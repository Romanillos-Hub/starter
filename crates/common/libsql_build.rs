//! Embeds `db/migration/sqlite/*.sql` for the libSQL migration runner
//! (`libsql_migrate.rs`), the way `sqlx::migrate!` embeds them
//! for the sqlx backends: the binary carries its schema and needs nothing
//! on disk at runtime.
//!
//! libSQL speaks SQLite's SQL, so it reuses the SQLite migrations: there is
//! no third folder. Only `DIR` differs between the copies of this file.
use std::{env, fmt::Write as _, fs, path::Path};

const DIR: &str = "../../db/migration/sqlite";

fn main() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join(DIR);
    // The directory itself: adding or removing a file changes its mtime.
    println!("cargo:rerun-if-changed={}", dir.display());

    let mut files: Vec<(i64, String, std::path::PathBuf)> = Vec::new();
    for entry in fs::read_dir(&dir).expect("read the migrations directory") {
        let path = entry.expect("read a migrations entry").path();
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let Some(stem) = name.strip_suffix(".sql") else {
            continue;
        };
        println!("cargo:rerun-if-changed={}", path.display());
        // Same naming rule as sqlx: <version>_<description>.sql, and the
        // description is the rest with `_` read as a space.
        let (version, description) = stem
            .split_once('_')
            .unwrap_or_else(|| panic!("{name}: expected <version>_<description>.sql"));
        let version: i64 = version
            .parse()
            .unwrap_or_else(|_| panic!("{name}: the version must be a number"));
        files.push((version, description.replace('_', " "), path));
    }
    files.sort_by_key(|(version, _, _)| *version);
    for pair in files.windows(2) {
        assert!(
            pair[0].0 != pair[1].0,
            "two migrations share version {}",
            pair[0].0
        );
    }

    let mut out = String::from("&[\n");
    for (version, description, path) in &files {
        writeln!(
            out,
            "    Migration {{ version: {version}, description: {description:?}, sql: include_str!({:?}) }},",
            path.display().to_string()
        )
        .unwrap();
    }
    out.push_str("]\n");
    let target = Path::new(&env::var("OUT_DIR").unwrap()).join("libsql_migrations.rs");
    fs::write(target, out).expect("write the embedded migrations list");
}
