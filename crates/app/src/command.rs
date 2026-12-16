//! Commands change state and return at most the aggregate they saved. Named as the business says it
//! (write a note, upload a file...), one per file. The two OAuth grants
//! are the exception that returns data: the tokens they issue.
mod add_member;
mod bootstrap_admin;
mod cancel_activity;
mod cancel_sign_up;
mod create_user;
mod delete_file;
mod delete_note;
mod demote_member;
mod edit_activity;
mod edit_note;
mod password_grant;
mod plan_activity;
mod promote_member;
mod publish_activity;
mod refresh_grant;
mod register_organization;
mod release_member;
mod remove_blob;
mod remove_member;
mod rename_organization;
mod replace_file;
mod revoke;
mod revoke_all;
mod sign_up;
// kind:site:begin
mod send_contact_message;
// kind:site:end
mod upload_file;
mod write_note;

pub use add_member::{AddMember, AddMemberHandler};
pub use bootstrap_admin::{ADMIN_ROLE, BootstrapAdmin, BootstrapAdminHandler};
pub use cancel_activity::{CancelActivity, CancelActivityHandler};
pub use cancel_sign_up::{CancelSignUp, CancelSignUpHandler};
pub use create_user::{CreateUser, CreateUserHandler};
pub use delete_file::{DeleteFile, DeleteFileHandler};
pub use delete_note::{DeleteNote, DeleteNoteHandler};
pub use demote_member::{DemoteMember, DemoteMemberHandler};
pub use edit_activity::{EditActivity, EditActivityHandler};
pub use edit_note::{EditNote, EditNoteHandler};
pub use password_grant::{PasswordGrant, PasswordGrantHandler};
pub use plan_activity::{PlanActivity, PlanActivityHandler};
pub use promote_member::{PromoteMember, PromoteMemberHandler};
pub use publish_activity::{PublishActivity, PublishActivityHandler};
pub use refresh_grant::{RefreshGrant, RefreshGrantHandler};
pub use register_organization::{RegisterOrganization, RegisterOrganizationHandler};
pub use release_member::{ReleaseMember, ReleaseMemberHandler};
pub use remove_blob::{RemoveBlob, RemoveBlobHandler};
pub use remove_member::{RemoveMember, RemoveMemberHandler};
pub use rename_organization::{RenameOrganization, RenameOrganizationHandler};
pub use replace_file::{ReplaceFile, ReplaceFileHandler};
pub use revoke::{Revoke, RevokeHandler};
pub use revoke_all::{RevokeAll, RevokeAllHandler};
pub use sign_up::{SignUp, SignUpHandler};
// kind:site:begin
pub use send_contact_message::{SendContactMessage, SendError};
// kind:site:end
pub use upload_file::{UploadFile, UploadFileHandler};
pub use write_note::{WriteNote, WriteNoteHandler};
