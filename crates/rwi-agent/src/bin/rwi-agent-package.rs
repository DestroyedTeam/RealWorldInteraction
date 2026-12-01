//! Build a bounded, private Windows agent import bundle on the Unix pairing
//! host. Only public pins and status are printed; private bytes are packaged
//! for native ACL import and are never written into the source tree.
use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde::Serialize;
use std::{collections::BTreeMap, io, path::PathBuf};
use zeroize::{Zeroize, Zeroizing};

#[derive(Serialize)]
struct FileEntry {
    sha256: String,
    base64: String,
}

impl Drop for FileEntry {
    fn drop(&mut self) {
        self.base64.zeroize();
    }
}

#[derive(Serialize)]
struct ImportBundle {
    version: u16,
    files: BTreeMap<String, FileEntry>,
}

fn main() {
    if let Err(error) = run() {
        eprintln!("rwi-agent-package: {error}");
        std::process::exit(1);
    }
}

fn run() -> io::Result<()> {
    let args = std::env::args_os().skip(1).collect::<Vec<_>>();
    if args.first().and_then(|arg| arg.to_str()) == Some("apply-profile") {
        if args.len() != 4 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "usage: rwi-agent-package apply-profile ABS_RENEWABLE_PAIR ABS_PRIVATE_RWI_PROFILE DEVICE_ID",
            ));
        }
        return apply_profile(
            &PathBuf::from(&args[1]),
            &PathBuf::from(&args[2]),
            args[3]
                .to_str()
                .ok_or_else(|| io::Error::other("device_id_invalid"))?,
        );
    }
    let usage = || {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "usage: rwi-agent-package initial|upgrade ABS_RENEWABLE_PAIR_WINDOWS_ROOT DEVICE_ID WINDOWS_BIND WINDOWS_LOCALAPPDATA USER_SID ordinary|admin OLD_MODEL_CERT_PIN OLD_CONTROLLER_CERT_PIN ABS_RWI_AGENT_EXE ABS_NEW_PRIVATE_OUTPUT_DIR",
        )
    };
    if args.len() != 11 {
        return Err(usage());
    }
    let mode = args[0].to_str().ok_or_else(usage)?;
    if !matches!(mode, "initial" | "upgrade") {
        return Err(usage());
    }
    let pair_root = PathBuf::from(&args[1]);
    let device_id = args[2].to_str().ok_or_else(usage)?;
    let bind = args[3].to_str().ok_or_else(usage)?;
    let windows_root = args[4].to_str().ok_or_else(usage)?;
    let user_sid = args[5].to_str().ok_or_else(usage)?;
    let privilege = args[6].to_str().ok_or_else(usage)?;
    let old_model_pin = args[7].to_str().ok_or_else(usage)?;
    let old_controller_pin = args[8].to_str().ok_or_else(usage)?;
    let executable = PathBuf::from(&args[9]);
    let output_dir = PathBuf::from(&args[10]);
    if !pair_root.is_absolute()
        || !executable.is_absolute()
        || !output_dir.is_absolute()
        || !rwi_core::device::valid_id(device_id)
        || bind.parse::<std::net::SocketAddr>().is_err()
        || !user_sid.starts_with("S-1-")
        || !matches!(privilege, "ordinary" | "admin")
        || !windows_root.starts_with("C:\\")
        || windows_root.contains("..")
        || windows_root.contains('/')
    {
        return Err(usage());
    }
    let old_model_pin = rwi_link_trust::PeerPin::parse(old_model_pin)?;
    let old_controller_pin = rwi_link_trust::PeerPin::parse(old_controller_pin)?;
    if old_model_pin.as_str().starts_with("spki:")
        || old_controller_pin.as_str().starts_with("spki:")
    {
        return Err(io::Error::other(
            "journal_identity_must_be_legacy_certificate_pin",
        ));
    }
    let manifest_bytes = Zeroizing::new(rwi_link_trust::read_private(
        &pair_root.join("renewal.json"),
        16384,
    )?);
    let manifest: rwi_link_trust::RenewalManifest = serde_json::from_slice(&manifest_bytes)?;
    let role_pin = |role: &str| {
        manifest
            .peers
            .iter()
            .find(|peer| peer.role == role)
            .map(|peer| peer.pin.clone())
            .ok_or_else(|| io::Error::other("renewal_role_missing"))
    };
    let agent_pin = role_pin("agent")?;
    let controller_pin = role_pin("controller")?;
    let model_pin = role_pin("model")?;
    let image_meta = std::fs::metadata(&executable)?;
    if !image_meta.is_file() || image_meta.len() == 0 || image_meta.len() > 16 * 1024 * 1024 {
        return Err(io::Error::other("windows_agent_image_size_or_type_invalid"));
    }
    let image = Zeroizing::new(std::fs::read(&executable)?);
    let image_hash = rwi_core::digest(&image);
    let windows_pair = format!("{windows_root}\\renewable-win11");
    let windows_state = format!("{windows_root}\\agent-v1\\state");
    let windows_agent_profile = format!("{windows_pair}\\agent");
    let config = serde_json::json!({
        "version": 1,
        "device_id": device_id,
        "bind": bind,
        "identity": {
            "ca": format!("{windows_agent_profile}\\ca.der"),
            "certificate": format!("{windows_agent_profile}\\certificate.der"),
            "private_key": format!("{windows_agent_profile}\\private-key.der"),
            "renewal_bundle": windows_pair,
        },
        "principals": [
            {"certificate": model_pin, "journal_identity": old_model_pin, "observe": true, "input": true},
            {"certificate": controller_pin, "journal_identity": old_controller_pin, "observe": true, "input": false},
        ],
        "state_root": windows_state,
        "platform": {"kind": "windows", "user_sid": user_sid, "privilege": privilege},
    });
    let config_bytes =
        Zeroizing::new(serde_json::to_vec_pretty(&config).map_err(io::Error::other)?);
    let mut files = BTreeMap::new();
    insert_file(&mut files, "agent.json", &config_bytes);
    insert_file(&mut files, "rwi-agent.exe", &image);
    if mode == "initial" {
        for name in [
            "renewal.json",
            "renewal.lock",
            "ca.der",
            "ca-private-key.der",
        ] {
            let bytes = Zeroizing::new(rwi_link_trust::read_private(
                &pair_root.join(name),
                1024 * 1024,
            )?);
            insert_file(&mut files, name, &bytes);
        }
        for role in ["agent", "controller", "model"] {
            for name in ["ca.der", "certificate.der", "private-key.der"] {
                let path = pair_root.join(role).join(name);
                let bytes = Zeroizing::new(rwi_link_trust::read_private(&path, 1024 * 1024)?);
                insert_file(&mut files, &format!("{role}/{name}"), &bytes);
            }
        }
    }
    let package = ImportBundle { version: 2, files };
    let package_bytes = Zeroizing::new(serde_json::to_vec(&package).map_err(io::Error::other)?);
    let package_hash = rwi_core::digest(&package_bytes);
    let directory = rwi_link_trust::PrivateDirectory::create(&output_dir)?;
    directory.write_new("windows-agent.json", &package_bytes)?;
    println!(
        "{}",
        serde_json::json!({
            "package": output_dir.join("windows-agent.json"),
            "sha256": package_hash,
            "bytes": package_bytes.len(),
            "mode": mode,
            "device_id": device_id,
            "binary_sha256": image_hash,
            "agent_pin": agent_pin,
            "controller_pin": controller_pin,
            "model_pin": model_pin,
            "ca_sha256": manifest.ca_sha256,
            "secret_bytes_printed": false,
        })
    );
    Ok(())
}

