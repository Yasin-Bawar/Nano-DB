-- The invoice model.
--
-- NANO became a single-purpose invoice application for an electric-motorcycle
-- shop. One `invoices` row is one complete sale: the buyer, the motorcycle, the
-- battery that went with it, the money taken, and the warranty and free tune-up
-- (آچارکشی) windows. The goods are typed onto the invoice, so the former
-- inventory, payment, warranty and service tables are no longer part of the
-- entity registry.
--
-- Those tables are deliberately left in place. Dropping them would destroy
-- rows that devices may still hold unsynchronized, and a table missing from the
-- registry is simply never pushed, pulled or schema-checked again.

-- Customers gained the fields an Afghan shop actually writes on a factor.
ALTER TABLE customers ADD COLUMN grandfather_name text;
ALTER TABLE customers ADD COLUMN province         text;
ALTER TABLE customers ADD COLUMN district         text;
ALTER TABLE customers ADD COLUMN job              text;
ALTER TABLE customers ADD COLUMN guarantor_name   text;
ALTER TABLE customers ADD COLUMN guarantor_phone  text;

CREATE TABLE invoices (
  id                   uuid PRIMARY KEY,
  version              bigint NOT NULL,
  created_at           timestamptz NOT NULL,
  updated_at           timestamptz NOT NULL,
  created_by           text,
  updated_by           text,
  origin_device        text,
  deleted              boolean NOT NULL DEFAULT false,
  server_seq           bigint NOT NULL,

  invoice_no           text NOT NULL,
  -- The original buyer; never changes, so the invoice stays a true record.
  customer_id          uuid NOT NULL REFERENCES customers (id) DEFERRABLE INITIALLY DEFERRED,
  -- Who owns the motorcycle now; moves with every ownership transfer.
  current_owner_id     uuid NOT NULL REFERENCES customers (id) DEFERRABLE INITIALLY DEFERRED,
  sale_date            date NOT NULL,
  amount               bigint NOT NULL DEFAULT 0 CHECK (amount >= 0),
  status               text NOT NULL CHECK (status IN ('completed','voided')),
  void_reason          text,
  seller_id            uuid REFERENCES users (id) DEFERRABLE INITIALLY DEFERRED,
  notes                text,

  mc_brand             text NOT NULL,
  mc_model             text NOT NULL,
  mc_color             text,
  mc_model_year        int CHECK (mc_model_year IS NULL OR mc_model_year BETWEEN 1990 AND 2100),
  mc_chassis_no        text NOT NULL,
  mc_motor_no          text,
  mc_plate_no          text,
  mc_motor_power_w     int CHECK (mc_motor_power_w IS NULL OR mc_motor_power_w BETWEEN 0 AND 100000),
  mc_warranty_months   int CHECK (mc_warranty_months IS NULL OR mc_warranty_months BETWEEN 0 AND 120),
  mc_warranty_end      date,
  mc_notes             text,

  bat_brand            text,
  bat_model            text,
  bat_serial           text,
  bat_chemistry        text CHECK (bat_chemistry IS NULL OR bat_chemistry IN ('lithium_ion','lifepo4','lead_acid','graphene','other')),
  bat_voltage          double precision CHECK (bat_voltage IS NULL OR bat_voltage BETWEEN 0 AND 1000),
  bat_capacity_ah      double precision CHECK (bat_capacity_ah IS NULL OR bat_capacity_ah BETWEEN 0 AND 1000),
  bat_count            int CHECK (bat_count IS NULL OR bat_count BETWEEN 1 AND 20),
  bat_warranty_months  int CHECK (bat_warranty_months IS NULL OR bat_warranty_months BETWEEN 0 AND 120),
  bat_warranty_end     date,
  bat_notes            text,

  free_service_months  int CHECK (free_service_months IS NULL OR free_service_months BETWEEN 0 AND 120),
  free_service_visits  int CHECK (free_service_visits IS NULL OR free_service_visits BETWEEN 0 AND 50),
  free_service_end     date,

  -- No window may close before the sale that opened it.
  CHECK (mc_warranty_end IS NULL OR mc_warranty_end >= sale_date),
  CHECK (bat_warranty_end IS NULL OR bat_warranty_end >= sale_date),
  CHECK (free_service_end IS NULL OR free_service_end >= sale_date),
  CHECK (status <> 'voided' OR void_reason IS NOT NULL)
);
CREATE UNIQUE INDEX invoices_invoice_no_uq ON invoices (invoice_no) WHERE NOT deleted;
-- One live invoice per machine. A voided invoice releases its chassis number so
-- a sale entered by mistake can be written again.
CREATE UNIQUE INDEX invoices_chassis_uq ON invoices (upper(mc_chassis_no)) WHERE NOT deleted AND status = 'completed';
CREATE INDEX invoices_customer_idx ON invoices (customer_id);
CREATE INDEX invoices_owner_idx ON invoices (current_owner_id);
CREATE INDEX invoices_date_idx ON invoices (sale_date);
CREATE INDEX invoices_plate_idx ON invoices (upper(mc_plate_no));
CREATE INDEX invoices_bat_serial_idx ON invoices (upper(bat_serial));

