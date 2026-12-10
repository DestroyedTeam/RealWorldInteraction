//! Windows per-user installation. Bundle/config describe a service, never a task.
#[cfg(windows)]
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct ImportFile {
    sha256: String,
    base64: String,
}

#[cfg(windows)]
impl Drop for ImportFile {
    fn drop(&mut self) {
        use zeroize::Zeroize;
        self.base64.zeroize();
    }
}

#[cfg(windows)]
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct ImportBundle {
    version: u16,
    files: std::collections::BTreeMap<String, ImportFile>,
}

/// One-shot configuration diagnosis. Creates only the explicitly named report
/// under an already validated private directory, never a service or state root.
#[cfg(windows)]
pub fn check_config(path: &std::path::Path, report: &std::path::Path) -> std::io::Result<()> {
    use rwi_windows::agent_binding::{PrivateDirectory, read_private_file_no_reparse};
    use std::io;
    let directory = PrivateDirectory::open(
        report
            .parent()
            .ok_or_else(|| io::Error::other("report_parent_required"))?,
    )
    .map_err(|e| io::Error::other(e.to_string()))?;
    let name = report
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| io::Error::other("literal_report_name_required"))?;
    let result = (|| -> io::Result<()> {
        let bytes = read_private_file_no_reparse(path, 65536)
            .map_err(|e| io::Error::other(e.to_string()))?;
        let config: crate::config::Config = serde_json::from_slice(&bytes)?;
        config.validate()
    })();
    let facts = serde_json::json!({
        "check":"private_config_read_and_schema_only",
        "configuration_valid":result.is_ok(),
        "error":result.as_ref().err().map(ToString::to_string),
        "checking_process":rwi_windows::agent_binding::current_process_status().ok(),
        "service_started":false,"state_directory_touched":false,
        "tls_loaded":false,"gui_validated":false,"input_sent":false
    });
    directory
        .create_new(name, &serde_json::to_vec(&facts)?, 65536)
        .map_err(|e| io::Error::other(e.to_string()))?;
    result
}

#[cfg(windows)]
pub fn import(path: &std::path::Path) -> std::io::Result<serde_json::Value> {
    use rwi_windows::agent_binding::read_private_file_no_reparse;
    use std::io;
    use zeroize::Zeroizing;
    fn err(e: rwi_core::Fault) -> io::Error {
        io::Error::other(e.to_string())
    }
    let raw = Zeroizing::new(read_private_file_no_reparse(path, 32 * 1024 * 1024).map_err(err)?);
    import_bytes(&raw)
}

#[cfg(windows)]
pub fn import_transfer(
    path: &std::path::Path,
    expected_sha256: &str,
) -> std::io::Result<serde_json::Value> {
    let raw = zeroize::Zeroizing::new(
        rwi_windows::agent_binding::read_transfer_file_pinned(
            path,
            32 * 1024 * 1024,
            expected_sha256,
        )
        .map_err(|e| std::io::Error::other(e.to_string()))?,
    );
    import_bytes(&raw)
}

