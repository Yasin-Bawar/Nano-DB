//! Print the PostgreSQL schema for NANO Parts Manager from the entity
//! registry.
//!
//!     cargo run -p nano-core --example gen_stock_schema > db/supabase/migrations/001_schema.sql
//!
//! The output is committed, not generated at build time, so the file in the
//! repository is the one that runs and can be read and reviewed. Re-run this
//! after adding an entity or a column; the guard test
//! `nano-core/tests/supabase_schema.rs` fails if the committed file and the
//! registry disagree.

use nano_shared::{entities_for, ColKind, Domain, EntityDef};

fn pg_type(kind: ColKind) -> &'static str {
    match kind {
        ColKind::Text => "text",
        ColKind::Int | ColKind::Bool => unreachable!("handled below"),
        ColKind::Date => "date",
        ColKind::Timestamp => "timestamptz",
        ColKind::Real => "double precision",
    }
}

fn column_sql(def: &EntityDef, name: &str, kind: ColKind) -> String {
    let ty = match kind {
        ColKind::Int => "bigint",
        ColKind::Bool => "boolean",
        other => pg_type(other),
    };
    // The metadata columns carry the same constraints in both databases.
    let extra = match name {
        // `settings` is keyed by a setting name, not a UUID.
        "id" if def.name == "settings" => " primary key",
        "id" => " primary key",
        "version" => " not null default 0",
        "deleted" => " not null default false",
        "created_at" | "updated_at" => " not null",
        _ => "",
    };
    // A column that points at another row holds a UUID, exactly like the `id`
    // it refers to. Without this every foreign key in 002_constraints.sql is
    // refused, because PostgreSQL will not match `text` against `uuid`
    // (SQLSTATE 42804, "constraint cannot be implemented").
    //
    // Three names end in `_id` without naming a row: the audit log records who
    // acted and on what as free text, so that a deleted user still reads
    // sensibly, and a national identity number is a number printed on a card,
    // not a key into anything. The hand-written sales schema draws the line in
    // the same place.
    const NOT_A_REFERENCE: [&str; 3] = ["user_id", "entity_id", "national_id"];
    let points_at_a_row = name.ends_with("_id") && !NOT_A_REFERENCE.contains(&name);
    let ty = if (name == "id" && def.name != "settings") || points_at_a_row { "uuid" } else { ty };
    format!("  {name} {ty}{extra}")
}

fn main() {
    println!("-- NANO Parts Manager — PostgreSQL schema (Supabase).");
    println!("--");
    println!("-- GENERATED from crates/nano-shared/src/entities.rs by");
    println!("--   cargo run -p nano-core --example gen_stock_schema");
    println!("-- Do not hand-edit the table definitions; add the column to the");
    println!("-- registry and regenerate. Everything that is not a table — the");
    println!("-- sync functions, row-level security, grants — lives in the later");
    println!("-- migrations and is written by hand.");
    println!();
    println!("create schema if not exists stock;");
    println!();
    println!("-- One global order for every change, so a device can ask for");
    println!("-- \"everything after N\" and get it in the order it was applied.");
    println!("create sequence if not exists stock.nano_change_seq;");
    println!();

    for def in entities_for(Domain::Stock) {
        println!("create table if not exists stock.{} (", def.table());
        let mut lines: Vec<String> = def.all_columns().map(|c| column_sql(def, c.name, c.kind)).collect();
        lines.push("  server_seq bigint not null".to_string());
        println!("{}", lines.join(",\n"));
        println!(");");
        println!(
            "create index if not exists {}_seq_idx on stock.{} (server_seq);",
            def.table(),
            def.table()
        );
        println!();
    }

    // The registry, in a form the plpgsql sync functions can read. Keeping it
    // in a table rather than hard-coding it in the functions is what lets the
    // guard test prove the two sides agree.
    println!("-- The entity registry, for the sync functions. Mirrors");
    println!("-- `nano_shared::ENTITIES` (stock + shared).");
    println!("create table if not exists stock.entity_defs (");
    println!("  name text primary key,");
    println!("  insert_only boolean not null,");
    println!("  write_permission text not null,");
    println!("  ordinal int not null");
    println!(");");
    print!("insert into stock.entity_defs (name, insert_only, write_permission, ordinal) values");
    let rows: Vec<String> = entities_for(Domain::Stock)
        .enumerate()
        .map(|(i, def)| {
            format!(
                "\n  ('{}', {}, '{}', {})",
                def.name,
                def.insert_only,
                def.write_permission.as_str(),
                i
            )
        })
        .collect();
    println!("{}", rows.join(","));
    println!("on conflict (name) do update set");
    println!("  insert_only = excluded.insert_only,");
    println!("  write_permission = excluded.write_permission,");
    println!("  ordinal = excluded.ordinal;");
}