fn apply_profile(
    pair_root: &std::path::Path,
    profile_path: &std::path::Path,
    device_id: &str,
) -> io::Result<()> {
    let source = Zeroizing::new(rwi_link_trust::read_private(profile_path, 1024 * 1024)?);
    let mut profile: serde_json::Value = serde_json::from_slice(&source)?;
    let manifest_bytes = Zeroizing::new(rwi_link_trust::read_private(
        &pair_root.join("renewal.json"),
        16384,
    )?);
    let manifest: rwi_link_trust::RenewalManifest = serde_json::from_slice(&manifest_bytes)?;
    let peer_pin = |role: &str| {
        manifest
            .peers
            .iter()
            .find(|peer| peer.role == role)
            .map(|peer| peer.pin.clone())
            .ok_or_else(|| io::Error::other("renewal_role_missing"))
    };
    let model_pin = peer_pin("model")?;
    let agent_pin = peer_pin("agent")?;
    let model_certificate = Zeroizing::new(rwi_link_trust::read_private(
        &pair_root.join("model/certificate.der"),
        rwi_link_trust::CERTIFICATE_CAP,
    )?);
    if rwi_link_trust::PeerPin::of_spki_der(&model_certificate)? != model_pin {
        return Err(io::Error::other(
            "model_role_certificate_does_not_match_manifest",
        ));
    }
    let devices = profile
        .get_mut("devices")
        .and_then(serde_json::Value::as_array_mut)
        .ok_or_else(|| io::Error::other("rwi_profile_devices_missing"))?;
    let matches = devices
        .iter()
        .enumerate()
        .filter(|(_, item)| {
            item.get("device_id").and_then(serde_json::Value::as_str) == Some(device_id)
        })
        .map(|(i, _)| i)
        .collect::<Vec<_>>();
    if matches.len() != 1 {
        return Err(io::Error::other("rwi_profile_device_id_not_unique"));
    }
    let index = matches[0];
    let mac_before = devices
        .iter()
        .find(|item| item.get("device_id").and_then(serde_json::Value::as_str) == Some("mac-host"))
        .cloned();
    let windows_before = devices[index].clone();
    let model = pair_root.join("model");
    devices[index]["identity"] = serde_json::json!({
        "ca": model.join("ca.der"),
        "certificate": model.join("certificate.der"),
        "private_key": model.join("private-key.der"),
        "renewal_bundle": pair_root,
    });
    devices[index]["agent_pin"] = serde_json::json!(agent_pin);
    let windows_after = devices[index].clone();
    if windows_before["endpoint"] != windows_after["endpoint"]
        || windows_before["device_id"] != windows_after["device_id"]
    {
        return Err(io::Error::other("rwi_profile_endpoint_identity_changed"));
    }
    let mac_after = devices
        .iter()
        .find(|item| item.get("device_id").and_then(serde_json::Value::as_str) == Some("mac-host"))
        .cloned();
    if mac_before != mac_after {
        return Err(io::Error::other("mac_host_profile_entry_changed"));
    }
    let updated = Zeroizing::new(serde_json::to_vec_pretty(&profile).map_err(io::Error::other)?);
    let parent = profile_path
        .parent()
        .ok_or_else(|| io::Error::other("profile_parent_missing"))?;
    let name = profile_path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| io::Error::other("profile_filename_invalid"))?;
    let directory = rwi_link_trust::PrivateDirectory::open(parent)?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(io::Error::other)?
        .as_secs();
    let backup_name = format!("{name}.before-win11-renewal-{stamp}");
    directory.write_new(&backup_name, &source)?;
    directory.replace(name, &updated)?;
    let actual = Zeroizing::new(rwi_link_trust::read_private(profile_path, 1024 * 1024)?);
    if *actual != *updated {
        return Err(io::Error::other("rwi_profile_atomic_readback_mismatch"));
    }
    println!(
        "{}",
        serde_json::json!({
            "profile": profile_path,
            "backup": parent.join(backup_name),
            "device_id": device_id,
            "sha256_before": rwi_core::digest(&source),
            "sha256_after": rwi_core::digest(&actual),
            "mac_host_entry_unchanged": true,
            "windows_endpoint_unchanged": true,
            "principal_identity": "renewable model role",
            "secret_bytes_printed": false,
        })
    );
    Ok(())
}

fn insert_file(files: &mut BTreeMap<String, FileEntry>, name: &str, bytes: &[u8]) {
    files.insert(
        name.into(),
        FileEntry {
            sha256: rwi_core::digest(bytes),
            base64: STANDARD.encode(bytes),
        },
    );
}
