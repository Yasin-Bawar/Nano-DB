-- `customers` became a shared table when NANO Parts Manager gained a counter:
-- the parts shop sells to the same people the motorcycle shop does, and two
-- lists of one person would mean two debts and two phone numbers. The three
-- columns the parts side adds are therefore here too, so a customer edited on
-- either side pushes cleanly.
ALTER TABLE customers ADD COLUMN shop_name    text;
ALTER TABLE customers ADD COLUMN customer_kind text;
ALTER TABLE customers ADD COLUMN credit_limit bigint;

ALTER TABLE customers DROP CONSTRAINT IF EXISTS customers_kind_ck;
ALTER TABLE customers
  ADD CONSTRAINT customers_kind_ck
  CHECK (customer_kind IS NULL OR customer_kind IN ('retail', 'wholesale'));

ALTER TABLE customers DROP CONSTRAINT IF EXISTS customers_credit_limit_ck;
ALTER TABLE customers
  ADD CONSTRAINT customers_credit_limit_ck
  CHECK (credit_limit IS NULL OR credit_limit BETWEEN 0 AND 1000000000);

CREATE INDEX IF NOT EXISTS idx_customers_shop ON customers(shop_name);

-- The repair benches were added to the registry as `battery_tech` and
-- `motorcycle_tech` but this check was never widened, so pushing either from a
-- disconnected computer was refused by the database. The list is now the roles
-- this server's application actually offers — `warehouse` and `counter` are
-- deliberately still absent, because a warehouse account has no business on
-- the sales server.
ALTER TABLE users DROP CONSTRAINT IF EXISTS users_role_check;
ALTER TABLE users
  ADD CONSTRAINT users_role_check
  CHECK (role IN ('admin', 'sales', 'technician', 'battery_tech', 'motorcycle_tech'));
