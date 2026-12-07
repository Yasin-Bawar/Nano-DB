//! Registry of every synchronizable entity and its columns.
//!
//! The registry drives generic SQL generation on the desktop (SQLite) and on
//! the server (PostgreSQL), and the conversion between database rows and the
//! JSON documents exchanged by the sync protocol.

/// Logical column type. Maps to SQLite and PostgreSQL storage types.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColKind {
    /// UTF-8 text.
    Text,
    /// 64-bit integer (money is stored as whole Afghani).
    Int,
    /// Boolean (SQLite: INTEGER 0/1, PostgreSQL: boolean).
    Bool,
    /// Calendar date `YYYY-MM-DD` (Gregorian, displayed as Solar Hijri).
    Date,
    /// RFC 3339 UTC timestamp.
    Timestamp,
    /// Floating point (battery voltage/capacity).
    Real,
}

#[derive(Debug, Clone, Copy)]
pub struct Col {
    pub name: &'static str,
    pub kind: ColKind,
}

const fn c(name: &'static str, kind: ColKind) -> Col {
    Col { name, kind }
}

use ColKind::*;

/// Columns present on every synchronized table.
pub const META_COLUMNS: &[Col] = &[
    c("id", Text),
    c("version", Int),
    c("created_at", Timestamp),
    c("updated_at", Timestamp),
    c("created_by", Text),
    c("updated_by", Text),
    c("origin_device", Text),
    c("deleted", Bool),
];

#[derive(Debug)]
pub struct EntityDef {
    /// Wire name of the entity (also the table name).
    pub name: &'static str,
    /// Business columns (metadata columns are added automatically).
    pub columns: &'static [Col],
    /// Append-only entities can never be updated after creation.
    pub insert_only: bool,
    /// Permissions that allow creating/updating rows of this entity (any one
    /// is enough). A sale, for example, also marks the bicycle as sold and
    /// creates warranties, so a salesperson may write those rows as part of it.
    pub write_permissions: &'static [crate::Permission],
}

impl EntityDef {
    pub fn table(&self) -> &'static str {
        self.name
    }

    /// All columns: metadata first, then business columns.
    pub fn all_columns(&self) -> impl Iterator<Item = &'static Col> + '_ {
        META_COLUMNS.iter().chain(self.columns.iter())
    }

    pub fn column(&self, name: &str) -> Option<&'static Col> {
        self.all_columns().find(|c| c.name == name)
    }
}

use crate::Permission as P;