#[cfg(windows)]
fn import_bytes(raw: &[u8]) -> std::io::Result<serde_json::Value> {
    use base64::{Engine as _, engine::general_purpose::STANDARD};
    use rwi_windows::agent_binding::PrivateDirectory;
    use std::{collections::BTreeMap, io};
    use zeroize::Zeroizing;
    fn err(e: rwi_core::Fault) -> io::Error {
        io::Error::other(e.to_string())
    }
    let bundle: ImportBundle = serde_json::from_slice(raw)?;
    let expected = [
        "agent.json",
        "ca.der",
        "certificate.der",
        "private-key.der",
        "rwi-agent.exe",
    ];
    if bundle.version == 2 {
        return import_renewable_v2(bundle.files);
    }
    if bundle.version != 1
        || bundle.files.len() != expected.len()
        || expected.iter().any(|n| !bundle.files.contains_key(*n))
    {
        return Err(io::Error::other("invalid_service_bundle"));
    }
    let mut files = BTreeMap::new();
    for (name, file) in bundle.files {
        let bytes = STANDARD
            .decode(file.base64.as_bytes())
            .map_err(io::Error::other)?;
        if bytes.len() > 16 * 1024 * 1024 || rwi_core::digest(&bytes) != file.sha256 {
            return Err(io::Error::other("bundle_digest_mismatch"));
        }
        files.insert(name, Zeroizing::new(bytes));
    }
    let config: crate::config::Config = serde_json::from_slice(&files["agent.json"])?;
    config.validate()?;
    let legacy_root = rwi_windows::agent_binding::fixed_agent_installation_root().map_err(err)?;
    let parent = legacy_root
        .parent()
        .ok_or_else(|| io::Error::other("installation_parent"))?;
    let root = parent.join("agent-v1");
    let trust = root.join("trust");
    if config.state_root != root.join("state")
        || config.identity.ca != trust.join("ca.der")
        || config.identity.certificate != trust.join("certificate.der")
        || config.identity.private_key != trust.join("private-key.der")
    {
        return Err(io::Error::other("service_installation_path_mismatch"));
    }
    match &config.platform {
        crate::config::PlatformPolicy::Windows {
            user_sid,
            privilege,
        } => {
            let session = rwi_windows::agent_binding::current_session().map_err(err)?;
            if &session.user_sid != user_sid {
                return Err(io::Error::other("installation_user_mismatch"));
            }
            let mode = if privilege == "admin" {
                rwi_windows::agent_contract::PrivilegeMode::Admin
            } else {
                rwi_windows::agent_contract::PrivilegeMode::Ordinary
            };
            rwi_windows::agent_binding::require_current_privilege(mode).map_err(err)?;
        }
        _ => return Err(io::Error::other("windows_policy_required")),
    }
    // Validate crypto before creating the installation. The native reader has
    // already established the bundle's private owner/ACL and no-reparse chain.
    let identity = config.identity.load_with(|p, _| {
        files
            .get(p.file_name().and_then(|n| n.to_str()).unwrap_or_default())
            .map(|b| b.to_vec())
            .ok_or_else(|| io::Error::other("identity_file_missing"))
    })?;
    identity.server_config(
        &config
            .principals
            .iter()
            .map(|p| p.certificate.clone())
            .collect::<Vec<_>>(),
    )?;
    if !parent.exists() {
        PrivateDirectory::create(parent).map_err(err)?;
    }
    let directory = PrivateDirectory::create(&root).map_err(err)?;
    let private_trust = PrivateDirectory::create(&trust).map_err(err)?;
    for (name, bytes) in files {
        let base = if name.ends_with(".der") {
            &private_trust
        } else {
            &directory
        };
        base.create_new(&name, &bytes, 16 * 1024 * 1024)
            .map_err(err)?;
    }
    Ok(
        serde_json::json!({"installed":true,"root":root,"device_id":config.device_id,"workflow_required":false,"started":false,"global_services_changed":false}),
    )
}

