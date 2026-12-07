#![allow(dead_code)]
use std::sync::{Arc, Mutex};

use nano_core::keystore::MemoryStore;
use nano_core::sync::{Transport, TransportFactory};
use nano_core::{Api, ApiError, ApiResult};
use nano_shared::sync::*;
use serde_json::{json, Value};

/// Scriptable fake cloud server.
#[derive(Default)]
pub struct FakeServer {
    pub pushes: Mutex<Vec<PushRequest>>,
    pub push_status: Mutex<Option<(GroupStatus, String)>>,
    pub pull_rows: Mutex<Vec<ServerRow>>,
    pub offline: Mutex<bool>,
    /// Server copies returned for conflicts/rejections, by row id.
    pub server_copies: Mutex<std::collections::HashMap<String, Value>>,
    pub registers: Mutex<Vec<RegisterRequest>>,
}

pub struct FakeTransport(pub Arc<FakeServer>);

impl Transport for FakeTransport {
    fn health(&self) -> ApiResult<HealthResponse> {
        if *self.0.offline.lock().unwrap() {
            return Err(ApiError::network("offline"));
        }
        Ok(HealthResponse { status: "ok".into(), protocol: 1, server_time: "".into() })
    }
    fn list_shops(&self) -> ApiResult<Vec<ShopInfo>> {
        Ok(vec![ShopInfo { id: "11111111-1111-4111-8111-111111111111".into(), name: "NANO Kabul".into(), city: Some("کابل".into()) }])
    }
    fn register(&self, req: &RegisterRequest) -> ApiResult<RegisterResponse> {
        self.0.registers.lock().unwrap().push(req.clone());
        Ok(RegisterResponse {
            device_id: req.device_id.clone(),
            device_code: "D07".into(),
            device_token: "tok".into(),
            server_empty: true,
            shop_id: Some(req.shop_id.clone().unwrap_or_else(|| "22222222-2222-4222-8222-222222222222".into())),
            shop_name: req.shop_name.clone(),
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
        Ok(PullResponse { changes: rows, next_cursor: next, has_more: false, latest_seq: None, epoch: None, shop_id: None, shop_name: None, realtime_topic: Some("topic-1".into()) })
    }
}

pub fn factory(server: Arc<FakeServer>) -> TransportFactory {
    Box::new(move |_ep, _tok| Ok(Box::new(FakeTransport(server.clone())) as Box<dyn Transport>))
}

pub struct TestApp {
    pub api: Api,
    pub server: Arc<FakeServer>,
    pub admin: String,
}

impl TestApp {
    pub fn new() -> Self {
        let server = Arc::new(FakeServer::default());
        let api = Api::open_memory(Arc::new(MemoryStore::default()), factory(server.clone())).unwrap();
        api.call(None, "setup.create_store", json!({
            "store_name": "NANO Kabul", "device_name": "Counter-1",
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

    pub fn customer(&self, name: &str) -> String {
        self.call("customers.save", json!({ "row": { "full_name": name, "phone": "0700123456" } }))["id"].as_str().unwrap().to_string()
    }

    pub fn bicycle(&self, serial: &str, price: i64) -> String {
        self.call("bicycles.save", json!({ "row": {
            "brand": "NANO", "model": "City X", "color": "سیاه", "frame_serial": serial, "sale_price": price,
            "purchase_price": price * 8 / 10, "warranty_months": 12, "status": "in_stock"
        }}))["id"].as_str().unwrap().to_string()
    }

    pub fn battery(&self, serial: &str, price: i64) -> String {
        self.call("batteries.save", json!({ "row": {
            "brand": "Volta", "serial": serial, "chemistry": "lithium_ion", "voltage": 48.0, "capacity_ah": 20.0,
            "sale_price": price, "purchase_price": price * 8 / 10, "warranty_months": 6, "status": "in_stock"
        }}))["id"].as_str().unwrap().to_string()
    }
}

pub fn login(api: &Api, user: &str, pw: &str) -> String {
    api.call(None, "auth.login", json!({ "username": user, "password": pw })).unwrap()["token"].as_str().unwrap().to_string()
}
