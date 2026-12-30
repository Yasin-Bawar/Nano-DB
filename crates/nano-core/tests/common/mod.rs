#![allow(dead_code)]
use std::sync::{Arc, Mutex};

use nano_core::keystore::MemoryStore;
use nano_core::sync::{Transport, TransportFactory};
use nano_core::{Api, ApiError, ApiResult, Domain};
use nano_shared::sync::*;
use serde_json::{json, Value};

/// Scriptable fake cloud server.
#[derive(Default)]
pub struct FakeServer {
    pub pushes: Mutex<Vec<PushRequest>>,
    pub push_status: Mutex<Option<(GroupStatus, String)>>,
    pub pull_rows: Mutex<Vec<ServerRow>>,
    pub offline: Mutex<bool>,
    /// Every registration the server was asked for, in order.
    pub registrations: Mutex<Vec<RegisterRequest>>,
    /// Set to refuse registration, the way a database that already holds a
    /// shop refuses one that brings no administrator's password.
    pub register_error: Mutex<Option<String>>,
    /// Device codes another computer already holds, so a joining computer has
    /// to be given a different one -- which is every computer but the first,
    /// when each was set up believing it was the whole shop.
    pub taken_codes: Mutex<Vec<String>>,
    /// Server copies returned for conflicts/rejections, by row id.
    pub server_copies: Mutex<std::collections::HashMap<String, Value>>,
}

pub struct FakeTransport(pub Arc<FakeServer>);

impl Transport for FakeTransport {
    fn health(&self) -> ApiResult<HealthResponse> {
        if *self.0.offline.lock().unwrap() {
            return Err(ApiError::network("offline"));
        }
        Ok(HealthResponse { status: "ok".into(), protocol: 1, server_time: "".into() })
    }
    fn register(&self, req: &RegisterRequest) -> ApiResult<RegisterResponse> {
        self.0.registrations.lock().unwrap().push(req.clone());
        if let Some(msg) = self.0.register_error.lock().unwrap().clone() {
            return Err(ApiError::bad_request(msg));
        }
        // Mirrors `pg::register`: a requested code is kept when free, and
        // quietly replaced when another computer holds it.
        let taken = self.0.taken_codes.lock().unwrap().clone();
        let code = match &req.requested_code {
            Some(c) if !taken.contains(c) => c.clone(),
            _ => (1..)
                .map(|n| format!("D{n:02}"))
                .find(|c| !taken.contains(c) && req.requested_code.as_deref() != Some(c.as_str()))
                .expect("a free code"),
        };
        Ok(RegisterResponse {
            device_id: req.device_id.clone(),
            device_code: code,
            device_token: "tok".into(),
            server_empty: taken.is_empty(),
        })
    }
    fn push(&self, req: &PushRequest) -> ApiResult<PushResponse> {
        self.0.pushes.lock().unwrap().push(req.clone());
        let status = self.0.push_status.lock().unwrap().clone();
        let mut seq = 100;
        let results = req
            .groups
            .iter()
            .map(|g| match &status {
                None => GroupResult {
                    group_id: g.group_id.clone(),
                    status: GroupStatus::Applied,
                    message: None,
                    applied: g.changes.iter().map(|c| { seq += 1; AppliedRow { entity: c.entity.clone(), id: c.id.clone(), version: c.base_version + 1, server_seq: seq } }).collect(),
                    server_rows: vec![],
                },
                Some((st, msg)) => GroupResult {
                    group_id: g.group_id.clone(),
                    status: *st,
                    message: Some(msg.clone()),
                    applied: vec![],
                    server_rows: g.changes.iter().filter(|c| c.base_version > 0).map(|c| {
                        let row = match self.0.server_copies.lock().unwrap().get(&c.id) {
                            Some(r) => r.clone(),
                            None => {
                                let mut row = c.row.clone();
                                row["version"] = json!(c.base_version + 1);
                                row
                            }
                        };
                        ServerRow { entity: c.entity.clone(), server_seq: 500, row }
                    }).collect(),
                },
            })
            .collect();
        Ok(PushResponse { results })
    }
    fn pull(&self, cursor: i64, _limit: u32) -> ApiResult<PullResponse> {
        let rows: Vec<ServerRow> = self.0.pull_rows.lock().unwrap().iter().filter(|r| r.server_seq > cursor).cloned().collect();
        let next = rows.iter().map(|r| r.server_seq).max().unwrap_or(cursor);
        Ok(PullResponse { changes: rows, next_cursor: next, has_more: false, latest_seq: None, epoch: None })
    }
}

