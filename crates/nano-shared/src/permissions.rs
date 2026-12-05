//! Role based access control.
//!
//! Every user has a role with a default permission set. An administrator may
//! customise the permissions of an individual user; the customised list is
//! stored as JSON in `users.permissions`. The `admin` role always has every
//! permission and cannot be restricted, so the store can never lock itself out.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Permission {
    #[serde(rename = "customers.view")]
    CustomersView,
    #[serde(rename = "customers.edit")]
    CustomersEdit,
    #[serde(rename = "inventory.view")]
    InventoryView,
    #[serde(rename = "inventory.edit")]
    InventoryEdit,
    #[serde(rename = "inventory.view_cost")]
    InventoryViewCost,
    #[serde(rename = "sales.view")]
    SalesView,
    #[serde(rename = "sales.create")]
    SalesCreate,
    #[serde(rename = "sales.void")]
    SalesVoid,
    #[serde(rename = "sales.discount")]
    SalesDiscount,
    #[serde(rename = "payments.view")]
    PaymentsView,
    #[serde(rename = "payments.create")]
    PaymentsCreate,
    #[serde(rename = "payments.void")]
    PaymentsVoid,
    #[serde(rename = "warranties.view")]
    WarrantiesView,
    #[serde(rename = "warranties.edit")]
    WarrantiesEdit,
    #[serde(rename = "service.view")]
    ServiceView,
    #[serde(rename = "service.edit")]
    ServiceEdit,
    #[serde(rename = "reports.view")]
    ReportsView,
    #[serde(rename = "users.manage")]
    UsersManage,
    #[serde(rename = "settings.manage")]
    SettingsManage,
    #[serde(rename = "audit.view")]
    AuditView,
    #[serde(rename = "sync.manage")]
    SyncManage,
    #[serde(rename = "backup.manage")]
    BackupManage,
    /// Marker for entities anyone authenticated may write (audit logs).
    #[serde(rename = "none")]
    None,
}

impl Permission {
    pub const ALL: &'static [Permission] = &[
        Permission::CustomersView,
        Permission::CustomersEdit,
        Permission::InventoryView,
        Permission::InventoryEdit,
        Permission::InventoryViewCost,
        Permission::SalesView,
        Permission::SalesCreate,
        Permission::SalesVoid,
        Permission::SalesDiscount,
        Permission::PaymentsView,
        Permission::PaymentsCreate,
        Permission::PaymentsVoid,
        Permission::WarrantiesView,
        Permission::WarrantiesEdit,
        Permission::ServiceView,
        Permission::ServiceEdit,
        Permission::ReportsView,
        Permission::UsersManage,
        Permission::SettingsManage,
        Permission::AuditView,
        Permission::SyncManage,
        Permission::BackupManage,
    ];

    pub fn as_str(&self) -> &'static str {
        match self {
            Permission::CustomersView => "customers.view",
            Permission::CustomersEdit => "customers.edit",
            Permission::InventoryView => "inventory.view",
            Permission::InventoryEdit => "inventory.edit",
            Permission::InventoryViewCost => "inventory.view_cost",
            Permission::SalesView => "sales.view",
            Permission::SalesCreate => "sales.create",
            Permission::SalesVoid => "sales.void",
            Permission::SalesDiscount => "sales.discount",
            Permission::PaymentsView => "payments.view",
            Permission::PaymentsCreate => "payments.create",
            Permission::PaymentsVoid => "payments.void",
            Permission::WarrantiesView => "warranties.view",
            Permission::WarrantiesEdit => "warranties.edit",
            Permission::ServiceView => "service.view",
            Permission::ServiceEdit => "service.edit",
            Permission::ReportsView => "reports.view",
            Permission::UsersManage => "users.manage",
            Permission::SettingsManage => "settings.manage",
            Permission::AuditView => "audit.view",
            Permission::SyncManage => "sync.manage",
            Permission::BackupManage => "backup.manage",
            Permission::None => "none",
        }
    }

    pub fn parse(s: &str) -> Option<Permission> {
        Permission::ALL.iter().copied().find(|p| p.as_str() == s)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    Admin,
    Sales,
    Technician,
}

impl Role {
    pub fn parse(s: &str) -> Option<Role> {
        match s {
            "admin" => Some(Role::Admin),
            "sales" => Some(Role::Sales),
            "technician" => Some(Role::Technician),
            _ => None,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Role::Admin => "admin",
            Role::Sales => "sales",
            Role::Technician => "technician",
        }
    }

    pub fn default_permissions(&self) -> Vec<Permission> {
        use Permission::*;
        match self {
            Role::Admin => Permission::ALL.to_vec(),
            Role::Sales => vec![
                CustomersView,
                CustomersEdit,
                InventoryView,
                SalesView,
                SalesCreate,
                PaymentsView,
                PaymentsCreate,
                WarrantiesView,
                ServiceView,
                ServiceEdit,
            ],
            Role::Technician => vec![
                CustomersView,
                InventoryView,
                WarrantiesView,
                ServiceView,
                ServiceEdit,
            ],
        }
    }
}

/// Resolve the effective permissions of a user from its role and the optional
/// JSON array of custom permissions. Unknown permission names are ignored.
pub fn effective_permissions(role: &str, custom_json: Option<&str>) -> Vec<Permission> {
    let Some(role) = Role::parse(role) else {
        return Vec::new();
    };
    if role == Role::Admin {
        return Permission::ALL.to_vec();
    }
    match custom_json.map(str::trim).filter(|s| !s.is_empty()) {
        Some(json) => match serde_json::from_str::<Vec<String>>(json) {
            Ok(list) => list.iter().filter_map(|s| Permission::parse(s)).collect(),
            Err(_) => role.default_permissions(),
        },
        None => role.default_permissions(),
    }
}

pub fn has_permission(role: &str, custom_json: Option<&str>, p: Permission) -> bool {
    p == Permission::None || effective_permissions(role, custom_json).contains(&p)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn admin_has_everything_even_with_custom_list() {
        assert!(has_permission("admin", Some("[]"), Permission::UsersManage));
    }

    #[test]
    fn sales_defaults() {
        assert!(has_permission("sales", None, Permission::SalesCreate));
        assert!(!has_permission("sales", None, Permission::SalesVoid));
        assert!(!has_permission("sales", None, Permission::UsersManage));
        assert!(!has_permission("sales", None, Permission::InventoryViewCost));
    }

    #[test]
    fn custom_permissions_override_role() {
        let custom = r#"["sales.view","reports.view","bogus"]"#;
        assert!(has_permission("sales", Some(custom), Permission::ReportsView));
        assert!(!has_permission("sales", Some(custom), Permission::SalesCreate));
    }

    #[test]
    fn unknown_role_has_nothing() {
        assert!(!has_permission("hacker", None, Permission::CustomersView));
    }

    #[test]
    fn permission_strings_roundtrip() {
        for p in Permission::ALL {
            assert_eq!(Permission::parse(p.as_str()), Some(*p));
            let json = serde_json::to_string(p).unwrap();
            assert_eq!(json, format!("\"{}\"", p.as_str()));
        }
    }
}
