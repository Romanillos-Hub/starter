//! Application layer: thin orchestration, one use case per file. If you can
//! tell from this code which database, storage or transport is in use,
//! something leaked.
//!
//! `Application` is a plain struct of handlers, no trait: ports are tested
//! with the real one built over the memory adapters.
pub mod access_token_signer;
mod blob;
pub mod command;
pub mod io;
pub mod mailer;
mod membership_access;
pub mod password_hasher;
pub mod query;
pub mod random_bytes;
pub mod storage;
pub mod token_issuer;

use std::sync::Arc;

use access_token_signer::AccessTokenSigner;
pub use blob::blob_key;
pub use common::clock::Clock;
use domain::{
    activity::ActivityRepository,
    file::FileRepository,
    identity::{RefreshStore, UserStore},
    note::NoteRepository,
    organization::OrganizationRepository,
};
use password_hasher::PasswordHasher;
use random_bytes::RandomBytes;
use storage::FileStorage;
use token_issuer::{TokenConfig, TokenIssuer};

/// Everything a port (HTTP, CLI, event handler) may call.
pub struct Application {
    pub command: Commands,
    pub query: Queries,
}

pub struct Commands {
    pub write_note: command::WriteNoteHandler,
    pub edit_note: command::EditNoteHandler,
    pub delete_note: command::DeleteNoteHandler,
    pub upload_file: command::UploadFileHandler,
    pub replace_file: command::ReplaceFileHandler,
    pub delete_file: command::DeleteFileHandler,
    pub remove_blob: command::RemoveBlobHandler,
    pub register_organization: command::RegisterOrganizationHandler,
    pub rename_organization: command::RenameOrganizationHandler,
    pub add_member: command::AddMemberHandler,
    pub promote_member: command::PromoteMemberHandler,
    pub demote_member: command::DemoteMemberHandler,
    pub remove_member: command::RemoveMemberHandler,
    pub plan_activity: command::PlanActivityHandler,
    pub edit_activity: command::EditActivityHandler,
    pub publish_activity: command::PublishActivityHandler,
    pub cancel_activity: command::CancelActivityHandler,
    pub sign_up: command::SignUpHandler,
    pub cancel_sign_up: command::CancelSignUpHandler,
    pub create_user: command::CreateUserHandler,
    pub bootstrap_admin: command::BootstrapAdminHandler,
    pub password_grant: command::PasswordGrantHandler,
    pub refresh_grant: command::RefreshGrantHandler,
    pub revoke: command::RevokeHandler,
    pub revoke_all: command::RevokeAllHandler,
}

pub struct Queries {
    pub list_notes: query::ListNotesHandler,
    pub get_note: query::GetNoteHandler,
    pub list_files: query::ListFilesHandler,
    pub get_file: query::GetFileHandler,
    pub get_file_content: query::GetFileContentHandler,
    pub list_organizations: query::ListOrganizationsHandler,
    pub get_organization: query::GetOrganizationHandler,
    pub list_memberships: query::ListMembershipsHandler,
    pub get_membership: query::GetMembershipHandler,
    pub list_activities: query::ListActivitiesHandler,
    pub get_activity: query::GetActivityHandler,
    pub list_sign_ups: query::ListSignUpsHandler,
    pub get_sign_up: query::GetSignUpHandler,
    pub get_me: query::GetMeHandler,
}

/// What the application is built over: the outputs the adapters provide.
pub struct Outputs {
    pub notes: Arc<dyn NoteRepository>,
    pub note_read: Arc<dyn query::NoteReadModel>,
    pub files: Arc<dyn FileRepository>,
    pub file_read: Arc<dyn query::FileReadModel>,
    pub organizations: Arc<dyn OrganizationRepository>,
    pub organizations_read: Arc<dyn query::OrganizationReadModel>,
    pub activities: Arc<dyn ActivityRepository>,
    pub activities_read: Arc<dyn query::ActivityReadModel>,
    /// Where file bytes live (S3 or a local folder; memory in tests).
    pub storage: Arc<dyn FileStorage>,
    pub clock: Arc<dyn Clock>,
    pub identity: IdentityOutputs,
}

/// What identity is built over (part of `Outputs`). The dependencies that
/// involve secrets or time are traits, so tests can control them.
pub struct IdentityOutputs {
    pub users: Arc<dyn UserStore>,
    pub refresh: Arc<dyn RefreshStore>,
    pub hasher: Arc<dyn PasswordHasher>,
    pub signer: Arc<dyn AccessTokenSigner>,
    pub random: Arc<dyn RandomBytes>,
    pub tokens: TokenConfig,
}

