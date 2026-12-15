-- Money in two currencies, and the motorcycle loses its own warranty.
--
-- The shop takes part of the price in dollars and part in afghani, with the
-- day's exchange rate recorded on the invoice so the two can be reconciled
-- later. Afghani stay whole; dollars and the rate do not.
--
-- The guarantee belongs to the battery alone, so `mc_warranty_months` and
-- `mc_warranty_end` are no longer in the entity registry. They are left on the
-- table, together with `mc_model_year` and the four customer fields dropped at
-- the same time: a column missing from the registry is never pushed, pulled or
-- schema-checked again, and dropping it would destroy rows a device may still
-- be holding unsynchronized.

ALTER TABLE invoices ADD COLUMN amount_usd    double precision CHECK (amount_usd IS NULL OR amount_usd >= 0);
ALTER TABLE invoices ADD COLUMN exchange_rate double precision CHECK (exchange_rate IS NULL OR (exchange_rate >= 0 AND exchange_rate <= 100000));

-- The motorcycle warranty is gone, so nothing fills these any more. Their NOT
-- NULL-free definitions already allow that; only the cross-column check that
-- tied the old expiry to the sale date has to go.
ALTER TABLE invoices DROP CONSTRAINT IF EXISTS invoices_mc_warranty_end_check;
