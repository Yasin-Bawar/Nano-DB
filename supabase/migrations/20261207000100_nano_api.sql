-- NANO online database: functions called by the desktop application through
-- the Supabase Data API (POST /rest/v1/rpc/<name>, body {"body": {...}}).
--
-- Public entry points (callable with the anon/publishable key):
--   nano_health       protocol check
--   nano_shops        list of shops a new computer can join
--   nano_create_shop  register a new shop and its first computer (needs the signup code)
--   nano_join         connect a computer to an existing shop (needs an administrator)
--   nano_push         upload change groups          (needs a device key)
--   nano_pull         download changes since cursor (needs a device key)
--
-- Errors meant for the user are raised with SQLSTATE PTxxx, which the Data
-- API turns into HTTP status xxx; the message is shown in the application.

-- ---------------------------------------------------------------- helpers

CREATE OR REPLACE FUNCTION nano.header(p_name text) RETURNS text
LANGUAGE sql STABLE SET search_path = '' AS $$
  SELECT nullif(current_setting('request.headers', true), '')::json ->> p_name
$$;

CREATE OR REPLACE FUNCTION nano.client_ip() RETURNS text
LANGUAGE sql STABLE SET search_path = '' AS $$
  SELECT coalesce(nullif(btrim(split_part(nano.header('x-forwarded-for'), ',', 1)), ''), 'unknown')
$$;

CREATE OR REPLACE FUNCTION nano.token_hash(p_token text) RETURNS text
LANGUAGE sql IMMUTABLE SET search_path = '' AS $$
  SELECT encode(extensions.digest(p_token, 'sha256'), 'hex')
$$;

-- Too many recent failures for this key?
CREATE OR REPLACE FUNCTION nano.throttled(p_key text, p_max int) RETURNS boolean
LANGUAGE sql STABLE SET search_path = '' AS $$
  SELECT count(*) >= p_max FROM nano.auth_failures
  WHERE key = p_key AND created_at > now() - interval '15 minutes'
$$;

CREATE OR REPLACE FUNCTION nano.fail(p_code text, p_message text) RETURNS jsonb
LANGUAGE sql IMMUTABLE SET search_path = '' AS $$
  SELECT jsonb_build_object('ok', false, 'code', p_code, 'message', p_message)
$$;

-- The computer making this request, from its device key.
CREATE OR REPLACE FUNCTION nano.auth_device() RETURNS nano.devices
LANGUAGE plpgsql SET search_path = '' AS $$
DECLARE
  tok text := nano.header('x-nano-device-token');
  d nano.devices;
BEGIN
  IF tok IS NULL OR length(tok) < 32 THEN
    RAISE EXCEPTION USING ERRCODE = 'PT401', MESSAGE = 'کلید دستگاه ارسال نشده است';
  END IF;
  SELECT * INTO d FROM nano.devices WHERE token_hash = nano.token_hash(tok) AND revoked_at IS NULL;
  IF NOT FOUND THEN
    RAISE EXCEPTION USING ERRCODE = 'PT401',
      MESSAGE = 'این کمپیوتر در سرور ثبت نشده یا مسدود شده است. با مدیر تماس بگیرید.';
  END IF;
  IF d.last_seen_at IS NULL OR d.last_seen_at < now() - interval '1 minute' THEN
    UPDATE nano.devices SET last_seen_at = now() WHERE id = d.id;
  END IF;
  RETURN d;
END $$;

-- Same rules as nano_shared::permissions::has_permission.
CREATE OR REPLACE FUNCTION nano.has_permission(p_role text, p_custom text, p_perm text) RETURNS boolean
LANGUAGE plpgsql STABLE SET search_path = '' AS $$
DECLARE j jsonb;
BEGIN
  IF p_perm = 'none' THEN
    RETURN true;
  END IF;
  IF p_role = 'admin' THEN
    RETURN EXISTS (SELECT 1 FROM nano.permissions WHERE name = p_perm);
  END IF;
  IF p_role IS NULL OR p_role NOT IN ('sales', 'technician') THEN
    RETURN false;
  END IF;
  IF p_custom IS NOT NULL AND btrim(p_custom) <> '' THEN
    BEGIN
      j := p_custom::jsonb;
    EXCEPTION WHEN others THEN
      j := NULL;
    END;
    IF j IS NOT NULL AND jsonb_typeof(j) = 'array'
       AND NOT EXISTS (SELECT 1 FROM jsonb_array_elements(j) e WHERE jsonb_typeof(e) <> 'string') THEN
      RETURN j ? p_perm AND EXISTS (SELECT 1 FROM nano.permissions WHERE name = p_perm);
    END IF;
  END IF;
  RETURN EXISTS (SELECT 1 FROM nano.role_permissions WHERE role = p_role AND permission = p_perm);
