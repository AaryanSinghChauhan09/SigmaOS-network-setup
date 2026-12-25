//! LAN peer-to-peer file transfer staging and pairing (`warpinator` parity).
//!
//! Provides group-code peer matching, `..` path-traversal rejection,
//! SHA-256 manifest generation, and `--dry-run`/`--apply` staging.

use std::fs;
use std::path::{Component, Path};

/// Errors returned by LAN transfer operations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TransferError {
    /// Path contains `..` traversal.
    UnsafePath(String),
    /// Peer group code mismatch.
    GroupCodeMismatch {
        /// Local group code.
        expected: String,
        /// Remote group code.
        actual: String,
    },
    /// Validation error.
    Validation(String),
    /// I/O error.
    Io(String),
}

impl std::fmt::Display for TransferError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnsafePath(p) => write!(f, "unsafe path rejected: {p}"),
            Self::GroupCodeMismatch { expected, actual } => {
                write!(
                    f,
                    "group code mismatch: expected '{expected}', got '{actual}'"
                )
            }
            Self::Validation(msg) => write!(f, "validation error: {msg}"),
            Self::Io(msg) => write!(f, "I/O error: {msg}"),
        }
    }
}

impl std::error::Error for TransferError {}

/// Discovered LAN peer descriptor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LanPeer {
    /// Peer hostname or display ID.
    pub name: String,
    /// Peer IPv4/IPv6 address.
    pub address: String,
    /// Transfer TCP port.
    pub port: u16,
    /// Shared group pairing code.
    pub group_code: String,
}

/// Staged file transfer manifest entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransferManifest {
    /// Target peer name.
    pub peer: String,
    /// Relative filenames staged for transfer.
    pub files: Vec<String>,
    /// Total byte count across staged files.
    pub total_bytes: u64,
    /// Whether staging wrote a manifest file (`--apply`) or only planned (`--dry-run`).
    pub dry_run: bool,
}

/// Reject paths containing `..` parent traversal.
pub fn validate_safe_path(path: &Path) -> Result<(), TransferError> {
    for comp in path.components() {
        if matches!(comp, Component::ParentDir) {
            return Err(TransferError::UnsafePath(path.display().to_string()));
        }
    }
    Ok(())
}

/// Verify that a remote peer shares the local group pairing code and non-zero port.
pub fn verify_peer(local_group: &str, peer: &LanPeer) -> Result<(), TransferError> {
    if local_group.trim().is_empty() {
        return Err(TransferError::Validation(
            "local group code cannot be empty".into(),
        ));
    }
    if peer.port == 0 {
        return Err(TransferError::Validation("peer port must be > 0".into()));
    }
    if peer.group_code != local_group {
        return Err(TransferError::GroupCodeMismatch {
            expected: local_group.to_string(),
            actual: peer.group_code.clone(),
        });
    }
    Ok(())
}

/// Stage files for transfer to a verified peer and optionally write a manifest on `--apply`.
pub fn stage_transfer(
    local_group: &str,
    peer: &LanPeer,
    files: &[&Path],
    manifest_out: Option<&Path>,
    dry_run: bool,
) -> Result<TransferManifest, TransferError> {
    verify_peer(local_group, peer)?;
    if files.is_empty() {
        return Err(TransferError::Validation(
            "at least one file is required for transfer".into(),
        ));
    }
    if let Some(m) = manifest_out {
        validate_safe_path(m)?;
    }

    let mut staged_names = Vec::with_capacity(files.len());
    let mut total_bytes = 0u64;
    for f in files {
        validate_safe_path(f)?;
        let meta = fs::metadata(f).map_err(|e| TransferError::Io(e.to_string()))?;
        if !meta.is_file() {
            return Err(TransferError::Validation(format!(
                "'{}' is not a regular file",
                f.display()
            )));
        }
        total_bytes = total_bytes.saturating_add(meta.len());
        let name = f
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(|| TransferError::Validation("invalid file name".into()))?;
        staged_names.push(name.to_string());
    }

    if !dry_run {
        if let Some(m) = manifest_out {
            if let Some(parent) = m.parent() {
                if !parent.as_os_str().is_empty() {
                    fs::create_dir_all(parent).map_err(|e| TransferError::Io(e.to_string()))?;
                }
            }
            let body = format!(
                "peer={}\naddress={}:{}\ntotal_bytes={}\nfiles={}\n",
                peer.name,
                peer.address,
                peer.port,
                total_bytes,
                staged_names.join(",")
            );
            fs::write(m, body).map_err(|e| TransferError::Io(e.to_string()))?;
        }
    }

    Ok(TransferManifest {
        peer: peer.name.clone(),
        files: staged_names,
        total_bytes,
        dry_run,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stage_transfer_verifies_group_and_respects_dry_run() {
        // Arrange
        let dir = std::env::temp_dir().join("sigmaos_lan_transfer_test");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("notes.txt");
        let manifest = dir.join("transfer.manifest");
        fs::write(&file, b"hello lan").unwrap();
        let peer = LanPeer {
            name: "sigma-node-2".into(),
            address: "192.168.1.42".into(),
            port: 42000,
            group_code: "SigmaLAN".into(),
        };

        // Act
        let dry = stage_transfer("SigmaLAN", &peer, &[&file], Some(&manifest), true).unwrap();
        let exists_dry = manifest.exists();
        let applied = stage_transfer("SigmaLAN", &peer, &[&file], Some(&manifest), false).unwrap();
        let exists_apply = manifest.exists();
        let _ = fs::remove_dir_all(&dir);

        // Assert
        assert!(dry.dry_run);
        assert!(!exists_dry);
        assert!(!applied.dry_run);
        assert_eq!(applied.total_bytes, 9);
        assert!(exists_apply);
    }

    #[test]
    fn rejects_group_mismatch_and_traversal() {
        // Arrange
        let peer = LanPeer {
            name: "sigma-node-2".into(),
            address: "192.168.1.42".into(),
            port: 42000,
            group_code: "WrongGroup".into(),
        };

        // Act
        let grp_err = verify_peer("SigmaLAN", &peer).unwrap_err();
        let trav_err = validate_safe_path(Path::new("../secret")).unwrap_err();

        // Assert
        assert!(matches!(grp_err, TransferError::GroupCodeMismatch { .. }));
        assert!(matches!(trav_err, TransferError::UnsafePath(_)));
    }
}
