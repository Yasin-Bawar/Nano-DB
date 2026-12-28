-- Keep the sales tables unreachable from anything but this service.
--
-- On a private PostgreSQL this changes nothing worth noticing: the service
-- holds the only credentials. On Supabase it is essential. Supabase publishes
-- every table in `public` through PostgREST, and the key that reaches it — the
-- anon/publishable key — is meant to be shipped inside clients. Without the
-- revokes below, anyone holding that key could read every customer, invoice,
-- repair job and identity photograph in the shop, and write to them.
--
-- NANO Sales does not use PostgREST at all. The desktop computers talk to the
-- axum service, which authenticates each device itself and holds the only
-- database password. So the correct setting for every one of these tables is:
-- no client role may touch it.
--
-- `nano-server` connects as the role that owns these tables, and a table owner
-- is not subject to row-level security, so the service keeps working.

do $$
declare
  t text;
  r text;
begin
  -- Only the roles that actually exist: a self-hosted PostgreSQL has no
  -- `anon` or `authenticated`, and revoking from a missing role is an error.
  for r in
    select rolname from pg_roles
     where rolname in ('anon', 'authenticated', 'service_role')
  loop
    execute format('revoke all on all tables in schema public from %I', r);
    execute format('revoke all on all sequences in schema public from %I', r);
    execute format('revoke all on all functions in schema public from %I', r);
    execute format('revoke all on schema public from %I', r);
    -- Tables added by a later migration must not quietly become readable.
    execute format('alter default privileges in schema public revoke all on tables from %I', r);
    execute format('alter default privileges in schema public revoke all on sequences from %I', r);
  end loop;

  -- Row-level security with no policy denies everyone except the owner, so it
  -- holds even if a grant is restored by accident later.
  for t in
    select tablename from pg_tables where schemaname = 'public'
  loop
    execute format('alter table public.%I enable row level security', t);
  end loop;
end
$$;
