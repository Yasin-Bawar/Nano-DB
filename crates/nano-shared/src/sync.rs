//! Wire protocol between the desktop application and the online database
//! (the `public.nano_*` functions in `supabase/migrations`).

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// One changed row, sent as a full snapshot.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Change {
    pub entity: String,
    pub id: String,
    /// The last server version this device had seen when the change was made.
    /// `0` means the row has never been on the server.
    pub base_version: i64,
    pub row: Value,
}

/// Changes that must be applied atomically (for example a sale together with
/// its items, warranties and the bicycle status change).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ChangeGroup {
    pub group_id: String,
    pub changes: Vec<Change>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PushRequest {
    pub protocol: u32,
    pub device_id: String,
    pub groups: Vec<ChangeGroup>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum GroupStatus {
    /// Every change was written to the central database.
    Applied,
    /// Another device changed one of the rows first; nothing was written.
    Conflict,
    /// The server refused the group (validation or business rule); nothing was written.
    Rejected,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AppliedRow {
    pub entity: String,
    pub id: String,
    pub version: i64,
    pub server_seq: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct GroupResult {
    pub group_id: String,
    pub status: GroupStatus,
    #[serde(default)]
    pub message: Option<String>,
    #[serde(default)]
    pub applied: Vec<AppliedRow>,
    /// For conflicts: the current server copy of each conflicting row.
    #[serde(default)]
    pub server_rows: Vec<ServerRow>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PushResponse {
    pub results: Vec<GroupResult>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ServerRow {
    pub entity: String,
    pub server_seq: i64,
    pub row: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PullResponse {
    pub changes: Vec<ServerRow>,
    pub next_cursor: i64,
    pub has_more: bool,
    /// Highest change number the server has issued. A computer whose cursor
    /// is beyond it knows the server database was restored from an older
    /// backup and must re-upload what the server lost.
    #[serde(default)]
    pub latest_seq: Option<i64>,
    /// Changes whenever the server database is restored from a backup
    /// (`select nano.mark_restored()`). A computer that saw another value
    /// stops synchronizing until an administrator runs the recovery.
    #[serde(default)]
    pub epoch: Option<String>,
    #[serde(default)]
    pub shop_id: Option<String>,
    #[serde(default)]
    pub shop_name: Option<String>,
    /// Channel on which the server announces new changes (Supabase Realtime).
    #[serde(default)]
    pub realtime_topic: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RegisterRequest {
    pub device_name: String,
    /// Device id generated locally on first start.
    pub device_id: String,
    /// New shop: the signup code from the operator of the online database ...
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signup_code: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shop_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub city: Option<String>,
    /// ... or an existing shop and the credentials of one of its administrators.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shop_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub admin_username: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub admin_password: Option<String>,
    /// Short code already used in this device's document numbers, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub requested_code: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RegisterResponse {
    pub device_id: String,
    pub device_code: String,
    pub device_token: String,
    #[serde(default)]
    pub server_empty: bool,
    #[serde(default)]
    pub shop_id: Option<String>,
    #[serde(default)]
    pub shop_name: Option<String>,
}

/// A shop listed for "connect to an existing shop".
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ShopInfo {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub city: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HealthResponse {
    pub status: String,
    pub protocol: u32,
    pub server_time: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiErrorBody {
    pub error: String,
    pub message: String,
}
