//! Shared compile-time build & protocol-feature identity for `rwi-mcp` and `rwi-agent`.
//!
//! Used by the `Describe` handshake and `computer.targets` so MCP adapters can
//! explicitly surface version/commit/feature drift instead of silently talking
//! to a newer or older `rwi-agent` binary.
use serde::{Deserialize, Serialize};

pub const BUILD_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const BUILD_GIT_SHA: &str = env!("RWI_BUILD_GIT_SHA");

/// Stable protocol/UX feature flags shared between `rwi-mcp` and `rwi-agent`.
/// Bump or append a flag whenever a new cross-process contract or default ships
/// so split-brain deployments surface an explicit drift warning in `computer.targets`.
pub const BUILD_FEATURES: &[&str] = &[
    "device_wire_v2",
    "fault_classification_v1",
    "snapshot_diff_last_v1",
    "snapshot_element_budget_v1",
    "snapshot_jpeg_q70_v1",
    "targets_build_handshake_v1",
];

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BuildInfo {
    pub component: String,
    pub version: String,
    pub git_sha: String,
    pub protocol_version: u16,
    #[serde(default)]
    pub features: Vec<String>,
}

pub fn current(component: &str) -> BuildInfo {
    BuildInfo {
        component: component.to_owned(),
        version: BUILD_VERSION.to_owned(),
        git_sha: BUILD_GIT_SHA.to_owned(),
        protocol_version: super::PROTOCOL_VERSION,
        features: BUILD_FEATURES.iter().map(|&f| f.to_owned()).collect(),
    }
}

pub fn version_banner(component: &str) -> String {
    format!(
        "{component} {BUILD_VERSION} (git {BUILD_GIT_SHA}, protocol v{})",
        super::PROTOCOL_VERSION
    )
}

fn is_valid_git_sha(s: &str) -> bool {
    (7..=40).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Returns true when both git SHAs are valid 7..=40 ASCII hex strings and agree
/// (exact or prefix match), or when either side explicitly reports `"unknown"`
/// (built outside a git checkout). Empty, blank, or malformed SHAs fail closed (`false`).
pub fn git_shas_compatible(a: &str, b: &str) -> bool {
    let a = a.trim();
    let b = b.trim();
    if a.is_empty() || b.is_empty() {
        return false;
    }
    let a_unknown = a.eq_ignore_ascii_case("unknown");
    let b_unknown = b.eq_ignore_ascii_case("unknown");
    if a_unknown && b_unknown {
        return true;
    }
    if a_unknown {
        return is_valid_git_sha(b);
    }
    if b_unknown {
        return is_valid_git_sha(a);
    }
    if !is_valid_git_sha(a) || !is_valid_git_sha(b) {
        return false;
    }
    let a_low = a.to_ascii_lowercase();
    let b_low = b.to_ascii_lowercase();
    if a_low.len() == b_low.len() {
        return a_low == b_low;
    }
    let (short, long) = if a_low.len() < b_low.len() {
        (a_low.as_str(), b_low.as_str())
    } else {
        (b_low.as_str(), a_low.as_str())
    };
    long.starts_with(short)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn current_build_info_has_valid_version_sha_and_sorted_unique_features() {
        let info = current("rwi-agent");
        assert_eq!(info.component, "rwi-agent");
        assert!(!info.version.is_empty());
        assert_eq!(info.protocol_version, super::super::PROTOCOL_VERSION);
        assert!(
            info.git_sha == "unknown"
                || ((7..=40).contains(&info.git_sha.len())
                    && info.git_sha.bytes().all(|b| b.is_ascii_hexdigit())),
            "unexpected git_sha: {}",
            info.git_sha
        );
        let mut sorted = info.features.clone();
        sorted.sort();
        sorted.dedup();
        assert_eq!(info.features, sorted);
        assert!(
            info.features
                .iter()
                .any(|f| f == "targets_build_handshake_v1")
        );
        assert!(info.features.iter().any(|f| f == "snapshot_jpeg_q70_v1"));

        let banner = version_banner("rwi-mcp");
        assert!(banner.starts_with("rwi-mcp "));
        assert!(banner.contains("protocol v2"));
    }

    #[test]
    fn git_sha_compatibility_handles_prefix_mismatch_and_unknown() {
        assert!(git_shas_compatible("0e359e986fba", "0e359e986fba"));
        assert!(git_shas_compatible("0e359e9", "0e359e986fba"));
        assert!(git_shas_compatible("0e359e986fba", "0E359E9"));
        assert!(!git_shas_compatible("0e359e986fba", "12a606a880ac"));
        assert!(!git_shas_compatible("2103f60", "12a606a"));
        assert!(!git_shas_compatible("", "0e359e986fba"));
        assert!(!git_shas_compatible("0e359e986fba", ""));
        assert!(!git_shas_compatible("   ", "unknown"));
        assert!(!git_shas_compatible("", ""));
        assert!(!git_shas_compatible("abc", "abc"));
        assert!(!git_shas_compatible("123456", "123456"));
        assert!(!git_shas_compatible("zzzzzzz", "zzzzzzz"));
        assert!(!git_shas_compatible("unknown", "abc"));
        assert!(!git_shas_compatible("not-a-sha", "unknown"));
        assert!(git_shas_compatible("unknown", "unknown"));
        assert!(git_shas_compatible("unknown", "0e359e986fba"));
        assert!(git_shas_compatible("0e359e986fba", "unknown"));
    }
}
