-- NANO online database for Supabase (PostgreSQL 15+).
--
-- Run the files in supabase/migrations in order (Supabase CLI `supabase db push`,
-- or paste them into the SQL editor one after another).
--
-- Security model
-- * All data lives in the private schema `nano`, which the Supabase Data API
--   does not expose. Row level security is enabled on every table with no
--   policies, so the `anon` and `authenticated` roles cannot read or change
--   anything directly.
-- * The desktop application only calls the functions in
--   20261207000100_nano_api.sql (`public.nano_*`). They authenticate each
--   computer with its device key (sent in the `x-nano-device-token` header;
--   only a SHA-256 hash is stored) and enforce the same permission and
--   integrity rules as the desktop.
-- * The Supabase anon/publishable key built into the application is public
--   by design. Never put the service_role / secret key in the application.
--
-- Several shops can share one project: every row carries `shop_id`, and a
-- computer only ever reads and writes the rows of its own shop.

CREATE SCHEMA IF NOT EXISTS extensions;
CREATE EXTENSION IF NOT EXISTS pgcrypto WITH SCHEMA extensions;

CREATE SCHEMA IF NOT EXISTS nano;
REVOKE ALL ON SCHEMA nano FROM PUBLIC;

-- Global change counter. Computers pull rows with server_seq > their cursor.
CREATE SEQUENCE nano.change_seq;

