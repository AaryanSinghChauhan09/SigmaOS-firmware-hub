//! SigmaOS firmware hub.
//!
//! Catalog of firmware blobs and initramfs pieces per
//! FUTURE_LINUX_BSD_PLAN: every binary firmware artifact (NIC, GPU,
//! Wi-Fi, DSP firmware; initramfs hooks/modules) is registered with
//! provenance (vendor, version, license, source URL) and a SHA-256
//! digest verified before staging into an initramfs or /lib/firmware.
//!
//! This crate is the registry + verification layer; actual firmware
//! loading is done by the kernel/drivers.

#![forbid(unsafe_code)]

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Errors from firmware-hub operations.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum FwError {
    #[error("io error: {0}")]
    Io(String),
    #[error("json error: {0}")]
    Json(String),
    #[error("entry {0} not found")]
    NotFound(String),
    #[error("duplicate entry {0}")]
    Duplicate(String),
    #[error("hash mismatch for {0}: expected {1}, got {2}")]
    HashMismatch(String, String, String),
    #[error("invalid name {0:?}")]
    BadName(String),
}

/// Kind of firmware artifact.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FwKind {
    /// Device firmware blob (NIC/GPU/Wi-Fi/DSP).
    Blob,
    /// Initramfs hook script or module.
    Initramfs,
    /// Kernel module (.ko).
    Kmod,
    /// Bootloader component.
    Boot,
}

/// One catalog entry.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct FwEntry {
    /// Unique entry id (filename-safe).
    pub id: String,
    pub kind: FwKind,
    /// Vendor/chip name.
    pub vendor: String,
    /// Firmware version string.
    pub version: String,
    /// License id (e.g. "linux-firmware", "MIT").
    pub license: String,
    /// Provenance URL.
    #[serde(default)]
    pub source_url: String,
    /// SHA-256 hex digest of the artifact bytes.
    pub sha256: String,
    /// Size in bytes.
    pub size: u64,
    /// Unix timestamp of registration.
    pub registered_unix: u64,
}

/// Valid id: alnum, `.`, `_`, `-`; no slashes.
fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

/// The firmware registry.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct FwHub {
    #[serde(default)]
    pub entries: BTreeMap<String, FwEntry>,
}

/// Hex SHA-256 of bytes.
pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(bytes);
    let d = h.finalize();
    d.iter().map(|b| format!("{:02x}", b)).collect()
}

impl FwHub {
    /// Register an entry; id must be unique and valid.
    pub fn register(&mut self, e: FwEntry) -> Result<(), FwError> {
        if !valid_id(&e.id) {
            return Err(FwError::BadName(e.id.clone()));
        }
        if self.entries.contains_key(&e.id) {
            return Err(FwError::Duplicate(e.id));
        }
        self.entries.insert(e.id.clone(), e);
        Ok(())
    }

    /// Verify artifact bytes against a registered entry and return
    /// the entry on success.
    pub fn verify(&self, id: &str, bytes: &[u8]) -> Result<&FwEntry, FwError> {
        let e = self
            .entries
            .get(id)
            .ok_or_else(|| FwError::NotFound(id.into()))?;
        let actual = sha256_hex(bytes);
        if actual != e.sha256 {
            return Err(FwError::HashMismatch(id.into(), e.sha256.clone(), actual));
        }
        Ok(e)
    }

    /// Stage a verified artifact into `dest_dir/<id>` atomically.
    pub fn stage(&self, id: &str, bytes: &[u8], dest_dir: &Path) -> Result<PathBuf, FwError> {
        self.verify(id, bytes)?;
        std::fs::create_dir_all(dest_dir).map_err(|e| FwError::Io(e.to_string()))?;
        let path = dest_dir.join(id);
        let tmp = dest_dir.join(format!("{}.tmp", id));
        std::fs::write(&tmp, bytes).map_err(|e| FwError::Io(e.to_string()))?;
        std::fs::rename(&tmp, &path).map_err(|e| FwError::Io(e.to_string()))?;
        Ok(path)
    }

    /// Entries of a kind.
    pub fn by_kind(&self, kind: FwKind) -> Vec<&FwEntry> {
        self.entries.values().filter(|e| e.kind == kind).collect()
    }

    /// Search vendor/name substring.
    pub fn search(&self, q: &str) -> Vec<&FwEntry> {
        let q = q.to_lowercase();
        self.entries
            .values()
            .filter(|e| e.id.to_lowercase().contains(&q) || e.vendor.to_lowercase().contains(&q))
            .collect()
    }

    /// Remove an entry.
    pub fn remove(&mut self, id: &str) -> Result<(), FwError> {
        self.entries
            .remove(id)
            .map(|_| ())
            .ok_or_else(|| FwError::NotFound(id.into()))
    }

    /// Save index atomically.
    pub fn save(&self, path: &Path) -> Result<(), FwError> {
        let tmp = path.with_extension("tmp");
        let text = serde_json::to_string_pretty(self).map_err(|e| FwError::Json(e.to_string()))?;
        std::fs::write(&tmp, text).map_err(|e| FwError::Io(e.to_string()))?;
        std::fs::rename(&tmp, path).map_err(|e| FwError::Io(e.to_string()))?;
        Ok(())
    }

