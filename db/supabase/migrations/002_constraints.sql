-- NANO Parts Manager — the rules the database itself enforces.
--
-- Hand-written, unlike 001. These are the invariants that must hold even if a
-- client is old, tampered with, or simply wrong: the local checks in
-- `nano-core` give the store keeper a readable message, and these make sure a
-- bad row can never actually land.
--
-- Every foreign key is DEFERRABLE INITIALLY DEFERRED because a sync group
-- arrives as a set: the document and the movements that point at it are
-- written in one transaction and may be inserted in any order. The keys are
-- checked when the group ends.

-- ---------------------------------------------------------------- identity

alter table stock.users
  add constraint users_role_ck check (role in ('admin', 'warehouse'));
-- A user name belongs to one person. Partial on `deleted`, so removing an
-- account frees the name again.
create unique index if not exists users_username_uq on stock.users (lower(username)) where not deleted;
alter table stock.users add constraint users_password_hashed_ck
  check (password_hash like '$argon2%');

-- A setting is keyed by its name, so the key format is part of the contract.
alter table stock.settings add constraint settings_key_ck
  check (id ~ '^[a-z_]{1,64}$');

-- ----------------------------------------------------------------- catalog

create unique index if not exists categories_name_uq on stock.categories (lower(name_fa)) where not deleted;
create unique index if not exists brands_name_uq on stock.brands (lower(name)) where not deleted;

alter table stock.locations add constraint locations_kind_ck check (kind in ('warehouse', 'shop'));
create unique index if not exists locations_code_uq on stock.locations (lower(code)) where not deleted;

alter table stock.parts add constraint parts_unit_ck
  check (unit in ('piece', 'pack', 'set', 'pair', 'meter', 'litre', 'kg'));
-- A pack of zero pieces would make every conversion a division by zero.
alter table stock.parts add constraint parts_pack_qty_ck check (pack_qty >= 1);
alter table stock.parts add constraint parts_min_stock_ck check (min_stock is null or min_stock >= 0);
alter table stock.parts add constraint parts_last_cost_ck check (last_cost is null or last_cost >= 0);
alter table stock.parts add constraint parts_category_fk
  foreign key (category_id) references stock.categories (id) deferrable initially deferred;
alter table stock.parts add constraint parts_brand_fk
  foreign key (brand_id) references stock.brands (id) deferrable initially deferred;

-- The duplicate guard. A part number and a barcode identify a part to the
-- outside world — a supplier's invoice, a scanner at the counter — so each may
-- exist once. Enforced here as well as in the client, because two computers
-- working offline can each believe a number is free; the second one to reach
-- the server is refused instead of quietly becoming a second part.
create unique index if not exists parts_code_uq on stock.parts (lower(code)) where not deleted and code is not null;
create unique index if not exists parts_sku_uq on stock.parts (lower(sku)) where not deleted and sku is not null;
create unique index if not exists parts_barcode_uq
  on stock.parts (lower(barcode)) where not deleted and barcode is not null and barcode <> '';

alter table stock.part_barcodes add constraint part_barcodes_part_fk
  foreign key (part_id) references stock.parts (id) deferrable initially deferred;
-- A pack barcode shares the namespace with a piece barcode: a scanner cannot
-- tell them apart, so neither may the catalog.
create unique index if not exists part_barcodes_barcode_uq
  on stock.part_barcodes (lower(barcode)) where not deleted;

create index if not exists parts_name_idx on stock.parts (name_fa);
create index if not exists parts_category_idx on stock.parts (category_id);
create index if not exists part_barcodes_part_idx on stock.part_barcodes (part_id);

-- -------------------------------------------------------------- purchasing

create unique index if not exists suppliers_name_uq on stock.suppliers (lower(name)) where not deleted;

alter table stock.purchases add constraint purchases_status_ck
  check (status in ('draft', 'open', 'partial', 'closed', 'cancelled'));
alter table stock.purchases add constraint purchases_supplier_fk
  foreign key (supplier_id) references stock.suppliers (id) deferrable initially deferred;
create unique index if not exists purchases_no_uq on stock.purchases (lower(doc_no)) where not deleted;
create index if not exists purchases_supplier_idx on stock.purchases (supplier_id);
create index if not exists purchases_date_idx on stock.purchases (purchase_date);

alter table stock.purchase_items add constraint purchase_items_purchase_fk
  foreign key (purchase_id) references stock.purchases (id) deferrable initially deferred;
alter table stock.purchase_items add constraint purchase_items_part_fk
  foreign key (part_id) references stock.parts (id) deferrable initially deferred;
alter table stock.purchase_items add constraint purchase_items_qty_ck check (qty_ordered >= 1);
alter table stock.purchase_items add constraint purchase_items_received_ck
  check (qty_received >= 0 and qty_received <= qty_ordered);
alter table stock.purchase_items add constraint purchase_items_cost_ck
  check (unit_cost is null or unit_cost >= 0);
create index if not exists purchase_items_purchase_idx on stock.purchase_items (purchase_id);
create index if not exists purchase_items_part_idx on stock.purchase_items (part_id);

-- ---------------------------------------------------------------- counting

alter table stock.stock_counts add constraint stock_counts_status_ck
  check (status in ('open', 'posted', 'cancelled'));
alter table stock.stock_counts add constraint stock_counts_location_fk
  foreign key (location_id) references stock.locations (id) deferrable initially deferred;
