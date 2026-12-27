-- NANO Parts Manager — assembly, counter sales and the owner's approval.
--
-- Hand-written, like 002. These are the rules that must hold even when a
-- client is old or tampered with.

-- -------------------------------------------------------------- the catalog

-- The motorcycles arrive from China in pieces, so the catalog holds both the
-- components and the finished machines. One catalog, so dispatching, counting
-- and valuation work for both without a second ledger.
alter table stock.parts add constraint parts_item_kind_ck
  check (item_kind in ('part', 'motorcycle'));
-- What a part is for. `both` belongs to either screen; it is one part serving
-- two purposes, not two rows.
alter table stock.parts add constraint parts_purpose_ck
  check (purpose in ('assembly', 'shop', 'both'));
alter table stock.parts add constraint parts_sale_price_ck
  check (sale_price is null or sale_price >= 0);
create index if not exists parts_purpose_idx on stock.parts (purpose, item_kind);

-- The assembly store joins the warehouse and the shop.
alter table stock.locations drop constraint if exists locations_kind_ck;
alter table stock.locations add constraint locations_kind_ck
  check (kind in ('warehouse', 'assembly', 'shop'));

-- --------------------------------------------------------------- the ledger

-- `production` (a day's assembly) and `sale` (a part sold over the counter)
-- join the reasons stock moves.
alter table stock.stock_docs drop constraint if exists stock_docs_kind_ck;
alter table stock.stock_docs add constraint stock_docs_kind_ck
  check (kind in ('receipt', 'dispatch', 'return_to_warehouse', 'purchase_return',
                  'adjustment', 'damage', 'loss', 'count', 'transfer', 'opening',
                  'production', 'sale'));

alter table stock.stock_docs add constraint stock_docs_built_ck
  check (motorcycles_built is null or motorcycles_built >= 0);
-- The end-of-day report exists to answer "how many machines did these parts
-- become", so the count is part of being one.
alter table stock.stock_docs add constraint stock_docs_production_built_ck
  check (kind <> 'production' or motorcycles_built is not null);
alter table stock.stock_docs add constraint stock_docs_motorcycle_fk
  foreign key (motorcycle_part_id) references stock.parts (id) deferrable initially deferred;

-- One production report per day. Filing twice would double-count the parts,
-- and a day's figures are a day's figures.
create unique index if not exists stock_docs_production_day_uq
  on stock.stock_docs (doc_date) where not deleted and kind = 'production';

-- -------------------------------------------------------------- the approval

alter table stock.transfer_requests add constraint transfer_requests_status_ck
  check (status in ('pending', 'approved', 'rejected', 'posted'));
alter table stock.transfer_requests add constraint transfer_requests_route_ck
  check (from_location_id <> to_location_id);
-- A refusal the manager cannot read is a request that silently never moves.
alter table stock.transfer_requests add constraint transfer_requests_reason_ck
  check (status <> 'rejected' or (decision_note is not null and btrim(decision_note) <> ''));
-- Goods must not be recorded as moved without the document that moved them.
alter table stock.transfer_requests add constraint transfer_requests_posted_ck
  check (status <> 'posted' or posted_doc_id is not null);
alter table stock.transfer_requests add constraint transfer_requests_from_fk
  foreign key (from_location_id) references stock.locations (id) deferrable initially deferred;
alter table stock.transfer_requests add constraint transfer_requests_to_fk
  foreign key (to_location_id) references stock.locations (id) deferrable initially deferred;
alter table stock.transfer_requests add constraint transfer_requests_doc_fk
  foreign key (posted_doc_id) references stock.stock_docs (id) deferrable initially deferred;
create unique index if not exists transfer_requests_no_uq
  on stock.transfer_requests (lower(doc_no)) where not deleted;
create index if not exists transfer_requests_status_idx
  on stock.transfer_requests (status, request_date);

alter table stock.transfer_request_items add constraint transfer_items_qty_ck check (qty >= 1);
alter table stock.transfer_request_items add constraint transfer_items_request_fk
  foreign key (request_id) references stock.transfer_requests (id) deferrable initially deferred;
alter table stock.transfer_request_items add constraint transfer_items_part_fk
  foreign key (part_id) references stock.parts (id) deferrable initially deferred;
create index if not exists transfer_items_request_idx on stock.transfer_request_items (request_id);

-- --------------------------------------------------------- counter sales

alter table stock.sales add constraint sales_total_ck check (total >= 0);
alter table stock.sales add constraint sales_discount_ck
  check (discount is null or discount >= 0);
alter table stock.sales add constraint sales_location_fk
  foreign key (location_id) references stock.locations (id) deferrable initially deferred;
create unique index if not exists sales_no_uq on stock.sales (lower(doc_no)) where not deleted;
create index if not exists sales_date_idx on stock.sales (sale_date);

alter table stock.sale_items add constraint sale_items_qty_ck check (qty >= 1);
alter table stock.sale_items add constraint sale_items_price_ck check (unit_price >= 0);
alter table stock.sale_items add constraint sale_items_sale_fk
  foreign key (sale_id) references stock.sales (id) deferrable initially deferred;
alter table stock.sale_items add constraint sale_items_part_fk
  foreign key (part_id) references stock.parts (id) deferrable initially deferred;
create index if not exists sale_items_sale_idx on stock.sale_items (sale_id);
create index if not exists sale_items_part_idx on stock.sale_items (part_id);

-- ---------------------------------------------------------------- the owner

-- `stock.approve` is not one of the warehouse role's defaults: the whole point
-- of the approval is that the person sending the goods is not the person who
-- agreed to it. `stock.author_can` reads the list below, so it has to grow
-- with the role — but deliberately without `stock.approve`.
create or replace function stock.author_can(author text, needed text)
returns boolean language plpgsql security definer set search_path = stock, public as $fn$
declare
  u stock.users;
  custom jsonb;
begin
  if needed = 'none' then
    return true;
  end if;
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
  -- Mirrors `nano_shared::permissions::Role::default_permissions` for
  -- `warehouse`. Note the absence of `stock.approve`.
  if u.role = 'warehouse' then
    return needed in ('parts.view', 'parts.edit', 'stock.view', 'stock.move', 'stock.count',
                      'production.record', 'parts_sales.view', 'parts_sales.create',
                      'purchasing.view', 'purchasing.edit', 'suppliers.edit', 'stock_reports.view');
  end if;
  return false;
end;
$fn$;

-- PUBLIC as well: it is the grant PostgreSQL gives a new function, and
-- `create or replace` above keeps whatever privileges the function already
-- had, so naming PUBLIC here costs nothing and is correct if it is ever
-- created fresh.
revoke all on function stock.author_can(text, text) from public, anon, authenticated;

-- The new tables need the same lock-down as the rest: reachable only through
-- the sync functions.
do $lock$
declare
  t text;
begin
  for t in select unnest(array['transfer_requests', 'transfer_request_items', 'sales', 'sale_items'])
  loop
    execute format('alter table stock.%I enable row level security', t);
    execute format('revoke all on stock.%I from anon, authenticated', t);
  end loop;
end;
$lock$;
