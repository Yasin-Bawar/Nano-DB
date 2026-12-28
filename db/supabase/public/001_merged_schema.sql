-- NANO — PostgreSQL schema for a build serving the whole business.
--
-- GENERATED from crates/nano-shared/src/entities.rs by
--   cargo run -p nano-core --example gen_public_schema
-- Do not hand-edit the table definitions; add the column to the
-- registry and regenerate.

create sequence if not exists public.nano_change_seq;

-- Move aside the empty tables the old sales application left behind,
-- whose names the warehouse entities need. Keyed on a column only the
-- old shape has, so running this twice changes nothing.
do $$ begin
  if exists (select 1 from information_schema.columns
             where table_schema = 'public' and table_name = 'sales'
               and column_name = 'invoice_no') then
    alter table public.sales rename to sales_legacy_v1;
  end if;
end $$;
do $$ begin
  if exists (select 1 from information_schema.columns
             where table_schema = 'public' and table_name = 'sale_items'
               and column_name = 'item_type') then
    alter table public.sale_items rename to sale_items_legacy_v1;
  end if;
end $$;
do $$ begin
  if exists (select 1 from information_schema.columns
             where table_schema = 'public' and table_name = 'payments'
               and column_name = 'receipt_no') then
    alter table public.payments rename to payments_legacy_v1;
  end if;
end $$;
do $$ begin
  if exists (select 1 from information_schema.columns
             where table_schema = 'public' and table_name = 'stock_movements'
               and column_name = 'product_id') then
    alter table public.stock_movements rename to stock_movements_legacy_v1;
  end if;
end $$;

