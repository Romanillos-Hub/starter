//! The business rules, one module per aggregate (`note.rs` + `note/`):
//! entities and value objects with private fields and constructors
//! (`Note::write` for the business, `Note::rehydrate` for repositories),
//! events, errors, and the repository trait each is stored through. No I/O.
// kind:site:begin
pub mod contact;
// kind:site:end
pub mod file;
pub mod identity;
pub mod note;

pub use common::{
    auth::{Actor, Role, UserId},
    error::{BoxError, DomainError, ErrorKind},
};
