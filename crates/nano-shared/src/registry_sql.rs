//! SQL describing the registry for the online (Supabase/PostgreSQL) database.
//!
//! The server functions check permissions with the same rules as the desktop.
//! Rather than writing those rules twice, this module renders them as SQL
//! (`supabase/migrations/*_nano_registry.sql`). A test fails when the file is
//! out of date; regenerate it with
//! `cargo run -p nano-shared --example registry_sql > supabase/migrations/<file>`.

use crate::entities::{ColKind, ENTITIES};
use crate::permissions::{Permission, Role};

fn q(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}

pub fn registry_sql() -> String {
    let mut out = String::new();
    out.push_str("-- GENERATED from crates/nano-shared (entities.rs, permissions.rs). Do not edit by hand.\n");
    out.push_str("-- Regenerate: cargo run -p nano-shared --example registry_sql\n\n");
    out.push_str("DELETE FROM nano.entity_permissions;\nDELETE FROM nano.role_permissions;\nDELETE FROM nano.permissions;\nDELETE FROM nano.columns;\nDELETE FROM nano.entities;\n\n");
    out.push_str("INSERT INTO nano.entities (name, ord, insert_only) VALUES\n");
    let rows: Vec<String> = ENTITIES
        .iter()
        .enumerate()
        .map(|(i, e)| format!("  ({}, {}, {})", q(e.name), i + 1, e.insert_only))
        .collect();
    out.push_str(&rows.join(",\n"));
    out.push_str(";\n\nINSERT INTO nano.columns (entity, name, kind) VALUES\n");
    let mut rows = Vec::new();
    for e in ENTITIES {
        for col in e.all_columns() {
            let kind = match col.kind {
                ColKind::Text => "text",
                ColKind::Int => "int",
                ColKind::Bool => "bool",
                ColKind::Date => "date",
                ColKind::Timestamp => "timestamp",
                ColKind::Real => "real",
            };
            rows.push(format!("  ({}, {}, {})", q(e.name), q(col.name), q(kind)));
        }
    }
    out.push_str(&rows.join(",\n"));
    out.push_str(";\n\nINSERT INTO nano.permissions (name) VALUES\n");
    let rows: Vec<String> = Permission::ALL.iter().map(|p| format!("  ({})", q(p.as_str()))).collect();
    out.push_str(&rows.join(",\n"));
    out.push_str(";\n\nINSERT INTO nano.role_permissions (role, permission) VALUES\n");
    let mut rows = Vec::new();
    for role in [Role::Admin, Role::Sales, Role::Technician] {
        for p in role.default_permissions() {
            rows.push(format!("  ({}, {})", q(role.as_str()), q(p.as_str())));
        }
    }
    out.push_str(&rows.join(",\n"));
    out.push_str(";\n\nINSERT INTO nano.entity_permissions (entity, permission) VALUES\n");
    let mut rows = Vec::new();
    for e in ENTITIES {
        for p in e.write_permissions {
            rows.push(format!("  ({}, {})", q(e.name), q(p.as_str())));
        }
    }
    out.push_str(&rows.join(",\n"));
    out.push_str(";\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The newest `*_nano_registry.sql` migration must match the registry.
    #[test]
    fn supabase_registry_migration_is_current() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../supabase/migrations");
        let mut files: Vec<_> = std::fs::read_dir(&dir)
            .expect("supabase/migrations exists")
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.to_string_lossy().ends_with("_nano_registry.sql"))
            .collect();
        files.sort();
        let latest = files.last().expect("a registry migration exists");
        let on_disk = std::fs::read_to_string(latest).unwrap().replace("\r\n", "\n");
        assert_eq!(on_disk, registry_sql(), "{} is out of date: regenerate it (see registry_sql.rs)", latest.display());
    }
}
