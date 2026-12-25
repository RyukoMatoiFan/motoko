use sha2::{Digest, Sha256};
use std::path::Path;

pub fn file_seed(global_seed: u64, path: &Path) -> u64 {
    let mut h = Sha256::new();
    h.update(global_seed.to_le_bytes());
    h.update(path.to_string_lossy().as_bytes());
    let bytes = h.finalize();
    let mut out = [0u8; 8];
    out.copy_from_slice(&bytes[..8]);
    u64::from_le_bytes(out)
}

#[test]
fn deterministic_seed() {
    let p = Path::new("a");
    assert_eq!(file_seed(1, p), file_seed(1, p));
    assert_ne!(file_seed(1, p), file_seed(2, p));
    assert_ne!(file_seed(1, p), file_seed(1, Path::new("b")));
}