CREATE TABLE nano.shops (
  id              uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  name            text NOT NULL CHECK (length(trim(name)) BETWEEN 1 AND 120),
  city            text,
  -- Secret channel name for "new changes" notifications (Supabase Realtime).
  realtime_topic  text NOT NULL DEFAULT encode(extensions.gen_random_bytes(16), 'hex'),
  -- Replaced by nano.mark_restored() after the database is restored from a
  -- backup, so every computer re-sends what the server lost.
  epoch           text NOT NULL DEFAULT gen_random_uuid()::text,
  listed          boolean NOT NULL DEFAULT true,
  created_at      timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE nano.devices (
  id              uuid PRIMARY KEY,
  shop_id         uuid NOT NULL REFERENCES nano.shops(id),
  name            text NOT NULL,
  code            text NOT NULL,
  token_hash      text NOT NULL UNIQUE,
  bootstrap       boolean NOT NULL DEFAULT false,
  registered_by   text,
  created_at      timestamptz NOT NULL DEFAULT now(),
  last_seen_at    timestamptz,
  revoked_at      timestamptz,
  UNIQUE (shop_id, code)
);

-- Failed sign-in / signup-code attempts, for throttling.
CREATE TABLE nano.auth_failures (
  id          bigserial PRIMARY KEY,
  key         text NOT NULL,
  created_at  timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX auth_failures_key_idx ON nano.auth_failures (key, created_at);

CREATE TABLE nano.server_events (
  id          bigserial PRIMARY KEY,
  created_at  timestamptz NOT NULL DEFAULT now(),
  event       text NOT NULL,
  shop_id     uuid,
  device_id   uuid,
  details     jsonb
);

-- Server configuration, e.g. the hash of the code needed to register a new shop.
CREATE TABLE nano.config (
  key    text PRIMARY KEY,
  value  text NOT NULL
);

-- Registry (filled by the generated *_nano_registry.sql migration).
CREATE TABLE nano.entities (
  name         text PRIMARY KEY,
  ord          int NOT NULL,
  insert_only  boolean NOT NULL
);
CREATE TABLE nano.columns (
  entity  text NOT NULL,
  name    text NOT NULL,
  kind    text NOT NULL CHECK (kind IN ('text', 'int', 'bool', 'date', 'timestamp', 'real')),
  PRIMARY KEY (entity, name)
);
CREATE TABLE nano.permissions (name text PRIMARY KEY);
CREATE TABLE nano.role_permissions (
  role        text NOT NULL,
  permission  text NOT NULL,
  PRIMARY KEY (role, permission)
);
CREATE TABLE nano.entity_permissions (
  entity      text NOT NULL,
  permission  text NOT NULL,
  PRIMARY KEY (entity, permission)
);

-- Business data. Same columns as the desktop registry plus shop_id and
-- server_seq. Foreign keys are DEFERRABLE so a group of related changes (a
-- sale with its items, payments and warranties) can arrive in any order.

CREATE TABLE nano.users (
  shop_id              uuid NOT NULL REFERENCES nano.shops(id),
  id                   uuid,
  version              bigint NOT NULL,
  created_at           timestamptz NOT NULL,
  updated_at           timestamptz NOT NULL,
  created_by           text,
  updated_by           text,
  origin_device        text,
  deleted              boolean NOT NULL DEFAULT false,
  server_seq           bigint NOT NULL,
  username             text NOT NULL,
  full_name            text NOT NULL,
  phone                text,
  role                 text NOT NULL CHECK (role IN ('admin','sales','technician')),
  permissions          text,
  password_hash        text NOT NULL,
  password_bcrypt      text,
  active               boolean NOT NULL DEFAULT true,
  must_change_password boolean NOT NULL DEFAULT false,
  PRIMARY KEY (shop_id, id)
);
CREATE UNIQUE INDEX users_username_uq ON nano.users (shop_id, lower(username)) WHERE NOT deleted;
CREATE INDEX users_seq_idx ON nano.users (shop_id, server_seq);

CREATE TABLE nano.settings (
  shop_id              uuid NOT NULL REFERENCES nano.shops(id),
  id                   text,
  version              bigint NOT NULL,
  created_at           timestamptz NOT NULL,
  updated_at           timestamptz NOT NULL,
  created_by           text,
  updated_by           text,
  origin_device        text,
  deleted              boolean NOT NULL DEFAULT false,
  server_seq           bigint NOT NULL,
  value                text,
  PRIMARY KEY (shop_id, id)
);
CREATE INDEX settings_seq_idx ON nano.settings (shop_id, server_seq);

CREATE TABLE nano.customers (
  shop_id              uuid NOT NULL REFERENCES nano.shops(id),
  id                   uuid,
  version              bigint NOT NULL,
  created_at           timestamptz NOT NULL,
  updated_at           timestamptz NOT NULL,
  created_by           text,
  updated_by           text,
  origin_device        text,
  deleted              boolean NOT NULL DEFAULT false,
  server_seq           bigint NOT NULL,
  code                 text,
  full_name            text NOT NULL,
  father_name          text,
  phone                text NOT NULL,
  phone2               text,
  national_id          text,
  address              text,
  notes                text,
  PRIMARY KEY (shop_id, id)
);
CREATE INDEX customers_phone_idx ON nano.customers (shop_id, phone);
CREATE INDEX customers_seq_idx ON nano.customers (shop_id, server_seq);

CREATE TABLE nano.batteries (
  shop_id              uuid NOT NULL REFERENCES nano.shops(id),
  id                   uuid,
  version              bigint NOT NULL,
  created_at           timestamptz NOT NULL,
  updated_at           timestamptz NOT NULL,
  created_by           text,
  updated_by           text,
  origin_device        text,
  deleted              boolean NOT NULL DEFAULT false,
  server_seq           bigint NOT NULL,
  brand                text NOT NULL,
  model                text,
  serial               text NOT NULL,
  chemistry            text NOT NULL,
  voltage              double precision,
  capacity_ah          double precision,
  supplier             text,
  received_date        date,
  purchase_price       bigint CHECK (purchase_price >= 0),
  sale_price           bigint NOT NULL CHECK (sale_price >= 0),
  warranty_months      bigint CHECK (warranty_months >= 0),
  status               text NOT NULL CHECK (status IN ('in_stock','installed','sold','in_service','returned','written_off')),
  bicycle_id           uuid,
  notes                text,
  PRIMARY KEY (shop_id, id)
);
CREATE UNIQUE INDEX batteries_serial_uq ON nano.batteries (shop_id, upper(serial)) WHERE NOT deleted;
CREATE INDEX batteries_seq_idx ON nano.batteries (shop_id, server_seq);

CREATE TABLE nano.bicycles (
  shop_id              uuid NOT NULL REFERENCES nano.shops(id),
  id                   uuid,
  version              bigint NOT NULL,
  created_at           timestamptz NOT NULL,
  updated_at           timestamptz NOT NULL,
  created_by           text,
  updated_by           text,
  origin_device        text,
  deleted              boolean NOT NULL DEFAULT false,
  server_seq           bigint NOT NULL,
  brand                text NOT NULL,
  model                text NOT NULL,
  color                text,
  frame_serial         text NOT NULL,
  motor_serial         text,
  model_year           bigint,
  motor_power_w        bigint,
  supplier             text,
  received_date        date,
  purchase_price       bigint CHECK (purchase_price >= 0),
  sale_price           bigint NOT NULL CHECK (sale_price >= 0),
  warranty_months      bigint CHECK (warranty_months >= 0),
  status               text NOT NULL CHECK (status IN ('in_stock','reserved','sold','in_service','returned','written_off')),
  battery_id           uuid,
  notes                text,
  PRIMARY KEY (shop_id, id)
);
CREATE UNIQUE INDEX bicycles_frame_serial_uq ON nano.bicycles (shop_id, upper(frame_serial)) WHERE NOT deleted;
CREATE INDEX bicycles_seq_idx ON nano.bicycles (shop_id, server_seq);

CREATE TABLE nano.products (
  shop_id              uuid NOT NULL REFERENCES nano.shops(id),
  id                   uuid,
  version              bigint NOT NULL,
  created_at           timestamptz NOT NULL,
  updated_at           timestamptz NOT NULL,
  created_by           text,
  updated_by           text,
  origin_device        text,
  deleted              boolean NOT NULL DEFAULT false,
  server_seq           bigint NOT NULL,
  sku                  text,
  name                 text NOT NULL,
  category             text,
  unit                 text,
  purchase_price       bigint CHECK (purchase_price >= 0),
  sale_price           bigint NOT NULL CHECK (sale_price >= 0),
  min_stock            bigint,
  active               boolean NOT NULL DEFAULT true,
  notes                text,
  PRIMARY KEY (shop_id, id)
);
CREATE UNIQUE INDEX products_sku_uq ON nano.products (shop_id, upper(sku)) WHERE sku IS NOT NULL AND NOT deleted;
CREATE INDEX products_seq_idx ON nano.products (shop_id, server_seq);

CREATE TABLE nano.stock_movements (
  shop_id              uuid NOT NULL REFERENCES nano.shops(id),
  id                   uuid,
  version              bigint NOT NULL,
  created_at           timestamptz NOT NULL,
  updated_at           timestamptz NOT NULL,
  created_by           text,
  updated_by           text,
  origin_device        text,
  deleted              boolean NOT NULL DEFAULT false,
  server_seq           bigint NOT NULL,
  product_id           uuid NOT NULL,
  quantity             bigint NOT NULL CHECK (quantity <> 0),
  reason               text NOT NULL,
  ref_type             text,
  ref_id               uuid,
  unit_cost            bigint,
  note                 text,
  PRIMARY KEY (shop_id, id)
);
CREATE INDEX stock_movements_product_idx ON nano.stock_movements (shop_id, product_id);
CREATE INDEX stock_movements_seq_idx ON nano.stock_movements (shop_id, server_seq);

CREATE TABLE nano.sales (
  shop_id              uuid NOT NULL REFERENCES nano.shops(id),
  id                   uuid,
  version              bigint NOT NULL,
  created_at           timestamptz NOT NULL,
  updated_at           timestamptz NOT NULL,
  created_by           text,
  updated_by           text,
  origin_device        text,
  deleted              boolean NOT NULL DEFAULT false,
  server_seq           bigint NOT NULL,
  invoice_no           text NOT NULL,
  customer_id          uuid NOT NULL,
  sale_date            date NOT NULL,
  subtotal             bigint NOT NULL CHECK (subtotal >= 0),
  discount             bigint NOT NULL CHECK (discount >= 0),
  total                bigint NOT NULL CHECK (total >= 0 AND total = subtotal - discount),
  status               text NOT NULL CHECK (status IN ('completed','voided')),
  void_reason          text,
  seller_id            uuid,
  notes                text,
  PRIMARY KEY (shop_id, id)
);
CREATE UNIQUE INDEX sales_invoice_no_uq ON nano.sales (shop_id, invoice_no);
CREATE INDEX sales_customer_idx ON nano.sales (shop_id, customer_id);
CREATE INDEX sales_date_idx ON nano.sales (shop_id, sale_date);
CREATE INDEX sales_seq_idx ON nano.sales (shop_id, server_seq);

CREATE TABLE nano.sale_items (
  shop_id              uuid NOT NULL REFERENCES nano.shops(id),
  id                   uuid,
  version              bigint NOT NULL,
  created_at           timestamptz NOT NULL,
  updated_at           timestamptz NOT NULL,
  created_by           text,
  updated_by           text,
  origin_device        text,
  deleted              boolean NOT NULL DEFAULT false,
  server_seq           bigint NOT NULL,
  sale_id              uuid NOT NULL,
  item_type            text NOT NULL CHECK (item_type IN ('bicycle','battery','product','service')),
  item_id              uuid,
  description          text NOT NULL,
  quantity             bigint NOT NULL CHECK (quantity > 0),
  unit_price           bigint NOT NULL CHECK (unit_price >= 0),
  discount             bigint NOT NULL CHECK (discount >= 0),
  line_total           bigint NOT NULL,
  PRIMARY KEY (shop_id, id)
);
CREATE INDEX sale_items_sale_idx ON nano.sale_items (shop_id, sale_id);
CREATE INDEX sale_items_item_idx ON nano.sale_items (shop_id, item_type, item_id);
CREATE INDEX sale_items_seq_idx ON nano.sale_items (shop_id, server_seq);

CREATE TABLE nano.payments (
  shop_id              uuid NOT NULL REFERENCES nano.shops(id),
  id                   uuid,
  version              bigint NOT NULL,
  created_at           timestamptz NOT NULL,
  updated_at           timestamptz NOT NULL,
  created_by           text,
  updated_by           text,
  origin_device        text,
  deleted              boolean NOT NULL DEFAULT false,
  server_seq           bigint NOT NULL,
  receipt_no           text NOT NULL,
  customer_id          uuid NOT NULL,
  sale_id              uuid,
  amount               bigint NOT NULL CHECK (amount > 0),
  method               text NOT NULL,
  payment_date         date NOT NULL,
  reference            text,
  status               text NOT NULL CHECK (status IN ('valid','voided')),
  void_reason          text,
  received_by          uuid,
  notes                text,
  PRIMARY KEY (shop_id, id)
);
CREATE UNIQUE INDEX payments_receipt_no_uq ON nano.payments (shop_id, receipt_no);
CREATE INDEX payments_customer_idx ON nano.payments (shop_id, customer_id);
CREATE INDEX payments_seq_idx ON nano.payments (shop_id, server_seq);

CREATE TABLE nano.warranties (
  shop_id              uuid NOT NULL REFERENCES nano.shops(id),
  id                   uuid,
  version              bigint NOT NULL,
  created_at           timestamptz NOT NULL,
  updated_at           timestamptz NOT NULL,
  created_by           text,
  updated_by           text,
  origin_device        text,
  deleted              boolean NOT NULL DEFAULT false,
  server_seq           bigint NOT NULL,
  warranty_no          text NOT NULL,
  sale_id              uuid,
  customer_id          uuid NOT NULL,
  item_type            text NOT NULL,
  item_id              uuid NOT NULL,
  serial               text,
  description          text,
  start_date           date NOT NULL,
  end_date             date NOT NULL CHECK (end_date >= start_date),
  terms                text,
  status               text NOT NULL CHECK (status IN ('active','void','expired')),
  PRIMARY KEY (shop_id, id)
);
CREATE UNIQUE INDEX warranties_no_uq ON nano.warranties (shop_id, warranty_no);
CREATE INDEX warranties_serial_idx ON nano.warranties (shop_id, upper(serial));
CREATE INDEX warranties_seq_idx ON nano.warranties (shop_id, server_seq);

CREATE TABLE nano.service_orders (
  shop_id              uuid NOT NULL REFERENCES nano.shops(id),
  id                   uuid,
  version              bigint NOT NULL,
  created_at           timestamptz NOT NULL,
  updated_at           timestamptz NOT NULL,
  created_by           text,
  updated_by           text,
  origin_device        text,
  deleted              boolean NOT NULL DEFAULT false,
  server_seq           bigint NOT NULL,
  order_no             text NOT NULL,
  customer_id          uuid NOT NULL,
  bicycle_id           uuid,
  battery_id           uuid,
  warranty_id          uuid,
  item_description     text,
  is_warranty_claim    boolean NOT NULL DEFAULT false,
  received_date        date NOT NULL,
  promised_date        date,
  problem              text NOT NULL,
  diagnosis            text,
  work_done            text,
  status               text NOT NULL,
  technician_id        uuid,
  labor_cost           bigint NOT NULL CHECK (labor_cost >= 0),
  parts_cost           bigint NOT NULL CHECK (parts_cost >= 0),
  total                bigint NOT NULL,
  delivered_date       date,
  notes                text,
  PRIMARY KEY (shop_id, id)
);
CREATE UNIQUE INDEX service_orders_no_uq ON nano.service_orders (shop_id, order_no);
CREATE INDEX service_orders_seq_idx ON nano.service_orders (shop_id, server_seq);

CREATE TABLE nano.audit_logs (
  shop_id              uuid NOT NULL REFERENCES nano.shops(id),
  id                   uuid,
  version              bigint NOT NULL,
  created_at           timestamptz NOT NULL,
  updated_at           timestamptz NOT NULL,
  created_by           text,
  updated_by           text,
  origin_device        text,
  deleted              boolean NOT NULL DEFAULT false,
  server_seq           bigint NOT NULL,
  user_id              text,
  username             text,
  action               text NOT NULL,
  entity               text,
  entity_id            text,
  details              text,
  PRIMARY KEY (shop_id, id)
);
CREATE INDEX audit_logs_created_idx ON nano.audit_logs (shop_id, created_at);
CREATE INDEX audit_logs_seq_idx ON nano.audit_logs (shop_id, server_seq);

-- Foreign keys stay inside one shop and are checked at the end of each change group.
ALTER TABLE nano.bicycles ADD CONSTRAINT bicycles_battery_id_fk FOREIGN KEY (shop_id, battery_id) REFERENCES nano.batteries(shop_id, id) DEFERRABLE INITIALLY DEFERRED;
ALTER TABLE nano.batteries ADD CONSTRAINT batteries_bicycle_id_fk FOREIGN KEY (shop_id, bicycle_id) REFERENCES nano.bicycles(shop_id, id) DEFERRABLE INITIALLY DEFERRED;
ALTER TABLE nano.stock_movements ADD CONSTRAINT stock_movements_product_id_fk FOREIGN KEY (shop_id, product_id) REFERENCES nano.products(shop_id, id) DEFERRABLE INITIALLY DEFERRED;
ALTER TABLE nano.sales ADD CONSTRAINT sales_customer_id_fk FOREIGN KEY (shop_id, customer_id) REFERENCES nano.customers(shop_id, id) DEFERRABLE INITIALLY DEFERRED;
ALTER TABLE nano.sales ADD CONSTRAINT sales_seller_id_fk FOREIGN KEY (shop_id, seller_id) REFERENCES nano.users(shop_id, id) DEFERRABLE INITIALLY DEFERRED;
ALTER TABLE nano.sale_items ADD CONSTRAINT sale_items_sale_id_fk FOREIGN KEY (shop_id, sale_id) REFERENCES nano.sales(shop_id, id) DEFERRABLE INITIALLY DEFERRED;
ALTER TABLE nano.payments ADD CONSTRAINT payments_customer_id_fk FOREIGN KEY (shop_id, customer_id) REFERENCES nano.customers(shop_id, id) DEFERRABLE INITIALLY DEFERRED;
ALTER TABLE nano.payments ADD CONSTRAINT payments_sale_id_fk FOREIGN KEY (shop_id, sale_id) REFERENCES nano.sales(shop_id, id) DEFERRABLE INITIALLY DEFERRED;
ALTER TABLE nano.payments ADD CONSTRAINT payments_received_by_fk FOREIGN KEY (shop_id, received_by) REFERENCES nano.users(shop_id, id) DEFERRABLE INITIALLY DEFERRED;
ALTER TABLE nano.warranties ADD CONSTRAINT warranties_sale_id_fk FOREIGN KEY (shop_id, sale_id) REFERENCES nano.sales(shop_id, id) DEFERRABLE INITIALLY DEFERRED;
ALTER TABLE nano.warranties ADD CONSTRAINT warranties_customer_id_fk FOREIGN KEY (shop_id, customer_id) REFERENCES nano.customers(shop_id, id) DEFERRABLE INITIALLY DEFERRED;
ALTER TABLE nano.service_orders ADD CONSTRAINT service_orders_customer_id_fk FOREIGN KEY (shop_id, customer_id) REFERENCES nano.customers(shop_id, id) DEFERRABLE INITIALLY DEFERRED;
ALTER TABLE nano.service_orders ADD CONSTRAINT service_orders_bicycle_id_fk FOREIGN KEY (shop_id, bicycle_id) REFERENCES nano.bicycles(shop_id, id) DEFERRABLE INITIALLY DEFERRED;
ALTER TABLE nano.service_orders ADD CONSTRAINT service_orders_battery_id_fk FOREIGN KEY (shop_id, battery_id) REFERENCES nano.batteries(shop_id, id) DEFERRABLE INITIALLY DEFERRED;
ALTER TABLE nano.service_orders ADD CONSTRAINT service_orders_warranty_id_fk FOREIGN KEY (shop_id, warranty_id) REFERENCES nano.warranties(shop_id, id) DEFERRABLE INITIALLY DEFERRED;
ALTER TABLE nano.service_orders ADD CONSTRAINT service_orders_technician_id_fk FOREIGN KEY (shop_id, technician_id) REFERENCES nano.users(shop_id, id) DEFERRABLE INITIALLY DEFERRED;

-- No direct access for API roles; everything goes through the nano_* functions.
DO $$
DECLARE t record;
BEGIN
  FOR t IN SELECT tablename FROM pg_tables WHERE schemaname = 'nano' LOOP
    EXECUTE format('ALTER TABLE nano.%I ENABLE ROW LEVEL SECURITY', t.tablename);
  END LOOP;
END $$;
