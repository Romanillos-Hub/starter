//! Commands change state and return no data. Named as the business says it
//! (write, edit, delete a note), one per file.
mod delete_note;
mod edit_note;
mod write_note;

pub use delete_note::{DeleteNote, DeleteNoteHandler};
pub use edit_note::{EditNote, EditNoteHandler};
pub use write_note::{WriteNote, WriteNoteHandler};
