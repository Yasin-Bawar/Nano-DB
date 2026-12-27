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
    #[serde(rename = "sales.view")]
    SalesView,
    #[serde(rename = "sales.create")]
    SalesCreate,
    #[serde(rename = "sales.void")]
    SalesVoid,
    /// View the free tune-up (آچارکشی) visit history of an invoice.
    #[serde(rename = "service.view")]
    ServiceView,
    /// Record a free tune-up or paid workshop visit against an invoice.
    #[serde(rename = "service.edit")]
    ServiceEdit,
    #[serde(rename = "reports.view")]
    ReportsView,
    /// See the repair jobs left at the shop.
    #[serde(rename = "repairs.view")]
    RepairsView,
    /// Book a machine in and record what the customer says is wrong.
    #[serde(rename = "repairs.edit")]
    RepairsEdit,
    /// Tick a problem off and close the job. The repair team has this
    /// without `repairs.edit`, so a technician reports on the work but does
    /// not rewrite what the customer brought the machine in for.
    #[serde(rename = "repairs.fix")]
    RepairsFix,
    // NANO Parts Manager. Reading the catalog and the stock figures is one
    // permission each; every change to stock goes through `stock.move`, so a
    // user who may look at the warehouse cannot silently alter it.
    #[serde(rename = "parts.view")]
    PartsView,
    #[serde(rename = "parts.edit")]
    PartsEdit,
    #[serde(rename = "stock.view")]
    StockView,
    /// Record any stock movement: receiving, dispatch to the shop, a return,
    /// an adjustment, damage or loss.
    #[serde(rename = "stock.move")]
    StockMove,
    /// Open an inventory count and post its corrections.
    #[serde(rename = "stock.count")]
    StockCount,
    /// Decide whether goods may leave for the shop.
    ///
    /// Deliberately **not** one of the warehouse role's defaults: the point of
    /// the approval is that the person sending the goods is not the person who
    /// agreed to it, so the manager asks and the owner decides.
    #[serde(rename = "stock.approve")]
    StockApprove,
    /// Record what the workers built today and the parts it took.
    #[serde(rename = "production.record")]
    ProductionRecord,
    /// Sell a part to a customer over the counter.
    ///
    /// Separate from `sales.*`, which is NANO Sales' motorcycle invoicing.
    #[serde(rename = "parts_sales.view")]
    PartsSalesView,
    #[serde(rename = "parts_sales.create")]
    PartsSalesCreate,
    #[serde(rename = "purchasing.view")]
    PurchasingView,
    #[serde(rename = "purchasing.edit")]
    PurchasingEdit,
    #[serde(rename = "suppliers.edit")]
    SuppliersEdit,
    #[serde(rename = "stock_reports.view")]
    StockReportsView,
    /// The money side of the parts business: what was spent on running the
    /// shop, what is owed and what is owing.
    #[serde(rename = "expenses.view")]
    ExpensesView,
    #[serde(rename = "expenses.edit")]
    ExpensesEdit,
    #[serde(rename = "payments.view")]
    PaymentsView,
    /// Take money from a customer or pay a supplier.
    #[serde(rename = "payments.edit")]
    PaymentsEdit,
    /// See real profit, the account balances and the daily and monthly
    /// figures. Separate from `stock_reports.view`: a store keeper may need
    /// the stock reports without being shown the margins.
    #[serde(rename = "accounting.view")]
    AccountingView,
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
        Permission::SalesView,
        Permission::SalesCreate,
        Permission::SalesVoid,
        Permission::ServiceView,
        Permission::ServiceEdit,
        Permission::ReportsView,
        Permission::RepairsView,
        Permission::RepairsEdit,
        Permission::RepairsFix,
        Permission::PartsView,
        Permission::PartsEdit,
        Permission::StockView,
        Permission::StockMove,
        Permission::StockCount,
        Permission::StockApprove,
        Permission::ProductionRecord,
        Permission::PartsSalesView,
        Permission::PartsSalesCreate,
        Permission::PurchasingView,
        Permission::PurchasingEdit,
        Permission::SuppliersEdit,
        Permission::StockReportsView,
        Permission::ExpensesView,
        Permission::ExpensesEdit,
        Permission::PaymentsView,
        Permission::PaymentsEdit,
        Permission::AccountingView,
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
            Permission::SalesView => "sales.view",
            Permission::SalesCreate => "sales.create",
            Permission::SalesVoid => "sales.void",
            Permission::ServiceView => "service.view",
            Permission::ServiceEdit => "service.edit",
            Permission::ReportsView => "reports.view",
            Permission::RepairsView => "repairs.view",
            Permission::RepairsEdit => "repairs.edit",
            Permission::RepairsFix => "repairs.fix",
            Permission::PartsView => "parts.view",
            Permission::PartsEdit => "parts.edit",
            Permission::StockView => "stock.view",
            Permission::StockMove => "stock.move",
            Permission::StockCount => "stock.count",
            Permission::StockApprove => "stock.approve",
            Permission::ProductionRecord => "production.record",
            Permission::PartsSalesView => "parts_sales.view",
            Permission::PartsSalesCreate => "parts_sales.create",
            Permission::PurchasingView => "purchasing.view",
            Permission::PurchasingEdit => "purchasing.edit",
            Permission::SuppliersEdit => "suppliers.edit",
            Permission::StockReportsView => "stock_reports.view",
            Permission::ExpensesView => "expenses.view",
            Permission::ExpensesEdit => "expenses.edit",
            Permission::PaymentsView => "payments.view",
            Permission::PaymentsEdit => "payments.edit",
            Permission::AccountingView => "accounting.view",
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

    /// Which application this permission is about.
    ///
    /// `Domain::Shared` covers what every application needs: accounts,
    /// settings, the audit log, synchronization and backups.
    pub fn domain(&self) -> crate::Domain {
        use crate::Domain::*;
        use Permission::*;
        match self {
            SalesView | SalesCreate | SalesVoid | ServiceView | ServiceEdit | ReportsView | RepairsView
            | RepairsEdit | RepairsFix => Sales,
            PartsView | PartsEdit | StockView | StockMove | StockCount | StockApprove | ProductionRecord
            | PartsSalesView | PartsSalesCreate | PurchasingView | PurchasingEdit | SuppliersEdit
            | StockReportsView | ExpensesView | ExpensesEdit | PaymentsView | PaymentsEdit
            | AccountingView => Stock,
            // `customers.*` is shared: the parts counter sells to the same
            // people the motorcycle shop sells to, and two lists of one person
            // would mean two debts and two phone numbers.
            CustomersView | CustomersEdit | UsersManage | SettingsManage | AuditView | SyncManage
            | BackupManage | None => Shared,
        }
    }

    /// The permissions an application serving `app` can grant. Keeps the other
    /// application's permissions out of the employee editor.
    pub fn for_domain(app: crate::Domain) -> Vec<Permission> {
        Permission::ALL.iter().copied().filter(|p| p.domain().belongs_to(app)).collect()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    Admin,
    /// The man who owns the shop.
    ///
    /// He reads: what was sold, what is owed, what is in the store house and
    /// what it is worth. He does not run the day's work -- he does not record
    /// production, count the shelves, or keep the parts catalogue -- so those
    /// screens are not on his sidebar, and the figures he does read are not
    /// buried under them.
    ///
    /// Not a lesser administrator: he deliberately cannot manage users or read
    /// the event log, because that is the account that fixes the application
    /// rather than the account that runs the business. Each of these is a
    /// starting point the administrator can change per person.
    Owner,
    Sales,
    Technician,
    /// The person who keeps the store house in NANO Parts Manager. Runs the
    /// whole warehouse but has no business with customers or invoices.
    Warehouse,
    /// The bench that mends batteries. Reads the jobs and reports on them;
    /// writes no invoices.
    BatteryTech,
    /// The bench that mends motorcycles, on the same terms.
    MotorcycleTech,
    /// The person behind the parts counter. Sells, takes money and keeps the
    /// customer list; does not move warehouse stock, buy, or see margins.
    Counter,
}

