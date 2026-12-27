-- NANO Parts Manager — PostgreSQL schema (Supabase).
--
-- GENERATED from crates/nano-shared/src/entities.rs by
--   cargo run -p nano-core --example gen_stock_schema
-- Do not hand-edit the table definitions; add the column to the
-- registry and regenerate. Everything that is not a table — the
-- sync functions, row-level security, grants — lives in the later
-- migrations and is written by hand.

create schema if not exists stock;

-- One global order for every change, so a device can ask for
-- "everything after N" and get it in the order it was applied.
create sequence if not exists stock.nano_change_seq;

create table if not exists stock.users (
  id uuid primary key,
  version bigint not null default 0,
  created_at timestamptz not null,
  updated_at timestamptz not null,
  created_by text,
  updated_by text,
  origin_device text,
  deleted boolean not null default false,
  username text,
  full_name text,
  phone text,
  role text,
  permissions text,
  password_hash text,
  active boolean,
  must_change_password boolean,
  server_seq bigint not null
);
create index if not exists users_seq_idx on stock.users (server_seq);

create table if not exists stock.settings (
  id text primary key,
  version bigint not null default 0,
  created_at timestamptz not null,
  updated_at timestamptz not null,
  created_by text,
  updated_by text,
  origin_device text,
  deleted boolean not null default false,
  value text,
  server_seq bigint not null
);
create index if not exists settings_seq_idx on stock.settings (server_seq);

create table if not exists stock.customers (
  id uuid primary key,
  version bigint not null default 0,
  created_at timestamptz not null,
  updated_at timestamptz not null,
  created_by text,
  updated_by text,
  origin_device text,
  deleted boolean not null default false,
  code text,
  full_name text,
  father_name text,
  grandfather_name text,
  phone text,
  phone2 text,
  national_id text,
  province text,
  address text,
  notes text,
  shop_name text,
  customer_kind text,
  credit_limit bigint,
  server_seq bigint not null
);
create index if not exists customers_seq_idx on stock.customers (server_seq);

create table if not exists stock.attachments (
  id uuid primary key,
  version bigint not null default 0,
  created_at timestamptz not null,
  updated_at timestamptz not null,
  created_by text,
  updated_by text,
  origin_device text,
  deleted boolean not null default false,
  owner_entity text,
  owner_id uuid,
  kind text,
  mime text,
  data text,
  bytes bigint,
  width bigint,
  height bigint,
  note text,
  server_seq bigint not null
);
create index if not exists attachments_seq_idx on stock.attachments (server_seq);

create table if not exists stock.categories (
  id uuid primary key,
  version bigint not null default 0,
  created_at timestamptz not null,
  updated_at timestamptz not null,
  created_by text,
  updated_by text,
  origin_device text,
  deleted boolean not null default false,
  name_fa text,
  name_en text,
  active boolean,
  server_seq bigint not null
);
create index if not exists categories_seq_idx on stock.categories (server_seq);

create table if not exists stock.brands (
  id uuid primary key,
  version bigint not null default 0,
  created_at timestamptz not null,
  updated_at timestamptz not null,
  created_by text,
  updated_by text,
  origin_device text,
  deleted boolean not null default false,
  name text,
  active boolean,
  server_seq bigint not null
);
create index if not exists brands_seq_idx on stock.brands (server_seq);

create table if not exists stock.locations (
  id uuid primary key,
  version bigint not null default 0,
  created_at timestamptz not null,
  updated_at timestamptz not null,
  created_by text,
  updated_by text,
  origin_device text,
  deleted boolean not null default false,
  code text,
  name text,
  kind text,
  active boolean,
  server_seq bigint not null
);
create index if not exists locations_seq_idx on stock.locations (server_seq);

create table if not exists stock.parts (
  id uuid primary key,
  version bigint not null default 0,
  created_at timestamptz not null,
  updated_at timestamptz not null,
  created_by text,
  updated_by text,
  origin_device text,
  deleted boolean not null default false,
  code text,
  item_kind text,
  purpose text,
  sku text,
  name_fa text,
  name_en text,
  barcode text,
  category_id uuid,
  brand_id uuid,
  compatible_models text,
  description text,
  unit text,
  pack_qty bigint,
  min_stock bigint,
  storage_location text,
  last_cost bigint,
  sale_price bigint,
  wholesale_price bigint,
  active boolean,
  notes text,
  server_seq bigint not null
);
create index if not exists parts_seq_idx on stock.parts (server_seq);

