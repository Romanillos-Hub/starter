//! Shared libSQL connections, opened once at startup.
//!
//! `libsql::Database::connect()` on a remote database builds a new HTTP
//! client every time, so a `connect()` per operation pays a fresh TCP + TLS
//! handshake to the provider (~0.5 s from a container to Bunny Database,
//! measured 2026-12-04). The hub rule for providers applies: connect once,
//! share across the app (hub-backend `references/database.md`).
//!
//! Why several connections and not one: a connection's plain statements
//! (`query`, `execute`) go through one Hrana stream behind a mutex, so they
//! run one at a time. Several connections, handed out in turn, let that many
//! statements run at once. A transaction (`transaction_with_behavior`) opens
//! its own stream on the connection's HTTP client, so transactions are
//! isolated from each other and from plain statements, and reuse the client's
//! open connections too.
//!
//! On a shared connection never run `BEGIN` / `COMMIT` as statements (use
//! `transaction_with_behavior`), do not read `last_insert_rowid` / `changes`
//! (another task may have run a statement since; use `RETURNING`), take a
//! connection per operation instead of keeping one in a struct, and inside a
//! transaction never wait on a write through another connection: SQLite has
//! one writer, so it waits for the transaction that is waiting for it.
use std::{
    sync::{
        Arc,
        atomic::{AtomicU64, AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};

/// Connections a server keeps: as many plain statements can be in flight at
/// once. Transactions are not limited by it.
pub const DEFAULT_SIZE: usize = 8;

/// A connection handed out again within this time keeps its server stream;
/// after it, the stream is dropped and a new one opened. Well under
/// libsql-server's idle expiry (~10 s).
const REUSE_WITHIN: Duration = Duration::from_secs(3);

#[derive(Clone)]
pub struct LibsqlPool {
    connections: Arc<[libsql::Connection]>,
    /// When each connection was last handed out, in ms since `epoch`.
    handed_out: Arc<[AtomicU64]>,
    epoch: Instant,
    next: Arc<AtomicUsize>,
}

impl LibsqlPool {
    /// Opens `size` connections (at least one) to `db`.
    pub fn open(db: &libsql::Database, size: usize) -> libsql::Result<Self> {
        let connections = (0..size.max(1))
            .map(|_| db.connect())
            .collect::<libsql::Result<Vec<_>>>()?;
        Ok(Self::from_connections(connections))
    }

    /// Shares connections opened elsewhere, e.g. the server's pool handed to
    /// a crate that cannot depend on this one.
    pub fn from_connections(connections: Vec<libsql::Connection>) -> Self {
        assert!(!connections.is_empty(), "a libSQL pool needs a connection");
        Self {
            handed_out: connections.iter().map(|_| AtomicU64::new(0)).collect(),
            connections: connections.into(),
            epoch: Instant::now(),
            next: Arc::default(),
        }
    }

    /// One of the shared connections, in turn, on a server stream that is
    /// still alive.
    ///
    /// `query` leaves the connection's Hrana stream open on the server, which
    /// expires it after ~10 s idle; libsql 0.10 then fails every later call
    /// with `STREAM_EXPIRED` and never recovers. So a connection idle for
    /// `REUSE_WITHIN` gets `reset`: the stream is forgotten locally (no
    /// request) and the next statement opens a new one in the same HTTP
    /// request; the HTTP client and its open TLS connections stay.
    ///
    /// Not on every hand-out: `reset` does not close the stream on the server
    /// (only dropping the last clone of a connection does), so resetting each
    /// time left one open stream per operation until it expired, and under
    /// load libsql-server answered 429 "Timed out while opening database
    /// connection" (test `many_short_operations_do_not_exhaust_the_server`).
    /// Reused within `REUSE_WITHIN`, at most one stream per connection is
    /// left to expire.
    pub async fn conn(&self) -> libsql::Connection {
        let i = self.next.fetch_add(1, Ordering::Relaxed) % self.connections.len();
        let conn = self.connections[i].clone();
        let now = u64::try_from(self.epoch.elapsed().as_millis()).unwrap_or(u64::MAX);
        let before = self.handed_out[i].swap(now, Ordering::Relaxed);
        // Idle since it was last handed out, at least: whatever ran on it
        // since then only makes the stream more recent.
        if Duration::from_millis(now.saturating_sub(before)) >= REUSE_WITHIN {
            conn.reset().await;
        }
        conn
    }

    /// Every connection, to share them with another crate's adapter.
    pub fn connections(&self) -> Vec<libsql::Connection> {
        self.connections.to_vec()
    }
}
