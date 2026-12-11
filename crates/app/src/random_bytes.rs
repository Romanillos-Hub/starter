//! The randomness port: where refresh tokens come from
//! (`adapter::random_bytes_os`; a fixed sequence in tests).
pub trait RandomBytes: Send + Sync {
    fn fill(&self, buf: &mut [u8]);
}
