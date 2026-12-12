//! Windows native HANDLE + SID/ACL private-file reader for host `rwi-mcp` profiles
//! and client mTLS identities.
//!
//! Architecture boundary invariant: `rwi-link-trust`'s Windows target dependency is
//! strictly limited to Win32 file/HANDLE/SID/ACL verification (mirroring Unix `libc`
//! `openat(O_NOFOLLOW)` + owner/`0o077` checks). Never add `Win32_UI`, windowing,
//! input, or desktop FFI to `rwi-link-trust`; path/ACL rules stay aligned with
//! `rwi-windows::agent_contract`.
use crate::{
    invalid,
    private_files_windows_policy::{
        FileIdentitySnapshot, WindowsAclEvidence, WindowsAclScope, validate_ace_size,
        validate_bounded_read, validate_local_dos_path,
    },
};
use std::{
    ffi::c_void,
    fs::File,
    io::{self, Read},
    mem::{offset_of, size_of},
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    path::{Path, PathBuf},
};
use windows::{
    Win32::{
        Foundation::{CloseHandle, GENERIC_READ, HANDLE, HLOCAL, LocalFree, MAX_PATH},
        Security::Authorization::{GetSecurityInfo, SE_FILE_OBJECT},
        Security::{
            ACCESS_ALLOWED_ACE, ACE_HEADER, CopySid, DACL_SECURITY_INFORMATION, EqualSid, GetAce,
            GetLengthSid, GetSecurityDescriptorControl, GetTokenInformation, IsValidAcl,
            IsValidSid, OWNER_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, PSID, SE_DACL_PROTECTED,
            TOKEN_QUERY, TOKEN_USER, TokenUser,
        },
        Storage::FileSystem::{
            BY_HANDLE_FILE_INFORMATION, CreateFileW, FILE_ATTRIBUTE_DIRECTORY,
            FILE_ATTRIBUTE_REPARSE_POINT, FILE_ATTRIBUTE_TAG_INFO, FILE_FLAG_BACKUP_SEMANTICS,
            FILE_FLAG_OPEN_REPARSE_POINT, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_READ,
            FILE_SHARE_WRITE, FILE_TYPE_DISK, FileAttributeTagInfo, GetDriveTypeW,
            GetFileInformationByHandle, GetFileInformationByHandleEx, GetFileType,
            GetFinalPathNameByHandleW, OPEN_EXISTING, VOLUME_NAME_DOS,
        },
        System::Threading::{GetCurrentProcess, OpenProcessToken},
    },
    core::PCWSTR,
};

struct LocalMem(HLOCAL);
impl Drop for LocalMem {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            unsafe {
                let _ = LocalFree(Some(self.0));
            }
        }
    }
}

struct TokenHandle(HANDLE);
impl Drop for TokenHandle {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
}

pub struct Lock;

pub struct Reader {
    _ancestors: Vec<File>,
    dir: File,
    path: PathBuf,
    path_str: String,
    user_sid: Vec<u8>,
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}

fn raw(file: &File) -> HANDLE {
    HANDLE(file.as_raw_handle())
}

fn validated_dos_path(path: &Path) -> io::Result<String> {
    let text = path
        .to_str()
        .ok_or_else(|| invalid("trust_windows_path_not_utf8"))?;
    validate_local_dos_path(text)
}