-- The owner chain of a motorcycle, oldest first. Append-only.
CREATE TABLE ownership_transfers (
  id                uuid PRIMARY KEY,
  version           bigint NOT NULL,
  created_at        timestamptz NOT NULL,
  updated_at        timestamptz NOT NULL,
  created_by        text,
  updated_by        text,
  origin_device     text,
  deleted           boolean NOT NULL DEFAULT false,
  server_seq        bigint NOT NULL,

  invoice_id        uuid NOT NULL REFERENCES invoices (id) DEFERRABLE INITIALLY DEFERRED,
  from_customer_id  uuid NOT NULL REFERENCES customers (id) DEFERRABLE INITIALLY DEFERRED,
  to_customer_id    uuid NOT NULL REFERENCES customers (id) DEFERRABLE INITIALLY DEFERRED,
  transfer_date     date NOT NULL,
  note              text,

  CHECK (from_customer_id <> to_customer_id)
);
CREATE INDEX ownership_transfers_invoice_idx ON ownership_transfers (invoice_id);
CREATE INDEX ownership_transfers_to_idx ON ownership_transfers (to_customer_id);

-- Every آچارکشی visit against an invoice, free or paid.
CREATE TABLE free_service_visits (
  id             uuid PRIMARY KEY,
  version        bigint NOT NULL,
  created_at     timestamptz NOT NULL,
  updated_at     timestamptz NOT NULL,
  created_by     text,
  updated_by     text,
  origin_device  text,
  deleted        boolean NOT NULL DEFAULT false,
  server_seq     bigint NOT NULL,

  invoice_id     uuid NOT NULL REFERENCES invoices (id) DEFERRABLE INITIALLY DEFERRED,
  customer_id    uuid NOT NULL REFERENCES customers (id) DEFERRABLE INITIALLY DEFERRED,
  visit_date     date NOT NULL,
  work_done      text,
  is_free        boolean NOT NULL DEFAULT true,
  charge         bigint NOT NULL DEFAULT 0 CHECK (charge >= 0),
  technician     text,
  notes          text,

  CHECK (NOT is_free OR charge = 0)
);
CREATE INDEX free_service_visits_invoice_idx ON free_service_visits (invoice_id);
CREATE INDEX free_service_visits_customer_idx ON free_service_visits (customer_id);

-- Images: the customer photo taken at the counter, his tazkira, the scan of the
-- signed paper invoice, and later his fingerprint. The bytes are base64 in the
-- row, because a desktop backup is a SQLCipher export of the database alone and
-- the sync protocol carries rows as JSON with no channel for binary. The size
-- limit is enforced by the shared validation on both sides.
CREATE TABLE attachments (
  id             uuid PRIMARY KEY,
  version        bigint NOT NULL,
  created_at     timestamptz NOT NULL,
  updated_at     timestamptz NOT NULL,
  created_by     text,
  updated_by     text,
  origin_device  text,
  deleted        boolean NOT NULL DEFAULT false,
  server_seq     bigint NOT NULL,

  owner_entity   text NOT NULL CHECK (owner_entity IN ('customers','invoices')),
  owner_id       uuid NOT NULL,
  kind           text NOT NULL CHECK (kind IN ('customer_photo','customer_id_card','invoice_paper','customer_fingerprint')),
  mime           text NOT NULL CHECK (mime IN ('image/jpeg','image/png')),
  data           text NOT NULL,
  bytes          bigint,
  width          int,
  height         int,
  note           text,

  CHECK (length(data) BETWEEN 1 AND 700000)
);
CREATE INDEX attachments_owner_idx ON attachments (owner_entity, owner_id);

-- Pull queries scan by server_seq.
CREATE INDEX invoices_seq_idx ON invoices (server_seq);
CREATE INDEX ownership_transfers_seq_idx ON ownership_transfers (server_seq);
CREATE INDEX free_service_visits_seq_idx ON free_service_visits (server_seq);
CREATE INDEX attachments_seq_idx ON attachments (server_seq);
