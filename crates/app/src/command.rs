//! Commands change state and return no data. Named as the business says it
//! (write a note, upload a file...), one per file. The two OAuth grants
//! are the exception that returns data: the tokens they issue.
mod bootstrap_admin;
mod create_user;
mod delete_file;
mod delete_note;
mod edit_note;
mod password_grant;
mod refresh_grant;
mod remove_blob;
mod replace_file;
mod revoke;
mod revoke_all;
// kind:site:begin
mod send_contact_message;
// kind:site:end
mod upload_file;
mod write_note;

pub use bootstrap_admin::{BootstrapAdmin, BootstrapAdminHandler};
pub use create_user::{CreateUser, CreateUserHandler};
pub use delete_file::{DeleteFile, DeleteFileHandler};
pub use delete_note::{DeleteNote, DeleteNoteHandler};
pub use edit_note::{EditNote, EditNoteHandler};
pub use password_grant::{PasswordGrant, PasswordGrantHandler};
pub use refresh_grant::{RefreshGrant, RefreshGrantHandler};
pub use remove_blob::{RemoveBlob, RemoveBlobHandler};
pub use replace_file::{ReplaceFile, ReplaceFileHandler};
pub use revoke::{Revoke, RevokeHandler};
pub use revoke_all::{RevokeAll, RevokeAllHandler};
// kind:site:begin
pub use send_contact_message::{ContactSender, SendContactMessage, SendError};
// kind:site:end
pub use upload_file::{UploadFile, UploadFileHandler};
pub use write_note::{WriteNote, WriteNoteHandler};