fn final_path(file: &File) -> io::Result<String> {
    let mut buf = vec![0u16; MAX_PATH as usize * 4];
    let len = unsafe { GetFinalPathNameByHandleW(raw(file), &mut buf, VOLUME_NAME_DOS) };
    if len == 0 || len as usize >= buf.len() {
        return Err(invalid("trust_windows_final_path_unavailable"));
    }
    let full = String::from_utf16(&buf[..len as usize])
        .map_err(|_| invalid("trust_windows_final_path_invalid"))?;
    Ok(full.strip_prefix(r"\\?\").unwrap_or(&full).to_owned())
}

fn check_open_path(
    file: &File,
    expected: &str,
    directory: bool,
) -> io::Result<FileIdentitySnapshot> {
    if unsafe { GetFileType(raw(file)) } != FILE_TYPE_DISK {
        return Err(invalid("trust_windows_not_local_disk"));
    }
    let mut tag = FILE_ATTRIBUTE_TAG_INFO::default();
    unsafe {
        GetFileInformationByHandleEx(
            raw(file),
            FileAttributeTagInfo,
            (&mut tag as *mut FILE_ATTRIBUTE_TAG_INFO).cast(),
            size_of::<FILE_ATTRIBUTE_TAG_INFO>() as u32,
        )
    }
    .map_err(|_| invalid("trust_windows_attributes_unavailable"))?;
    if tag.FileAttributes & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0 || tag.ReparseTag != 0 {
        return Err(invalid("trust_windows_reparse_refused"));
    }
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    unsafe { GetFileInformationByHandle(raw(file), &mut info) }
        .map_err(|_| invalid("trust_windows_file_info_unavailable"))?;
    let is_dir = (info.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY.0) != 0;
    if is_dir != directory
        || !final_path(file)?.eq_ignore_ascii_case(expected)
        || (!directory && info.nNumberOfLinks != 1)
    {
        return Err(invalid("trust_file_not_private_owned_regular_single_link"));
    }
    Ok(FileIdentitySnapshot {
        size: (u64::from(info.nFileSizeHigh) << 32) | u64::from(info.nFileSizeLow),
        mtime_high: info.ftLastWriteTime.dwHighDateTime,
        mtime_low: info.ftLastWriteTime.dwLowDateTime,
        volume_serial: info.dwVolumeSerialNumber,
        index_high: info.nFileIndexHigh,
        index_low: info.nFileIndexLow,
        nlink: info.nNumberOfLinks,
    })
}

fn open_literal(path: &str, directory: bool) -> io::Result<(File, FileIdentitySnapshot)> {
    let text = wide(path);
    let flags = FILE_FLAG_OPEN_REPARSE_POINT
        | if directory {
            FILE_FLAG_BACKUP_SEMANTICS
        } else {
            FILE_FLAGS_AND_ATTRIBUTES(0)
        };
    // Withhold FILE_SHARE_DELETE on pinned directories/ancestors to prevent
    // rename/delete while open; files allow read-only sharing only.
    let share = if directory {
        FILE_SHARE_READ | FILE_SHARE_WRITE
    } else {
        FILE_SHARE_READ
    };
    let handle = unsafe {
        CreateFileW(
            PCWSTR(text.as_ptr()),
            GENERIC_READ.0,
            share,
            None,
            OPEN_EXISTING,
            flags,
            None,
        )
    }
    .map_err(|e| io::Error::other(format!("trust_open_private_file: {e}")))?;
    let owned = unsafe { OwnedHandle::from_raw_handle(handle.0) };
    let file = File::from(owned);
    let snap = check_open_path(&file, path, directory)?;
    Ok((file, snap))
}

fn current_user_sid() -> io::Result<Vec<u8>> {
    let mut token = HANDLE::default();
    unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) }
        .map_err(|_| invalid("trust_windows_token_unavailable"))?;
    let _token = TokenHandle(token);
    let mut needed = 0u32;
    let _ = unsafe { GetTokenInformation(token, TokenUser, None, 0, &mut needed) };
    if needed == 0 || needed > 4096 {
        return Err(invalid("trust_windows_token_user_unavailable"));
    }
    let mut buf = vec![0u8; needed as usize];
    unsafe {
        GetTokenInformation(
            token,
            TokenUser,
            Some(buf.as_mut_ptr().cast()),
            needed,
            &mut needed,
        )
    }
    .map_err(|_| invalid("trust_windows_token_user_unavailable"))?;
    let user = unsafe { &*(buf.as_ptr().cast::<TOKEN_USER>()) };
    let sid = user.User.Sid;
    if sid.0.is_null() || !unsafe { IsValidSid(sid) }.as_bool() {
        return Err(invalid("trust_windows_user_sid_invalid"));
    }
    let len = unsafe { GetLengthSid(sid) } as usize;
    let mut out = vec![0u8; len];
    unsafe { CopySid(len as u32, PSID(out.as_mut_ptr().cast()), sid) }
        .map_err(|_| invalid("trust_windows_user_sid_copy_failed"))?;
    Ok(out)
}

