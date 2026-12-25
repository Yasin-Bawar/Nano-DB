-- NANO Parts Manager — the synchronization protocol, in the database.
--
-- NANO Sales talks to an axum service (`crates/nano-server`) which applies
-- change groups in a transaction. NANO Parts Manager talks to Supabase
-- directly, so the same work happens here instead: these functions are the
-- server half of the protocol, and the wire types are unchanged
-- (`nano_shared::sync`), so the desktop core's outbox, conflict handling and
-- recovery all work exactly as they do for Sales.
--
-- Why this is safe without a service in front of it:
--
--   * Every function is SECURITY DEFINER and does its own authentication.
--   * The tables are revoked from `anon` and `authenticated` (migration 004),
--     so a client cannot reach a row except through these functions.
--   * Each group runs inside a `begin … exception` block, which in PL/pgSQL is
--     a real subtransaction — the same savepoint-per-group behaviour the axum
--     server relies on. A group applies completely or not at all.
--   * `version` gives optimistic concurrency, so two computers editing one row
--     produce a conflict rather than a silent overwrite.

-- pgcrypto, for the token hashing and password checking just below. It used
-- to be installed by 004_security.sql, two files after the first use: every
-- Supabase project has it already, so nothing complained there, but applying
-- these migrations to a plain PostgreSQL failed here with
-- `function digest(text, unknown) does not exist`.
create schema if not exists extensions;
create extension if not exists pgcrypto with schema extensions;

-- ------------------------------------------------------------------ helpers

create or replace function stock.hash_token(token text)
returns text language sql immutable as $$
  select encode(extensions.digest(token, 'sha256'), 'hex');
$$;

-- Authenticate a device by its bearer token, and record that it was seen.
-- Returns null when the token is unknown or revoked.
create or replace function stock.auth_device(token text)
returns stock.devices language plpgsql security definer set search_path = stock, public as $$
declare
  d stock.devices;
begin
  if token is null or length(token) <> 64 then
    return null;
  end if;
  update stock.devices
     set last_seen_at = now()
   where token_hash = stock.hash_token(token) and revoked_at is null
  returning * into d;
  return d;
end;
$$;

-- Does the person who wrote this row have the permission the entity needs?
--
-- Re-checked here because the desktop's own check can be bypassed by a
-- tampered client: the warehouse role may move stock, and nothing it sends can
-- make it an administrator.
create or replace function stock.author_can(author text, needed text)
returns boolean language plpgsql security definer set search_path = stock, public as $$
declare
  u stock.users;
  custom jsonb;
begin
  -- The marker permission every authenticated author has (the audit log).
  if needed = 'none' then
    return true;
  end if;
  -- First-run rows are written before any account exists.
  if author = 'system' then
    return true;
  end if;
  select * into u from stock.users where id::text = author and active and not deleted;
  if not found then
    return false;
  end if;
  if u.role = 'admin' then
    return true;
  end if;
  -- A narrowed list on the account wins over the role's defaults.
  if u.permissions is not null and btrim(u.permissions) <> '' then
    begin
      custom := u.permissions::jsonb;
    exception when others then
      custom := null;
    end;
    if custom is not null then
      return custom ? needed;
    end if;
  end if;
  -- The warehouse role's defaults, mirroring
  -- `nano_shared::permissions::Role::default_permissions`.
  if u.role = 'warehouse' then
    return needed in ('parts.view', 'parts.edit', 'stock.view', 'stock.move', 'stock.count',
                      'purchasing.view', 'purchasing.edit', 'suppliers.edit', 'stock_reports.view');
  end if;
  return false;
end;
$$;

-- ------------------------------------------------------------------- health