impl Application {
    #[expect(clippy::too_many_lines, reason = "one line per use case, no logic")]
    pub fn new(out: Outputs) -> Self {
        let Outputs {
            notes,
            note_read,
            files,
            file_read,
            organizations,
            organizations_read,
            activities,
            activities_read,
            storage,
            clock,
            identity,
        } = out;
        let IdentityOutputs {
            users,
            refresh,
            hasher,
            signer,
            random,
            tokens,
        } = identity;
        let issuer = Arc::new(TokenIssuer {
            refresh: refresh.clone(),
            signer,
            clock: clock.clone(),
            random,
            config: tokens,
        });
        let create_user = command::CreateUserHandler::new(users.clone(), hasher.clone());
        Self {
            command: Commands {
                write_note: command::WriteNoteHandler::new(notes.clone(), clock.clone()),
                edit_note: command::EditNoteHandler::new(notes.clone(), clock.clone()),
                delete_note: command::DeleteNoteHandler::new(notes),
                upload_file: command::UploadFileHandler::new(
                    files.clone(),
                    storage.clone(),
                    clock.clone(),
                ),
                replace_file: command::ReplaceFileHandler::new(
                    files.clone(),
                    storage.clone(),
                    clock.clone(),
                ),
                delete_file: command::DeleteFileHandler::new(files),
                remove_blob: command::RemoveBlobHandler::new(storage.clone()),
                register_organization: command::RegisterOrganizationHandler::new(
                    organizations.clone(),
                    users.clone(),
                    clock.clone(),
                ),
                rename_organization: command::RenameOrganizationHandler::new(
                    organizations.clone(),
                    clock.clone(),
                ),
                add_member: command::AddMemberHandler::new(
                    organizations.clone(),
                    users.clone(),
                    clock.clone(),
                ),
                promote_member: command::PromoteMemberHandler::new(
                    organizations.clone(),
                    clock.clone(),
                ),
                demote_member: command::DemoteMemberHandler::new(
                    organizations.clone(),
                    clock.clone(),
                ),
                remove_member: command::RemoveMemberHandler::new(organizations.clone()),
                plan_activity: command::PlanActivityHandler::new(
                    organizations.clone(),
                    activities.clone(),
                    clock.clone(),
                ),
                edit_activity: command::EditActivityHandler::new(
                    organizations.clone(),
                    activities.clone(),
                    clock.clone(),
                ),
                publish_activity: command::PublishActivityHandler::new(
                    organizations.clone(),
                    activities.clone(),
                    clock.clone(),
                ),
                cancel_activity: command::CancelActivityHandler::new(
                    organizations.clone(),
                    activities.clone(),
                    clock.clone(),
                ),
                sign_up: command::SignUpHandler::new(
                    organizations.clone(),
                    activities.clone(),
                    clock.clone(),
                ),
                cancel_sign_up: command::CancelSignUpHandler::new(
                    organizations.clone(),
                    activities.clone(),
                    clock.clone(),
                ),
                bootstrap_admin: command::BootstrapAdminHandler::new(
                    users.clone(),
                    create_user.clone(),
                ),
                create_user,
                password_grant: command::PasswordGrantHandler::new(
                    users.clone(),
                    hasher,
                    issuer.clone(),
                ),
                refresh_grant: command::RefreshGrantHandler::new(
                    users.clone(),
                    refresh.clone(),
                    clock,
                    issuer,
                ),
                revoke: command::RevokeHandler::new(refresh.clone()),
                revoke_all: command::RevokeAllHandler::new(refresh),
            },
            query: Queries {
                list_notes: query::ListNotesHandler::new(note_read.clone()),
                get_note: query::GetNoteHandler::new(note_read),
                list_files: query::ListFilesHandler::new(file_read.clone()),
                get_file: query::GetFileHandler::new(file_read.clone()),
                get_file_content: query::GetFileContentHandler::new(file_read, storage),
                list_organizations: query::ListOrganizationsHandler::new(
                    organizations_read.clone(),
                ),
                get_organization: query::GetOrganizationHandler::new(
                    organizations.clone(),
                    organizations_read.clone(),
                ),
                list_memberships: query::ListMembershipsHandler::new(
                    organizations.clone(),
                    organizations_read.clone(),
                ),
                get_membership: query::GetMembershipHandler::new(
                    organizations.clone(),
                    organizations_read.clone(),
                ),
                list_activities: query::ListActivitiesHandler::new(
                    organizations.clone(),
                    organizations_read.clone(),
                    activities_read.clone(),
                ),
                get_activity: query::GetActivityHandler::new(
                    organizations.clone(),
                    organizations_read.clone(),
                    activities.clone(),
                    activities_read.clone(),
                ),
                list_sign_ups: query::ListSignUpsHandler::new(
                    organizations.clone(),
                    organizations_read.clone(),
                    activities.clone(),
                    activities_read.clone(),
                ),
                get_sign_up: query::GetSignUpHandler::new(
                    organizations.clone(),
                    activities.clone(),
                    activities_read.clone(),
                ),
                get_me: query::GetMeHandler::new(users),
            },
        }
    }
}