/// Install a content-addressed Windows executable while keeping trust and
/// operation state in stable siblings. Each upgrade gets a fresh executable
/// directory; it never overwrites the previous binary, journal, or CA bundle.
#[cfg(windows)]
fn import_renewable_v2(
    source: std::collections::BTreeMap<String, ImportFile>,
) -> std::io::Result<serde_json::Value> {
    use base64::{Engine as _, engine::general_purpose::STANDARD};
    use rwi_link_trust::RenewalStore;
    use rwi_windows::agent_binding::PrivateDirectory;
    use std::{collections::BTreeMap, io, path::Path};
    use zeroize::Zeroizing;

    const INITIAL: [&str; 15] = [
        "agent.json",
        "rwi-agent.exe",
        "renewal.json",
        "renewal.lock",
        "ca.der",
        "ca-private-key.der",
        "agent/ca.der",
        "agent/certificate.der",
        "agent/private-key.der",
        "controller/ca.der",
        "controller/certificate.der",
        "controller/private-key.der",
        "model/ca.der",
        "model/certificate.der",
        "model/private-key.der",
    ];
    const UPGRADE: [&str; 2] = ["agent.json", "rwi-agent.exe"];
    let has_pair_bundle =
        source.len() == INITIAL.len() && INITIAL.iter().all(|name| source.contains_key(*name));
    if !has_pair_bundle
        && (source.len() != UPGRADE.len() || UPGRADE.iter().any(|name| !source.contains_key(*name)))
    {
        return Err(io::Error::other("invalid_renewable_windows_bundle"));
    }
    let mut files = BTreeMap::<String, Zeroizing<Vec<u8>>>::new();
    for (name, file) in source {
        let bytes = STANDARD
            .decode(file.base64.as_bytes())
            .map_err(io::Error::other)?;
        if bytes.is_empty()
            || bytes.len() > 16 * 1024 * 1024
            || rwi_core::digest(&bytes) != file.sha256
        {
            return Err(io::Error::other("bundle_digest_mismatch"));
        }
        files.insert(name, Zeroizing::new(bytes));
    }

    let legacy_root = rwi_windows::agent_binding::fixed_agent_installation_root()
        .map_err(|e| io::Error::other(e.to_string()))?;
    let parent = legacy_root
        .parent()
        .ok_or_else(|| io::Error::other("installation_parent"))?;
    let image_hash = rwi_core::digest(&files["rwi-agent.exe"]);
    let root = parent.join(format!("agent-{image_hash}"));
    let renewal_root = parent.join("renewable-win11");
    let state_root = parent.join("agent-v1").join("state");
    if root.exists() {
        return Err(io::Error::other(
            "content_addressed_agent_version_already_installed",
        ));
    }
    if !renewal_root.exists() && !has_pair_bundle {
        return Err(io::Error::other(
            "initial_install_requires_renewable_pair_bundle",
        ));
    }
    let config: crate::config::Config = serde_json::from_slice(&files["agent.json"])?;
    config.validate()?;
    let expected_identity =
        rwi_link_trust::IdentityPaths::in_renewable_bundle(&renewal_root, "agent")?;
    if config.state_root != state_root
        || config.identity.ca != expected_identity.ca
        || config.identity.certificate != expected_identity.certificate
        || config.identity.private_key != expected_identity.private_key
        || config.identity.renewal_bundle.as_deref() != Some(renewal_root.as_path())
    {
        return Err(io::Error::other(
            "renewable_service_installation_path_mismatch",
        ));
    }
    match &config.platform {
        crate::config::PlatformPolicy::Windows {
            user_sid,
            privilege,
        } => {
            let session = rwi_windows::agent_binding::current_session()
                .map_err(|e| io::Error::other(e.to_string()))?;
            if &session.user_sid != user_sid {
                return Err(io::Error::other("installation_user_mismatch"));
            }
            let mode = if privilege == "admin" {
                rwi_windows::agent_contract::PrivilegeMode::Admin
            } else {
                rwi_windows::agent_contract::PrivilegeMode::Ordinary
            };
            rwi_windows::agent_binding::require_current_privilege(mode)
                .map_err(|e| io::Error::other(e.to_string()))?;
        }
        _ => return Err(io::Error::other("windows_policy_required")),
    }

    struct MemoryStore<'a> {
        root: &'a Path,
        files: &'a BTreeMap<String, Zeroizing<Vec<u8>>>,
    }
    impl RenewalStore for MemoryStore<'_> {
        fn read_private(&self, path: &Path, cap: usize) -> io::Result<Vec<u8>> {
            let relative = path
                .strip_prefix(self.root)
                .map_err(|_| io::Error::other("renewal_path_outside_bundle"))?;
            let key = relative.to_string_lossy().replace('\\', "/");
            let bytes = self
                .files
                .get(&key)
                .ok_or_else(|| io::Error::other("bundle_private_file_missing"))?;
            if bytes.is_empty() || bytes.len() > cap {
                return Err(io::Error::other("bundle_private_file_size_invalid"));
            }
            Ok(bytes.to_vec())
        }
        fn acquire_lock(&self, _root: &Path) -> io::Result<Box<dyn Send>> {
            Ok(Box::new(()))
        }
        fn replace_private(&self, _path: &Path, _bytes: &[u8]) -> io::Result<()> {
            Err(io::Error::other("bundle_validation_store_is_read_only"))
        }
    }
    let (report, identity) = if renewal_root.exists() {
        let store = crate::windows_renewal::WindowsRenewalStore::open(&renewal_root)?;
        let report = crate::windows_renewal::renewal_status(&renewal_root)?;
        rwi_link_trust::validate_renewal_authority_with(&renewal_root, &store)?;
        if has_pair_bundle {
            let candidate = MemoryStore {
                root: &renewal_root,
                files: &files,
            };
            let candidate_report = rwi_link_trust::renewal_status_with(&renewal_root, &candidate)?;
            if !same_pairing_policy(&report, &candidate_report) {
                return Err(io::Error::other(
                    "upgrade_pairing_policy_does_not_match_installed_bundle",
                ));
            }
        }
        let identity = config.identity.load_with_store(
            |path, cap| {
                rwi_windows::agent_binding::read_private_file_no_reparse(path, cap)
                    .map_err(|e| io::Error::other(e.to_string()))
            },
            &store,
        )?;
        (report, identity)
    } else {
        let store = MemoryStore {
            root: &renewal_root,
            files: &files,
        };
        let report = rwi_link_trust::renewal_status_with(&renewal_root, &store)?;
        rwi_link_trust::validate_renewal_authority_with(&renewal_root, &store)?;
        let mut static_identity = config.identity.clone();
        static_identity.renewal_bundle = None;
        let identity = static_identity.load_with(|path, cap| store.read_private(path, cap))?;
        rwi_link_trust::validate_identity_with(&config.identity, &identity, &store)?;
        (report, identity)
    };
    let controller_pin = report
        .leaves
        .iter()
        .find(|leaf| leaf.role == "controller")
        .map(|leaf| &leaf.pin)
        .ok_or_else(|| io::Error::other("renewal_controller_role_missing"))?;
    let model_pin = report
        .leaves
        .iter()
        .find(|leaf| leaf.role == "model")
        .map(|leaf| &leaf.pin)
        .ok_or_else(|| io::Error::other("renewal_model_role_missing"))?;
    if config.principals.len() != 2
        || !config
            .principals
            .iter()
            .any(|p| p.observe && !p.input && p.certificate == *controller_pin)
        || !config
            .principals
            .iter()
            .any(|p| p.observe && p.input && p.certificate == *model_pin)
    {
        return Err(io::Error::other(
            "renewable_principals_do_not_match_controller_model_roles",
        ));
    }
    identity.server_config(
        &config
            .principals
            .iter()
            .map(|p| p.certificate.clone())
            .collect::<Vec<_>>(),
    )?;

    ensure_renewable_base_dirs(parent, |dir| {
        PrivateDirectory::create(dir)
            .map(|_| ())
            .map_err(|e| io::Error::other(e.to_string()))
    })?;
    if !renewal_root.exists() {
        let renewal =
            PrivateDirectory::create(&renewal_root).map_err(|e| io::Error::other(e.to_string()))?;
        for name in [
            "renewal.json",
            "renewal.lock",
            "ca.der",
            "ca-private-key.der",
        ] {
            renewal
                .create_new(name, &files[name], 16 * 1024 * 1024)
                .map_err(|e| io::Error::other(e.to_string()))?;
        }
        for role in ["agent", "controller", "model"] {
            let profile = PrivateDirectory::create(&renewal_root.join(role))
                .map_err(|e| io::Error::other(e.to_string()))?;
            for name in ["ca.der", "certificate.der", "private-key.der"] {
                profile
                    .create_new(name, &files[&format!("{role}/{name}")], 16 * 1024 * 1024)
                    .map_err(|e| io::Error::other(e.to_string()))?;
            }
        }
    }
    let verified = crate::windows_renewal::renewal_status(&renewal_root)?;
    let directory = PrivateDirectory::create(&root).map_err(|e| io::Error::other(e.to_string()))?;
    directory
        .create_new("agent.json", &files["agent.json"], 16 * 1024 * 1024)
        .map_err(|e| io::Error::other(e.to_string()))?;
    directory
        .create_new("rwi-agent.exe", &files["rwi-agent.exe"], 16 * 1024 * 1024)
        .map_err(|e| io::Error::other(e.to_string()))?;
    rwi_windows::agent_binding::read_private_file_no_reparse(
        &root.join("agent.json"),
        16 * 1024 * 1024,
    )
    .map_err(|e| io::Error::other(e.to_string()))?;
    Ok(serde_json::json!({
        "installed": true,
        "root": root,
        "renewal_bundle": renewal_root,
        "state_root": state_root,
        "device_id": config.device_id,
        "renewal_roles": verified.leaves.iter().map(|leaf| &leaf.role).collect::<Vec<_>>(),
        "workflow_required": false,
        "started": false,
        "global_services_changed": false
    }))
}

