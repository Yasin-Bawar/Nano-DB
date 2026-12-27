//! Print the PostgreSQL schema for a NANO build serving the whole business.
//!
//!     cargo run -p nano-core --example gen_public_schema > db/supabase/public/001_merged_schema.sql
//!
//! One application carries the shop and the warehouse together, so one schema
//! holds every entity in the registry rather than `public` for the invoices and
//! `stock` for the parts. The output is committed, not generated at build time,
//! so the file in the repository is the one that runs and can be read.
//!
//! This emits tables only. The direct-PostgreSQL transport in `nano-core::pg`
//! does the work the `stock` schema's plpgsql functions do, in Rust, so there
//! is nothing here to mirror them.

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
    let extra = match name {
        "id" => " primary key",
        "version" => " not null default 0",
        "deleted" => " not null default false",
        "created_at" | "updated_at" => " not null",
        _ => "",
    };
    // Same rule as the warehouse schema: a column naming another row holds a
    // UUID. Three names end in `_id` without pointing at one -- the audit log
    // records who acted and on what as free text so a deleted user still reads
    // sensibly, and a national identity number is printed on a card.
    const NOT_A_REFERENCE: [&str; 3] = ["user_id", "entity_id", "national_id"];
    let points_at_a_row = name.ends_with("_id") && !NOT_A_REFERENCE.contains(&name);
    let ty = if (name == "id" && def.name != "settings") || points_at_a_row { "uuid" } else { ty };
    format!("  {name} {ty}{extra}")
}

/// Tables the pre-rework sales application left in `public` that carry the name
/// of a warehouse entity but a different shape. They are empty -- the old app
/// never ran against this database -- so they are moved aside rather than
/// dropped: nothing is lost, and the rename can be undone by hand.
///
/// Each is recognized by a column only the old shape has, so this runs once and
/// does nothing on a database that has already been migrated, or a fresh one.
const DISPLACED: [(&str, &str); 4] = [
    ("sales", "invoice_no"),
    ("sale_items", "item_type"),
    ("payments", "receipt_no"),
    ("stock_movements", "product_id"),
];

fn main() {
    println!("-- NANO — PostgreSQL schema for a build serving the whole business.");
    println!("--");
    println!("-- GENERATED from crates/nano-shared/src/entities.rs by");
    println!("--   cargo run -p nano-core --example gen_public_schema");
    println!("-- Do not hand-edit the table definitions; add the column to the");
    println!("-- registry and regenerate.");
    println!();
    println!("create sequence if not exists public.nano_change_seq;");
    println!();

    println!("-- Move aside the empty tables the old sales application left behind,");
    println!("-- whose names the warehouse entities need. Keyed on a column only the");
    println!("-- old shape has, so running this twice changes nothing.");
    for (table, marker) in DISPLACED {
        println!("do $$ begin");
        println!("  if exists (select 1 from information_schema.columns");
        println!("             where table_schema = 'public' and table_name = '{table}'");
        println!("               and column_name = '{marker}') then");
        println!("    alter table public.{table} rename to {table}_legacy_v1;");
        println!("  end if;");
        println!("end $$;");
    }
    println!();

    for def in entities_for(Domain::All) {
        println!("create table if not exists public.{} (", def.table());
        let mut lines: Vec<String> = def.all_columns().map(|c| column_sql(def, c.name, c.kind)).collect();
        lines.push("  server_seq bigint not null".to_string());
        println!("{}", lines.join(",\n"));
        println!(");");
        println!(
            "create index if not exists {}_seq_idx on public.{} (server_seq);",
            def.table(),
            def.table()
        );
        println!();
    }
}
