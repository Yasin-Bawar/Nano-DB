-- The NFC card tied to a motorcycle's handlebars.
--
-- The counter scans the card instead of reading a chassis number off a bike
-- parked outside. What is stored is the card's own uid -- nothing is written
-- to the card -- so a shop can use any blank card it already has.
--
-- Nullable, and no unique index: a shop that has no cards yet keeps writing
-- invoices, and the "one card, one motorcycle" rule is enforced where the
-- shop can be told which invoice already holds the card, while the card is
-- still in their hand. A constraint here would surface the same thing as a
-- sync rejection hours later, in a message nobody at a counter can act on --
-- the same reason the chassis number has no unique index either.
--
-- Separators and case are settled before the value is ever stored
-- (`normalize_card_uid`), so comparisons are plain equality.

-- Two of them: a motorcycle is sold with one card that stays on the machine
-- and one that goes in the owner's pocket. Different cards, different
-- numbers, and either must find this same invoice.
ALTER TABLE invoices ADD COLUMN nfc_uid  text CHECK (nfc_uid  IS NULL OR nfc_uid  <> '');
ALTER TABLE invoices ADD COLUMN nfc_uid2 text CHECK (nfc_uid2 IS NULL OR nfc_uid2 <> '');

CREATE INDEX IF NOT EXISTS invoices_nfc_idx  ON invoices (nfc_uid);
CREATE INDEX IF NOT EXISTS invoices_nfc2_idx ON invoices (nfc_uid2);

-- Every role the program offers.
--
-- The check was written when there were five. `warehouse` and `counter` came
-- with the warehouse, `owner` with the shop's own account, and a user holding
-- one of them could be created in the program and then refused on the way up:
-- the push failed, and nothing on screen said why. `models::roles()` is now
-- built from the enum, so the two lists cannot drift again -- this one still
-- has to be kept level with it by hand.
ALTER TABLE users DROP CONSTRAINT IF EXISTS users_role_check;
ALTER TABLE users
  ADD CONSTRAINT users_role_check
  CHECK (role IN ('admin', 'owner', 'sales', 'technician', 'warehouse', 'battery_tech', 'motorcycle_tech', 'counter'));
