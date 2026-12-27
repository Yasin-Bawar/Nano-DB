-- NANO Parts Manager — who may touch what.
--
-- The desktop application talks to Supabase with no service of its own in
-- front of it, so this migration is what stands between a client and the data.
-- The rule is simple and absolute: **no client may reach a table.** Every
-- table is revoked and has row-level security enabled with no permissive
-- policy, and the only things granted are the four sync functions, which are
-- SECURITY DEFINER and authenticate the calling device themselves.
--
-- That is stricter than the arrangement NANO Sales has, where the axum service
-- holds the only database credentials. Here the credentials are in the client,
-- so the database itself has to be the boundary.

-- pgcrypto is installed by 003_sync.sql, which is the first file to use it.
-- It was created here until it turned out that 003 had already called
-- `digest`, two migrations earlier. `gen_random_uuid` needs no extension: it
-- has been part of PostgreSQL itself since version 13.

-- --------------------------------------------------------------- lock down

do $$
declare
  t text;
begin
  for t in
    select table_name from information_schema.tables
     where table_schema = 'stock' and table_type = 'BASE TABLE'
  loop
    execute format('alter table stock.%I enable row level security', t);
    -- Belt and braces: RLS alone would still let the table owner through, and
    -- a revoked grant is what actually stops `anon` and `authenticated`.
    execute format('revoke all on stock.%I from anon, authenticated', t);
    -- No policy is created on purpose. With RLS on and no policy, every
    -- ordinary role sees nothing, which is exactly what we want: the data is
    -- reachable only through the functions below.
  end loop;
end;
$$;

revoke all on all sequences in schema stock from anon, authenticated;
-- The schema itself must be visible, or a function call cannot be resolved.
grant usage on schema stock to anon, authenticated;

-- ------------------------------------------------------------ the only door

-- PostgreSQL grants EXECUTE on a new function to PUBLIC, and every role is a
-- member of PUBLIC. Revoking from `anon` therefore removes nothing: the right
-- it is actually using is the one PUBLIC holds, so the revoke has to name
-- PUBLIC or the function stays callable by everyone. Each function below is
-- closed to PUBLIC first and then opened only to the roles that need it.
revoke all on all functions in schema stock from public, anon, authenticated;

-- `sync_health` and `sync_register` are reachable before a device has a token,
-- so they are open to `anon`; both verify what they need themselves — the
-- bootstrap token, or an administrator's password.
grant execute on function stock.sync_health() to anon, authenticated;
grant execute on function stock.sync_register(jsonb) to anon, authenticated;

-- Push and pull take the device token as their first argument and refuse
-- anything they cannot authenticate.
grant execute on function stock.sync_push(text, jsonb) to anon, authenticated;
grant execute on function stock.sync_pull(text, bigint, int) to anon, authenticated;

-- Everything else stays shut by the blanket revoke above, including the helpers
-- the functions above call internally and the restore marker, which is an
-- operator's job through a privileged connection. They are named again here so
-- that the list is explicit, and so a function added later without thought is
-- not quietly reachable.
revoke all on function stock.apply_change(text, text, bigint, jsonb) from public, anon, authenticated;
revoke all on function stock.auth_device(text) from public, anon, authenticated;
revoke all on function stock.author_can(text, text) from public, anon, authenticated;
revoke all on function stock.rows_for(jsonb) from public, anon, authenticated;
revoke all on function stock.hash_token(text) from public, anon, authenticated;
revoke all on function stock.mark_restored() from public, anon, authenticated;

-- ------------------------------------------------------- the admin's window

-- A read-only view of stock for the owner's application, later. It is a view
-- rather than table access so the shape stays a deliberate contract and the
-- password hashes in `users` are never exposed.
create or replace view stock.v_stock_on_hand
  with (security_invoker = false) as
select p.id as part_id,
       p.code,
       p.sku,
       p.name_fa,
       p.name_en,
       c.name_fa as category,
       b.name as brand,
       p.unit,
       p.min_stock,
       l.id as location_id,
       l.name as location_name,
       l.kind as location_kind,
       coalesce(sum(m.qty_delta), 0) as on_hand
  from stock.parts p
  cross join stock.locations l
  left join stock.stock_movements m
    on m.part_id = p.id and m.location_id = l.id and not m.deleted
  left join stock.categories c on c.id = p.category_id and not c.deleted
  left join stock.brands b on b.id = p.brand_id and not b.deleted
 where not p.deleted and not l.deleted
 group by p.id, c.name_fa, b.name, l.id;

comment on view stock.v_stock_on_hand is
  'Read-only stock per part per location, summed from the ledger. Intended for the owner''s reporting application; grant select to a dedicated role.';