pub fn factory(server: Arc<FakeServer>) -> TransportFactory {
    Box::new(move |_url, _tok| Ok(Box::new(FakeTransport(server.clone())) as Box<dyn Transport>))
}

pub struct TestApp {
    pub api: Api,
    pub server: Arc<FakeServer>,
    pub admin: String,
}

impl TestApp {
    /// A NANO Sales computer with a store and an administrator.
    pub fn new() -> Self {
        Self::for_domain(Domain::Sales, "NANO Kabul", "Counter-1")
    }

    /// A NANO Parts Manager computer: the same core, the warehouse half of the
    /// registry.
    pub fn warehouse() -> Self {
        Self::for_domain(Domain::Stock, "گدام NANO", "Store-1")
    }

    pub fn for_domain(domain: Domain, store: &str, device: &str) -> Self {
        let server = Arc::new(FakeServer::default());
        let api = Api::open_memory(Arc::new(MemoryStore::default()), factory(server.clone()), domain).unwrap();
        api.call(None, "setup.create_store", json!({
            "store_name": store, "device_name": device,
            "admin_username": "Admin", "admin_full_name": "مدیر", "admin_password": "admin1234"
        })).unwrap();
        let admin = login(&api, "admin", "admin1234");
        TestApp { api, server, admin }
    }

    pub fn call(&self, method: &str, params: Value) -> Value {
        self.call_as(&self.admin.clone(), method, params).unwrap_or_else(|e| panic!("{method} failed: {e:?}"))
    }

    pub fn call_as(&self, token: &str, method: &str, params: Value) -> ApiResult<Value> {
        self.api.call(Some(token), method, params)
    }

    /// The error a call is expected to fail with. Panics if it succeeded,
    /// which is a real failure: a rule that does not refuse is not a rule.
    pub fn call_err(&self, method: &str, params: Value) -> ApiError {
        match self.call_as(&self.admin.clone(), method, params) {
            Err(e) => e,
            Ok(v) => panic!("{method} was allowed, but should have been refused: {v}"),
        }
    }

    pub fn customer(&self, name: &str) -> String {
        self.call("customers.save", json!({ "row": { "full_name": name, "phone": "0700123456" } }))["id"].as_str().unwrap().to_string()
    }

    /// A full invoice for one motorcycle and its battery. `chassis` identifies
    /// the machine, so every fixture needs its own.
    pub fn invoice(&self, chassis: &str, amount: i64) -> Value {
        let customer = self.customer(&format!("خریدار {chassis}"));
        self.call(
            "invoices.create",
            json!({ "customer_id": customer, "row": {
                "amount": amount,
                "mc_brand": "NANO", "mc_model": "City X", "mc_color": "سیاه",
                "mc_chassis_no": chassis, "mc_motor_no": format!("M-{chassis}"),
                "bat_brand": "Volta", "bat_serial": format!("BT-{chassis}"),
                "bat_chemistry": "lithium_ion", "bat_voltage": 60.0, "bat_capacity_ah": 32.0,
                "bat_count": 1, "bat_warranty_months": 6
            }}),
        )
    }

    /// What is queued to go up, in the order it will be sent.
    pub fn outbox_entities(&self) -> Vec<String> {
        let conn = self.api.conn.lock().unwrap();
        let mut stmt = conn.prepare("SELECT entity FROM sync_outbox ORDER BY seq").unwrap();
        let rows = stmt.query_map([], |r| r.get::<_, String>(0)).unwrap();
        rows.map(|r| r.unwrap()).collect()
    }

    /// A one-pixel JPEG, enough to exercise the attachment path.
    pub fn image(&self, owner_entity: &str, owner_id: &str, kind: &str) -> Value {
        self.call(
            "attachments.put",
            json!({ "owner_entity": owner_entity, "owner_id": owner_id, "kind": kind,
                    "mime": "image/jpeg", "data": "data:image/jpeg;base64,/9j/4AAQSkZJRg==",
                    "width": 1, "height": 1 }),
        )
    }
}

pub fn login(api: &Api, user: &str, pw: &str) -> String {
    api.call(None, "auth.login", json!({ "username": user, "password": pw })).unwrap()["token"].as_str().unwrap().to_string()
}
