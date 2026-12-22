//! The business rules, one module per aggregate (`note.rs` + `note/`), one
//! file per concept: `note.rs` holds the entity (private fields, getters)
//! and re-exports the rest; `note/factory.rs` its constructors (`Note::write`
//! for the business, `Note::rehydrate` for repositories); `note/update.rs`
//! the changes; then a file per value object, the access policy, events,
//! errors and the repository trait it is stored through. No I/O.
pub mod activity;
// kind:site:begin
pub mod contact;
// kind:site:end
pub mod file;
pub mod identity;
pub mod note;
pub mod organization;

pub use common::{
    auth::{Actor, Role, UserId, Viewer},
    error::{BoxError, DomainError, ErrorKind},
};