#[cfg(windows)]
fn same_pairing_policy(
    a: &rwi_link_trust::RenewalReport,
    b: &rwi_link_trust::RenewalReport,
) -> bool {
    a.ca_sha256 == b.ca_sha256
        && ["agent", "controller", "model"]
            .iter()
            .all(|role| role_pin(a, role) == role_pin(b, role))
}

#[cfg(windows)]
fn role_pin<'a>(
    report: &'a rwi_link_trust::RenewalReport,
    role: &str,
) -> Option<&'a rwi_link_trust::PeerPin> {
    report
        .leaves
        .iter()
        .find(|leaf| leaf.role == role)
        .map(|leaf| &leaf.pin)
}

#[cfg_attr(not(windows), allow(dead_code))]
fn ensure_renewable_base_dirs<F>(
    parent: &std::path::Path,
    mut create_private: F,
) -> std::io::Result<std::path::PathBuf>
where
    F: FnMut(&std::path::Path) -> std::io::Result<()>,
{
    if !parent.exists() {
        create_private(parent)?;
    }
    let state_parent = parent.join("agent-v1");
    if !state_parent.exists() {
        create_private(&state_parent)?;
    }
    Ok(state_parent)
}

#[cfg(test)]
mod tests {
    use super::ensure_renewable_base_dirs;
    use std::path::PathBuf;

