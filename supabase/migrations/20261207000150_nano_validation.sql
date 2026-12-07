-- NANO online database: row validation.
--
-- The same rules as crates/nano-shared/src/models.rs (validate_row), checked
-- again by the server for every uploaded row, so a modified or broken client
-- cannot store invalid data. Keep both in step.

CREATE OR REPLACE FUNCTION nano.vfail(p_field text, p_message text) RETURNS void
LANGUAGE plpgsql VOLATILE SET search_path = '' AS $$
BEGIN
  RAISE EXCEPTION USING ERRCODE = 'NR001', MESSAGE = p_field || ': ' || p_message;
END $$;

-- The value when it is a JSON string, else NULL.
CREATE OR REPLACE FUNCTION nano.vstr(r jsonb, f text) RETURNS text
LANGUAGE sql IMMUTABLE SET search_path = '' AS $$
  SELECT CASE WHEN jsonb_typeof(r -> f) = 'string' THEN r ->> f END
$$;

-- The value when it is a JSON integer (as serde_json's as_i64), else NULL.
CREATE OR REPLACE FUNCTION nano.vint(r jsonb, f text) RETURNS numeric
LANGUAGE sql IMMUTABLE SET search_path = '' AS $$
  SELECT CASE WHEN jsonb_typeof(r -> f) = 'number' AND (r -> f)::text ~ '^-?[0-9]{1,19}$'
              AND (r ->> f)::numeric BETWEEN -9223372036854775808 AND 9223372036854775807
         THEN (r ->> f)::numeric END
$$;

CREATE OR REPLACE FUNCTION nano.vabsent(r jsonb, f text) RETURNS boolean
LANGUAGE sql IMMUTABLE SET search_path = '' AS $$
  SELECT NOT (r ? f) OR jsonb_typeof(r -> f) = 'null'
$$;

CREATE OR REPLACE FUNCTION nano.is_date(s text) RETURNS boolean
LANGUAGE plpgsql IMMUTABLE SET search_path = '' AS $$
BEGIN
  IF s IS NULL OR s !~ '^[0-9]{4}-[0-9]{2}-[0-9]{2}$' THEN
    RETURN false;
  END IF;
  RETURN to_char(to_date(s, 'YYYY-MM-DD'), 'YYYY-MM-DD') = s;
EXCEPTION WHEN OTHERS THEN
  RETURN false;
END $$;

CREATE OR REPLACE FUNCTION nano.is_uuid(s text) RETURNS boolean
LANGUAGE sql IMMUTABLE SET search_path = '' AS $$
  SELECT s IS NOT NULL AND (s ~* '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$' OR s ~* '^[0-9a-f]{32}$')
$$;

CREATE OR REPLACE FUNCTION nano.v_max_len(r jsonb, f text, label text, mx int) RETURNS void
LANGUAGE plpgsql IMMUTABLE SET search_path = '' AS $$
BEGIN
  IF char_length(nano.vstr(r, f)) > mx THEN
    PERFORM nano.vfail(f, format('%s نباید بیشتر از %s حرف باشد', label, mx));
  END IF;
END $$;

CREATE OR REPLACE FUNCTION nano.v_required(r jsonb, f text, label text, mx int) RETURNS void
LANGUAGE plpgsql IMMUTABLE SET search_path = '' AS $$
BEGIN
  IF coalesce(btrim(nano.vstr(r, f)), '') = '' THEN
    PERFORM nano.vfail(f, label || ' الزامی است');
  END IF;
  PERFORM nano.v_max_len(r, f, label, mx);
END $$;

CREATE OR REPLACE FUNCTION nano.v_one_of(r jsonb, f text, label text, allowed text[]) RETURNS void
LANGUAGE plpgsql IMMUTABLE SET search_path = '' AS $$
BEGIN
  IF nano.vstr(r, f) IS NULL OR NOT (nano.vstr(r, f) = ANY (allowed)) THEN
    PERFORM nano.vfail(f, label || ' معتبر نیست');
  END IF;
END $$;

CREATE OR REPLACE FUNCTION nano.v_money(r jsonb, f text, label text, req boolean) RETURNS void
LANGUAGE plpgsql IMMUTABLE SET search_path = '' AS $$
DECLARE n numeric := nano.vint(r, f);
BEGIN
  IF NOT req AND nano.vabsent(r, f) THEN
    RETURN;
  END IF;
  IF n IS NULL THEN
    PERFORM nano.vfail(f, label || ' الزامی است');
  ELSIF n < 0 OR n > 1000000000 THEN
    PERFORM nano.vfail(f, label || ' باید عدد مثبت و معقول باشد');
  END IF;
END $$;

CREATE OR REPLACE FUNCTION nano.v_positive(r jsonb, f text, label text) RETURNS void
LANGUAGE plpgsql IMMUTABLE SET search_path = '' AS $$
DECLARE n numeric := nano.vint(r, f);
BEGIN
  IF n IS NULL OR n <= 0 OR n > 1000000000 THEN
    PERFORM nano.vfail(f, label || ' باید بزرگتر از صفر باشد');
  END IF;
END $$;

CREATE OR REPLACE FUNCTION nano.v_date(r jsonb, f text, label text, req boolean) RETURNS void
LANGUAGE plpgsql IMMUTABLE SET search_path = '' AS $$
BEGIN
  IF NOT req AND nano.vabsent(r, f) THEN
    RETURN;
  END IF;
  IF NOT nano.is_date(nano.vstr(r, f)) THEN
    PERFORM nano.vfail(f, label || ' تاریخ معتبر نیست');
  END IF;
END $$;

CREATE OR REPLACE FUNCTION nano.v_uuid(r jsonb, f text, label text, req boolean) RETURNS void
LANGUAGE plpgsql IMMUTABLE SET search_path = '' AS $$
BEGIN
  IF NOT req AND nano.vabsent(r, f) THEN
    RETURN;
  END IF;
  IF NOT nano.is_uuid(nano.vstr(r, f)) THEN
    PERFORM nano.vfail(f, label || ' انتخاب نشده یا معتبر نیست');
  END IF;
END $$;

CREATE OR REPLACE FUNCTION nano.v_phone(r jsonb, f text, label text, req boolean) RETURNS void
LANGUAGE plpgsql IMMUTABLE SET search_path = '' AS $$
DECLARE
  s text := nullif(btrim(nano.vstr(r, f)), '');
  digits int;
BEGIN
  IF s IS NULL THEN
    IF req THEN
      PERFORM nano.vfail(f, label || ' الزامی است');
    END IF;
    RETURN;
  END IF;
  digits := char_length(regexp_replace(s, '[^0-9]', '', 'g'));
  IF s !~ '^[0-9 +()-]+$' OR digits NOT BETWEEN 7 AND 15 THEN
    PERFORM nano.vfail(f, label || ' معتبر نیست');
  END IF;
END $$;

-- Keep only registry columns (anything else is ignored, as before) and check
-- each value's JSON type. Returns the cleaned row.
CREATE OR REPLACE FUNCTION nano.clean_row(p_entity text, r jsonb) RETURNS jsonb
LANGUAGE plpgsql STABLE SET search_path = '' AS $$
DECLARE
  out jsonb := '{}'::jsonb;
  kv record;
  kind text;
  t text;
  ok boolean;
BEGIN
  FOR kv IN SELECT key, value FROM jsonb_each(r) LOOP
    SELECT c.kind INTO kind FROM nano.columns c WHERE c.entity = p_entity AND c.name = kv.key;
    CONTINUE WHEN NOT FOUND;
    t := jsonb_typeof(kv.value);
    ok := CASE
      WHEN t = 'null' THEN kv.key NOT IN ('id', 'version')
      WHEN kind IN ('text', 'date', 'timestamp') THEN t = 'string'
      WHEN kind = 'int' THEN t = 'number' AND kv.value::text ~ '^-?[0-9]{1,19}$'
      WHEN kind = 'real' THEN t = 'number'
      WHEN kind = 'bool' THEN t = 'boolean'
      ELSE false
    END;
    IF NOT ok THEN
      PERFORM nano.vfail(kv.key, 'نوع داده نادرست است');
    END IF;
    out := out || jsonb_build_object(kv.key, kv.value);
  END LOOP;
  RETURN out;
END $$;

CREATE OR REPLACE FUNCTION nano.validate_row(p_entity text, r jsonb) RETURNS void
LANGUAGE plpgsql STABLE SET search_path = '' AS $$
DECLARE
  s text;
  n numeric;
  x float8;
  sub numeric;
  disc numeric;
  q numeric;
BEGIN
  IF p_entity = 'settings' THEN
    s := coalesce(nano.vstr(r, 'id'), '');
    IF s = '' OR length(s) > 64 OR s !~ '^[a-z_]+$' THEN
      PERFORM nano.vfail('id', 'کلید تنظیمات معتبر نیست');
    END IF;
  ELSE
    PERFORM nano.v_uuid(r, 'id', 'شناسه', true);
  END IF;

  CASE p_entity
  WHEN 'users' THEN
    PERFORM nano.v_required(r, 'username', 'نام کاربری', 50);
    s := nano.vstr(r, 'username');
    IF s !~ '^[A-Za-z0-9_.]+$' OR length(s) < 3 THEN
      PERFORM nano.vfail('username', 'نام کاربری باید حداقل ۳ حرف انگلیسی، عدد، نقطه یا _ باشد');
    END IF;
    PERFORM nano.v_required(r, 'full_name', 'نام کامل', 120);
    PERFORM nano.v_one_of(r, 'role', 'نقش', ARRAY['admin', 'sales', 'technician']);
    PERFORM nano.v_required(r, 'password_hash', 'رمز عبور', 512);
    IF nano.vstr(r, 'password_hash') NOT LIKE '$argon2%' THEN
      PERFORM nano.vfail('password_hash', 'رمز عبور باید هش شده باشد');
    END IF;
    s := nano.vstr(r, 'password_bcrypt');
    IF coalesce(s, '') <> '' AND (s NOT LIKE '$2a$%' OR length(s) <> 60) THEN
      PERFORM nano.vfail('password_bcrypt', 'رمز عبور باید هش شده باشد');
    END IF;
    PERFORM nano.v_phone(r, 'phone', 'شماره تماس', false);
    s := nano.vstr(r, 'permissions');
    IF coalesce(s, '') <> '' THEN
      BEGIN
        IF jsonb_typeof(s::jsonb) <> 'array' OR EXISTS (
             SELECT 1 FROM jsonb_array_elements(s::jsonb) e WHERE jsonb_typeof(e) <> 'string') THEN
          PERFORM nano.vfail('permissions', 'فهرست صلاحیت‌ها معتبر نیست');
        END IF;
      EXCEPTION WHEN invalid_text_representation THEN
        PERFORM nano.vfail('permissions', 'فهرست صلاحیت‌ها معتبر نیست');
      END;
    END IF;
  WHEN 'settings' THEN
    PERFORM nano.v_max_len(r, 'value', 'مقدار', 10000);
  WHEN 'customers' THEN
    PERFORM nano.v_required(r, 'full_name', 'نام مشتری', 120);
    PERFORM nano.v_max_len(r, 'father_name', 'نام پدر', 120);
    PERFORM nano.v_phone(r, 'phone', 'شماره تماس', true);
    PERFORM nano.v_phone(r, 'phone2', 'شماره تماس دوم', false);
    PERFORM nano.v_max_len(r, 'national_id', 'شماره تذکره', 40);
    PERFORM nano.v_max_len(r, 'address', 'آدرس', 500);
    PERFORM nano.v_max_len(r, 'notes', 'یادداشت', 2000);
  WHEN 'bicycles' THEN
    PERFORM nano.v_required(r, 'brand', 'برند', 80);
    PERFORM nano.v_required(r, 'model', 'مدل', 80);
    PERFORM nano.v_required(r, 'frame_serial', 'شماره شاسی', 80);
    PERFORM nano.v_max_len(r, 'motor_serial', 'شماره موتور', 80);
    PERFORM nano.v_max_len(r, 'color', 'رنگ', 40);
    PERFORM nano.v_money(r, 'purchase_price', 'قیمت خرید', false);
    PERFORM nano.v_money(r, 'sale_price', 'قیمت فروش', true);
    PERFORM nano.v_money(r, 'warranty_months', 'مدت گرانتی', false);
    PERFORM nano.v_one_of(r, 'status', 'وضعیت', ARRAY['in_stock', 'reserved', 'sold', 'in_service', 'returned', 'written_off']);
    PERFORM nano.v_uuid(r, 'battery_id', 'بتری', false);
    PERFORM nano.v_date(r, 'received_date', 'تاریخ دریافت', false);
    n := nano.vint(r, 'model_year');
    IF n IS NOT NULL AND n NOT BETWEEN 1990 AND 2100 THEN
      PERFORM nano.vfail('model_year', 'سال تولید معتبر نیست');
    END IF;
  WHEN 'batteries' THEN
    PERFORM nano.v_required(r, 'serial', 'شماره سریال', 80);
    PERFORM nano.v_required(r, 'brand', 'برند', 80);
    PERFORM nano.v_one_of(r, 'chemistry', 'نوع بتری', ARRAY['lithium_ion', 'lifepo4', 'lead_acid', 'graphene', 'other']);
    PERFORM nano.v_money(r, 'purchase_price', 'قیمت خرید', false);
    PERFORM nano.v_money(r, 'sale_price', 'قیمت فروش', true);
    PERFORM nano.v_money(r, 'warranty_months', 'مدت گرانتی', false);
    PERFORM nano.v_one_of(r, 'status', 'وضعیت', ARRAY['in_stock', 'installed', 'sold', 'in_service', 'returned', 'written_off']);
    PERFORM nano.v_uuid(r, 'bicycle_id', 'بایسکل', false);
    PERFORM nano.v_date(r, 'received_date', 'تاریخ دریافت', false);
    IF jsonb_typeof(r -> 'voltage') = 'number' THEN
      x := (r ->> 'voltage')::float8;
      IF x < 0 OR x > 1000 THEN PERFORM nano.vfail('voltage', 'ولتاژ معتبر نیست'); END IF;
    END IF;
    IF jsonb_typeof(r -> 'capacity_ah') = 'number' THEN
      x := (r ->> 'capacity_ah')::float8;
      IF x < 0 OR x > 1000 THEN PERFORM nano.vfail('capacity_ah', 'ظرفیت معتبر نیست'); END IF;
    END IF;
  WHEN 'products' THEN
    PERFORM nano.v_required(r, 'name', 'نام جنس', 120);
    PERFORM nano.v_max_len(r, 'sku', 'کد جنس', 60);
    PERFORM nano.v_money(r, 'purchase_price', 'قیمت خرید', false);
    PERFORM nano.v_money(r, 'sale_price', 'قیمت فروش', true);
    PERFORM nano.v_money(r, 'min_stock', 'حداقل موجودی', false);
  WHEN 'stock_movements' THEN
    PERFORM nano.v_uuid(r, 'product_id', 'جنس', true);
    PERFORM nano.v_one_of(r, 'reason', 'دلیل', ARRAY['purchase', 'sale', 'sale_void', 'adjustment', 'service', 'return', 'damage', 'opening']);
    n := nano.vint(r, 'quantity');
    IF n IS NULL OR n = 0 OR abs(n) > 1000000 THEN
      PERFORM nano.vfail('quantity', 'تعداد معتبر نیست');
    END IF;
  WHEN 'sales' THEN
    PERFORM nano.v_required(r, 'invoice_no', 'شماره فاکتور', 40);
    PERFORM nano.v_uuid(r, 'customer_id', 'مشتری', true);
    PERFORM nano.v_date(r, 'sale_date', 'تاریخ فروش', true);
    PERFORM nano.v_money(r, 'subtotal', 'جمع', true);
    PERFORM nano.v_money(r, 'discount', 'تخفیف', true);
    PERFORM nano.v_money(r, 'total', 'مجموع', true);
    PERFORM nano.v_one_of(r, 'status', 'وضعیت', ARRAY['completed', 'voided']);
    sub := nano.vint(r, 'subtotal');
    disc := nano.vint(r, 'discount');
    IF disc > sub THEN
      PERFORM nano.vfail('discount', 'تخفیف نمی‌تواند از جمع بیشتر باشد');
    END IF;
    IF nano.vint(r, 'total') <> sub - disc THEN
      PERFORM nano.vfail('total', 'مجموع فاکتور با جمع و تخفیف مطابقت ندارد');
    END IF;
    IF nano.vstr(r, 'status') = 'voided' THEN
      PERFORM nano.v_required(r, 'void_reason', 'دلیل ابطال', 500);
    END IF;
  WHEN 'sale_items' THEN
    PERFORM nano.v_uuid(r, 'sale_id', 'فاکتور', true);
    PERFORM nano.v_one_of(r, 'item_type', 'نوع جنس', ARRAY['bicycle', 'battery', 'product', 'service']);
    IF nano.vstr(r, 'item_type') <> 'service' THEN
      PERFORM nano.v_uuid(r, 'item_id', 'جنس', true);
    END IF;
    PERFORM nano.v_required(r, 'description', 'شرح', 200);
    PERFORM nano.v_positive(r, 'quantity', 'تعداد');
    PERFORM nano.v_money(r, 'unit_price', 'قیمت واحد', true);
    PERFORM nano.v_money(r, 'discount', 'تخفیف', true);
    PERFORM nano.v_money(r, 'line_total', 'جمع سطر', true);
    q := nano.vint(r, 'quantity');
    n := q * nano.vint(r, 'unit_price') - nano.vint(r, 'discount');
    IF n < 0 OR nano.vint(r, 'line_total') IS DISTINCT FROM n THEN
      PERFORM nano.vfail('line_total', 'جمع سطر نادرست است');
    END IF;
    IF nano.vstr(r, 'item_type') IN ('bicycle', 'battery') AND q <> 1 THEN
      PERFORM nano.vfail('quantity', 'اجناس سریال‌دار باید تعداد ۱ داشته باشند');
    END IF;
  WHEN 'payments' THEN
    PERFORM nano.v_required(r, 'receipt_no', 'شماره رسید', 40);
    PERFORM nano.v_uuid(r, 'customer_id', 'مشتری', true);
    PERFORM nano.v_uuid(r, 'sale_id', 'فاکتور', false);
    PERFORM nano.v_positive(r, 'amount', 'مبلغ');
    PERFORM nano.v_one_of(r, 'method', 'روش پرداخت', ARRAY['cash', 'bank', 'hawala', 'mobile', 'card', 'other']);
    PERFORM nano.v_date(r, 'payment_date', 'تاریخ پرداخت', true);
    PERFORM nano.v_one_of(r, 'status', 'وضعیت', ARRAY['valid', 'voided']);
    PERFORM nano.v_max_len(r, 'reference', 'شماره مرجع', 100);
    IF nano.vstr(r, 'status') = 'voided' THEN
      PERFORM nano.v_required(r, 'void_reason', 'دلیل ابطال', 500);
    END IF;
  WHEN 'warranties' THEN
    PERFORM nano.v_required(r, 'warranty_no', 'شماره گرانتی', 40);
    PERFORM nano.v_uuid(r, 'customer_id', 'مشتری', true);
    PERFORM nano.v_uuid(r, 'sale_id', 'فاکتور', false);
    PERFORM nano.v_one_of(r, 'item_type', 'نوع جنس', ARRAY['bicycle', 'battery', 'product']);
    PERFORM nano.v_uuid(r, 'item_id', 'جنس', true);
    PERFORM nano.v_date(r, 'start_date', 'تاریخ شروع', true);
    PERFORM nano.v_date(r, 'end_date', 'تاریخ ختم', true);
    PERFORM nano.v_one_of(r, 'status', 'وضعیت', ARRAY['active', 'void', 'expired']);
    IF nano.vstr(r, 'end_date') < nano.vstr(r, 'start_date') THEN
      PERFORM nano.vfail('end_date', 'تاریخ ختم باید بعد از تاریخ شروع باشد');
    END IF;
  WHEN 'service_orders' THEN
    PERFORM nano.v_required(r, 'order_no', 'شماره سفارش', 40);
    PERFORM nano.v_uuid(r, 'customer_id', 'مشتری', true);
    PERFORM nano.v_uuid(r, 'bicycle_id', 'بایسکل', false);
    PERFORM nano.v_uuid(r, 'battery_id', 'بتری', false);
    PERFORM nano.v_uuid(r, 'warranty_id', 'گرانتی', false);
    PERFORM nano.v_date(r, 'received_date', 'تاریخ دریافت', true);
    PERFORM nano.v_date(r, 'promised_date', 'تاریخ وعده', false);
    PERFORM nano.v_date(r, 'delivered_date', 'تاریخ تحویل', false);
    PERFORM nano.v_required(r, 'problem', 'شرح مشکل', 2000);
    PERFORM nano.v_one_of(r, 'status', 'وضعیت', ARRAY['received', 'diagnosing', 'in_progress', 'waiting_parts', 'ready', 'delivered', 'cancelled']);
    PERFORM nano.v_money(r, 'labor_cost', 'اجرت', true);
    PERFORM nano.v_money(r, 'parts_cost', 'قیمت پرزه‌جات', true);
    PERFORM nano.v_money(r, 'total', 'مجموع', true);
    IF nano.vint(r, 'total') IS DISTINCT FROM nano.vint(r, 'labor_cost') + nano.vint(r, 'parts_cost') THEN
      PERFORM nano.vfail('total', 'مجموع سرویس نادرست است');
    END IF;
    IF nano.vstr(r, 'status') = 'delivered' THEN
      PERFORM nano.v_date(r, 'delivered_date', 'تاریخ تحویل', true);
    END IF;
  WHEN 'audit_logs' THEN
    PERFORM nano.v_required(r, 'action', 'عملیات', 80);
    PERFORM nano.v_max_len(r, 'details', 'جزئیات', 10000);
  ELSE
    NULL;
  END CASE;
END $$;

REVOKE ALL ON ALL FUNCTIONS IN SCHEMA nano FROM PUBLIC;
