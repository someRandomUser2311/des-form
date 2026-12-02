//! Content-addressed blob store: every file version a revision refers to, stored
//! once, zstd-compressed, under `blobs/<first 2 hex>/<rest>.zst` in app data.

use std::io;
use std::path::{Path, PathBuf};

/// BLAKE3 hex of some bytes (64 lowercase hex characters).
pub fn hash_bytes(bytes: &[u8]) -> String {
    blake3::hash(bytes).to_hex().to_string()
}

fn valid_hash(hash: &str) -> bool {
    hash.len() == 64
        && hash
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

#[derive(Debug, Clone)]
pub struct BlobStore {
    dir: PathBuf,
}

impl BlobStore {
    pub fn new(dir: impl Into<PathBuf>) -> io::Result<Self> {
        let dir = dir.into();
        std::fs::create_dir_all(&dir)?;
        Ok(Self { dir })
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    fn path(&self, hash: &str) -> io::Result<PathBuf> {
        if !valid_hash(hash) {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "bad blob hash"));
        }
        Ok(self
            .dir
            .join(&hash[..2])
            .join(format!("{}.zst", &hash[2..])))
    }

    pub fn has(&self, hash: &str) -> bool {
        self.path(hash).map(|p| p.is_file()).unwrap_or(false)
    }

    /// Store `bytes` and return their hash.
    pub fn put(&self, bytes: &[u8]) -> io::Result<String> {
        let hash = hash_bytes(bytes);
        self.put_hashed(&hash, bytes)?;
        Ok(hash)
    }

    /// Store `bytes` whose hash the caller already computed. No-op if present.
    pub fn put_hashed(&self, hash: &str, bytes: &[u8]) -> io::Result<()> {
        let path = self.path(hash)?;
        if path.is_file() {
            return Ok(());
        }
        let compressed = zstd::encode_all(bytes, 3)?;
        crate::fsx::write_atomic(&path, &compressed)
    }

    /// Read a blob back, checking its content against the hash.
    pub fn get(&self, hash: &str) -> io::Result<Vec<u8>> {
        let compressed = std::fs::read(self.path(hash)?)?;
        let bytes = zstd::decode_all(compressed.as_slice())?;
        if hash_bytes(&bytes) != hash {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("blob {hash} is corrupt"),
            ));
        }
        Ok(bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_and_dedupe() {
        let dir = tempfile::tempdir().unwrap();
        let blobs = BlobStore::new(dir.path().join("blobs")).unwrap();
        let h = blobs.put(b"body { color: red }").unwrap();
        assert_eq!(h.len(), 64);
        assert!(blobs.has(&h));
        assert_eq!(blobs.put(b"body { color: red }").unwrap(), h);
        assert_eq!(blobs.get(&h).unwrap(), b"body { color: red }");
        assert!(blobs.get("../../etc/passwd").is_err());
        assert!(!blobs.has(&"0".repeat(64)));
    }
}