create table if not exists stock.part_barcodes (
  id uuid primary key,
  version bigint not null default 0,
  created_at timestamptz not null,
  updated_at timestamptz not null,
  created_by text,
  updated_by text,
  origin_device text,
  deleted boolean not null default false,
  part_id uuid,
  barcode text,
  label text,
  server_seq bigint not null
);
create index if not exists part_barcodes_seq_idx on stock.part_barcodes (server_seq);

create table if not exists stock.suppliers (
  id uuid primary key,
  version bigint not null default 0,
  created_at timestamptz not null,
  updated_at timestamptz not null,
  created_by text,
  updated_by text,
  origin_device text,
  deleted boolean not null default false,
  name text,
  phone text,
  address text,
  notes text,
  active boolean,
  server_seq bigint not null
);
create index if not exists suppliers_seq_idx on stock.suppliers (server_seq);

create table if not exists stock.purchases (
  id uuid primary key,
  version bigint not null default 0,
  created_at timestamptz not null,
  updated_at timestamptz not null,
  created_by text,
  updated_by text,
  origin_device text,
  deleted boolean not null default false,
  doc_no text,
  supplier_id uuid,
  purchase_date date,
  status text,
  supplier_ref text,
  notes text,
  server_seq bigint not null
);
create index if not exists purchases_seq_idx on stock.purchases (server_seq);

create table if not exists stock.purchase_items (
  id uuid primary key,
  version bigint not null default 0,
  created_at timestamptz not null,
  updated_at timestamptz not null,
  created_by text,
  updated_by text,
  origin_device text,
  deleted boolean not null default false,
  purchase_id uuid,
  part_id uuid,
  qty_ordered bigint,
  unit_cost bigint,
  qty_received bigint,
  seq bigint,
  server_seq bigint not null
);
create index if not exists purchase_items_seq_idx on stock.purchase_items (server_seq);

create table if not exists stock.stock_counts (
  id uuid primary key,
  version bigint not null default 0,
  created_at timestamptz not null,
  updated_at timestamptz not null,
  created_by text,
  updated_by text,
  origin_device text,
  deleted boolean not null default false,
  doc_no text,
  location_id uuid,
  count_date date,
  status text,
  posted_doc_id uuid,
  note text,
  server_seq bigint not null
);
create index if not exists stock_counts_seq_idx on stock.stock_counts (server_seq);

create table if not exists stock.stock_count_items (
  id uuid primary key,
  version bigint not null default 0,
  created_at timestamptz not null,
  updated_at timestamptz not null,
  created_by text,
  updated_by text,
  origin_device text,
  deleted boolean not null default false,
  count_id uuid,
  part_id uuid,
  counted_qty bigint,
  system_qty bigint,
  note text,
  server_seq bigint not null
);
create index if not exists stock_count_items_seq_idx on stock.stock_count_items (server_seq);

create table if not exists stock.stock_docs (
  id uuid primary key,
  version bigint not null default 0,
  created_at timestamptz not null,
  updated_at timestamptz not null,
  created_by text,
  updated_by text,
  origin_device text,
  deleted boolean not null default false,
  doc_no text,
  kind text,
  doc_date date,
  from_location_id uuid,
  to_location_id uuid,
  worker_name text,
  supplier_id uuid,
  ref_entity text,
  ref_id uuid,
  note text,
  motorcycles_built bigint,
  motorcycle_part_id uuid,
  server_seq bigint not null
);
create index if not exists stock_docs_seq_idx on stock.stock_docs (server_seq);

create table if not exists stock.transfer_requests (
  id uuid primary key,
  version bigint not null default 0,
  created_at timestamptz not null,
  updated_at timestamptz not null,
  created_by text,
  updated_by text,
  origin_device text,
  deleted boolean not null default false,
  doc_no text,
  request_date date,
  from_location_id uuid,
  to_location_id uuid,
  worker_name text,
  note text,
  status text,
  decided_by text,
  decided_at timestamptz,
  decision_note text,
  posted_doc_id uuid,
  server_seq bigint not null
);
create index if not exists transfer_requests_seq_idx on stock.transfer_requests (server_seq);

create table if not exists stock.transfer_request_items (
  id uuid primary key,
  version bigint not null default 0,
  created_at timestamptz not null,
  updated_at timestamptz not null,
  created_by text,
  updated_by text,
  origin_device text,
  deleted boolean not null default false,
  request_id uuid,
  part_id uuid,
  qty bigint,
  seq bigint,
  server_seq bigint not null
);
create index if not exists transfer_request_items_seq_idx on stock.transfer_request_items (server_seq);