fn check_private_acl(file: &File, expected_sid: &[u8], scope: WindowsAclScope) -> io::Result<()> {
    let mut owner = PSID::default();
    let mut dacl = std::ptr::null_mut();
    let mut descriptor = PSECURITY_DESCRIPTOR::default();
    unsafe {
        GetSecurityInfo(
            raw(file),
            SE_FILE_OBJECT,
            OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION,
            Some(&mut owner),
            None,
            Some(&mut dacl),
            None,
            Some(&mut descriptor),
        )
    }
    .ok()
    .map_err(|_| invalid("trust_windows_acl_unavailable"))?;
    let _alloc = LocalMem(HLOCAL(descriptor.0));
    let mut control = 0u16;
    let mut revision = 0u32;
    unsafe { GetSecurityDescriptorControl(descriptor, &mut control, &mut revision) }
        .map_err(|_| invalid("trust_windows_acl_unavailable"))?;
    let expected = PSID(expected_sid.as_ptr().cast_mut().cast());
    if owner.0.is_null()
        || dacl.is_null()
        || !unsafe { IsValidSid(owner) }.as_bool()
        || !unsafe { IsValidAcl(dacl) }.as_bool()
    {
        return Err(invalid("trust_windows_acl_not_user_only"));
    }
    let ace_count = unsafe { (*dacl).AceCount };
    if ace_count != 1 {
        return Err(invalid("trust_windows_acl_not_user_only"));
    }
    let mut ace = std::ptr::null_mut::<c_void>();
    unsafe { GetAce(dacl, 0, &mut ace) }.map_err(|_| invalid("trust_windows_acl_invalid"))?;
    if ace.is_null() {
        return Err(invalid("trust_windows_acl_invalid"));
    }
    let header = unsafe { &*(ace.cast::<ACE_HEADER>()) };
    if header.AceType != 0 || usize::from(header.AceSize) < size_of::<ACCESS_ALLOWED_ACE>() {
        return Err(invalid("trust_windows_acl_not_user_only"));
    }
    let allowed = unsafe { &*(ace.cast::<ACCESS_ALLOWED_ACE>()) };
    let ace_sid = PSID((&allowed.SidStart as *const u32).cast_mut().cast());
    if !unsafe { IsValidSid(ace_sid) }.as_bool() {
        return Err(invalid("trust_windows_acl_invalid"));
    }
    let sid_len = unsafe { GetLengthSid(ace_sid) } as usize;
    validate_ace_size(
        header.AceSize,
        offset_of!(ACCESS_ALLOWED_ACE, SidStart),
        sid_len,
    )?;
    WindowsAclEvidence {
        owner_matches_user: unsafe { EqualSid(owner, expected) }.is_ok(),
        ace_sid_matches_user: unsafe { EqualSid(ace_sid, expected) }.is_ok(),
        dacl_protected: (control & SE_DACL_PROTECTED.0) != 0,
        ace_count,
        ace_type: header.AceType,
        ace_flags: header.AceFlags,
        ace_mask: allowed.Mask,
    }
    .validate(scope)
}

impl Reader {
    pub fn lock(&self) -> io::Result<Lock> {
        Err(invalid(
            "trust_renewal_requires_native_private_file_support",
        ))
    }

    pub fn replace(&self, _name: &str, _bytes: &[u8]) -> io::Result<()> {
        Err(invalid(
            "trust_renewal_requires_native_private_file_support",
        ))
    }

