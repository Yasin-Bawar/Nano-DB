-- Identifies the current "life" of the database. `nano-server mark-restored`
-- replaces it after a restore from backup, so every computer notices that the
-- server forgot changes it had already accepted.
CREATE TABLE IF NOT EXISTS nano_meta (
    key   text PRIMARY KEY,
    value text NOT NULL
);
INSERT INTO nano_meta(key, value) VALUES ('epoch', gen_random_uuid()::text) ON CONFLICT (key) DO NOTHING;