create unique index if not exists stock_counts_no_uq on stock.stock_counts (lower(doc_no)) where not deleted;
create index if not exists stock_counts_date_idx on stock.stock_counts (count_date);

alter table stock.stock_count_items add constraint count_items_count_fk
  foreign key (count_id) references stock.stock_counts (id) deferrable initially deferred;
alter table stock.stock_count_items add constraint count_items_part_fk
  foreign key (part_id) references stock.parts (id) deferrable initially deferred;
alter table stock.stock_count_items add constraint count_items_counted_ck check (counted_qty >= 0);
-- One part appears once on a count sheet, or two people counted the same shelf
-- and posting would correct it twice.
create unique index if not exists count_items_uq
  on stock.stock_count_items (count_id, part_id) where not deleted;

-- ------------------------------------------------------------- the ledger

alter table stock.stock_docs add constraint stock_docs_kind_ck
  check (kind in ('receipt', 'dispatch', 'return_to_warehouse', 'purchase_return',
                  'adjustment', 'damage', 'loss', 'count', 'transfer', 'opening'));
-- Stock has to come from somewhere or go somewhere, or the document moves
-- nothing and the ledger gains rows that mean nothing.
alter table stock.stock_docs add constraint stock_docs_route_ck
  check (from_location_id is not null or to_location_id is not null);
alter table stock.stock_docs add constraint stock_docs_distinct_route_ck
  check (from_location_id is null or from_location_id <> to_location_id);
-- Handing parts to a worker without writing his name down defeats the purpose
-- of the report the shop owner reads.
alter table stock.stock_docs add constraint stock_docs_dispatch_worker_ck
  check (kind <> 'dispatch' or (worker_name is not null and btrim(worker_name) <> ''));
alter table stock.stock_docs add constraint stock_docs_from_fk
  foreign key (from_location_id) references stock.locations (id) deferrable initially deferred;
alter table stock.stock_docs add constraint stock_docs_to_fk
  foreign key (to_location_id) references stock.locations (id) deferrable initially deferred;
alter table stock.stock_docs add constraint stock_docs_supplier_fk
  foreign key (supplier_id) references stock.suppliers (id) deferrable initially deferred;
create unique index if not exists stock_docs_no_uq on stock.stock_docs (lower(doc_no)) where not deleted;
create index if not exists stock_docs_date_idx on stock.stock_docs (doc_date);
create index if not exists stock_docs_kind_idx on stock.stock_docs (kind, doc_date);
create index if not exists stock_docs_worker_idx on stock.stock_docs (worker_name);
create index if not exists stock_docs_ref_idx on stock.stock_docs (ref_entity, ref_id);

-- A movement of nothing is not a movement. The sign carries the direction, so
-- zero is the only forbidden value.
alter table stock.stock_movements add constraint stock_movements_qty_ck check (qty_delta <> 0);
alter table stock.stock_movements add constraint stock_movements_cost_ck
  check (unit_cost is null or unit_cost >= 0);
alter table stock.stock_movements add constraint stock_movements_doc_fk
  foreign key (doc_id) references stock.stock_docs (id) deferrable initially deferred;
alter table stock.stock_movements add constraint stock_movements_part_fk
  foreign key (part_id) references stock.parts (id) deferrable initially deferred;
alter table stock.stock_movements add constraint stock_movements_location_fk
  foreign key (location_id) references stock.locations (id) deferrable initially deferred;
create index if not exists stock_movements_doc_idx on stock.stock_movements (doc_id);
-- Every balance is a sum over this index: part and location together.
create index if not exists stock_movements_part_loc_idx on stock.stock_movements (part_id, location_id);

-- The ledger is append-only. The registry says so and `nano-core`'s Writer
-- refuses an update, but a trigger makes it true of the database itself: a
-- mistake is corrected by posting the opposite movement, never by rewriting
-- what happened. Only the sync bookkeeping columns may change.
create or replace function stock.stock_movements_are_append_only()
returns trigger language plpgsql as $$
begin
  if new.doc_id is distinct from old.doc_id
     or new.part_id is distinct from old.part_id
     or new.location_id is distinct from old.location_id
     or new.qty_delta is distinct from old.qty_delta then
    raise exception 'stock_movements is append-only: post a correcting movement instead'
      using errcode = 'check_violation';
  end if;
  return new;
end;
$$;

drop trigger if exists stock_movements_append_only on stock.stock_movements;
create trigger stock_movements_append_only
  before update on stock.stock_movements
  for each row execute function stock.stock_movements_are_append_only();

-- ----------------------------------------------------------- server state

-- Rotated when the database is restored from a backup, so every device can
-- tell that the server has forgotten changes it had already accepted.
create table if not exists stock.nano_meta (key text primary key, value text not null);
insert into stock.nano_meta (key, value)
values ('epoch', gen_random_uuid()::text)
on conflict (key) do nothing;

-- The computers allowed to synchronize. Tokens are stored only as a SHA-256
-- hash, so a leaked database does not hand over the ability to sync.
create table if not exists stock.devices (
  id uuid primary key,
  name text not null,
  code text not null unique,
  token_hash text not null,
  bootstrap boolean not null default false,
  registered_by text,
  created_at timestamptz not null default now(),
  last_seen_at timestamptz,
  revoked_at timestamptz
);

create table if not exists stock.server_events (
  id bigserial primary key,
  created_at timestamptz not null default now(),
  event text not null,
  device_id uuid,
  details jsonb
);