    /// Load index; missing file yields empty hub.
    pub fn load(path: &Path) -> Result<Self, FwError> {
        match std::fs::read_to_string(path) {
            Ok(t) => serde_json::from_str(&t).map_err(|e| FwError::Json(e.to_string())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(FwError::Io(e.to_string())),
        }
    }

    /// Default index path.
    pub fn default_path() -> Option<PathBuf> {
        std::env::var("XDG_DATA_HOME")
            .ok()
            .map(PathBuf::from)
            .or_else(|| {
                std::env::var("HOME")
                    .ok()
                    .map(|h| PathBuf::from(h).join(".local/share"))
            })
            .map(|d| d.join("sigmaos/firmware-hub.json"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: &str, bytes: &[u8]) -> FwEntry {
        FwEntry {
            id: id.into(),
            kind: FwKind::Blob,
            vendor: "test".into(),
            version: "1.0".into(),
            license: "MIT".into(),
            source_url: String::new(),
            sha256: sha256_hex(bytes),
            size: bytes.len() as u64,
            registered_unix: 1,
        }
    }

    #[test]
    fn register_and_verify() {
        let mut h = FwHub::default();
        h.register(entry("nic-fw", b"fwbytes")).unwrap();
        assert!(h.verify("nic-fw", b"fwbytes").is_ok());
        assert!(matches!(
            h.verify("nic-fw", b"wrong"),
            Err(FwError::HashMismatch(..))
        ));
        assert!(matches!(h.verify("nope", b"x"), Err(FwError::NotFound(_))));
    }

    #[test]
    fn duplicate_and_bad_id() {
        let mut h = FwHub::default();
        h.register(entry("a", b"1")).unwrap();
        assert!(matches!(
            h.register(entry("a", b"2")),
            Err(FwError::Duplicate(_))
        ));
        assert!(matches!(
            h.register(entry("bad/id", b"3")),
            Err(FwError::BadName(_))
        ));
    }

    #[test]
    fn stage_writes_verified_file() {
        let dir = tempfile::tempdir().unwrap();
        let mut h = FwHub::default();
        h.register(entry("kmod-x", b"module")).unwrap();
        let p = h.stage("kmod-x", b"module", dir.path()).unwrap();
        assert!(p.exists());
        assert_eq!(std::fs::read(&p).unwrap(), b"module");
        // corrupted bytes never reach disk
        assert!(h.stage("kmod-x", b"evil", dir.path()).is_err());
        assert_eq!(std::fs::read(&p).unwrap(), b"module");
    }

    #[test]
    fn by_kind_and_search() {
        let mut h = FwHub::default();
        let mut e = entry("gpu-fw", b"g");
        e.kind = FwKind::Blob;
        h.register(e).unwrap();
        let mut k = entry("hook-foo", b"h");
        k.kind = FwKind::Initramfs;
        h.register(k).unwrap();
        assert_eq!(h.by_kind(FwKind::Initramfs).len(), 1);
        assert_eq!(h.search("gpu").len(), 1);
    }

    #[test]
    fn save_load_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("fw.json");
        let mut h = FwHub::default();
        h.register(entry("a", b"1")).unwrap();
        h.save(&path).unwrap();
        let loaded = FwHub::load(&path).unwrap();
        assert_eq!(loaded.entries.len(), 1);
        assert!(!path.with_extension("tmp").exists());
    }

    #[test]
    fn remove_entry() {
        let mut h = FwHub::default();
        h.register(entry("a", b"1")).unwrap();
        h.register(entry("b", b"2")).unwrap();
        assert_eq!(h.entries.len(), 2);
        h.remove("a").unwrap();
        assert_eq!(h.entries.len(), 1);
        assert!(h.entries.contains_key("b"));
        assert!(matches!(h.remove("a"), Err(FwError::NotFound(_))));
    }

    #[test]
    fn load_missing_file_returns_empty() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nonexistent.json");
        let h = FwHub::load(&path).unwrap();
        assert!(h.entries.is_empty());
    }

    #[test]
    fn load_invalid_json_fails() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("bad.json");
        std::fs::write(&path, "not json").unwrap();
        assert!(FwHub::load(&path).is_err());
    }

    #[test]
    fn verify_wrong_hash_fails() {
        let mut h = FwHub::default();
        h.register(entry("fw", b"correct")).unwrap();
        // Verify with wrong bytes
        assert!(matches!(
            h.verify("fw", b"wrong"),
            Err(FwError::HashMismatch(_, _, _))
        ));
        // Verify with correct bytes
        assert!(h.verify("fw", b"correct").is_ok());
    }

    #[test]
    fn verify_nonexistent_id_fails() {
        let h = FwHub::default();
        assert!(matches!(
            h.verify("nonexistent", b"data"),
            Err(FwError::NotFound(_))
        ));
    }