pub const ENTITIES: &[EntityDef] = &[
    EntityDef {
        name: "users",
        columns: &[
            c("username", Text),
            c("full_name", Text),
            c("phone", Text),
            c("role", Text),
            c("permissions", Text),
            c("password_hash", Text),
            // bcrypt copy of the password, checked by the online server when
            // an administrator connects a new computer ("join existing shop").
            c("password_bcrypt", Text),
            c("active", Bool),
            c("must_change_password", Bool),
        ],
        insert_only: false,
        write_permissions: &[P::UsersManage],
    },
    EntityDef {
        name: "settings",
        columns: &[c("value", Text)],
        insert_only: false,
        write_permissions: &[P::SettingsManage],
    },
    EntityDef {
        name: "customers",
        columns: &[
            c("code", Text),
            c("full_name", Text),
            c("father_name", Text),
            c("phone", Text),
            c("phone2", Text),
            c("national_id", Text),
            c("address", Text),
            c("notes", Text),
        ],
        insert_only: false,
        write_permissions: &[P::CustomersEdit, P::SalesCreate, P::ServiceEdit],
    },
    EntityDef {
        name: "bicycles",
        columns: &[
            c("brand", Text),
            c("model", Text),
            c("color", Text),
            c("frame_serial", Text),
            c("motor_serial", Text),
            c("model_year", Int),
            c("motor_power_w", Int),
            c("supplier", Text),
            c("received_date", Date),
            c("purchase_price", Int),
            c("sale_price", Int),
            c("warranty_months", Int),
            c("status", Text),
            c("battery_id", Text),
            c("notes", Text),
        ],
        insert_only: false,
        write_permissions: &[P::InventoryEdit, P::SalesCreate, P::SalesVoid, P::ServiceEdit],
    },
    EntityDef {
        name: "batteries",
        columns: &[
            c("brand", Text),
            c("model", Text),
            c("serial", Text),
            c("chemistry", Text),
            c("voltage", Real),
            c("capacity_ah", Real),
            c("supplier", Text),
            c("received_date", Date),
            c("purchase_price", Int),
            c("sale_price", Int),
            c("warranty_months", Int),
            c("status", Text),
            c("bicycle_id", Text),
            c("notes", Text),
        ],
        insert_only: false,
        write_permissions: &[P::InventoryEdit, P::SalesCreate, P::SalesVoid, P::ServiceEdit],
    },
    EntityDef {
        name: "products",
        columns: &[
            c("sku", Text),
            c("name", Text),
            c("category", Text),
            c("unit", Text),
            c("purchase_price", Int),
            c("sale_price", Int),
            c("min_stock", Int),
            c("active", Bool),
            c("notes", Text),
        ],
        insert_only: false,
        write_permissions: &[P::InventoryEdit],
    },
    EntityDef {
        name: "stock_movements",
        columns: &[
            c("product_id", Text),
            c("quantity", Int),
            c("reason", Text),
            c("ref_type", Text),
            c("ref_id", Text),
            c("unit_cost", Int),
            c("note", Text),
        ],
        insert_only: true,
        write_permissions: &[P::InventoryEdit, P::SalesCreate, P::SalesVoid, P::ServiceEdit],
    },
    EntityDef {
        name: "sales",
        columns: &[
            c("invoice_no", Text),
            c("customer_id", Text),
            c("sale_date", Date),
            c("subtotal", Int),
            c("discount", Int),
            c("total", Int),
            c("status", Text),
            c("void_reason", Text),
            c("seller_id", Text),
            c("notes", Text),
        ],
        insert_only: false,
        write_permissions: &[P::SalesCreate, P::SalesVoid],
    },
    EntityDef {
        name: "sale_items",
        columns: &[
            c("sale_id", Text),
            c("item_type", Text),
            c("item_id", Text),
            c("description", Text),
            c("quantity", Int),
            c("unit_price", Int),
            c("discount", Int),
            c("line_total", Int),
        ],
        insert_only: true,
        write_permissions: &[P::SalesCreate],
    },
    EntityDef {
        name: "payments",
        columns: &[
            c("receipt_no", Text),
            c("customer_id", Text),
            c("sale_id", Text),
            c("amount", Int),
            c("method", Text),
            c("payment_date", Date),
            c("reference", Text),
            c("status", Text),
            c("void_reason", Text),
            c("received_by", Text),
            c("notes", Text),
        ],
        insert_only: false,
        write_permissions: &[P::PaymentsCreate, P::PaymentsVoid, P::SalesCreate, P::SalesVoid],
    },
    EntityDef {
        name: "warranties",
        columns: &[
            c("warranty_no", Text),
            c("sale_id", Text),
            c("customer_id", Text),
            c("item_type", Text),
            c("item_id", Text),
            c("serial", Text),
            c("description", Text),
            c("start_date", Date),
            c("end_date", Date),
            c("terms", Text),
            c("status", Text),
        ],
        insert_only: false,
        write_permissions: &[P::WarrantiesEdit, P::SalesCreate, P::SalesVoid],
    },
    EntityDef {
        name: "service_orders",
        columns: &[
            c("order_no", Text),
            c("customer_id", Text),
            c("bicycle_id", Text),
            c("battery_id", Text),
            c("warranty_id", Text),
            c("item_description", Text),
            c("is_warranty_claim", Bool),
            c("received_date", Date),
            c("promised_date", Date),
            c("problem", Text),
            c("diagnosis", Text),
            c("work_done", Text),
            c("status", Text),
            c("technician_id", Text),
            c("labor_cost", Int),
            c("parts_cost", Int),
            c("total", Int),
            c("delivered_date", Date),
            c("notes", Text),
        ],
        insert_only: false,
        write_permissions: &[P::ServiceEdit],
    },
    EntityDef {
        name: "audit_logs",
        columns: &[
            c("user_id", Text),
            c("username", Text),
            c("action", Text),
            c("entity", Text),
            c("entity_id", Text),
            c("details", Text),
        ],
        insert_only: true,
        write_permissions: &[P::None],
    },
];

/// Look up an entity definition by its wire name.
pub fn entity(name: &str) -> Option<&'static EntityDef> {
    ENTITIES.iter().find(|e| e.name == name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entity_names_unique_and_lookup_works() {
        let mut names: Vec<_> = ENTITIES.iter().map(|e| e.name).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), ENTITIES.len());
        assert!(entity("customers").is_some());
        assert!(entity("nope").is_none());
    }

    #[test]
    fn no_business_column_shadows_metadata() {
        for e in ENTITIES {
            for col in e.columns {
                assert!(
                    !META_COLUMNS.iter().any(|m| m.name == col.name),
                    "{}.{} shadows a metadata column",
                    e.name,
                    col.name
                );
            }
        }
    }
}
