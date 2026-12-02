//! The frontend is embedded from web/dist (see src/main.rs). Two things the
//! embed needs from the build:
//! - the folder must exist, or the crate does not compile. A backend-only
//!   checkout (or `cargo test` before the first `pnpm build`) gets an empty
//!   one, and the server then runs as an API only and says so.
//! - a rebuild when the folder's content changes. Without this, a cached
//!   build could keep serving the previous frontend.
use std::{fs, path::Path};

fn main() {
    let dist = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../web/dist");
    fs::create_dir_all(&dist).expect("create web/dist");
    println!("cargo:rerun-if-changed={}", dist.display());
    watch(&dist);
}

fn watch(dir: &Path) {
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        println!("cargo:rerun-if-changed={}", path.display());
        if path.is_dir() {
            watch(&path);
        }
    }
}