END $$;

-- May the author of a change write this row?
CREATE OR REPLACE FUNCTION nano.author_can(d nano.devices, p_author text, p_entity text, p_row jsonb, p_cur jsonb)
RETURNS boolean LANGUAGE plpgsql STABLE SET search_path = '' AS $$
DECLARE u record;
BEGIN
  IF EXISTS (SELECT 1 FROM nano.entity_permissions WHERE entity = p_entity AND permission = 'none') THEN
    RETURN true;
  END IF;
  IF p_author = 'system' THEN
    -- Only the computer that created the shop may upload its first administrator and settings.
    RETURN d.bootstrap AND p_entity IN ('users', 'settings');
  END IF;
  SELECT role, permissions INTO u FROM nano.users
  WHERE shop_id = d.shop_id AND id::text = p_author AND active AND NOT deleted;
  IF NOT FOUND THEN
    RETURN false;
  END IF;
  IF EXISTS (SELECT 1 FROM nano.entity_permissions ep
             WHERE ep.entity = p_entity AND nano.has_permission(u.role, u.permissions, ep.permission)) THEN
    RETURN true;
  END IF;
  -- Anyone may change their own password, but not their role, permissions or status.
  IF p_entity = 'users' AND p_author = p_row ->> 'id' AND p_cur IS NOT NULL
     AND (p_row ->> 'role') IS NOT DISTINCT FROM (p_cur ->> 'role')
     AND (p_row ->> 'permissions') IS NOT DISTINCT FROM (p_cur ->> 'permissions')
     AND (p_row ->> 'active') IS NOT DISTINCT FROM (p_cur ->> 'active')
     AND (p_row ->> 'deleted') IS NOT DISTINCT FROM (p_cur ->> 'deleted')
     AND lower(p_row ->> 'username') IS NOT DISTINCT FROM lower(p_cur ->> 'username') THEN
    RETURN true;
  END IF;
  RETURN false;
END $$;

CREATE OR REPLACE FUNCTION nano.friendly_error(p_state text, p_constraint text, p_message text) RETURNS text
LANGUAGE sql IMMUTABLE SET search_path = '' AS $$
  SELECT CASE
    WHEN p_constraint = 'bicycles_frame_serial_uq' THEN 'بایسکل دیگری با این شماره شاسی در سرور ثبت شده است'
    WHEN p_constraint = 'batteries_serial_uq' THEN 'بتری دیگری با این شماره سریال در سرور ثبت شده است'
    WHEN p_constraint = 'products_sku_uq' THEN 'جنس دیگری با این کد در سرور ثبت شده است'
    WHEN p_constraint = 'users_username_uq' THEN 'این نام کاربری در سرور قبلاً ثبت شده است'
    WHEN p_constraint IN ('sales_invoice_no_uq', 'payments_receipt_no_uq', 'warranties_no_uq', 'service_orders_no_uq')
      THEN 'شماره سند تکراری است (کد دستگاه را بررسی کنید)'
    WHEN p_state LIKE '23%' THEN format('قواعد یکپارچگی داده رعایت نشده است (%s)', coalesce(nullif(p_constraint, ''), p_state))
    WHEN p_state LIKE '22%' THEN format('مقدار نامعتبر: %s', p_message)
    ELSE format('خطای پایگاه داده: %s', p_message)
  END
$$;

-- Business rules that need the whole shop's data.
CREATE OR REPLACE FUNCTION nano.check_business_rules(d nano.devices, p_group jsonb) RETURNS void
LANGUAGE plpgsql SET search_path = '' AS $$
DECLARE
  c jsonb;
  it text;
  n bigint;
BEGIN
  FOR c IN SELECT value FROM jsonb_array_elements(p_group -> 'changes') LOOP
    IF c ->> 'entity' = 'sale_items' THEN
      it := c -> 'row' ->> 'item_type';
      IF it IN ('bicycle', 'battery') THEN
        SELECT count(*) INTO n
        FROM nano.sale_items i JOIN nano.sales s ON s.shop_id = i.shop_id AND s.id = i.sale_id
        WHERE i.shop_id = d.shop_id AND i.item_type = it AND i.item_id::text = c -> 'row' ->> 'item_id'
          AND s.status = 'completed' AND NOT s.deleted AND NOT i.deleted;
        IF n > 1 THEN
          RAISE EXCEPTION USING ERRCODE = 'NR001',
            MESSAGE = 'این جنس قبلاً توسط کمپیوتر دیگری فروخته شده است: ' || coalesce(c -> 'row' ->> 'description', '');
        END IF;
      END IF;
    ELSIF c ->> 'entity' = 'users' THEN
      IF NOT EXISTS (SELECT 1 FROM nano.users WHERE shop_id = d.shop_id AND role = 'admin' AND active AND NOT deleted) THEN
        RAISE EXCEPTION USING ERRCODE = 'NR001', MESSAGE = 'حداقل یک مدیر فعال باید باقی بماند';
      END IF;
    END IF;
  END LOOP;
