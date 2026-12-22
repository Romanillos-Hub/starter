//! Identity: who the users are and which roles they hold, and the refresh
//! tokens of their logins. Lighter than a core aggregate on purpose: no
//! update closure, no events; authentication is where CQRS does not fit.
//! Other aggregates never use these types: they read `sub` and `roles` from
//! a verified access token (`common::auth`). One file per concept; `user.rs`
//! has a `factory` but no `update`: nothing changes a user yet.
mod email;
mod error;
mod locale;
mod plain_password;
mod refresh_token;
mod repository;
mod role_name;
mod user;

pub use self::{
    email::Email,
    error::IdentityError,
    locale::Locale,
    plain_password::PlainPassword,
    refresh_token::{Consumed, NextRefreshToken, RefreshRecord},
    repository::*,
    role_name::RoleName,
    user::User,
};