impl Role {
    /// Every role there is. `models::ROLES` is built from this, so a role
    /// added to the enum cannot be missing from what the database accepts --
    /// which is how `owner` came to exist in the program while a user holding
    /// it was refused on the way in.
    pub const ALL: &'static [Role] = &[
        Role::Admin,
        Role::Owner,
        Role::Sales,
        Role::Technician,
        Role::Warehouse,
        Role::BatteryTech,
        Role::MotorcycleTech,
        Role::Counter,
    ];

    pub fn parse(s: &str) -> Option<Role> {
        match s {
            "admin" => Some(Role::Admin),
            "owner" => Some(Role::Owner),
            "sales" => Some(Role::Sales),
            "technician" => Some(Role::Technician),
            "warehouse" => Some(Role::Warehouse),
            "battery_tech" => Some(Role::BatteryTech),
            "motorcycle_tech" => Some(Role::MotorcycleTech),
            "counter" => Some(Role::Counter),
            _ => None,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Role::Admin => "admin",
            Role::Owner => "owner",
            Role::Sales => "sales",
            Role::Technician => "technician",
            Role::Warehouse => "warehouse",
            Role::BatteryTech => "battery_tech",
            Role::MotorcycleTech => "motorcycle_tech",
            Role::Counter => "counter",
        }
    }

    /// The roles an application serving `app` offers. `Admin` exists in both.
    pub fn for_domain(app: crate::Domain) -> &'static [Role] {
        match app {
            crate::Domain::Stock => &[Role::Admin, Role::Owner, Role::Warehouse, Role::Counter],
            // A build serving everything offers every role, because every job
            // in the shop can be done from it. `Admin` is listed once.
            crate::Domain::All => &[
                Role::Admin,
                Role::Owner,
                Role::Sales,
                Role::Technician,
                Role::BatteryTech,
                Role::MotorcycleTech,
                Role::Warehouse,
                Role::Counter,
            ],
            _ => &[Role::Admin, Role::Owner, Role::Sales, Role::Technician, Role::BatteryTech, Role::MotorcycleTech],
        }
    }

    pub fn default_permissions(&self) -> Vec<Permission> {
        use Permission::*;
        match self {
            Role::Admin => Permission::ALL.to_vec(),
            // Reading, and the decisions only he makes.
            //
            // `StockView` without `StockMove` is the point of the role: he
            // sees how many are on the shelf and what they are worth, and the
            // ledger stays the store keeper's to write. Likewise he may void
            // an invoice and set the shop's terms, which nobody below him may,
            // and he may not keep the catalogue or record the day's output.
            Role::Owner => vec![
                CustomersView,
                SalesView,
                SalesCreate,
                SalesVoid,
                ServiceView,
                RepairsView,
                ReportsView,
                PartsView,
                StockView,
                StockReportsView,
                PartsSalesView,
                PurchasingView,
                ExpensesView,
                ExpensesEdit,
                PaymentsView,
                AccountingView,
                SettingsManage,
                BackupManage,
            ],
            Role::Sales => vec![
                CustomersView,
                CustomersEdit,
                SalesView,
                SalesCreate,
                ServiceView,
                ServiceEdit,
                RepairsView,
                RepairsEdit,
            ],
            Role::Technician => vec![CustomersView, SalesView, ServiceView, ServiceEdit, RepairsView, RepairsFix],
            // The repair benches see every job and report on it. They are
            // two roles rather than one so the application can open each
            // team on its own list.
            Role::BatteryTech | Role::MotorcycleTech => {
                vec![CustomersView, RepairsView, RepairsFix]
            }
            // The store keeper runs the warehouse: he books goods in, asks to
            // send them to the shop, records what was built and sells parts
            // over the counter. He cannot approve his own request to move
            // stock — that is the owner's, and is the whole point of it.
            Role::Warehouse => vec![
                PartsView,
                PartsEdit,
                StockView,
                StockMove,
                StockCount,
                ProductionRecord,
                PartsSalesView,
                PartsSalesCreate,
                PurchasingView,
                PurchasingEdit,
                SuppliersEdit,
                StockReportsView,
                ExpensesView,
                ExpensesEdit,
                PaymentsView,
                PaymentsEdit,
                CustomersView,
                CustomersEdit,
            ],
            // The counter clerk sells and takes money. No purchasing, no stock
            // movements, and no `accounting.view` — what the shop earns on a
            // part is the owner's business, not the counter's. An
            // administrator can still grant any of it to an individual user.
            Role::Counter => vec![
                PartsView,
                StockView,
                PartsSalesView,
                PartsSalesCreate,
                CustomersView,
                CustomersEdit,
                PaymentsView,
                PaymentsEdit,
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
        assert!(!has_permission("sales", None, Permission::SettingsManage));
    }

    #[test]
    fn technician_cannot_write_invoices() {
        assert!(has_permission("technician", None, Permission::ServiceEdit));
        assert!(!has_permission("technician", None, Permission::SalesCreate));
        assert!(!has_permission("technician", None, Permission::CustomersEdit));
    }

    #[test]
    fn warehouse_runs_the_store_house_and_nothing_else() {
        assert!(has_permission("warehouse", None, Permission::StockMove));
        assert!(has_permission("warehouse", None, Permission::PartsEdit));
        assert!(has_permission("warehouse", None, Permission::StockCount));
        // The store keeper runs the money side of the warehouse too: he buys,
        // records what the shop costs to run, and takes money at the counter.
        assert!(has_permission("warehouse", None, Permission::ExpensesEdit));
        assert!(has_permission("warehouse", None, Permission::PaymentsEdit));
        assert!(has_permission("warehouse", None, Permission::CustomersEdit));
        // No motorcycle invoicing, no accounts, and two things withheld on
        // purpose: he cannot approve his own request to move stock, and the
        // margins are the owner's business. An administrator can still grant
        // either to an individual account.
        assert!(!has_permission("warehouse", None, Permission::SalesCreate));
        assert!(!has_permission("warehouse", None, Permission::UsersManage));
        assert!(!has_permission("warehouse", None, Permission::StockApprove));
        assert!(!has_permission("warehouse", None, Permission::AccountingView));
    }

    /// The limited account the brief asks for: sells and takes money, but does
    /// not move warehouse stock, buy, or see what the shop earns.
    #[test]
    fn the_counter_clerk_sells_and_nothing_more() {
        for allowed in [Permission::PartsSalesCreate, Permission::CustomersEdit, Permission::PaymentsEdit] {
            assert!(has_permission("counter", None, allowed), "{allowed:?}");
        }
        for withheld in [
            Permission::StockMove,
            Permission::StockApprove,
            Permission::PurchasingEdit,
            Permission::ExpensesEdit,
            Permission::AccountingView,
            Permission::PartsEdit,
        ] {
            assert!(!has_permission("counter", None, withheld), "{withheld:?}");
        }
    }

    /// Neither application's own role may write the other's data, which is what
    /// keeps one shared registry from leaking across the two.
    #[test]
    fn sales_roles_cannot_touch_stock() {
        for role in ["sales", "technician"] {
            assert!(!has_permission(role, None, Permission::StockMove));
            assert!(!has_permission(role, None, Permission::PartsEdit));
        }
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

    /// What an employee editor may offer is the application's own permissions
    /// plus the shared ones — never the other application's.
    #[test]
    fn catalog_is_scoped_per_application() {
        use crate::Domain;

        let sales = Permission::for_domain(Domain::Sales);
        let stock = Permission::for_domain(Domain::Stock);

        assert!(sales.contains(&Permission::SalesCreate));
        assert!(!sales.contains(&Permission::StockMove));
        assert!(stock.contains(&Permission::StockMove));
        assert!(!stock.contains(&Permission::SalesCreate));
        for shared in [Permission::SettingsManage, Permission::SyncManage, Permission::BackupManage] {
            assert!(sales.contains(&shared));
            assert!(stock.contains(&shared));
        }

        // Every grantable permission reaches at least one application, so none
        // is defined but unreachable.
        for p in Permission::ALL {
            assert!(sales.contains(p) || stock.contains(p), "{} is in no application", p.as_str());
        }

        assert!(Role::for_domain(Domain::Stock).contains(&Role::Warehouse));
        assert!(!Role::for_domain(Domain::Sales).contains(&Role::Warehouse));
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


#[cfg(test)]
mod role_tests {
    use super::*;

    #[test]
    fn every_role_is_listed_named_and_parses_back() {
        for r in Role::ALL {
            assert_eq!(Role::parse(r.as_str()), Some(*r), "`{}` does not parse back", r.as_str());
        }
        // Nothing missing from ALL: every name the parser accepts is in it.
        for name in ["admin", "owner", "sales", "technician", "warehouse", "battery_tech", "motorcycle_tech", "counter"] {
            let role = Role::parse(name).unwrap_or_else(|| panic!("`{name}` is not a role"));
            assert!(Role::ALL.contains(&role), "`{name}` is missing from Role::ALL");
        }
    }
}