create table if not exists stock.sales (
  id uuid primary key,
  version bigint not null default 0,
  created_at timestamptz not null,
  updated_at timestamptz not null,
  created_by text,
  updated_by text,
  origin_device text,
  deleted boolean not null default false,
  doc_no text,
  sale_date date,
  customer_id uuid,
  customer_name text,
  customer_phone text,
  price_mode text,
  total bigint,
  discount bigint,
  paid bigint,
  payment_method text,
  note text,
  location_id uuid,
  sold_by text,
  server_seq bigint not null
);
create index if not exists sales_seq_idx on stock.sales (server_seq);

create table if not exists stock.sale_items (
  id uuid primary key,
  version bigint not null default 0,
  created_at timestamptz not null,
  updated_at timestamptz not null,
  created_by text,
  updated_by text,
  origin_device text,
  deleted boolean not null default false,
  sale_id uuid,
  part_id uuid,
  qty bigint,
  unit_price bigint,
  seq bigint,
  server_seq bigint not null
);
create index if not exists sale_items_seq_idx on stock.sale_items (server_seq);

create table if not exists stock.expenses (
  id uuid primary key,
  version bigint not null default 0,
  created_at timestamptz not null,
  updated_at timestamptz not null,
  created_by text,
  updated_by text,
  origin_device text,
  deleted boolean not null default false,
  doc_no text,
  expense_date date,
  category text,
  amount bigint,
  paid_to text,
  method text,
  note text,
  server_seq bigint not null
);
create index if not exists expenses_seq_idx on stock.expenses (server_seq);

create table if not exists stock.payments (
  id uuid primary key,
  version bigint not null default 0,
  created_at timestamptz not null,
  updated_at timestamptz not null,
  created_by text,
  updated_by text,
  origin_device text,
  deleted boolean not null default false,
  doc_no text,
  payment_date date,
  direction text,
  party_kind text,
  party_id uuid,
  party_name text,
  amount bigint,
  method text,
  ref_entity text,
  ref_id uuid,
  note text,
  server_seq bigint not null
);
create index if not exists payments_seq_idx on stock.payments (server_seq);

create table if not exists stock.stock_movements (
  id uuid primary key,
  version bigint not null default 0,
  created_at timestamptz not null,
  updated_at timestamptz not null,
  created_by text,
  updated_by text,
  origin_device text,
  deleted boolean not null default false,
  doc_id uuid,
  part_id uuid,
  location_id uuid,
  qty_delta bigint,
  unit_cost bigint,
  seq bigint,
  server_seq bigint not null
);
create index if not exists stock_movements_seq_idx on stock.stock_movements (server_seq);

create table if not exists stock.audit_logs (
  id uuid primary key,
  version bigint not null default 0,
  created_at timestamptz not null,
  updated_at timestamptz not null,
  created_by text,
  updated_by text,
  origin_device text,
  deleted boolean not null default false,
  user_id text,
  username text,
  action text,
  entity text,
  entity_id text,
  details text,
  server_seq bigint not null
);
create index if not exists audit_logs_seq_idx on stock.audit_logs (server_seq);

-- The entity registry, for the sync functions. Mirrors
-- `nano_shared::ENTITIES` (stock + shared).
create table if not exists stock.entity_defs (
  name text primary key,
  insert_only boolean not null,
  write_permission text not null,
  ordinal int not null
);
insert into stock.entity_defs (name, insert_only, write_permission, ordinal) values
  ('users', false, 'users.manage', 0),
  ('settings', false, 'settings.manage', 1),
  ('customers', false, 'customers.edit', 2),
  ('attachments', false, 'customers.edit', 3),
  ('categories', false, 'parts.edit', 4),
  ('brands', false, 'parts.edit', 5),
  ('locations', false, 'settings.manage', 6),
  ('parts', false, 'parts.edit', 7),
  ('part_barcodes', false, 'parts.edit', 8),
  ('suppliers', false, 'suppliers.edit', 9),
  ('purchases', false, 'purchasing.edit', 10),
  ('purchase_items', false, 'purchasing.edit', 11),
  ('stock_counts', false, 'stock.count', 12),
  ('stock_count_items', false, 'stock.count', 13),
  ('stock_docs', false, 'stock.move', 14),
  ('transfer_requests', false, 'stock.move', 15),
  ('transfer_request_items', false, 'stock.move', 16),
  ('sales', false, 'parts_sales.create', 17),
  ('sale_items', false, 'parts_sales.create', 18),
  ('expenses', false, 'expenses.edit', 19),
  ('payments', true, 'payments.edit', 20),
  ('stock_movements', true, 'stock.move', 21),
  ('audit_logs', true, 'none', 22)
on conflict (name) do update set
  insert_only = excluded.insert_only,
  write_permission = excluded.write_permission,
  ordinal = excluded.ordinal;
