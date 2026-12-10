//! Read types the queries return and the ports turn into wire types: public
//! fields, primitives, no behaviour. Shared by every query of an aggregate.
mod file;
mod me;
mod note;

pub use file::FileView;
pub use me::Me;
pub use note::NoteView;