    #[test]
    fn renewable_install_creates_parent_and_agent_v1_on_fresh_machine() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let parent = tmp.path().join("RealComputerUse");
        let mut created: Vec<PathBuf> = Vec::new();
        let state_parent = ensure_renewable_base_dirs(&parent, |dir| {
            std::fs::create_dir(dir)?;
            created.push(dir.to_path_buf());
            Ok(())
        })
        .expect("fresh base dirs");
        assert_eq!(state_parent, parent.join("agent-v1"));
        assert_eq!(created, vec![parent.clone(), parent.join("agent-v1")]);
        assert!(state_parent.is_dir());

        // Second call (upgrade on existing machine) is strictly idempotent.
        created.clear();
        let again = ensure_renewable_base_dirs(&parent, |dir| {
            created.push(dir.to_path_buf());
            Ok(())
        })
        .expect("idempotent base dirs");
        assert_eq!(again, state_parent);
        assert!(created.is_empty());
    }

    #[test]
    fn renewable_install_creates_missing_agent_v1_when_parent_exists() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let parent = tmp.path().join("RealComputerUse");
        std::fs::create_dir(&parent).expect("create parent");
        let mut created: Vec<PathBuf> = Vec::new();
        let state_parent = ensure_renewable_base_dirs(&parent, |dir| {
            std::fs::create_dir(dir)?;
            created.push(dir.to_path_buf());
            Ok(())
        })
        .expect("create missing agent-v1");
        assert_eq!(created, vec![parent.join("agent-v1")]);
        assert_eq!(state_parent, parent.join("agent-v1"));
    }
}
