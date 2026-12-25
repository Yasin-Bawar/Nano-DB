-- Repair jobs.
--
-- A machine left at the shop to be mended: a battery on its own, or a whole
-- motorcycle. One table for both, because a job is a job — the same list, the
-- same problem log, the same closing. `kind` says which bench it belongs to and
-- only the columns of that kind are filled in.
--
-- The customer is either one already on file or just the name given at the
-- counter, so `customer_id` is nullable and `customer_name` carries the rest.
-- The check below makes sure a job always has one or the other.

CREATE TABLE repair_jobs (
  id               uuid PRIMARY KEY,
  version          bigint NOT NULL,
  created_at       timestamptz NOT NULL,
  updated_at       timestamptz NOT NULL,
  created_by       text,
  updated_by       text,
  origin_device    text,
  deleted          boolean NOT NULL DEFAULT false,
  server_seq       bigint NOT NULL,

  job_no           text NOT NULL,
  kind             text NOT NULL CHECK (kind IN ('battery','motorcycle')),

  customer_id      uuid REFERENCES customers (id) DEFERRABLE INITIALLY DEFERRED,
  customer_name    text,
  customer_phone   text,

  -- Recorded for a battery too: it is how the shop recognises the machine the
  -- battery came off when the customer comes back for it.
  mc_chassis_no    text NOT NULL,
  mc_brand         text,
  mc_model         text,
  mc_color         text,
  mc_motor_no      text,

  bat_brand        text,
  bat_model        text,
  bat_serial       text,
  bat_chemistry    text CHECK (bat_chemistry IS NULL OR bat_chemistry IN ('lithium_ion','lifepo4','lead_acid','graphene','other')),
  bat_voltage      double precision CHECK (bat_voltage IS NULL OR bat_voltage BETWEEN 0 AND 1000),
  bat_capacity_ah  double precision CHECK (bat_capacity_ah IS NULL OR bat_capacity_ah BETWEEN 0 AND 1000),
  bat_count        int CHECK (bat_count IS NULL OR bat_count BETWEEN 1 AND 20),

  received_date    date NOT NULL,
  status           text NOT NULL CHECK (status IN ('received','in_progress','fixed','not_fixable','delivered')),
  work_done        text,
  charge           bigint CHECK (charge IS NULL OR charge >= 0),
  technician       text,
  fixed_date       date,
  delivered_date   date,
  notes            text,

  CHECK (customer_id IS NOT NULL OR nullif(btrim(coalesce(customer_name, '')), '') IS NOT NULL),
  CHECK (status NOT IN ('fixed','delivered') OR fixed_date IS NOT NULL),
  CHECK (fixed_date IS NULL OR fixed_date >= received_date),
  CHECK (delivered_date IS NULL OR delivered_date >= received_date)
);
CREATE UNIQUE INDEX repair_jobs_no_uq ON repair_jobs (job_no) WHERE NOT deleted;
CREATE INDEX repair_jobs_kind_idx ON repair_jobs (kind, status);
CREATE INDEX repair_jobs_chassis_idx ON repair_jobs (upper(mc_chassis_no));
CREATE INDEX repair_jobs_customer_idx ON repair_jobs (customer_id);
CREATE INDEX repair_jobs_date_idx ON repair_jobs (received_date);

-- What the customer says is wrong with it, one row per complaint, each ticked
-- off on its own as the bench works through the list.
CREATE TABLE repair_problems (
  id             uuid PRIMARY KEY,
  version        bigint NOT NULL,
  created_at     timestamptz NOT NULL,
  updated_at     timestamptz NOT NULL,
  created_by     text,
  updated_by     text,
  origin_device  text,
  deleted        boolean NOT NULL DEFAULT false,
  server_seq     bigint NOT NULL,

  job_id         uuid NOT NULL REFERENCES repair_jobs (id) DEFERRABLE INITIALLY DEFERRED,
  title          text NOT NULL,
  detail         text,
  is_fixed       boolean NOT NULL DEFAULT false,
  fixed_date     date,
  fixed_note     text,

  CHECK (NOT is_fixed OR fixed_date IS NOT NULL)
);
CREATE INDEX repair_problems_job_idx ON repair_problems (job_id);

-- Pull queries scan by server_seq.
CREATE INDEX repair_jobs_seq_idx ON repair_jobs (server_seq);
CREATE INDEX repair_problems_seq_idx ON repair_problems (server_seq);
