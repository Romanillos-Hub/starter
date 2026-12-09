//! Ports: every way a request ENTERS the context. A port is a thin
//! translator and makes no decisions: authenticate and build the `Actor`,
//! turn the input into a command or query (value objects are built here,
//! which is where bad input is rejected), call `Application`, turn the
//! result or error into the transport's output. Ports never import
//! `adapters` or `sqlx`.
pub mod events;
pub mod http;
