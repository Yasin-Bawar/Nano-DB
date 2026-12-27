-- NANO central database schema (PostgreSQL 14+)
--
-- Every synchronized table carries the same metadata columns:
--   id, version (optimistic concurrency), created_at/updated_at,
--   created_by/updated_by (user id), origin_device, deleted (soft delete) and
--   server_seq (global change sequence used by devices to pull changes).
-- Foreign keys are DEFERRABLE so a group of related changes (e.g. a sale with
-- its items) can be applied in one transaction in any order.
-- The design already contains branch_id-free single-store data; future
-- multi-branch support adds a `branch_id` column with a default branch.

CREATE SEQUENCE IF NOT EXISTS nano_change_seq;

CREATE TABLE devices (
  id              uuid PRIMARY KEY,
  name            text NOT NULL,
  code            text NOT NULL UNIQUE,
  token_hash      text NOT NULL,
  bootstrap       boolean NOT NULL DEFAULT false,
  registered_by   text,
  created_at      timestamptz NOT NULL DEFAULT now(),
  last_seen_at    timestamptz,
  revoked_at      timestamptz
);

CREATE TABLE server_events (
  id          bigserial PRIMARY KEY,
  created_at  timestamptz NOT NULL DEFAULT now(),
  event       text NOT NULL,
  device_id   uuid,
  details     jsonb
);

CREATE TABLE users (
  id                    uuid PRIMARY KEY,
  version               bigint NOT NULL,
  created_at            timestamptz NOT NULL,
  updated_at            timestamptz NOT NULL,
  created_by            text,
  updated_by            text,
  origin_device         text,
  deleted               boolean NOT NULL DEFAULT false,
  server_seq            bigint NOT NULL,
  username              text NOT NULL,
  full_name             text NOT NULL,
  phone                 text,
  role                  text NOT NULL CHECK (role IN ('admin','sales','technician')),
  permissions           text,
  password_hash         text NOT NULL,
  active                boolean NOT NULL DEFAULT true,
  must_change_password  boolean NOT NULL DEFAULT false
);
CREATE UNIQUE INDEX users_username_uq ON users (lower(username)) WHERE NOT deleted;

CREATE TABLE settings (
  id             text PRIMARY KEY,
  version        bigint NOT NULL,
  created_at     timestamptz NOT NULL,
  updated_at     timestamptz NOT NULL,
  created_by     text,
  updated_by     text,
  origin_device  text,
  deleted        boolean NOT NULL DEFAULT false,
  server_seq     bigint NOT NULL,
  value          text
);

CREATE TABLE customers (
  id             uuid PRIMARY KEY,
  version        bigint NOT NULL,
  created_at     timestamptz NOT NULL,
  updated_at     timestamptz NOT NULL,
  created_by     text,
  updated_by     text,
  origin_device  text,
  deleted        boolean NOT NULL DEFAULT false,
  server_seq     bigint NOT NULL,
  code           text,
  full_name      text NOT NULL,
  father_name    text,
  phone          text NOT NULL,
  phone2         text,
  national_id    text,
  address        text,
  notes          text
);
CREATE INDEX customers_phone_idx ON customers (phone);

CREATE TABLE batteries (
  id               uuid PRIMARY KEY,
  version          bigint NOT NULL,
  created_at       timestamptz NOT NULL,
  updated_at       timestamptz NOT NULL,
  created_by       text,
  updated_by       text,
  origin_device    text,
  deleted          boolean NOT NULL DEFAULT false,
  server_seq       bigint NOT NULL,
  brand            text NOT NULL,
  model            text,
  serial           text NOT NULL,
  chemistry        text NOT NULL,
  voltage          double precision,
  capacity_ah      double precision,
  supplier         text,
  received_date    date,
  purchase_price   bigint CHECK (purchase_price >= 0),
  sale_price       bigint NOT NULL CHECK (sale_price >= 0),
  warranty_months  bigint CHECK (warranty_months >= 0),
  status           text NOT NULL CHECK (status IN ('in_stock','installed','sold','in_service','returned','written_off')),
  bicycle_id       uuid,
  notes            text
);
CREATE UNIQUE INDEX batteries_serial_uq ON batteries (upper(serial)) WHERE NOT deleted;

CREATE TABLE bicycles (
  id               uuid PRIMARY KEY,
  version          bigint NOT NULL,
  created_at       timestamptz NOT NULL,
  updated_at       timestamptz NOT NULL,
  created_by       text,
  updated_by       text,
  origin_device    text,
  deleted          boolean NOT NULL DEFAULT false,
  server_seq       bigint NOT NULL,
  brand            text NOT NULL,
  model            text NOT NULL,
  color            text,
  frame_serial     text NOT NULL,
  motor_serial     text,
  model_year       bigint,
  motor_power_w    bigint,
  supplier         text,
  received_date    date,
  purchase_price   bigint CHECK (purchase_price >= 0),
  sale_price       bigint NOT NULL CHECK (sale_price >= 0),
  warranty_months  bigint CHECK (warranty_months >= 0),
  status           text NOT NULL CHECK (status IN ('in_stock','reserved','sold','in_service','returned','written_off')),
  battery_id       uuid REFERENCES batteries(id) DEFERRABLE INITIALLY DEFERRED,
  notes            text
);
CREATE UNIQUE INDEX bicycles_frame_serial_uq ON bicycles (upper(frame_serial)) WHERE NOT deleted;
ALTER TABLE batteries ADD CONSTRAINT batteries_bicycle_fk FOREIGN KEY (bicycle_id) REFERENCES bicycles(id) DEFERRABLE INITIALLY DEFERRED;

