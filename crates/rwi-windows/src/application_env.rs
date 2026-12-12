//! Sanitized UTF-16 environment block builder for `CreateProcessW`
//! (`RWI-TICKET-20261209-002`).
//!
//! Instead of passing `lpEnvironment = None` (which inherits every `RWI_*`,
//! proxy, and credential variable from `rwi-agent.exe`), build a sorted UTF-16
//! block (`CREATE_UNICODE_ENVIRONMENT`) containing only allowlisted standard
//! Windows system/user-profile variables.
use std::collections::BTreeMap;

/// Explicit case-insensitive allowlist of standard Windows GUI application
/// environment variables. Strips all `RWI_*`, `HTTP_PROXY`/`HTTPS_PROXY`/
/// `ALL_PROXY`/`NO_PROXY`, and API key/token/credential variables by default.
const ALLOWED_ENV_KEYS: &[&str] = &[
    "ALLUSERSPROFILE",
    "APPDATA",
    "CLIENTNAME",
    "COMMONPROGRAMFILES",
    "COMMONPROGRAMFILES(X86)",
    "COMMONPROGRAMW6432",
    "COMPUTERNAME",
    "COMSPEC",
    "DRIVERDATA",
    "FPS_BROWSER_APP_PROFILE_STRING",
    "FPS_BROWSER_USER_PROFILE_STRING",
    "HOMEDRIVE",
    "HOMEPATH",
    "LOCALAPPDATA",
    "LOGONSERVER",
    "NUMBER_OF_PROCESSORS",
    "ONEDRIVE",
    "OS",
    "PATH",
    "PATHEXT",
    "PROCESSOR_ARCHITECTURE",
    "PROCESSOR_IDENTIFIER",
    "PROCESSOR_LEVEL",
    "PROCESSOR_REVISION",
    "PROGRAMDATA",
    "PROGRAMFILES",
    "PROGRAMFILES(X86)",
    "PROGRAMW6432",
    "PSMODULEPATH",
    "PUBLIC",
    "SESSIONNAME",
    "SYSTEMDRIVE",
    "SYSTEMROOT",
    "TEMP",
    "TMP",
    "USERDOMAIN",
    "USERDOMAIN_ROAMINGPROFILE",
    "USERNAME",
    "USERPROFILE",
    "WINDIR",
];

fn is_allowed_env_key(key: &str) -> bool {
    if key.is_empty() || key.contains('=') || key.contains('\0') {
        return false;
    }
    let upper = key.to_ascii_uppercase();
    if upper.starts_with("RWI_") {
        return false;
    }
    ALLOWED_ENV_KEYS.contains(&upper.as_str())
}

/// Build a sorted, NUL-delimited, double-NUL-terminated UTF-16 environment block
/// suitable for `CreateProcessW` with `CREATE_UNICODE_ENVIRONMENT`.
pub(super) fn build_sanitized_environment_block<I, K, V>(vars: I) -> Vec<u16>
where
    I: IntoIterator<Item = (K, V)>,
    K: AsRef<str>,
    V: AsRef<str>,
{
    // Windows requires Unicode environment blocks to be sorted case-insensitively
    // by variable name. Keying on ASCII-uppercase deduplicates case variants.
    let mut kept: BTreeMap<String, (String, String)> = BTreeMap::new();
    for (k, v) in vars {
        let key = k.as_ref();
        let val = v.as_ref();
        if !is_allowed_env_key(key) || val.contains('\0') {
            continue;
        }
        kept.insert(key.to_ascii_uppercase(), (key.to_owned(), val.to_owned()));
    }
    let mut block = Vec::new();
    for (_, (key, val)) in kept {
        block.extend(key.encode_utf16());
        block.push(b'=' as u16);
        block.extend(val.encode_utf16());
        block.push(0);
    }
    if block.is_empty() {
        block.push(0);
    }
    block.push(0);
    block
}

/// Build a sanitized UTF-16 environment block from OS environment pairs
/// (`std::env::vars_os()`), safely skipping any non-Unicode / lone UTF-16
/// surrogate entries instead of panicking (`RWI-TICKET-20261209-015`).
pub(super) fn build_sanitized_environment_block_os<I>(vars: I) -> Vec<u16>
where
    I: IntoIterator<Item = (std::ffi::OsString, std::ffi::OsString)>,
{
    build_sanitized_environment_block(vars.into_iter().filter_map(|(k, v)| {
        match (k.into_string(), v.into_string()) {
            (Ok(key), Ok(val)) => Some((key, val)),
            _ => None,
        }
    }))
}

