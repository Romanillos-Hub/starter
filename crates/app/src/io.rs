//! The input and output types of the use cases that are not domain types:
//! what the queries return and the ports turn into wire types. Public
//! fields, primitives, no behaviour; one file per type.
mod file_bytes;
mod file_view;
mod me;
mod note_view;

pub use file_bytes::FileBytes;
pub use file_view::FileView;
pub use me::Me;
pub use note_view::NoteView;