END $$;

-- Apply the changes of one group. Raises NC001 (conflict) or NR001 (rejected).
-- p_chain maps "entity:id" to [base_version, new_version] for rows changed by
-- earlier groups of the same upload.
CREATE OR REPLACE FUNCTION nano.apply_changes(d nano.devices, p_group jsonb, p_chain jsonb) RETURNS jsonb
LANGUAGE plpgsql SET search_path = '' AS $$
DECLARE
  c jsonb;
  ent text;
  rid text;
  r jsonb;
  cur jsonb;
  ins_only boolean;
  base bigint;
  k text;
  seq bigint;
  newv bigint;
  cols text;
  applied jsonb := '[]'::jsonb;
  local_chain jsonb := '{}'::jsonb;
BEGIN
  IF jsonb_typeof(p_group -> 'changes') IS DISTINCT FROM 'array' THEN
    RAISE EXCEPTION USING ERRCODE = 'NR001', MESSAGE = 'گروه تغییرات نامعتبر است';
  END IF;
  FOR c IN SELECT value FROM jsonb_array_elements(p_group -> 'changes') LOOP
    ent := c ->> 'entity';
    rid := c ->> 'id';
    SELECT e.insert_only INTO ins_only FROM nano.entities e WHERE e.name = ent;
    IF NOT FOUND THEN
      RAISE EXCEPTION USING ERRCODE = 'NR001', MESSAGE = 'نوع رکورد ناشناخته: ' || coalesce(ent, '');
    END IF;
    r := c -> 'row';
    IF r IS NULL OR jsonb_typeof(r) <> 'object' THEN
      RAISE EXCEPTION USING ERRCODE = 'NR001', MESSAGE = 'رکورد نامعتبر';
    END IF;
    IF rid IS NULL OR (r ->> 'id') IS DISTINCT FROM rid THEN
      RAISE EXCEPTION USING ERRCODE = 'NR001', MESSAGE = 'شناسه رکورد مطابقت ندارد';
    END IF;
    -- Only registry columns are kept; the row must pass the shared validation rules.
    r := nano.clean_row(ent, r);
    PERFORM nano.validate_row(ent, r);

    EXECUTE format('SELECT to_jsonb(t) FROM nano.%I t WHERE t.shop_id = $1 AND t.id::text = $2 FOR UPDATE', ent)
      INTO cur USING d.shop_id, rid;

    IF NOT nano.author_can(d, coalesce(r ->> 'updated_by', ''), ent, r, cur) THEN
      RAISE EXCEPTION USING ERRCODE = 'NR001', MESSAGE = format('کاربر صلاحیت ثبت این تغییر را ندارد (%s)', ent);
    END IF;

    base := coalesce((c ->> 'base_version')::bigint, 0);
    k := ent || ':' || rid;
    IF p_chain ? k AND (p_chain -> k ->> 0)::bigint = base THEN
      base := (p_chain -> k ->> 1)::bigint;
    END IF;

    IF cur IS NULL THEN
      IF base <> 0 THEN
        RAISE EXCEPTION USING ERRCODE = 'NR001', MESSAGE = 'این رکورد در سرور وجود ندارد';
      END IF;
      seq := nextval('nano.change_seq');
      r := r || jsonb_build_object('version', 1, 'origin_device', d.id::text, 'server_seq', seq, 'shop_id', d.shop_id);
      EXECUTE format('INSERT INTO nano.%I SELECT * FROM jsonb_populate_record(NULL::nano.%I, $1)', ent, ent) USING r;
      newv := 1;
    ELSIF (cur ->> 'version')::bigint <> base THEN
      RAISE EXCEPTION USING ERRCODE = 'NC001', MESSAGE = 'این رکورد در کمپیوتر دیگری تغییر کرده است';
    ELSIF ins_only THEN
      -- Append-only rows never change; an identical re-send is accepted.
      applied := applied || jsonb_build_array(jsonb_build_object('entity', ent, 'id', rid,
        'version', (cur ->> 'version')::bigint, 'server_seq', (cur ->> 'server_seq')::bigint));
      CONTINUE;
    ELSE
      seq := nextval('nano.change_seq');
      newv := (cur ->> 'version')::bigint + 1;
      -- Creation metadata can never be changed by a client.
      r := r || jsonb_build_object('created_at', cur -> 'created_at', 'created_by', cur -> 'created_by',
        'origin_device', cur -> 'origin_device', 'version', newv, 'server_seq', seq, 'shop_id', d.shop_id);
      SELECT string_agg(quote_ident(attname), ', ' ORDER BY attnum) INTO cols
      FROM pg_catalog.pg_attribute
      WHERE attrelid = format('nano.%I', ent)::regclass AND attnum > 0 AND NOT attisdropped;
      EXECUTE format('UPDATE nano.%I t SET (%s) = (SELECT %s FROM jsonb_populate_record(NULL::nano.%I, $1)) '
                     'WHERE t.shop_id = $2 AND t.id::text = $3', ent, cols, cols, ent)
        USING r, d.shop_id, rid;
    END IF;
    local_chain := local_chain || jsonb_build_object(k, jsonb_build_array(coalesce((c ->> 'base_version')::bigint, 0), newv));
    applied := applied || jsonb_build_array(jsonb_build_object('entity', ent, 'id', rid, 'version', newv, 'server_seq', seq));
  END LOOP;

  -- Foreign keys are checked at the end of each group.
  SET CONSTRAINTS ALL IMMEDIATE;
  SET CONSTRAINTS ALL DEFERRED;
  PERFORM nano.check_business_rules(d, p_group);
  RETURN jsonb_build_object('applied', applied, 'chain', p_chain || local_chain);
