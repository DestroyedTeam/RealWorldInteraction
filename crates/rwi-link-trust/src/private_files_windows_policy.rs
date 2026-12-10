//! Pure-Rust Windows private-file path, ACL-evidence, and bounded-read policy checks.
//!
//! Compiled and unit-tested on every host OS (macOS, Linux, Windows) so Windows
//! security invariants stay aligned with `rwi-windows::agent_contract` and Unix
//! `private_files.rs` without requiring Win32 FFI in cross-platform tests.
#![cfg_attr(not(windows), allow(dead_code))]
use crate::invalid;
use std::io;

/// `FILE_ALL_ACCESS` (0x001F01FF), `OBJECT_INHERIT_ACE | CONTAINER_INHERIT_ACE` (3),
/// `INHERITED_ACE` (16), and `ACCESS_ALLOWED_ACE_TYPE` (0) from the Win32 ACL contract.
pub(crate) const WIN_FILE_ALL_ACCESS: u32 = 0x001f_01ff;
pub(crate) const WIN_DIR_INHERIT_FLAGS: u8 = 3;
pub(crate) const WIN_INHERITED_ACE_FLAG: u8 = 16;
pub(crate) const WIN_ACCESS_ALLOWED_ACE_TYPE: u8 = 0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum WindowsAclScope {
    Directory,
    #[allow(dead_code)]
    StandaloneFile,
    /// Valid only while the caller retains and re-verifies the protected private
    /// parent directory handle (`Reader::dir`).
    FileInPinnedPrivateDirectory,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct WindowsAclEvidence {
    pub(crate) owner_matches_user: bool,
    pub(crate) ace_sid_matches_user: bool,
    pub(crate) dacl_protected: bool,
    pub(crate) ace_count: u16,
    pub(crate) ace_type: u8,
    pub(crate) ace_flags: u8,
    pub(crate) ace_mask: u32,
}

impl WindowsAclEvidence {
    pub(crate) fn validate(&self, scope: WindowsAclScope) -> io::Result<()> {
        let flags_valid = match scope {
            WindowsAclScope::Directory => {
                self.dacl_protected && self.ace_flags == WIN_DIR_INHERIT_FLAGS
            }
            WindowsAclScope::StandaloneFile => self.dacl_protected && self.ace_flags == 0,
            WindowsAclScope::FileInPinnedPrivateDirectory => {
                (self.dacl_protected && self.ace_flags == 0)
                    || self.ace_flags == WIN_INHERITED_ACE_FLAG
            }
        };
        if !self.owner_matches_user
            || !self.ace_sid_matches_user
            || self.ace_count != 1
            || self.ace_type != WIN_ACCESS_ALLOWED_ACE_TYPE
            || self.ace_mask != WIN_FILE_ALL_ACCESS
            || !flags_valid
        {
            return Err(invalid("trust_windows_acl_not_user_only"));
        }
        Ok(())
    }
}

/// Verifies the variable-length `ACCESS_ALLOWED_ACE` buffer actually covers the
/// entire embedded SID before reading/comparing the SID bytes.
pub(crate) fn validate_ace_size(
    ace_size: u16,
    sid_offset: usize,
    sid_len: usize,
) -> io::Result<()> {
    if sid_len == 0 || usize::from(ace_size) < sid_offset.saturating_add(sid_len) {
        return Err(invalid("trust_windows_acl_invalid"));
    }
    Ok(())
}

/// Validates a single literal Windows path segment; excludes NTFS ADS (`:`),
/// trailing dots/spaces, control chars, wildcards, traversal, and DOS reserved names.
pub(crate) fn validate_private_name(name: &str) -> io::Result<()> {
    let stem = name
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end_matches(' ')
        .to_ascii_uppercase();
    let reserved = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "CLOCK$")
        || ["COM", "LPT"].iter().any(|prefix| {
            stem.strip_prefix(prefix).is_some_and(|tail| {
                matches!(
                    tail,
                    "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
                )
            })
        });
    if name.is_empty()
        || name.encode_utf16().count() > 240
        || matches!(name, "." | "..")
        || name.ends_with(['.', ' '])
        || name
            .chars()
            .any(|c| c.is_control() || "\\/:<>\"|?*".contains(c))
        || reserved
    {
        return Err(invalid("trust_windows_private_name_invalid"));
    }
    Ok(())
}

