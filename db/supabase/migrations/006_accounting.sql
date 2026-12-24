-- NANO Parts Manager — customers, wholesale prices, expenses and payments.
--
-- Hand-written, like 002 and 005. `001_schema.sql` is regenerated from the
-- entity registry and creates these tables and columns on a **fresh** database;
-- the `alter table ... add column if not exists` statements here are what bring
-- a database that already has 001 up to date. Both paths end in the same place,
-- and the constraints below are stated once for both.
--
-- The lock-down at the foot repeats what `004_security.sql` does for every
-- table in the schema. It is here as well so this file is correct applied on
-- its own, against a database where 004 already ran before these tables
-- existed.

-- ------------------------------------------------------------- customers

-- `customers` became a shared table when the parts counter gained a customer
-- list: the shop sells to the same people the motorcycle business does, and two
-- lists of one person would mean two debts and two phone numbers. On a database
-- created before this, the table exists but these three columns do not.
alter table stock.customers add column if not exists shop_name text;
alter table stock.customers add column if not exists customer_kind text;
alter table stock.customers add column if not exists credit_limit bigint;

alter table stock.customers drop constraint if exists customers_kind_ck;
alter table stock.customers add constraint customers_kind_ck
  check (customer_kind is null or customer_kind in ('retail', 'wholesale'));
alter table stock.customers drop constraint if exists customers_credit_limit_ck;
alter table stock.customers add constraint customers_credit_limit_ck
  check (credit_limit is null or credit_limit >= 0);

create index if not exists customers_shop_idx on stock.customers (shop_name);
create index if not exists customers_phone_idx on stock.customers (phone);

-- ------------------------------------------------------------ two prices

-- One part, two prices: what a walk-in is asked and what a repair shop buying
-- in quantity is asked. Two catalog rows would mean two barcodes for one
-- physical part, which a scanner cannot tell apart.
alter table stock.parts add column if not exists wholesale_price bigint;
alter table stock.parts drop constraint if exists parts_wholesale_price_ck;
alter table stock.parts add constraint parts_wholesale_price_ck
  check (wholesale_price is null or wholesale_price >= 0);

-- ----------------------------------------------------------------- sales

alter table stock.sales add column if not exists customer_id uuid;
alter table stock.sales add column if not exists price_mode text;
alter table stock.sales add column if not exists paid bigint;
alter table stock.sales add column if not exists payment_method text;

alter table stock.sales drop constraint if exists sales_customer_fk;
alter table stock.sales add constraint sales_customer_fk
  foreign key (customer_id) references stock.customers (id) deferrable initially deferred;

alter table stock.sales drop constraint if exists sales_price_mode_ck;
alter table stock.sales add constraint sales_price_mode_ck
  check (price_mode is null or price_mode in ('retail', 'wholesale'));
alter table stock.sales drop constraint if exists sales_payment_method_ck;
alter table stock.sales add constraint sales_payment_method_ck
  check (payment_method is null or payment_method in ('cash', 'bank', 'hawala', 'credit'));

-- What was taken at the till can be none of the total or all of it, never more.
-- The balance owed is `total - paid` less any later payment, so an impossible
-- `paid` would make a customer's statement impossible too.
alter table stock.sales drop constraint if exists sales_paid_ck;
alter table stock.sales add constraint sales_paid_ck
  check (paid is null or (paid >= 0 and paid <= total));

-- A debt has to belong to somebody: an unpaid sale with no customer is money
-- owed by nobody, which cannot be collected and cannot be written off.
alter table stock.sales drop constraint if exists sales_credit_needs_customer_ck;
alter table stock.sales add constraint sales_credit_needs_customer_ck
  check (paid is null or paid >= total or customer_id is not null);

create index if not exists sales_customer_idx on stock.sales (customer_id);

-- -------------------------------------------------------------- expenses

alter table stock.expenses drop constraint if exists expenses_category_ck;
alter table stock.expenses add constraint expenses_category_ck
  check (category in ('rent', 'power', 'wages', 'transport', 'repairs', 'tools', 'tax', 'marketing', 'other'));
alter table stock.expenses drop constraint if exists expenses_method_ck;
alter table stock.expenses add constraint expenses_method_ck
  check (method is null or method in ('cash', 'bank', 'hawala', 'credit'));