END $$;

-- Apply one group atomically. Nothing of a refused group is stored; the
-- result then carries the server's current copy of every row it touched.
CREATE OR REPLACE FUNCTION nano.apply_group(d nano.devices, p_group jsonb, p_chain jsonb) RETURNS jsonb
LANGUAGE plpgsql SET search_path = '' AS $$
DECLARE
  res jsonb;
  st text;
  msg text;
  cname text;
  state text;
  c jsonb;
  cur jsonb;
  srv jsonb := '[]'::jsonb;
BEGIN
  BEGIN
    SET CONSTRAINTS ALL DEFERRED;
    res := nano.apply_changes(d, p_group, p_chain);
    RETURN jsonb_build_object(
      'applied', true,
      'chain', res -> 'chain',
      'result', jsonb_build_object('group_id', p_group ->> 'group_id', 'status', 'applied',
                                   'applied', res -> 'applied', 'server_rows', '[]'::jsonb));
  EXCEPTION WHEN OTHERS THEN
    GET STACKED DIAGNOSTICS state = RETURNED_SQLSTATE, msg = MESSAGE_TEXT, cname = CONSTRAINT_NAME;
    IF state = 'NC001' THEN
      st := 'conflict';
    ELSIF state = 'NR001' THEN
      st := 'rejected';
    ELSE
      st := 'rejected';
      msg := nano.friendly_error(state, cname, msg);
    END IF;
  END;
  FOR c IN SELECT value FROM jsonb_array_elements(coalesce(p_group -> 'changes', '[]'::jsonb)) LOOP
    IF EXISTS (SELECT 1 FROM nano.entities WHERE name = c ->> 'entity') THEN
      cur := NULL;
      EXECUTE format('SELECT jsonb_build_object(''entity'', %L, ''server_seq'', t.server_seq, '
                     '''row'', to_jsonb(t) - ''server_seq'' - ''shop_id'') '
                     'FROM nano.%I t WHERE t.shop_id = $1 AND t.id::text = $2', c ->> 'entity', c ->> 'entity')
        INTO cur USING d.shop_id, c ->> 'id';
      IF cur IS NOT NULL THEN
        srv := srv || jsonb_build_array(cur);
      END IF;
    END IF;
  END LOOP;
  RETURN jsonb_build_object(
    'applied', false,
    'chain', p_chain,
    'result', jsonb_build_object('group_id', p_group ->> 'group_id', 'status', st, 'message', msg,
                                 'applied', '[]'::jsonb, 'server_rows', srv));
END $$;

-- Tell the shop's computers that new changes are available (Supabase
-- Realtime broadcast). Only a timestamp is sent; computers then pull. Best
-- effort: without Realtime, computers still synchronize every minute.
CREATE OR REPLACE FUNCTION nano.notify_shop(p_shop uuid) RETURNS void
LANGUAGE plpgsql SET search_path = '' AS $$
DECLARE topic text;
BEGIN
  IF to_regprocedure('realtime.send(jsonb,text,text,boolean)') IS NULL THEN
    RETURN;
  END IF;
  SELECT realtime_topic INTO topic FROM nano.shops WHERE id = p_shop;
  EXECUTE 'SELECT realtime.send($1, $2, $3, false)'
    USING jsonb_build_object('at', now()), 'changes', 'nano-' || topic;
EXCEPTION WHEN OTHERS THEN
  NULL;
END $$;

CREATE OR REPLACE FUNCTION nano.valid_device(p_id text, p_name text) RETURNS void
LANGUAGE plpgsql IMMUTABLE SET search_path = '' AS $$
BEGIN
  IF p_id IS NULL OR p_id !~ '^[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}$' THEN
    RAISE EXCEPTION USING ERRCODE = 'PT400', MESSAGE = 'شناسه دستگاه نامعتبر است';
  END IF;
  IF p_name IS NULL OR length(btrim(p_name)) NOT BETWEEN 1 AND 80 THEN
    RAISE EXCEPTION USING ERRCODE = 'PT400', MESSAGE = 'نام کمپیوتر الزامی است';
  END IF;
END $$;

-- Device code for a computer joining a shop: the one it already uses in its
-- document numbers, or the next free D01, D02, ...
CREATE OR REPLACE FUNCTION nano.device_code(p_shop uuid, p_requested text) RETURNS text
LANGUAGE plpgsql SET search_path = '' AS $$
DECLARE
  n int;
  candidate text;
BEGIN
  IF p_requested IS NOT NULL AND p_requested <> '' THEN
    IF p_requested !~ '^[A-Za-z0-9]{1,8}$' THEN
      RAISE EXCEPTION USING ERRCODE = 'PT400', MESSAGE = 'کد دستگاه نامعتبر است';
    END IF;
    IF EXISTS (SELECT 1 FROM nano.devices WHERE shop_id = p_shop AND code = p_requested) THEN
      RAISE EXCEPTION USING ERRCODE = 'PT409',
        MESSAGE = format('کد دستگاه %s قبلاً به کمپیوتر دیگری داده شده است', p_requested);
    END IF;
    RETURN p_requested;
  END IF;
  SELECT count(*) INTO n FROM nano.devices WHERE shop_id = p_shop;
  LOOP
    n := n + 1;
    candidate := 'D' || lpad(n::text, 2, '0');
    EXIT WHEN NOT EXISTS (SELECT 1 FROM nano.devices WHERE shop_id = p_shop AND code = candidate);
  END LOOP;
  RETURN candidate;
END $$;

-- ------------------------------------------------------------- public API

CREATE OR REPLACE FUNCTION public.nano_health(body jsonb DEFAULT '{}'::jsonb) RETURNS jsonb
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = '' AS $$
  SELECT jsonb_build_object('status', 'ok', 'protocol', 1, 'server_time', now())
$$;

-- Shops a new computer can join (name and city only).
CREATE OR REPLACE FUNCTION public.nano_shops(body jsonb DEFAULT '{}'::jsonb) RETURNS jsonb
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = '' AS $$
  SELECT coalesce(jsonb_agg(jsonb_build_object('id', s.id, 'name', s.name, 'city', s.city) ORDER BY s.name), '[]'::jsonb)
  FROM nano.shops s
  WHERE s.listed AND EXISTS (SELECT 1 FROM nano.devices d WHERE d.shop_id = s.id AND d.revoked_at IS NULL)
$$;

-- Register a new shop with its first computer. Needs the signup code set by
-- the operator with nano.set_signup_code().
CREATE OR REPLACE FUNCTION public.nano_create_shop(body jsonb) RETURNS jsonb
LANGUAGE plpgsql SECURITY DEFINER SET search_path = '' AS $$
DECLARE
  expected text;
  fail_key text := 'signup:' || nano.client_ip();
  shop nano.shops;
  code text;
  tok text;
BEGIN
  SELECT value INTO expected FROM nano.config WHERE key = 'signup_code_hash';
  IF expected IS NULL THEN
    RAISE EXCEPTION USING ERRCODE = 'PT403', MESSAGE = 'ثبت فروشگاه جدید روی این سرور فعال نیست';
  END IF;
  IF nano.throttled(fail_key, 10) THEN
    RETURN nano.fail('TOO_MANY', 'تلاش‌های ناموفق زیاد بود. ۱۵ دقیقه بعد دوباره تلاش کنید.');
  END IF;
  IF nano.token_hash(coalesce(body ->> 'signup_code', '')) <> expected THEN
    INSERT INTO nano.auth_failures(key) VALUES (fail_key);
    RETURN nano.fail('UNAUTHORIZED', 'کد ثبت فروشگاه نادرست است');
  END IF;
  PERFORM nano.valid_device(body ->> 'device_id', body ->> 'device_name');
  IF length(btrim(coalesce(body ->> 'shop_name', ''))) NOT BETWEEN 1 AND 120 THEN
    RAISE EXCEPTION USING ERRCODE = 'PT400', MESSAGE = 'نام فروشگاه الزامی است';
  END IF;
  IF EXISTS (SELECT 1 FROM nano.devices WHERE id = (body ->> 'device_id')::uuid) THEN
    RAISE EXCEPTION USING ERRCODE = 'PT409', MESSAGE = 'این کمپیوتر قبلاً در سرور ثبت شده است';
  END IF;

  INSERT INTO nano.shops(name, city) VALUES (btrim(body ->> 'shop_name'), nullif(btrim(body ->> 'city'), ''))
  RETURNING * INTO shop;
  code := nano.device_code(shop.id, body ->> 'requested_code');
  tok := encode(extensions.gen_random_bytes(32), 'hex');
  INSERT INTO nano.devices(id, shop_id, name, code, token_hash, bootstrap, registered_by)
  VALUES ((body ->> 'device_id')::uuid, shop.id, btrim(body ->> 'device_name'), code, nano.token_hash(tok), true, 'signup');
  INSERT INTO nano.server_events(event, shop_id, device_id, details)
  VALUES ('shop.created', shop.id, (body ->> 'device_id')::uuid, jsonb_build_object('name', shop.name, 'ip', nano.client_ip()));
  RETURN jsonb_build_object('ok', true, 'device_id', body ->> 'device_id', 'device_code', code, 'device_token', tok,
                            'shop_id', shop.id, 'shop_name', shop.name, 'server_empty', true);
END $$;

-- Connect a computer to an existing shop with an administrator's username and password.
CREATE OR REPLACE FUNCTION public.nano_join(body jsonb) RETURNS jsonb
LANGUAGE plpgsql SECURITY DEFINER SET search_path = '' AS $$
DECLARE
  shop nano.shops;
  uname text := lower(btrim(coalesce(body ->> 'admin_username', '')));
  pw text := coalesce(body ->> 'admin_password', '');
  user_key text;
  shop_key text;
  admin record;
  ok boolean;
  existing nano.devices;
  code text;
  tok text;
BEGIN
  IF coalesce(body ->> 'shop_id', '') !~ '^[0-9a-fA-F-]{36}$' THEN
    RAISE EXCEPTION USING ERRCODE = 'PT400', MESSAGE = 'فروشگاه را انتخاب کنید';
  END IF;
  SELECT * INTO shop FROM nano.shops WHERE id = (body ->> 'shop_id')::uuid;
  IF NOT FOUND THEN
    RAISE EXCEPTION USING ERRCODE = 'PT404', MESSAGE = 'این فروشگاه در سرور پیدا نشد';
  END IF;
  PERFORM nano.valid_device(body ->> 'device_id', body ->> 'device_name');

  user_key := 'join:' || shop.id || ':' || uname;
  shop_key := 'join-shop:' || shop.id;
  IF nano.throttled(user_key, 5) OR nano.throttled(shop_key, 30) THEN
    RETURN nano.fail('TOO_MANY', 'تلاش‌های ناموفق زیاد بود. ۱۵ دقیقه بعد دوباره تلاش کنید.');
  END IF;

  SELECT id, password_bcrypt INTO admin FROM nano.users
  WHERE shop_id = shop.id AND lower(username) = uname AND role = 'admin' AND active AND NOT deleted;
  IF FOUND AND admin.password_bcrypt IS NOT NULL THEN
    ok := extensions.crypt(pw, admin.password_bcrypt) = admin.password_bcrypt;
  ELSE
    -- Same amount of work for unknown users.
    PERFORM extensions.crypt(pw, '$2a$10$edXyHROxo6UXaLOTPb6nYePodnfzhKPE1nLWMalNWo8Icq3IrJ2ye');
    ok := false;
  END IF;
  IF NOT ok THEN
    INSERT INTO nano.auth_failures(key) VALUES (user_key), (shop_key);
    RETURN nano.fail('UNAUTHORIZED', 'نام کاربری یا رمز عبور مدیر نادرست است');
  END IF;

  PERFORM pg_advisory_xact_lock(hashtextextended('nano-devices:' || shop.id, 0));
  SELECT * INTO existing FROM nano.devices WHERE id = (body ->> 'device_id')::uuid;
  IF FOUND AND existing.shop_id <> shop.id THEN
    RAISE EXCEPTION USING ERRCODE = 'PT409', MESSAGE = 'این کمپیوتر به فروشگاه دیگری وصل است';
  END IF;
  code := CASE WHEN existing.id IS NOT NULL THEN existing.code ELSE nano.device_code(shop.id, body ->> 'requested_code') END;
  tok := encode(extensions.gen_random_bytes(32), 'hex');
  INSERT INTO nano.devices(id, shop_id, name, code, token_hash, registered_by)
  VALUES ((body ->> 'device_id')::uuid, shop.id, btrim(body ->> 'device_name'), code, nano.token_hash(tok), admin.id::text)
  ON CONFLICT (id) DO UPDATE SET name = excluded.name, token_hash = excluded.token_hash,
    revoked_at = NULL, registered_by = excluded.registered_by;
  DELETE FROM nano.auth_failures WHERE key = user_key;
  INSERT INTO nano.server_events(event, shop_id, device_id, details)
  VALUES ('device.joined', shop.id, (body ->> 'device_id')::uuid,
          jsonb_build_object('name', body ->> 'device_name', 'code', code, 'by', admin.id, 'ip', nano.client_ip()));
  RETURN jsonb_build_object('ok', true, 'device_id', body ->> 'device_id', 'device_code', code, 'device_token', tok,
                            'shop_id', shop.id, 'shop_name', shop.name, 'server_empty', false);
END $$;

-- Upload change groups. Each group is applied atomically or not at all.
CREATE OR REPLACE FUNCTION public.nano_push(body jsonb) RETURNS jsonb
LANGUAGE plpgsql SECURITY DEFINER SET search_path = '' AS $$
DECLARE
  d nano.devices := nano.auth_device();
  g jsonb;
  r jsonb;
  chain jsonb := '{}'::jsonb;
  results jsonb := '[]'::jsonb;
  any_applied boolean := false;
BEGIN
  IF coalesce((body ->> 'protocol')::int, 0) <> 1 THEN
    RAISE EXCEPTION USING ERRCODE = 'PT400', MESSAGE = 'نسخه پروتکل همگام‌سازی پشتیبانی نمی‌شود';
  END IF;
  IF (body ->> 'device_id') IS DISTINCT FROM d.id::text THEN
    RAISE EXCEPTION USING ERRCODE = 'PT403', MESSAGE = 'شناسه دستگاه با کلید آن مطابقت ندارد';
  END IF;
  IF jsonb_typeof(body -> 'groups') IS DISTINCT FROM 'array' OR jsonb_array_length(body -> 'groups') > 200 THEN
    RAISE EXCEPTION USING ERRCODE = 'PT400', MESSAGE = 'تعداد تغییرات ارسالی بیش از حد مجاز است';
  END IF;
  -- One writer per shop at a time, so change numbers become visible in order.
  PERFORM pg_advisory_xact_lock(hashtextextended('nano-push:' || d.shop_id, 0));
  FOR g IN SELECT value FROM jsonb_array_elements(body -> 'groups') LOOP
    r := nano.apply_group(d, g, chain);
    chain := r -> 'chain';
    results := results || jsonb_build_array(r -> 'result');
    any_applied := any_applied OR (r ->> 'applied')::boolean;
  END LOOP;
  IF any_applied THEN
    PERFORM nano.notify_shop(d.shop_id);
  END IF;
  RETURN jsonb_build_object('results', results);
END $$;

-- Download this shop's changes with server_seq > cursor.
CREATE OR REPLACE FUNCTION public.nano_pull(body jsonb) RETURNS jsonb
LANGUAGE plpgsql SECURITY DEFINER SET search_path = '' AS $$
DECLARE
  d nano.devices := nano.auth_device();
  cur bigint := coalesce((body ->> 'cursor')::bigint, 0);
  lim int := least(greatest(coalesce((body ->> 'limit')::int, 500), 1), 1000);
  ent text;
  part jsonb;
  rows jsonb := '[]'::jsonb;
  page jsonb;
  total int;
  latest bigint;
  shop nano.shops;
BEGIN
  FOR ent IN SELECT name FROM nano.entities ORDER BY ord LOOP
    EXECUTE format('SELECT coalesce(jsonb_agg(x ORDER BY (x ->> ''server_seq'')::bigint), ''[]''::jsonb) FROM ('
                   '  SELECT jsonb_build_object(''entity'', %L, ''server_seq'', t.server_seq,'
                   '         ''row'', to_jsonb(t) - ''server_seq'' - ''shop_id'') AS x'
                   '  FROM nano.%I t WHERE t.shop_id = $1 AND t.server_seq > $2 ORDER BY t.server_seq LIMIT $3) s',
                   ent, ent)
      INTO part USING d.shop_id, cur, lim + 1;
    rows := rows || part;
  END LOOP;
  total := jsonb_array_length(rows);
  SELECT coalesce(jsonb_agg(x ORDER BY (x ->> 'server_seq')::bigint), '[]'::jsonb) INTO page
  FROM (SELECT x FROM jsonb_array_elements(rows) x ORDER BY (x ->> 'server_seq')::bigint LIMIT lim) s;
  SELECT CASE WHEN is_called THEN last_value ELSE 0 END INTO latest FROM nano.change_seq;
  SELECT * INTO shop FROM nano.shops WHERE id = d.shop_id;
  RETURN jsonb_build_object(
    'changes', page,
    'next_cursor', coalesce((page -> -1 ->> 'server_seq')::bigint, cur),
    'has_more', total > lim,
    'latest_seq', latest,
    'epoch', shop.epoch,
    'shop_id', shop.id,
    'shop_name', shop.name,
    'realtime_topic', shop.realtime_topic);
END $$;

-- ------------------------------------------------- operator functions
-- Run these in the Supabase SQL editor; they are not reachable through the API.

-- Set (or change) the code needed to register a new shop.
CREATE OR REPLACE FUNCTION nano.set_signup_code(p_code text) RETURNS text
LANGUAGE plpgsql SET search_path = '' AS $$
BEGIN
  IF p_code IS NULL OR length(p_code) < 12 THEN
    RAISE EXCEPTION 'signup code must have at least 12 characters';
  END IF;
  INSERT INTO nano.config(key, value) VALUES ('signup_code_hash', nano.token_hash(p_code))
  ON CONFLICT (key) DO UPDATE SET value = excluded.value;
  RETURN 'signup code set';
END $$;

-- After restoring the database from a backup: every computer stops
-- synchronizing until an administrator runs «ارسال دوباره اطلاعات به سرور».
CREATE OR REPLACE FUNCTION nano.mark_restored() RETURNS text
LANGUAGE plpgsql SET search_path = '' AS $$
BEGIN
  UPDATE nano.shops SET epoch = gen_random_uuid()::text;
  INSERT INTO nano.server_events(event) VALUES ('database.marked_restored');
  RETURN 'database marked as restored';
END $$;

-- Block a lost or stolen computer.
CREATE OR REPLACE FUNCTION nano.revoke_device(p_device uuid) RETURNS text
LANGUAGE plpgsql SET search_path = '' AS $$
BEGIN
  UPDATE nano.devices SET revoked_at = now() WHERE id = p_device;
  IF NOT FOUND THEN
    RETURN 'device not found';
  END IF;
  INSERT INTO nano.server_events(event, device_id) VALUES ('device.revoked', p_device);
  RETURN 'device revoked';
END $$;

-- Computers per shop, for the operator.
CREATE OR REPLACE VIEW nano.device_list AS
  SELECT s.name AS shop, d.code, d.name, d.id, d.created_at, d.last_seen_at, d.revoked_at
  FROM nano.devices d JOIN nano.shops s ON s.id = d.shop_id
  ORDER BY s.name, d.code;

-- ------------------------------------------------------------- privileges

REVOKE ALL ON ALL FUNCTIONS IN SCHEMA nano FROM PUBLIC;
REVOKE ALL ON FUNCTION public.nano_health(jsonb), public.nano_shops(jsonb), public.nano_create_shop(jsonb),
  public.nano_join(jsonb), public.nano_push(jsonb), public.nano_pull(jsonb) FROM PUBLIC;
DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'anon') THEN
    GRANT EXECUTE ON FUNCTION public.nano_health(jsonb), public.nano_shops(jsonb), public.nano_create_shop(jsonb),
      public.nano_join(jsonb), public.nano_push(jsonb), public.nano_pull(jsonb) TO anon;
  END IF;
  IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'authenticated') THEN
    GRANT EXECUTE ON FUNCTION public.nano_health(jsonb), public.nano_shops(jsonb), public.nano_create_shop(jsonb),
      public.nano_join(jsonb), public.nano_push(jsonb), public.nano_pull(jsonb) TO authenticated;
  END IF;
END $$;
