//! The use cases, one test file per command and query (mirroring `src/`),
//! each run through `Application` over the memory adapters.
//!
//! They live here and not in a `#[cfg(test)] mod tests` next to each file:
//! the adapter crate depends on app, and a unit test builds a second copy
//! of app whose traits the memory adapters do not implement. An integration
//! test links the same app the adapters do.
mod command;
mod memory_application;
mod query;