    pub fn create(_path: &Path) -> io::Result<Self> {
        Err(invalid(
            "trust_private_provisioning_requires_unix_preparation_host",
        ))
    }

    pub fn write_new(&self, _name: &str, _bytes: &[u8]) -> io::Result<()> {
        Err(invalid(
            "trust_private_provisioning_requires_unix_preparation_host",
        ))
    }

    pub fn open(path: &Path) -> io::Result<Self> {
        let path_str = validated_dos_path(path)?;
        let mut prefix = path_str[..3].to_owned();
        let root_w = wide(&prefix);
        if unsafe { GetDriveTypeW(PCWSTR(root_w.as_ptr())) } != 3 {
            return Err(invalid("trust_windows_local_fixed_drive_required"));
        }
        let mut ancestors = vec![open_literal(&prefix, true)?.0];
        let parts: Vec<&str> = path_str[3..].split('\\').collect();
        for name in &parts[..parts.len() - 1] {
            if !prefix.ends_with('\\') {
                prefix.push('\\');
            }
            prefix.push_str(name);
            ancestors.push(open_literal(&prefix, true)?.0);
        }
        let user_sid = current_user_sid()?;
        let (dir, _) = open_literal(&path_str, true)?;
        check_private_acl(&dir, &user_sid, WindowsAclScope::Directory)?;
        Ok(Self {
            _ancestors: ancestors,
            dir,
            path: path.to_owned(),
            path_str,
            user_sid,
        })
    }