CREATE TABLE products (
  id              uuid PRIMARY KEY,
  version         bigint NOT NULL,
  created_at      timestamptz NOT NULL,
  updated_at      timestamptz NOT NULL,
  created_by      text,
  updated_by      text,
  origin_device   text,
  deleted         boolean NOT NULL DEFAULT false,
  server_seq      bigint NOT NULL,
  sku             text,
  name            text NOT NULL,
  category        text,
  unit            text,
  purchase_price  bigint CHECK (purchase_price >= 0),
  sale_price      bigint NOT NULL CHECK (sale_price >= 0),
  min_stock       bigint,
  active          boolean NOT NULL DEFAULT true,
  notes           text
);
CREATE UNIQUE INDEX products_sku_uq ON products (upper(sku)) WHERE sku IS NOT NULL AND NOT deleted;

CREATE TABLE stock_movements (
  id             uuid PRIMARY KEY,
  version        bigint NOT NULL,
  created_at     timestamptz NOT NULL,
  updated_at     timestamptz NOT NULL,
  created_by     text,
  updated_by     text,
  origin_device  text,
  deleted        boolean NOT NULL DEFAULT false,
  server_seq     bigint NOT NULL,
  product_id     uuid NOT NULL REFERENCES products(id) DEFERRABLE INITIALLY DEFERRED,
  quantity       bigint NOT NULL CHECK (quantity <> 0),
  reason         text NOT NULL,
  ref_type       text,
  ref_id         uuid,
  unit_cost      bigint,
  note           text
);
CREATE INDEX stock_movements_product_idx ON stock_movements (product_id);

CREATE TABLE sales (
  id             uuid PRIMARY KEY,
  version        bigint NOT NULL,
  created_at     timestamptz NOT NULL,
  updated_at     timestamptz NOT NULL,
  created_by     text,
  updated_by     text,
  origin_device  text,
  deleted        boolean NOT NULL DEFAULT false,
  server_seq     bigint NOT NULL,
  invoice_no     text NOT NULL,
  customer_id    uuid NOT NULL REFERENCES customers(id) DEFERRABLE INITIALLY DEFERRED,
  sale_date      date NOT NULL,
  subtotal       bigint NOT NULL CHECK (subtotal >= 0),
  discount       bigint NOT NULL CHECK (discount >= 0),
  total          bigint NOT NULL CHECK (total >= 0 AND total = subtotal - discount),
  status         text NOT NULL CHECK (status IN ('completed','voided')),
  void_reason    text,
  seller_id      uuid REFERENCES users(id) DEFERRABLE INITIALLY DEFERRED,
  notes          text
);
CREATE UNIQUE INDEX sales_invoice_no_uq ON sales (invoice_no);
CREATE INDEX sales_customer_idx ON sales (customer_id);
CREATE INDEX sales_date_idx ON sales (sale_date);

CREATE TABLE sale_items (
  id             uuid PRIMARY KEY,
  version        bigint NOT NULL,
  created_at     timestamptz NOT NULL,
  updated_at     timestamptz NOT NULL,
  created_by     text,
  updated_by     text,
  origin_device  text,
  deleted        boolean NOT NULL DEFAULT false,
  server_seq     bigint NOT NULL,
  sale_id        uuid NOT NULL REFERENCES sales(id) DEFERRABLE INITIALLY DEFERRED,
  item_type      text NOT NULL CHECK (item_type IN ('bicycle','battery','product','service')),
  item_id        uuid,
  description    text NOT NULL,
  quantity       bigint NOT NULL CHECK (quantity > 0),
  unit_price     bigint NOT NULL CHECK (unit_price >= 0),
  discount       bigint NOT NULL CHECK (discount >= 0),
  line_total     bigint NOT NULL
);
CREATE INDEX sale_items_sale_idx ON sale_items (sale_id);
CREATE INDEX sale_items_item_idx ON sale_items (item_type, item_id);