#[cfg_attr(not(windows), allow(dead_code))]
pub(super) fn current_sanitized_environment_block() -> Vec<u16> {
    build_sanitized_environment_block_os(std::env::vars_os())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decode_block(block: &[u16]) -> Vec<String> {
        assert!(block.len() >= 2);
        assert_eq!(block[block.len() - 1], 0);
        assert_eq!(block[block.len() - 2], 0);
        let body = &block[..block.len() - 1];
        if body == [0] {
            return vec![];
        }
        body.split(|&u| u == 0)
            .filter(|s| !s.is_empty())
            .map(|s| String::from_utf16(s).unwrap())
            .collect()
    }

    #[test]
    fn strips_rwi_proxies_and_credentials_and_sorts_unicode_block() {
        let block = build_sanitized_environment_block([
            ("WINDIR", r"C:\Windows"),
            ("RWI_AGENT_TOKEN", "secret-token"),
            ("rwi_companion_live", "on"),
            ("HTTPS_PROXY", "http://127.0.0.1:7890"),
            ("http_proxy", "http://127.0.0.1:7890"),
            ("ALL_PROXY", "socks5://127.0.0.1:7890"),
            ("NO_PROXY", "localhost"),
            ("OPENAI_API_KEY", "sk-live-secret"),
            ("ANTHROPIC_API_KEY", "sk-ant-secret"),
            ("GH_TOKEN", "ghp_secret"),
            ("AWS_SECRET_ACCESS_KEY", "aws-secret"),
            ("SystemRoot", r"C:\Windows"),
            ("APPDATA", r"C:\Users\Alice\AppData\Roaming"),
            ("Path", r"C:\Windows\System32"),
            ("TEMP", "C:\\Temp\0injected"),
            ("BAD=KEY", "1"),
        ]);
        let entries = decode_block(&block);
        assert_eq!(
            entries,
            vec![
                r"APPDATA=C:\Users\Alice\AppData\Roaming",
                r"Path=C:\Windows\System32",
                r"SystemRoot=C:\Windows",
                r"WINDIR=C:\Windows",
            ]
        );
    }

    #[test]
    fn empty_environment_still_produces_valid_double_nul_block() {
        let block = build_sanitized_environment_block([("RWI_SECRET", "1"), ("HTTP_PROXY", "x")]);
        assert_eq!(block, vec![0, 0]);
        assert!(decode_block(&block).is_empty());
    }

    #[test]
    fn case_insensitive_sorting_orders_path_before_pathext_and_programdata() {
        // Case-sensitive ASCII would wrongly place PATHEXT ('A'=65) before Path ('a'=97).
        let block = build_sanitized_environment_block([
            ("PROGRAMFILES", r"C:\Program Files"),
            ("PATHEXT", ".COM;.EXE"),
            ("ProgramData", r"C:\ProgramData"),
            ("path", r"C:\old"),
            ("Path", r"C:\Windows\System32"),
        ]);
        let entries = decode_block(&block);
        assert_eq!(
            entries,
            vec![
                r"Path=C:\Windows\System32",
                "PATHEXT=.COM;.EXE",
                r"ProgramData=C:\ProgramData",
                r"PROGRAMFILES=C:\Program Files",
            ]
        );
    }

    #[test]
    fn vars_os_skips_non_unicode_entries_without_panicking() {
        use std::ffi::OsString;

        #[cfg(unix)]
        let invalid_os = || -> OsString {
            use std::os::unix::ffi::OsStringExt;
            OsString::from_vec(vec![b'b', b'a', b'd', 0xff, 0xfe])
        };
        #[cfg(windows)]
        let invalid_os = || -> OsString {
            use std::os::windows::ffi::OsStringExt;
            OsString::from_wide(&[b'b' as u16, 0xD800])
        };

        let block = build_sanitized_environment_block_os([
            (invalid_os(), OsString::from("ignored-key")),
            (OsString::from("TEMP"), invalid_os()),
            (OsString::from("WINDIR"), OsString::from(r"C:\Windows")),
            (OsString::from("RWI_SECRET"), OsString::from("nope")),
        ]);
        assert_eq!(decode_block(&block), vec![r"WINDIR=C:\Windows"]);
    }
}