    pub fn read(&self, path: &Path, cap: usize) -> io::Result<Vec<u8>> {
        if path.parent() != Some(self.path.as_path()) || cap == 0 || cap > 1024 * 1024 {
            return Err(invalid("trust_reader_path_or_cap_invalid"));
        }
        check_open_path(&self.dir, &self.path_str, true)?;
        check_private_acl(&self.dir, &self.user_sid, WindowsAclScope::Directory)?;
        let file_str = validated_dos_path(path)?;
        let (file, before) = open_literal(&file_str, false)?;
        check_private_acl(
            &file,
            &self.user_sid,
            WindowsAclScope::FileInPinnedPrivateDirectory,
        )?;
        if before.size == 0 || before.size > cap as u64 {
            return Err(invalid("trust_file_empty_or_oversize"));
        }
        let mut bytes = zeroize::Zeroizing::new(Vec::with_capacity(before.size as usize));
        (&file).take(cap as u64 + 1).read_to_end(&mut bytes)?;
        let after = check_open_path(&file, &file_str, false)?;
        check_private_acl(
            &file,
            &self.user_sid,
            WindowsAclScope::FileInPinnedPrivateDirectory,
        )?;
        check_open_path(&self.dir, &self.path_str, true)?;
        check_private_acl(&self.dir, &self.user_sid, WindowsAclScope::Directory)?;
        validate_bounded_read(&before, &after, bytes.len(), cap)?;
        Ok(std::mem::take(&mut *bytes))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    fn set_user_owner(path: &Path, sid: &str) {
        let set_owner = Command::new("icacls")
            .arg(path)
            .args(["/setowner", &format!("*{sid}")])
            .status()
            .expect("icacls set current user owner");
        assert!(set_owner.success(), "icacls owner update failed");
    }

    fn lock_user_only_dir(dir: &Path) -> String {
        let whoami = Command::new("whoami")
            .arg("/user")
            .output()
            .expect("whoami /user");
        assert!(whoami.status.success());
        let text = String::from_utf8_lossy(&whoami.stdout);
        let sid = text
            .split_whitespace()
            .find(|tok| tok.starts_with("S-1-"))
            .expect("current user SID")
            .to_owned();
        let inheritance = Command::new("icacls")
            .arg(dir)
            .arg("/inheritance:r")
            .status()
            .expect("icacls disable inheritance");
        assert!(inheritance.success(), "icacls inheritance removal failed");
        // GitHub's runner temp ACL may carry SYSTEM/Administrators entries as
        // explicit ACEs even after inheritance is disabled. Remove them so the
        // fixture exactly matches the production single-user ACL contract.
        let remove_broad = Command::new("icacls")
            .arg(dir)
            .args(["/remove:g", "*S-1-5-18", "*S-1-5-32-544"])
            .status()
            .expect("icacls remove broad principals");
        assert!(remove_broad.success(), "icacls broad ACE removal failed");
        let grant_user = Command::new("icacls")
            .arg(dir)
            .args(["/grant:r", &format!("*{sid}:(OI)(CI)F")])
            .status()
            .expect("icacls grant current user");
        assert!(grant_user.success(), "icacls user grant failed");
        set_user_owner(dir, &sid);
        sid
    }

    fn canonical_dos_path(path: &Path) -> PathBuf {
        let canon = std::fs::canonicalize(path).expect("canonicalize temp path");
        let text = canon.to_str().expect("utf8 canonical path");
        PathBuf::from(text.strip_prefix(r"\\?\").unwrap_or(text))
    }

    #[test]
    fn windows_reader_rejects_unprotected_dir_and_reads_private_file() {
        let tmp = tempfile::tempdir().expect("tempdir");
        // GitHub Actions `windows-latest` sets `%TEMP%` to an 8.3 short alias
        // (`C:\Users\RUNNER~1\...`); canonicalize to the long DOS path so the
        // test exercises ACL/read checks rather than rejecting 8.3 aliases.
        let root = canonical_dos_path(tmp.path());

        // Default temp directory inherits SYSTEM/Administrators ACEs -> must fail closed.
        let unprotected_err = Reader::open(&root)
            .err()
            .expect("unprotected temp dir must be rejected");
        assert!(
            unprotected_err
                .to_string()
                .contains("trust_windows_acl_not_user_only"),
            "unexpected error for unprotected dir: {unprotected_err}"
        );

        let priv_dir_alias = root.join("priv");
        std::fs::create_dir(&priv_dir_alias).expect("create priv dir");
        let user_sid = lock_user_only_dir(&priv_dir_alias);
        // Resolve the directory itself to its long DOS path. On GitHub's Windows
        // runners, canonicalizing only the temp root can still leave child paths
        // in 8.3 form, while GetFinalPathNameByHandleW returns the long form.
        let priv_dir = canonical_dos_path(&priv_dir_alias);
        if priv_dir_alias != priv_dir {
            assert!(
                Reader::open(&priv_dir_alias).is_err(),
                "the production reader must reject an 8.3 path alias"
            );
        }

        let file = priv_dir.join("profile.json");
        std::fs::write(&file, b"{\"devices\":[]}").expect("write profile");
        // Elevated CI tokens may create files with BUILTIN\Administrators as
        // owner even when their inherited DACL is correctly user-only.
        set_user_owner(&file, &user_sid);
        let empty = priv_dir.join("empty.json");
        std::fs::write(&empty, b"").expect("write empty");
        set_user_owner(&empty, &user_sid);

        let reader = Reader::open(&priv_dir).expect("open canonical private dir");
        let data = reader.read(&file, 4096).expect("read private file");
        assert_eq!(data, b"{\"devices\":[]}");
        // Empty file, oversize cap, ADS, and DOS reserved names must all fail closed.
        assert!(
            reader
                .read(&empty, 4096)
                .unwrap_err()
                .to_string()
                .contains("trust_file_empty_or_oversize")
        );
        assert!(
            reader
                .read(&file, 4)
                .unwrap_err()
                .to_string()
                .contains("trust_file_empty_or_oversize")
        );
        assert!(
            reader
                .read(&priv_dir.join("profile.json:hidden"), 4096)
                .unwrap_err()
                .to_string()
                .contains("trust_windows_private_name_invalid")
        );
        assert!(
            reader
                .read(&priv_dir.join("CON"), 4096)
                .unwrap_err()
                .to_string()
                .contains("trust_windows_private_name_invalid")
        );
    }
}
