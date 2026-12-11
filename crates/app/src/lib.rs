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
    file::FileRepository,
    identity::{RefreshStore, UserStore},
    note::NoteRepository,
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
    pub get_me: query::GetMeHandler,
}

/// What the application is built over: the outputs the adapters provide.
pub struct Outputs {
    pub notes: Arc<dyn NoteRepository>,
    pub note_read: Arc<dyn query::NoteReadModel>,
    pub files: Arc<dyn FileRepository>,
    pub file_read: Arc<dyn query::FileReadModel>,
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
    pub fn new(out: Outputs) -> Self {
        let Outputs {
            notes,
            note_read,
            files,
            file_read,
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
                get_me: query::GetMeHandler::new(users),
            },
        }
    }
}
