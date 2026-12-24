//! NANO desktop core library.
//!
//! Everything a NANO desktop application does lives here so it can be tested
//! without a window: the encrypted local database, authentication and
//! sessions, role based permissions, the business operations, reports, backups
//! and the synchronization engine. A Tauri application is a thin shell around
//! [`api::Api`].
//!
//! One core serves both applications. [`Domain`] picks which: `Domain::Sales`
//! for NANO Sales (customers and invoices), `Domain::Stock` for NANO Parts
//! Manager (the parts catalog and the stock ledger). The domain decides which
//! half of the shared entity registry the local database materializes, so
//! neither application carries the other's tables.

pub mod api;
pub mod auth;
pub mod backup;
pub mod db;
pub mod error;
pub mod keystore;
pub mod nfc;
pub mod pg;
pub mod session;
pub mod sync;
pub mod util;
pub mod writer;

pub use api::Api;
pub use error::{ApiError, ApiResult};
pub use nano_shared::Domain;
