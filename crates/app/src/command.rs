//! Commands change state and return no data. Named as the business says it
//! (write a note, upload a file...), one per file.
mod delete_file;
mod delete_note;
mod edit_note;
mod remove_blob;
mod replace_file;
// kind:site:begin
mod send_contact_message;
// kind:site:end
mod upload_file;
mod write_note;

pub use delete_file::{DeleteFile, DeleteFileHandler};
pub use delete_note::{DeleteNote, DeleteNoteHandler};
pub use edit_note::{EditNote, EditNoteHandler};
pub use remove_blob::{RemoveBlob, RemoveBlobHandler};
pub use replace_file::{ReplaceFile, ReplaceFileHandler};
// kind:site:begin
pub use send_contact_message::{ContactSender, SendContactMessage, SendError};
// kind:site:end
pub use upload_file::{UploadFile, UploadFileHandler};
pub use write_note::{WriteNote, WriteNoteHandler};