CREATE TABLE payments (
  id             uuid PRIMARY KEY,
  version        bigint NOT NULL,
  created_at     timestamptz NOT NULL,
  updated_at     timestamptz NOT NULL,
  created_by     text,
  updated_by     text,
  origin_device  text,
  deleted        boolean NOT NULL DEFAULT false,
  server_seq     bigint NOT NULL,
  receipt_no     text NOT NULL,
  customer_id    uuid NOT NULL REFERENCES customers(id) DEFERRABLE INITIALLY DEFERRED,
  sale_id        uuid REFERENCES sales(id) DEFERRABLE INITIALLY DEFERRED,
  amount         bigint NOT NULL CHECK (amount > 0),
  method         text NOT NULL,
  payment_date   date NOT NULL,
  reference      text,
  status         text NOT NULL CHECK (status IN ('valid','voided')),
  void_reason    text,
  received_by    uuid REFERENCES users(id) DEFERRABLE INITIALLY DEFERRED,
  notes          text
);
CREATE UNIQUE INDEX payments_receipt_no_uq ON payments (receipt_no);
CREATE INDEX payments_customer_idx ON payments (customer_id);

CREATE TABLE warranties (
  id             uuid PRIMARY KEY,
  version        bigint NOT NULL,
  created_at     timestamptz NOT NULL,
  updated_at     timestamptz NOT NULL,
  created_by     text,
  updated_by     text,
  origin_device  text,
  deleted        boolean NOT NULL DEFAULT false,
  server_seq     bigint NOT NULL,
  warranty_no    text NOT NULL,
  sale_id        uuid REFERENCES sales(id) DEFERRABLE INITIALLY DEFERRED,
  customer_id    uuid NOT NULL REFERENCES customers(id) DEFERRABLE INITIALLY DEFERRED,
  item_type      text NOT NULL,
  item_id        uuid NOT NULL,
  serial         text,
  description    text,
  start_date     date NOT NULL,
  end_date       date NOT NULL CHECK (end_date >= start_date),
  terms          text,
  status         text NOT NULL CHECK (status IN ('active','void','expired'))
);
CREATE UNIQUE INDEX warranties_no_uq ON warranties (warranty_no);
CREATE INDEX warranties_serial_idx ON warranties (upper(serial));

CREATE TABLE service_orders (
  id                 uuid PRIMARY KEY,
  version            bigint NOT NULL,
  created_at         timestamptz NOT NULL,
  updated_at         timestamptz NOT NULL,
  created_by         text,
  updated_by         text,
  origin_device      text,
  deleted            boolean NOT NULL DEFAULT false,
  server_seq         bigint NOT NULL,
  order_no           text NOT NULL,
  customer_id        uuid NOT NULL REFERENCES customers(id) DEFERRABLE INITIALLY DEFERRED,
  bicycle_id         uuid REFERENCES bicycles(id) DEFERRABLE INITIALLY DEFERRED,
  battery_id         uuid REFERENCES batteries(id) DEFERRABLE INITIALLY DEFERRED,
  warranty_id        uuid REFERENCES warranties(id) DEFERRABLE INITIALLY DEFERRED,
  item_description   text,
  is_warranty_claim  boolean NOT NULL DEFAULT false,
  received_date      date NOT NULL,
  promised_date      date,
  problem            text NOT NULL,
  diagnosis          text,
  work_done          text,
  status             text NOT NULL,
  technician_id      uuid REFERENCES users(id) DEFERRABLE INITIALLY DEFERRED,
  labor_cost         bigint NOT NULL CHECK (labor_cost >= 0),
  parts_cost         bigint NOT NULL CHECK (parts_cost >= 0),
  total              bigint NOT NULL,
  delivered_date     date,
  notes              text
);
CREATE UNIQUE INDEX service_orders_no_uq ON service_orders (order_no);

CREATE TABLE audit_logs (
  id             uuid PRIMARY KEY,
  version        bigint NOT NULL,
  created_at     timestamptz NOT NULL,
  updated_at     timestamptz NOT NULL,
  created_by     text,
  updated_by     text,
  origin_device  text,
  deleted        boolean NOT NULL DEFAULT false,
  server_seq     bigint NOT NULL,
  user_id        text,
  username       text,
  action         text NOT NULL,
  entity         text,
  entity_id      text,
  details        text
);
CREATE INDEX audit_logs_created_idx ON audit_logs (created_at);

-- Pull queries scan by server_seq.
CREATE INDEX users_seq_idx ON users (server_seq);
CREATE INDEX settings_seq_idx ON settings (server_seq);
CREATE INDEX customers_seq_idx ON customers (server_seq);
CREATE INDEX bicycles_seq_idx ON bicycles (server_seq);
CREATE INDEX batteries_seq_idx ON batteries (server_seq);
CREATE INDEX products_seq_idx ON products (server_seq);
CREATE INDEX stock_movements_seq_idx ON stock_movements (server_seq);
CREATE INDEX sales_seq_idx ON sales (server_seq);
CREATE INDEX sale_items_seq_idx ON sale_items (server_seq);
CREATE INDEX payments_seq_idx ON payments (server_seq);
CREATE INDEX warranties_seq_idx ON warranties (server_seq);
CREATE INDEX service_orders_seq_idx ON service_orders (server_seq);
CREATE INDEX audit_logs_seq_idx ON audit_logs (server_seq);
