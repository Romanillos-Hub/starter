//! Read types the queries return and the ports turn into wire types: public
//! fields, primitives, no behaviour. Shared by every query of an aggregate.
mod file;
mod note;

pub use file::FileView;
pub use note::NoteView;
