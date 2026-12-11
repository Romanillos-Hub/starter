//! Randomness: the operating system's CSPRNG (`getrandom`), where refresh
//! tokens come from.
use app::random_bytes::RandomBytes;

/// The operating system's CSPRNG.
pub struct RandomBytesOs;

impl RandomBytes for RandomBytesOs {
    fn fill(&self, buf: &mut [u8]) {
        getrandom::fill(buf).expect("the OS random source is unavailable");
    }
}