-- An expense of nothing is a mistake, not a record.
alter table stock.expenses drop constraint if exists expenses_amount_ck;
alter table stock.expenses add constraint expenses_amount_ck
  check (amount > 0);

create unique index if not exists expenses_no_uq on stock.expenses (lower(doc_no)) where not deleted;
create index if not exists expenses_date_idx on stock.expenses (expense_date);
create index if not exists expenses_category_idx on stock.expenses (category, expense_date);

-- -------------------------------------------------------------- payments

alter table stock.payments drop constraint if exists payments_direction_ck;
alter table stock.payments add constraint payments_direction_ck
  check (direction in ('in', 'out'));
alter table stock.payments drop constraint if exists payments_party_kind_ck;
alter table stock.payments add constraint payments_party_kind_ck
  check (party_kind in ('customer', 'supplier'));
alter table stock.payments drop constraint if exists payments_method_ck;
alter table stock.payments add constraint payments_method_ck
  check (method is null or method in ('cash', 'bank', 'hawala'));
-- The direction carries the sign, so the amount is always positive. A payment
-- of zero settles nothing.
alter table stock.payments drop constraint if exists payments_amount_ck;
alter table stock.payments add constraint payments_amount_ck
  check (amount > 0);
alter table stock.payments drop constraint if exists payments_ref_entity_ck;
alter table stock.payments add constraint payments_ref_entity_ck
  check (ref_entity is null or ref_entity in ('sales', 'purchases', 'payments'));

create unique index if not exists payments_no_uq on stock.payments (lower(doc_no)) where not deleted;
create index if not exists payments_date_idx on stock.payments (payment_date);
-- Every account balance is a sum over this index.
create index if not exists payments_party_idx on stock.payments (party_kind, party_id);
create index if not exists payments_ref_idx on stock.payments (ref_entity, ref_id);

-- `payments` is append-only in the registry, which the generated schema already
-- enforces with the shared trigger. A payment entered by mistake is undone by
-- its opposite (`payments.reverse`), so both rows stay in the record and a
-- receipt already in a customer's hand still matches something here.

-- ------------------------------------------------------- role permissions

-- Mirrors `nano_shared::permissions::Role::default_permissions`. Two things
-- stay deliberately out of the warehouse role: `stock.approve`, because the
-- person sending the goods must not be the person who agreed to it, and
-- `accounting.view`, because what the shop earns on a part is the owner's
-- business. An administrator can still grant either to an individual account,
-- which is what the `custom` branch above reads.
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
  if u.role = 'warehouse' then
    return needed in ('parts.view', 'parts.edit', 'stock.view', 'stock.move', 'stock.count',
                      'production.record', 'parts_sales.view', 'parts_sales.create',
                      'purchasing.view', 'purchasing.edit', 'suppliers.edit', 'stock_reports.view',
                      'expenses.view', 'expenses.edit', 'payments.view', 'payments.edit',
                      'customers.view', 'customers.edit');
  end if;
  -- The counter clerk: sells, takes money, keeps the customer list. No
  -- purchasing, no stock movements, no margins.
  if u.role = 'counter' then
    return needed in ('parts.view', 'stock.view', 'parts_sales.view', 'parts_sales.create',
                      'customers.view', 'customers.edit', 'payments.view', 'payments.edit');
  end if;
  return false;
end;
$fn$;

-- PUBLIC as well: it is the grant PostgreSQL gives a new function, and
-- `create or replace` above keeps whatever privileges the function already
-- had, so naming PUBLIC here costs nothing and is correct if it is ever
-- created fresh.
revoke all on function stock.author_can(text, text) from public, anon, authenticated;

-- `counter` joins the roles this application accepts. `sales`, `technician`
-- and the repair benches stay out: they belong to NANO Sales and have no
-- screen here.
alter table stock.users drop constraint if exists users_role_ck;
alter table stock.users add constraint users_role_ck
  check (role in ('admin', 'warehouse', 'counter'));

-- ----------------------------------------------------------- lock-down

-- The same lock-down as every other table: reachable only through the sync
-- functions. Named explicitly as well as being caught by 004's loop, so this
-- migration is correct even if applied on its own.
do $lock$
declare
  t text;
begin
  for t in select unnest(array['expenses', 'payments', 'customers'])
  loop
    execute format('alter table stock.%I enable row level security', t);
    execute format('revoke all on stock.%I from anon, authenticated', t);
  end loop;
end;
$lock$;
