//! Shared domain definitions used by both the NANO desktop application
//! (`nano-core`) and the online database (`supabase/`).
//!
//! Keeping the entity registry, validation rules, permissions and the
//! synchronization protocol in one crate guarantees that the desktop client
//! and the server validate records with exactly the same rules.

pub mod entities;
pub mod models;
pub mod permissions;
pub mod registry_sql;
pub mod sync;

pub use entities::{entity, Col, ColKind, EntityDef, ENTITIES};
pub use models::{validate_row, ValidationError};
pub use permissions::{Permission, Role};

/// Version of the sync protocol. Bumped on breaking wire changes.
pub const SYNC_PROTOCOL_VERSION: u32 = 1;
