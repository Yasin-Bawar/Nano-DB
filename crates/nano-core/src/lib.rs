//! NANO desktop core library.
//!
//! Everything the desktop application does lives here so it can be tested
//! without a window: the encrypted local database, authentication and
//! sessions, role based permissions, the business operations (customers,
//! inventory, sales, payments, warranties, service), reports, backups and the
//! synchronization engine. The Tauri application is a thin shell around
//! [`api::Api`].

pub mod api;
pub mod auth;
pub mod backup;
pub mod db;
pub mod error;
pub mod keystore;
pub mod session;
pub mod realtime;
pub mod sync;
pub mod util;
pub mod worker;
pub mod writer;

pub use api::Api;
pub use error::{ApiError, ApiResult};