/// Validates a local drive-absolute DOS path (`X:\...`). Rejects UNC/device
/// prefixes, relative paths, traversal, NTFS ADS, trailing dots/spaces, DOS
/// reserved device names, excessive UTF-16 length (>32700), and depth (>64).
pub(crate) fn validate_local_dos_path(path: &str) -> io::Result<String> {
    let bytes = path.as_bytes();
    if path.encode_utf16().count() > 32700
        || bytes.len() < 4
        || !bytes[0].is_ascii_alphabetic()
        || &bytes[1..3] != b":\\"
        || path.ends_with('\\')
        || path[3..].split('\\').count() > 64
    {
        return Err(invalid("trust_windows_local_dos_path_required"));
    }
    for name in path[3..].split('\\') {
        validate_private_name(name)?;
    }
    Ok(path.to_owned())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct FileIdentitySnapshot {
    pub(crate) size: u64,
    pub(crate) mtime_high: u32,
    pub(crate) mtime_low: u32,
    pub(crate) volume_serial: u32,
    pub(crate) index_high: u32,
    pub(crate) index_low: u32,
    pub(crate) nlink: u32,
}

/// Mirrors Unix `private_files.rs` bounded-read TOCTOU invariants: rejects empty
/// files, oversize files, multi-link files, or any metadata drift across the read.
pub(crate) fn validate_bounded_read(
    before: &FileIdentitySnapshot,
    after: &FileIdentitySnapshot,
    read_len: usize,
    cap: usize,
) -> io::Result<()> {
    if before.size == 0 || before.size > cap as u64 {
        return Err(invalid("trust_file_empty_or_oversize"));
    }
    if read_len > cap
        || read_len as u64 != before.size
        || before.nlink != 1
        || after.nlink != 1
        || before != after
    {
        return Err(invalid("trust_file_changed_during_bounded_read"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn valid_dir_acl() -> WindowsAclEvidence {
        WindowsAclEvidence {
            owner_matches_user: true,
            ace_sid_matches_user: true,
            dacl_protected: true,
            ace_count: 1,
            ace_type: WIN_ACCESS_ALLOWED_ACE_TYPE,
            ace_flags: WIN_DIR_INHERIT_FLAGS,
            ace_mask: WIN_FILE_ALL_ACCESS,
        }
    }

    fn valid_snapshot(size: u64) -> FileIdentitySnapshot {
        FileIdentitySnapshot {
            size,
            mtime_high: 31291000,
            mtime_low: 420001,
            volume_serial: 0xABCD_1234,
            index_high: 0,
            index_low: 99123,
            nlink: 1,
        }
    }

    #[test]
    fn local_dos_path_accepts_valid_private_paths() {
        assert!(
            validate_local_dos_path(
                r"C:\Users\vince\AppData\Local\RealWorldInteraction\client-v1\profile.json"
            )
            .is_ok()
        );
        assert!(validate_local_dos_path(r"D:\private\ca.der").is_ok());
    }

    #[test]
    fn local_dos_path_rejects_ads_unc_traversal_reserved_and_limits() {
        let bad = [
            r"\\server\share\profile.json",
            r"\\?\C:\Users\vince\profile.json",
            r"\\.\C:\Users\vince\profile.json",
            r"relative\profile.json",
            r"C:profile.json",
            r"C:/Users/vince/profile.json",
            r"C:\Users\vince\",
            r"C:\Users\..\vince\profile.json",
            r"C:\Users\.\vince\profile.json",
            r"C:\Users\vince\profile.json:hidden",
            r"C:\Users\vince\profile.json.",
            r"C:\Users\vince\profile.json ",
            "C:\\Users\\vince\\bad\x01name",
            r"C:\Users\vince\CON",
            r"C:\Users\vince\nul.txt",
            r"C:\Users\vince\PRN .json",
            r"C:\Users\vince\AUX",
            r"C:\Users\vince\CLOCK$",
            r"C:\Users\vince\COM1",
            r"C:\Users\vince\LPT9.der",
            r"C:\Users\vince\COM¹",
            r"C:\Users\vince\a*b",
            r"C:\Users\vince\a?b",
            r"C:\Users\vince\a<b",
        ];
        for path in bad {
            assert!(
                validate_local_dos_path(path).is_err(),
                "expected invalid path to be rejected: {path:?}"
            );
        }
        // Segment length > 240 UTF-16 code units
        let long_seg = format!(r"C:\{}", "a".repeat(241));
        assert!(validate_local_dos_path(&long_seg).is_err());
        // Depth > 64 segments
        let deep = format!(r"C:\{}", vec!["d"; 65].join(r"\"));
        assert!(validate_local_dos_path(&deep).is_err());
        // Total UTF-16 length > 32700 (even with <=64 segments of <=240? check boundary via 200x165 > 32700)
        let huge = format!(r"C:\{}", vec!["x".repeat(200); 165].join(r"\"));
        assert!(validate_local_dos_path(&huge).is_err());
    }

    #[test]
    fn acl_evidence_validates_strict_scopes_and_rejects_violations() {
        let dir = valid_dir_acl();
        assert!(dir.validate(WindowsAclScope::Directory).is_ok());

        // Standalone file requires protected + flags == 0
        let standalone = WindowsAclEvidence {
            ace_flags: 0,
            ..dir
        };
        assert!(standalone.validate(WindowsAclScope::StandaloneFile).is_ok());
        assert!(
            standalone
                .validate(WindowsAclScope::FileInPinnedPrivateDirectory)
                .is_ok()
        );

        // Inherited file inside pinned private dir accepts flags == INHERITED_ACE (16)
        let inherited = WindowsAclEvidence {
            dacl_protected: false,
            ace_flags: WIN_INHERITED_ACE_FLAG,
            ..dir
        };
        assert!(
            inherited
                .validate(WindowsAclScope::FileInPinnedPrivateDirectory)
                .is_ok()
        );
        assert!(inherited.validate(WindowsAclScope::StandaloneFile).is_err());
        assert!(inherited.validate(WindowsAclScope::Directory).is_err());

        // Reject unprotected directory, multi-ACE, wrong type, wrong flags, wrong/zero mask, SID mismatch
        assert!(
            WindowsAclEvidence {
                dacl_protected: false,
                ..dir
            }
            .validate(WindowsAclScope::Directory)
            .is_err()
        );
        assert!(
            WindowsAclEvidence {
                ace_count: 2,
                ..dir
            }
            .validate(WindowsAclScope::Directory)
            .is_err()
        );
        assert!(
            WindowsAclEvidence {
                ace_type: 1, // ACCESS_DENIED_ACE_TYPE
                ..dir
            }
            .validate(WindowsAclScope::Directory)
            .is_err()
        );
        assert!(
            WindowsAclEvidence {
                ace_flags: 1, // missing CONTAINER_INHERIT_ACE
                ..dir
            }
            .validate(WindowsAclScope::Directory)
            .is_err()
        );
        assert!(
            WindowsAclEvidence { ace_mask: 0, ..dir }
                .validate(WindowsAclScope::Directory)
                .is_err()
        );
        assert!(
            WindowsAclEvidence {
                ace_mask: 0x0012_0089, // read-only mask, not FILE_ALL_ACCESS
                ..dir
            }
            .validate(WindowsAclScope::Directory)
            .is_err()
        );
        assert!(
            WindowsAclEvidence {
                owner_matches_user: false,
                ..dir
            }
            .validate(WindowsAclScope::Directory)
            .is_err()
        );
        assert!(
            WindowsAclEvidence {
                ace_sid_matches_user: false,
                ..dir
            }
            .validate(WindowsAclScope::Directory)
            .is_err()
        );
    }

    #[test]
    fn ace_size_bounds_reject_truncated_or_empty_sid() {
        assert!(validate_ace_size(36, 8, 28).is_ok());
        assert!(validate_ace_size(40, 8, 28).is_ok());
        assert!(validate_ace_size(35, 8, 28).is_err());
        assert!(validate_ace_size(12, 8, 0).is_err());
    }

    #[test]
    fn bounded_read_rejects_empty_oversize_multilink_and_midread_mutation() {
        let s = valid_snapshot(128);
        assert!(validate_bounded_read(&s, &s, 128, 4096).is_ok());
        // Empty file rejected
        let empty = valid_snapshot(0);
        assert!(validate_bounded_read(&empty, &empty, 0, 4096).is_err());
        // Oversize rejected
        assert!(validate_bounded_read(&s, &s, 128, 64).is_err());
        // Partial read rejected
        assert!(validate_bounded_read(&s, &s, 127, 4096).is_err());
        // Multi-link rejected
        let linked = FileIdentitySnapshot { nlink: 2, ..s };
        assert!(validate_bounded_read(&linked, &linked, 128, 4096).is_err());
        // Mid-read mtime drift rejected
        let drifted = FileIdentitySnapshot {
            mtime_low: s.mtime_low + 1,
            ..s
        };
        assert!(validate_bounded_read(&s, &drifted, 128, 4096).is_err());
        // Mid-read file index/volume change rejected
        let swapped = FileIdentitySnapshot {
            index_low: s.index_low + 1,
            ..s
        };
        assert!(validate_bounded_read(&s, &swapped, 128, 4096).is_err());
    }
}