    #[test]
    fn stage_to_nested_directory() {
        let dir = tempfile::tempdir().unwrap();
        let nested = dir.path().join("nested/deep/path");
        let mut h = FwHub::default();
        h.register(entry("fw", b"data")).unwrap();
        let p = h.stage("fw", b"data", &nested).unwrap();
        assert!(p.exists());
        assert_eq!(std::fs::read(&p).unwrap(), b"data");
    }

    #[test]
    fn search_empty_query_matches_all() {
        let mut h = FwHub::default();
        h.register(entry("fw1", b"1")).unwrap();
        h.register(entry("fw2", b"2")).unwrap();
        let results = h.search("");
        assert_eq!(results.len(), 2);
    }

    #[test]
    fn search_case_insensitive() {
        let mut h = FwHub::default();
        let mut e = entry("GPU-Firmware", b"data");
        e.vendor = "AMD".into();
        h.register(e).unwrap();
        // Search should be case-insensitive
        assert_eq!(h.search("gpu").len(), 1);
        assert_eq!(h.search("AMD").len(), 1);
        assert_eq!(h.search("amd").len(), 1);
    }

    #[test]
    fn all_fwkind_variants() {
        let mut h = FwHub::default();
        for kind in [FwKind::Blob, FwKind::Initramfs, FwKind::Kmod, FwKind::Boot] {
            let mut e = entry(&format!("fw-{}", kind_str(&kind)), b"data");
            e.kind = kind;
            h.register(e).unwrap();
        }
        assert_eq!(h.by_kind(FwKind::Blob).len(), 1);
        assert_eq!(h.by_kind(FwKind::Initramfs).len(), 1);
        assert_eq!(h.by_kind(FwKind::Kmod).len(), 1);
        assert_eq!(h.by_kind(FwKind::Boot).len(), 1);
    }

    #[test]
    fn entry_metadata_preserved() {
        let mut h = FwHub::default();
        let e = FwEntry {
            id: "test-fw".into(),
            kind: FwKind::Blob,
            vendor: "TestVendor".into(),
            version: "2.0".into(),
            license: "GPL-3.0".into(),
            source_url: "https://example.com/fw".into(),
            sha256: sha256_hex(b"data"),
            size: 4,
            registered_unix: 1234567890,
        };
        h.register(e.clone()).unwrap();
        let stored = &h.entries["test-fw"];
        assert_eq!(stored.vendor, "TestVendor");
        assert_eq!(stored.version, "2.0");
        assert_eq!(stored.license, "GPL-3.0");
        assert_eq!(stored.source_url, "https://example.com/fw");
        assert_eq!(stored.size, 4);
        assert_eq!(stored.registered_unix, 1234567890);
    }

    #[test]
    fn id_validation_edge_cases() {
        let mut h = FwHub::default();
        // Valid IDs
        assert!(h.register(entry("valid-id_1.0", b"d")).is_ok());
        assert!(h.register(entry("UPPERCASE", b"d")).is_ok());
        assert!(h.register(entry("with.dots", b"d")).is_ok());
        // Invalid IDs
        assert!(matches!(
            h.register(entry("", b"d")),
            Err(FwError::BadName(_))
        ));
        assert!(matches!(
            h.register(entry("has/slash", b"d")),
            Err(FwError::BadName(_))
        ));
        assert!(matches!(
            h.register(entry("has space", b"d")),
            Err(FwError::BadName(_))
        ));
        assert!(matches!(
            h.register(entry("has@symbol", b"d")),
            Err(FwError::BadName(_))
        ));
    }

    #[test]
    fn stage_overwrites_existing() {
        let dir = tempfile::tempdir().unwrap();
        let mut h = FwHub::default();
        h.register(entry("fw", b"v1")).unwrap();
        let p1 = h.stage("fw", b"v1", dir.path()).unwrap();
        assert_eq!(std::fs::read(&p1).unwrap(), b"v1");
        // Update entry with new hash
        let mut e = entry("fw", b"v2");
        e.sha256 = sha256_hex(b"v2");
        h.entries.insert("fw".into(), e);
        let p2 = h.stage("fw", b"v2", dir.path()).unwrap();
        assert_eq!(std::fs::read(&p2).unwrap(), b"v2");
        assert_eq!(p1, p2); // Same path
    }

    #[test]
    fn search_by_vendor() {
        let mut h = FwHub::default();
        let mut e1 = entry("fw1", b"d1");
        e1.vendor = "NVIDIA".into();
        h.register(e1).unwrap();
        let mut e2 = entry("fw2", b"d2");
        e2.vendor = "AMD".into();
        h.register(e2).unwrap();
        assert_eq!(h.search("nvidia").len(), 1);
        assert_eq!(h.search("amd").len(), 1);
        assert_eq!(h.search("intel").len(), 0);
    }

    fn kind_str(k: &FwKind) -> &'static str {
        match k {
            FwKind::Blob => "blob",
            FwKind::Initramfs => "initramfs",
            FwKind::Kmod => "kmod",
            FwKind::Boot => "boot",
        }
    }
}