create or replace function stock.sync_health()
returns jsonb language plpgsql security definer set search_path = stock, public as $$
begin
  return jsonb_build_object(
    'status', 'ok',
    -- Must equal `nano_shared::SYNC_PROTOCOL_VERSION`; the client refuses to
    -- talk to a server that disagrees.
    'protocol', 1,
    'server_time', to_char(now() at time zone 'utc', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"')
  );
end;
$$;

-- --------------------------------------------------------------- registering

-- Attach a computer to this warehouse.
--
-- The first one may use the bootstrap token, and only while no account exists
-- yet. After that a computer needs an administrator's credentials, verified
-- against the replicated `users` table.
create or replace function stock.sync_register(payload jsonb)
returns jsonb language plpgsql security definer set search_path = stock, public as $$
declare
  dev_id uuid := (payload->>'device_id')::uuid;
  dev_name text := coalesce(nullif(btrim(payload->>'device_name'), ''), 'NANO-PC');
  requested text := nullif(btrim(payload->>'requested_code'), '');
  bootstrap_token text := payload->>'bootstrap_token';
  admin_user text := lower(nullif(btrim(payload->>'admin_username'), ''));
  admin_pass text := payload->>'admin_password';
  expected text := current_setting('stock.bootstrap_token', true);
  users_exist boolean;
  is_bootstrap boolean := false;
  new_token text;
  dev_code text;
  u stock.users;
begin
  if dev_id is null then
    raise exception 'device_id الزامی است' using errcode = 'invalid_parameter_value';
  end if;
  perform pg_advisory_xact_lock(7102);

  select exists (select 1 from stock.users where not deleted) into users_exist;

  if not users_exist then
    -- Nothing here yet: the bootstrap token is the only way in.
    if expected is null or btrim(expected) = '' or bootstrap_token is null
       or length(bootstrap_token) < 16 or bootstrap_token <> expected then
      raise exception 'توکن راه‌اندازی نادرست است' using errcode = 'insufficient_privilege';
    end if;
    is_bootstrap := true;
  else
    if admin_user is null or admin_pass is null then
      raise exception 'اطلاعات ورود مدیر لازم است' using errcode = 'insufficient_privilege';
    end if;
    select * into u from stock.users
     where lower(username) = admin_user and role = 'admin' and active and not deleted;
    if not found or u.password_hash is null
       or not (extensions.crypt(admin_pass, u.password_hash) = u.password_hash) then
      raise exception 'نام کاربری یا رمز عبور مدیر نادرست است' using errcode = 'insufficient_privilege';
    end if;
  end if;

  new_token := encode(extensions.gen_random_bytes(32), 'hex');

  -- `dev_code`, not `code`: a PL/pgSQL variable sharing a name with a column
  -- of a table the body queries makes every mention of it ambiguous, and
  -- PostgreSQL refuses the statement (SQLSTATE 42702) rather than guess.
  -- A computer that has already issued document numbers keeps its code, or its
  -- next invoice number could collide with another computer's.
  if requested is not null and not exists (
       select 1 from stock.devices where code = requested and id <> dev_id) then
    dev_code := requested;
  else
    select coalesce(c, 'D01') into dev_code from (
      select 'D' || lpad((coalesce(max(substring(code from 2)::int), 0) + 1)::text, 2, '0') as c
        from stock.devices where code ~ '^D[0-9]+$') s;
  end if;

  insert into stock.devices (id, name, code, token_hash, bootstrap, registered_by)
  values (dev_id, dev_name, dev_code, stock.hash_token(new_token), is_bootstrap, admin_user)
  on conflict (id) do update
    set name = excluded.name,
        token_hash = excluded.token_hash,
        revoked_at = null,
        registered_by = excluded.registered_by
  returning stock.devices.code into dev_code;

  insert into stock.server_events (event, device_id, details)
  values ('device.registered', dev_id, jsonb_build_object('bootstrap', is_bootstrap, 'code', dev_code));

  return jsonb_build_object(
    'device_id', dev_id,
    'device_code', dev_code,
    'device_token', new_token,
    'server_empty', not users_exist
  );
end;
$$;

-- -------------------------------------------------------------------- push

-- Apply one change to one table. Raises to abort the group it belongs to.
--
-- Returns the new version and server_seq so the caller can tell the device
-- what its row became.
create or replace function stock.apply_change(
  entity text, row_id text, base_version bigint, row_json jsonb,
  out new_version bigint, out new_seq bigint
) language plpgsql security definer set search_path = stock, public as $$
declare
  def stock.entity_defs;
  cols text;
  current_version bigint;
  current_row jsonb;
  payload jsonb;
begin
  select * into def from stock.entity_defs where name = entity;
  if not found then
    raise exception 'نوع رکورد ناشناخته: %', entity using errcode = 'undefined_table';
  end if;
  if coalesce(row_json->>'id', '') <> row_id then
    raise exception 'شناسه رکورد مطابقت ندارد' using errcode = 'invalid_parameter_value';
  end if;
  if not stock.author_can(coalesce(row_json->>'updated_by', 'system'), def.write_permission) then
    raise exception 'اجازه ثبت این رکورد را ندارید' using errcode = 'insufficient_privilege';
  end if;

  -- Only the columns this table really has; anything else a client invents is
  -- dropped rather than causing an error.
  --
  -- `version` and `server_seq` are left out even when the row carries them,
  -- and a device's row always carries `version`. Both statements below name
  -- those two themselves, from values this function decides, so taking the
  -- client's copy as well made the column appear twice:
  --
  --   column "version" specified more than once
  --
  -- Dropping them here is also the correct rule, not only the fix: a device
  -- may say which version it is editing, through `base_version`, but never
  -- what the new one is.
  select string_agg(quote_ident(column_name), ', '), jsonb_object_agg(column_name, row_json->column_name)
    into cols, payload
    from information_schema.columns
   where table_schema = 'stock' and table_name = entity
     and column_name not in ('server_seq', 'version')
     and row_json ? column_name;

  execute format('select version, to_jsonb(t) from stock.%I t where t.id::text = $1 for update', entity)
    into current_version, current_row using row_id;

  new_seq := nextval('stock.nano_change_seq');

  if current_version is null then
    if base_version <> 0 then
      -- The device is editing a row the server has never had: its copy is
      -- newer than anything here, which only happens after a restore.
      raise exception 'این رکورد در سرور وجود ندارد' using errcode = 'no_data_found';
    end if;
    new_version := 1;
    payload := payload || jsonb_build_object('version', new_version, 'server_seq', new_seq);
    execute format(
      'insert into stock.%I (%s, version, server_seq) select %s, $2, $3 from jsonb_populate_record(null::stock.%I, $1)',
      entity, cols, cols, entity)
      using payload, new_version, new_seq;
  else
    if def.insert_only then
      -- An append-only row that is sent twice is the same row; accept it
      -- without change rather than calling a retry a conflict.
      new_version := current_version;
      return;
    end if;
    if current_version <> base_version then
      raise exception 'این رکورد در کمپیوتر دیگری تغییر کرده است' using errcode = 'serialization_failure';
    end if;
    new_version := current_version + 1;
    -- Who created a row, and where, is history: an update never rewrites it.
    payload := payload
      || jsonb_build_object('version', new_version)
      || jsonb_build_object('created_at', current_row->'created_at',
                            'created_by', current_row->'created_by',
                            'origin_device', current_row->'origin_device');
    execute format(
      'update stock.%I t set (%s, version, server_seq) = (select %s, $2, $3 from jsonb_populate_record(null::stock.%I, $1)) where t.id::text = $4',
      entity, cols, cols, entity)
      using payload, new_version, new_seq, row_id;
  end if;
end;
$$;

-- The whole push: groups oldest first, each in its own subtransaction.
create or replace function stock.sync_push(token text, payload jsonb)
returns jsonb language plpgsql security definer set search_path = stock, public as $$
declare
  dev stock.devices;
  grp jsonb;
  change jsonb;
  results jsonb := '[]'::jsonb;
  applied jsonb;
  touched jsonb;
  v bigint;
  s bigint;
  group_count int;
begin
  dev := stock.auth_device(token);
  if dev.id is null then
    raise exception 'این کمپیوتر اجازه همگام‌سازی ندارد' using errcode = 'insufficient_privilege';
  end if;
  if coalesce((payload->>'protocol')::int, 0) <> 1 then
    raise exception 'نسخه پروتکل همگام‌سازی سازگار نیست' using errcode = 'feature_not_supported';
  end if;
  group_count := jsonb_array_length(coalesce(payload->'groups', '[]'::jsonb));
  if group_count > 200 then
    raise exception 'تعداد گروه‌های ارسالی زیاد است' using errcode = 'program_limit_exceeded';
  end if;

  -- One writer at a time, so `server_seq` becomes visible in the order it was
  -- allocated and a device pulling "everything after N" cannot skip a row.
  perform pg_advisory_xact_lock(7103);

  for grp in select * from jsonb_array_elements(coalesce(payload->'groups', '[]'::jsonb)) loop
    applied := '[]'::jsonb;
    touched := '[]'::jsonb;
    begin
      -- Foreign keys are checked when the group ends, not per row: a document
      -- and the movements pointing at it arrive together and in any order.
      set constraints all deferred;
      for change in select * from jsonb_array_elements(coalesce(grp->'changes', '[]'::jsonb)) loop
        touched := touched || jsonb_build_object('entity', change->>'entity', 'id', change->>'id');
        select new_version, new_seq into v, s from stock.apply_change(
          change->>'entity', change->>'id',
          coalesce((change->>'base_version')::bigint, 0), change->'row');
        applied := applied || jsonb_build_object(
          'entity', change->>'entity', 'id', change->>'id', 'version', v, 'server_seq', s);
      end loop;
      set constraints all immediate;
      results := results || jsonb_build_object(
        'group_id', grp->>'group_id', 'status', 'applied', 'applied', applied);
    exception
      when serialization_failure then
        results := results || jsonb_build_object(
          'group_id', grp->>'group_id', 'status', 'conflict',
          'message', 'این رکورد در کمپیوتر دیگری تغییر کرده است',
          'server_rows', stock.rows_for(touched));
      when others then
        results := results || jsonb_build_object(
          'group_id', grp->>'group_id', 'status', 'rejected',
          'message', stock.friendly_error(sqlstate, sqlerrm),
          'server_rows', stock.rows_for(touched));
    end;
  end loop;

  return jsonb_build_object('results', results);
end;
$$;

-- The server's copy of the rows a refused group touched, so the device can
-- show the person both sides of a conflict.
create or replace function stock.rows_for(touched jsonb)
returns jsonb language plpgsql security definer set search_path = stock, public as $$
declare
  t jsonb;
  out_rows jsonb := '[]'::jsonb;
  r jsonb;
  seq bigint;
begin
  for t in select * from jsonb_array_elements(coalesce(touched, '[]'::jsonb)) loop
    if not exists (select 1 from stock.entity_defs where name = t->>'entity') then
      continue;
    end if;
    execute format('select to_jsonb(x) - ''server_seq'', x.server_seq from stock.%I x where x.id::text = $1',
                   t->>'entity')
      into r, seq using t->>'id';
    if r is not null then
      out_rows := out_rows || jsonb_build_object('entity', t->>'entity', 'server_seq', seq, 'row', r);
    end if;
  end loop;
  return out_rows;
end;
$$;

-- Turn a constraint name into something the store keeper can act on.
create or replace function stock.friendly_error(state text, message text)
returns text language plpgsql immutable as $$
begin
  if message like '%parts_sku_uq%' then
    return 'این کود پرزه قبلاً برای قطعه دیگری ثبت شده است';
  elsif message like '%parts_barcode_uq%' or message like '%part_barcodes_barcode_uq%' then
    return 'این بارکد قبلاً برای قطعه دیگری ثبت شده است';
  elsif message like '%parts_code_uq%' then
    return 'این کد قطعه تکراری است';
  elsif message like '%users_username_uq%' then
    return 'این نام کاربری قبلاً استفاده شده است';
  elsif message like '%suppliers_name_uq%' then
    return 'این تأمین‌کننده قبلاً ثبت شده است';
  elsif message like '%stock_docs_no_uq%' or message like '%purchases_no_uq%'
     or message like '%stock_counts_no_uq%' then
    return 'شماره سند تکراری است';
  elsif message like '%count_items_uq%' then
    return 'این قطعه در همین شمارش دو بار ثبت شده است';
  elsif message like '%append-only%' then
    return 'حرکت انبار قابل تغییر نیست؛ یک حرکت اصلاحی ثبت کنید';
  elsif state = '23503' then
    return 'رکورد مرتبط در سرور پیدا نشد';
  elsif state = '23514' then
    return 'مقدار وارد شده با قواعد سیستم سازگار نیست';
  end if;
  return message;
end;
$$;

-- -------------------------------------------------------------------- pull

-- Everything with `server_seq` greater than the cursor, in registry order
-- within a sequence position so parents land before children.
create or replace function stock.sync_pull(token text, cursor_seq bigint, lim int)
returns jsonb language plpgsql security definer set search_path = stock, public as $$
declare
  dev stock.devices;
  def stock.entity_defs;
  page_limit int := least(greatest(coalesce(lim, 500), 1), 1000);
  all_rows jsonb := '[]'::jsonb;
  part jsonb;
  kept jsonb := '[]'::jsonb;
  item jsonb;
  bytes int := 0;
  next_cursor bigint := coalesce(cursor_seq, 0);
  has_more boolean := false;
  latest bigint;
  n int := 0;
begin
  dev := stock.auth_device(token);
  if dev.id is null then
    raise exception 'این کمپیوتر اجازه همگام‌سازی ندارد' using errcode = 'insufficient_privilege';
  end if;

  for def in select * from stock.entity_defs order by ordinal loop
    execute format($q$
      select coalesce(jsonb_agg(jsonb_build_object(
               'entity', %L, 'server_seq', t.server_seq, 'row', to_jsonb(t) - 'server_seq')
             order by t.server_seq), '[]'::jsonb)
        from (select * from stock.%I where server_seq > $1 order by server_seq limit $2) t
    $q$, def.name, def.name) into part using coalesce(cursor_seq, 0), page_limit + 1;
    all_rows := all_rows || part;
  end loop;

  -- Merge the per-table pages into one stream in global order.
  select coalesce(jsonb_agg(x order by (x->>'server_seq')::bigint), '[]'::jsonb)
    into all_rows from jsonb_array_elements(all_rows) x;

  -- Cut the page short when the rows are large; at least one always goes out,
  -- or a device holding a big row could never make progress.
  for item in select * from jsonb_array_elements(all_rows) loop
    exit when n >= page_limit;
    if n > 0 and bytes > 8 * 1024 * 1024 then
      has_more := true;
      exit;
    end if;
    bytes := bytes + length(item::text);
    kept := kept || item;
    next_cursor := (item->>'server_seq')::bigint;
    n := n + 1;
  end loop;
  if jsonb_array_length(all_rows) > n then
    has_more := true;
  end if;

  select case when is_called then last_value else 0 end into latest from stock.nano_change_seq;

  return jsonb_build_object(
    'changes', kept,
    'next_cursor', next_cursor,
    'has_more', has_more,
    'latest_seq', latest,
    -- A device compares this with what it last saw. A different value means
    -- the database was restored from a backup and has forgotten changes it had
    -- already accepted, so the device stops and asks a person.
    'epoch', (select value from stock.nano_meta where key = 'epoch')
  );
end;
$$;

-- Run after restoring this schema from a backup: every device then refuses to
-- sync until an administrator re-uploads what the server lost.
create or replace function stock.mark_restored()
returns text language plpgsql security definer set search_path = stock, public as $$
declare
  v text;
begin
  update stock.nano_meta set value = gen_random_uuid()::text where key = 'epoch' returning value into v;
  insert into stock.server_events (event, details) values ('server.marked_restored', jsonb_build_object('epoch', v));
  return v;
end;
$$;