create table if not exists public.users (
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
create index if not exists users_seq_idx on public.users (server_seq);

create table if not exists public.settings (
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
create index if not exists settings_seq_idx on public.settings (server_seq);

create table if not exists public.customers (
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
create index if not exists customers_seq_idx on public.customers (server_seq);

create table if not exists public.invoices (
  id uuid primary key,
  version bigint not null default 0,
  created_at timestamptz not null,
  updated_at timestamptz not null,
  created_by text,
  updated_by text,
  origin_device text,
  deleted boolean not null default false,
  invoice_no text,
  customer_id uuid,
  current_owner_id uuid,
  sale_date date,
  amount bigint,
  amount_usd double precision,
  exchange_rate double precision,
  status text,
  void_reason text,
  seller_id uuid,
  notes text,
  mc_brand text,
  mc_model text,
  mc_color text,
  mc_chassis_no text,
  mc_motor_no text,
  mc_motor_power_w bigint,
  nfc_uid text,
  nfc_uid2 text,
  mc_notes text,
  bat_brand text,
  bat_model text,
  bat_serial text,
  bat_chemistry text,
  bat_voltage double precision,
  bat_capacity_ah double precision,
  bat_count bigint,
  bat_warranty_months bigint,
  bat_warranty_end date,
  bat_notes text,
  free_service_months bigint,
  free_service_visits bigint,
  free_service_end date,
  server_seq bigint not null
);
create index if not exists invoices_seq_idx on public.invoices (server_seq);

create table if not exists public.ownership_transfers (
  id uuid primary key,
  version bigint not null default 0,
  created_at timestamptz not null,
  updated_at timestamptz not null,
  created_by text,
  updated_by text,
  origin_device text,
  deleted boolean not null default false,
  invoice_id uuid,
  from_customer_id uuid,
  to_customer_id uuid,
  transfer_date date,
  note text,
  server_seq bigint not null
);
create index if not exists ownership_transfers_seq_idx on public.ownership_transfers (server_seq);

create table if not exists public.free_service_visits (
  id uuid primary key,
  version bigint not null default 0,
  created_at timestamptz not null,
  updated_at timestamptz not null,
  created_by text,
  updated_by text,
  origin_device text,
  deleted boolean not null default false,
  invoice_id uuid,
  customer_id uuid,
  visit_date date,
  work_done text,
  is_free boolean,
  charge bigint,
  technician text,
  notes text,
  server_seq bigint not null
);
create index if not exists free_service_visits_seq_idx on public.free_service_visits (server_seq);

create table if not exists public.attachments (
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
create index if not exists attachments_seq_idx on public.attachments (server_seq);

create table if not exists public.repair_jobs (
  id uuid primary key,
  version bigint not null default 0,
  created_at timestamptz not null,
  updated_at timestamptz not null,
  created_by text,
  updated_by text,
  origin_device text,
  deleted boolean not null default false,
  job_no text,
  kind text,
  customer_id uuid,
  customer_name text,
  customer_phone text,
  mc_chassis_no text,
  mc_brand text,
  mc_model text,
  mc_color text,
  mc_motor_no text,
  bat_brand text,
  bat_model text,
  bat_serial text,
  bat_chemistry text,
  bat_voltage double precision,
  bat_capacity_ah double precision,
  bat_count bigint,
  received_date date,
  status text,
  work_done text,
  charge bigint,
  technician text,
  fixed_date date,
  delivered_date date,
  notes text,
  server_seq bigint not null
);
create index if not exists repair_jobs_seq_idx on public.repair_jobs (server_seq);

create table if not exists public.repair_problems (
  id uuid primary key,
  version bigint not null default 0,
  created_at timestamptz not null,
  updated_at timestamptz not null,
  created_by text,
  updated_by text,
  origin_device text,
  deleted boolean not null default false,
  job_id uuid,
  title text,
  detail text,
  is_fixed boolean,
  fixed_date date,
  fixed_note text,
  server_seq bigint not null
);
create index if not exists repair_problems_seq_idx on public.repair_problems (server_seq);

create table if not exists public.categories (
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
create index if not exists categories_seq_idx on public.categories (server_seq);

create table if not exists public.brands (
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
create index if not exists brands_seq_idx on public.brands (server_seq);

create table if not exists public.locations (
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
create index if not exists locations_seq_idx on public.locations (server_seq);

create table if not exists public.parts (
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
create index if not exists parts_seq_idx on public.parts (server_seq);

create table if not exists public.part_barcodes (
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
create index if not exists part_barcodes_seq_idx on public.part_barcodes (server_seq);

create table if not exists public.suppliers (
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
create index if not exists suppliers_seq_idx on public.suppliers (server_seq);

create table if not exists public.purchases (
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
create index if not exists purchases_seq_idx on public.purchases (server_seq);

create table if not exists public.purchase_items (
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
create index if not exists purchase_items_seq_idx on public.purchase_items (server_seq);

create table if not exists public.stock_counts (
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
create index if not exists stock_counts_seq_idx on public.stock_counts (server_seq);

create table if not exists public.stock_count_items (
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
create index if not exists stock_count_items_seq_idx on public.stock_count_items (server_seq);

create table if not exists public.stock_docs (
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
create index if not exists stock_docs_seq_idx on public.stock_docs (server_seq);

create table if not exists public.transfer_requests (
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
create index if not exists transfer_requests_seq_idx on public.transfer_requests (server_seq);

create table if not exists public.transfer_request_items (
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
create index if not exists transfer_request_items_seq_idx on public.transfer_request_items (server_seq);

create table if not exists public.sales (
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
create index if not exists sales_seq_idx on public.sales (server_seq);

create table if not exists public.sale_items (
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
create index if not exists sale_items_seq_idx on public.sale_items (server_seq);

create table if not exists public.expenses (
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
create index if not exists expenses_seq_idx on public.expenses (server_seq);

create table if not exists public.payments (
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
create index if not exists payments_seq_idx on public.payments (server_seq);

create table if not exists public.stock_movements (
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
create index if not exists stock_movements_seq_idx on public.stock_movements (server_seq);

create table if not exists public.audit_logs (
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
create index if not exists audit_logs_seq_idx on public.audit_logs (server_seq);

