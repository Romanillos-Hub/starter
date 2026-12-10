//! Ports: every way a request ENTERS. A port is a thin translator and makes
//! no decisions: authenticate and build the `Actor`, turn the input into a
//! command or query (value objects are built here, which is where bad input
//! is rejected), call `Application`, turn the result or error into the
//! transport's output. This crate cannot depend on the adapter crate or a
//! database driver (see Cargo.toml).
pub mod event;
pub mod http;
// kind:site:begin
pub mod site;
// kind:site:end
