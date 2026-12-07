//! Print the registry SQL for the online database migration.
fn main() {
    print!("{}", nano_shared::registry_sql::registry_sql());
}
