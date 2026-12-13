//! Build-version, git-SHA, and protocol-feature handshake & drift warnings for `computer.targets`.
//!
//! Ensures split-brain deployments (e.g. a newly deployed `rwi-agent` paired with an older
//! `rwi-mcp`, or vice versa) surface an explicit top-level `version_drift_warnings` array in
//! `computer.targets` rather than silently losing new tool parameters or safety defaults.
use rwi_core::device::{
    DeviceResult,
    build_info::{BuildInfo, current, git_shas_compatible},
};
use serde_json::{Value, json};
use std::collections::BTreeSet;

const REMEDIATION: &str =
    "Run tools/sync_rwi_macos_prod.py (macOS) or redeploy matching rwi-agent.exe.";

pub(super) fn adapter_build_info() -> BuildInfo {
    current("rwi-mcp")
}

pub(super) fn adapter_runtime(instance: &str) -> Value {
    let info = adapter_build_info();
    json!({
        "pid": std::process::id(),
        "instance": instance,
        "version": info.version,
        "git_sha": info.git_sha,
        "protocol_version": info.protocol_version,
        "features": info.features,
    })
}

pub(super) fn server_version_string() -> String {
    let info = adapter_build_info();
    if info.git_sha == "unknown" {
        info.version
    } else {
        format!("{}+git.{}", info.version, info.git_sha)
    }
}

pub(super) fn targets_payload(
    devices: Vec<Value>,
    targets: Vec<Value>,
    profile_error: Option<&str>,
    instance: &str,
) -> DeviceResult {
    let mcp = adapter_build_info();
    let warnings = detect_version_drift(&mcp, &devices);
    let mut data = json!({
        "devices": devices,
        "targets": targets,
        "profile_error": profile_error,
        "service": "healthy",
        "workflow_required": false,
        "adapter_runtime": adapter_runtime(instance),
    });
    if !warnings.is_empty() {
        data["version_drift_warnings"] = Value::Array(warnings);
    }
    DeviceResult::value(data)
}

pub(super) fn detect_version_drift(mcp: &BuildInfo, devices: &[Value]) -> Vec<Value> {
    let mcp_features: BTreeSet<&str> = mcp.features.iter().map(String::as_str).collect();
    let mut warnings = Vec::new();
    for device in devices {
        if device.get("is_error").and_then(Value::as_bool) != Some(false) {
            continue;
        }
        let Some(device_id) = device.get("device_id").and_then(Value::as_str) else {
            continue;
        };
        let Some(state) = device.get("state").and_then(Value::as_object) else {
            continue;
        };
        let Some(raw_build) = state.get("build_info") else {
            warnings.push(json!({
                "device_id": device_id,
                "severity": "warning",
                "kind": "agent_missing_build_info",
                "mcp_version": mcp.version,
                "mcp_git_sha": mcp.git_sha,
                "agent_version": Value::Null,
                "agent_git_sha": Value::Null,
                "agent_only_features": [],
                "mcp_only_features": mcp.features,
                "message": format!(
                    "Device '{device_id}' did not advertise build_info; its rwi-agent binary predates build handshake or differs from rwi-mcp {} ({}).",
                    mcp.version, mcp.git_sha
                ),
                "remediation": REMEDIATION,
            }));
            continue;
        };
        let Ok(agent) = serde_json::from_value::<BuildInfo>(raw_build.clone()) else {
            warnings.push(json!({
                "device_id": device_id,
                "severity": "warning",
                "kind": "agent_build_info_malformed",
                "mcp_version": mcp.version,
                "mcp_git_sha": mcp.git_sha,
                "agent_version": Value::Null,
                "agent_git_sha": Value::Null,
                "agent_only_features": [],
                "mcp_only_features": [],
                "message": format!(
                    "Device '{device_id}' returned malformed build_info; inspect agent deployment."
                ),
                "remediation": REMEDIATION,
            }));
            continue;
        };
        let agent_features: BTreeSet<&str> = agent.features.iter().map(String::as_str).collect();
        let agent_only: Vec<String> = agent_features
            .difference(&mcp_features)
            .map(|&s| s.to_owned())
            .collect();
        let mcp_only: Vec<String> = mcp_features
            .difference(&agent_features)
            .map(|&s| s.to_owned())
            .collect();
        let protocol_mismatch = agent.protocol_version != mcp.protocol_version;
        let version_mismatch = agent.version != mcp.version;
        let sha_mismatch = !git_shas_compatible(&mcp.git_sha, &agent.git_sha);

        if !(protocol_mismatch
            || version_mismatch
            || sha_mismatch
            || !agent_only.is_empty()
            || !mcp_only.is_empty())
        {
            continue;
        }
        let kind = if protocol_mismatch {
            "protocol_version_mismatch"
        } else if !agent_only.is_empty() {
            "agent_ahead_of_mcp"
        } else if !mcp_only.is_empty() {
            "mcp_ahead_of_agent"
        } else if version_mismatch {
            "version_mismatch"
        } else {
            "git_sha_mismatch"
        };
        let message = match kind {
            "protocol_version_mismatch" => format!(
                "Device '{device_id}' protocol v{} differs from rwi-mcp protocol v{}.",
                agent.protocol_version, mcp.protocol_version
            ),
            "agent_ahead_of_mcp" => format!(
                "Device '{device_id}' rwi-agent ({} / {}) advertises newer features {:?} missing from rwi-mcp ({} / {}); rebuild and redeploy rwi-mcp.",
                agent.version, agent.git_sha, agent_only, mcp.version, mcp.git_sha
            ),
            "mcp_ahead_of_agent" => format!(
                "rwi-mcp ({} / {}) advertises newer features {:?} missing from device '{device_id}' rwi-agent ({} / {}); redeploy rwi-agent.",
                mcp.version, mcp.git_sha, mcp_only, agent.version, agent.git_sha
            ),
            "version_mismatch" => format!(
                "Device '{device_id}' rwi-agent version {} differs from rwi-mcp version {}.",
                agent.version, mcp.version
            ),
            _ => format!(
                "Device '{device_id}' rwi-agent commit {} differs from rwi-mcp commit {}.",
                agent.git_sha, mcp.git_sha
            ),
        };
        warnings.push(json!({
            "device_id": device_id,
            "severity": "warning",
            "kind": kind,
            "mcp_version": mcp.version,
            "mcp_git_sha": mcp.git_sha,
            "agent_version": agent.version,
            "agent_git_sha": agent.git_sha,
            "agent_only_features": agent_only,
            "mcp_only_features": mcp_only,
            "message": message,
            "remediation": REMEDIATION,
        }));
    }
    warnings
}

/// Two-stage budget compaction for `version_drift_warnings` and `adapter_runtime.features`:
/// Stage 1 strips redundant prose (`message`/`remediation`) while retaining structured fields;
/// Stage 2 truncates long `agent_only_features`/`mcp_only_features` arrays and `adapter_runtime.features`
/// if payload still exceeds `budget`, recording exact omitted pointers for `computer.result`.
pub(super) fn compact_for_targets_budget(
    data: &mut Value,
    budget: usize,
    omitted: &mut Vec<&'static str>,
) -> bool {
    let mut changed = false;
    if serde_json::to_vec(data).map(|b| b.len()).unwrap_or(0) > budget
        && let Some(warnings) = data
            .get_mut("version_drift_warnings")
            .and_then(Value::as_array_mut)
    {
        let mut compacted_prose = false;
        for (idx, w) in warnings.iter_mut().enumerate() {
            if let Some(obj) = w.as_object_mut() {
                let removed_msg = obj.remove("message").is_some();
                let removed_rem = obj.remove("remediation").is_some();
                if removed_msg || removed_rem {
                    obj.insert(
                        "details_pointer".into(),
                        Value::String(format!("/version_drift_warnings/{idx}")),
                    );
                    compacted_prose = true;
                }
            }
        }
        if compacted_prose {
            omitted.push(
                "/version_drift_warnings/*/{message,remediation} prose (raw in computer.result)",
            );
            changed = true;
        }
    }
    if serde_json::to_vec(data).map(|b| b.len()).unwrap_or(0) > budget {
        let mut trimmed_features = false;
        if let Some(warnings) = data
            .get_mut("version_drift_warnings")
            .and_then(Value::as_array_mut)
        {
            for (idx, w) in warnings.iter_mut().enumerate() {
                let Some(obj) = w.as_object_mut() else {
                    continue;
                };
                for (key, trunc_key) in [
                    ("agent_only_features", "agent_only_features_truncated_count"),
                    ("mcp_only_features", "mcp_only_features_truncated_count"),
                ] {
                    if let Some(arr) = obj.get_mut(key).and_then(Value::as_array_mut)
                        && arr.len() > 4
                    {
                        let dropped = arr.len() - 4;
                        arr.truncate(4);
                        obj.insert(trunc_key.into(), json!(dropped));
                        obj.entry("details_pointer".to_owned()).or_insert_with(|| {
                            Value::String(format!("/version_drift_warnings/{idx}"))
                        });
                        trimmed_features = true;
                    }
                }
            }
        }
        if serde_json::to_vec(data).map(|b| b.len()).unwrap_or(0) > budget
            && let Some(rt) = data
                .get_mut("adapter_runtime")
                .and_then(Value::as_object_mut)
            && rt.remove("features").is_some()
        {
            rt.insert(
                "details_pointer".into(),
                Value::String("/adapter_runtime".into()),
            );
            trimmed_features = true;
        }
        if serde_json::to_vec(data).map(|b| b.len()).unwrap_or(0) > budget
            && let Some(devices) = data.get_mut("devices").and_then(Value::as_array_mut)
        {
            for (idx, dev) in devices.iter_mut().enumerate() {
                if let Some(bi) = dev
                    .pointer_mut("/state/build_info")
                    .and_then(Value::as_object_mut)
                    && bi.remove("features").is_some()
                {
                    bi.insert(
                        "details_pointer".into(),
                        Value::String(format!("/devices/{idx}/state/build_info")),
                    );
                    trimmed_features = true;
                }
            }
        }
        if trimmed_features {
            omitted.push(
                "/version_drift_warnings/*/*_features, /adapter_runtime/features, and /devices/*/state/build_info/features (raw in computer.result)",
            );
            changed = true;
        }
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gateway::presentation::{Presentation, TargetsTextProjection};

    fn sample_mcp() -> BuildInfo {
        BuildInfo {
            component: "rwi-mcp".into(),
            version: "0.4.0-m3a.7".into(),
            git_sha: "0e359e986fba".into(),
            protocol_version: 2,
            features: vec![
                "device_wire_v2".into(),
                "snapshot_jpeg_q70_v1".into(),
                "targets_build_handshake_v1".into(),
            ],
        }
    }

    #[test]
    fn synced_agent_produces_zero_drift_warnings_and_offline_devices_are_skipped() {
        let mcp = sample_mcp();
        let mut agent = mcp.clone();
        agent.component = "rwi-agent".into();
        let devices = vec![
            json!({"device_id": "mac-local", "is_error": false, "state": {"availability": "available", "build_info": agent}}),
            json!({"device_id": "win-offline", "is_error": true, "state": {"code": "device_connection_failed"}}),
        ];
        assert!(detect_version_drift(&mcp, &devices).is_empty());
    }

    #[test]
    fn detects_missing_build_info_agent_ahead_mcp_ahead_and_git_sha_drift() {
        let mcp = sample_mcp();
        let mut ahead = mcp.clone();
        ahead.component = "rwi-agent".into();
        ahead.git_sha = "12a606a880ac".into();
        ahead.features.push("future_feature_v9".into());

        let mut sha_only = mcp.clone();
        sha_only.component = "rwi-agent".into();
        sha_only.git_sha = "deadbeef1234".into();

        let devices = vec![
            json!({"device_id": "legacy-agent", "is_error": false, "state": {"availability": "available"}}),
            json!({"device_id": "newer-agent", "is_error": false, "state": {"availability": "available", "build_info": ahead}}),
            json!({"device_id": "sha-drift", "is_error": false, "state": {"availability": "available", "build_info": sha_only}}),
        ];
        let warnings = detect_version_drift(&mcp, &devices);
        assert_eq!(warnings.len(), 3);
        assert_eq!(warnings[0]["device_id"], "legacy-agent");
        assert_eq!(warnings[0]["kind"], "agent_missing_build_info");
        assert_eq!(warnings[1]["device_id"], "newer-agent");
        assert_eq!(warnings[1]["kind"], "agent_ahead_of_mcp");
        assert_eq!(
            warnings[1]["agent_only_features"],
            json!(["future_feature_v9"])
        );
        assert_eq!(warnings[2]["device_id"], "sha-drift");
        assert_eq!(warnings[2]["kind"], "git_sha_mismatch");
    }

    #[test]
    fn targets_payload_and_presentation_preserve_version_drift_warnings_under_budget_and_summary() {
        let mut stale_agent = adapter_build_info();
        stale_agent.component = "rwi-agent".into();
        stale_agent.version = "0.3.9-old".into();
        let devices = vec![json!({
            "device_id": "mac-local",
            "is_error": false,
            "state": {
                "device_id": "mac-local",
                "instance": "inst-1",
                "platform": "macos",
                "availability": "available",
                "service": "healthy",
                "build_info": stale_agent,
                "capabilities": vec![json!({"id":"computer.snapshot","implemented":true,"available":true,"authorized":true,"reason":null}); 40],
                "executor_features": {"padding": "x".repeat(18_000)},
            }
        })];
        let targets = vec![json!({
            "target": "mac-local:inst-1:desktop",
            "capabilities": {"adapter": "rust-macos-native", "platform": "macos"}
        })];
        let raw = targets_payload(devices, targets, None, "adapter-1");
        assert_eq!(
            raw.data["version_drift_warnings"][0]["kind"],
            "version_mismatch"
        );
        let mut pres = Presentation::default();
        let projected = pres.project("computer.targets", raw);
        assert_eq!(
            projected.data["version_drift_warnings"][0]["kind"], "version_mismatch",
            "16 KiB compaction must preserve top-level version_drift_warnings"
        );
        let summary = pres
            .targets_text_for(&projected, TargetsTextProjection::StructuredSummaryV1)
            .expect("structured_summary_v1 projection");
        assert_eq!(
            summary["version_drift_warnings"][0]["kind"], "version_mismatch",
            "structured_summary_v1 must preserve top-level version_drift_warnings"
        );
    }

    #[test]
    fn two_drifted_devices_compact_warning_prose_and_stay_within_16_kib_budget() {
        let mut ahead = adapter_build_info();
        ahead.component = "rwi-agent".into();
        ahead.git_sha = "12a606a880ac".into();
        ahead.features.push("future_feature_v9".into());

        let devices = vec![
            json!({
                "device_id": "mac-host",
                "is_error": false,
                "state": {
                    "device_id": "mac-host",
                    "instance": "mac-inst",
                    "platform": "macos",
                    "availability": "available",
                    "service": "healthy",
                    "build_info": ahead,
                    "capabilities": vec![json!({"id":"computer.snapshot","implemented":true,"available":true,"authorized":true,"reason":null}); 40],
                    "executor_features": {"padding": "x".repeat(12_000)},
                }
            }),
            json!({
                "device_id": "win-phys-x64",
                "is_error": false,
                "state": {
                    "device_id": "win-phys-x64",
                    "instance": "win-inst",
                    "platform": "windows",
                    "availability": "available",
                    "service": "healthy",
                    "capabilities": vec![json!({"id":"computer.snapshot","implemented":true,"available":true,"authorized":true,"reason":null}); 40],
                    "executor_features": {"padding": "y".repeat(12_000)},
                }
            }),
        ];
        let targets = vec![
            json!({
                "target": "mac-host:mac-inst:desktop",
                "capabilities": {"adapter": "rust-macos-native", "platform": "macos", "extra_detail": "m".repeat(5_000)}
            }),
            json!({
                "target": "win-phys-x64:win-inst:desktop",
                "capabilities": {"adapter": "rust-windows-native", "platform": "windows", "extra_detail": "w".repeat(5_000)}
            }),
        ];
        let raw = targets_payload(devices, targets, None, "adapter-2");
        assert_eq!(
            raw.data["version_drift_warnings"].as_array().unwrap().len(),
            2
        );

        let mut pres = Presentation::default();
        let projected = pres.project("computer.targets", raw);
        let projected_bytes = serde_json::to_vec(&projected.data).unwrap().len();
        assert!(
            projected_bytes <= 16 * 1024,
            "2-device drifted computer.targets ({projected_bytes} B) exceeded 16 KiB budget"
        );
        assert!(projected.data["presentation"].get("over_budget").is_none());
        let warnings = projected.data["version_drift_warnings"].as_array().unwrap();
        assert_eq!(warnings.len(), 2);
        assert_eq!(warnings[0]["device_id"], "mac-host");
        assert_eq!(warnings[0]["kind"], "agent_ahead_of_mcp");
        assert_eq!(
            warnings[0]["agent_only_features"],
            json!(["future_feature_v9"])
        );
        assert_eq!(warnings[1]["device_id"], "win-phys-x64");
        assert_eq!(warnings[1]["kind"], "agent_missing_build_info");
    }

    #[test]
    fn oversized_drift_feature_arrays_trigger_stage_two_truncation_within_16_kib() {
        use super::super::presentation::Presentation;

        let long_features: Vec<String> = (0..40)
            .map(|i| format!("experimental_long_protocol_capability_feature_flag_{i:02}_v9"))
            .collect();
        let make_dev = |id: &str| {
            json!({
                "device_id": id,
                "is_error": false,
                "state": {
                    "device_id": id,
                    "instance": format!("{id}-inst"),
                    "platform": "macos",
                    "availability": "available",
                    "service": "healthy",
                    "build_info": {
                        "component": "rwi-agent",
                        "version": rwi_core::device::build_info::BUILD_VERSION,
                        "git_sha": "deadbeef1234",
                        "protocol_version": rwi_core::device::PROTOCOL_VERSION,
                        "features": long_features,
                    },
                    "capabilities": vec![json!({"id":"computer.snapshot","implemented":true,"available":true,"authorized":true,"reason":null}); 40],
                }
            })
        };
        let devices = vec![make_dev("mac-a"), make_dev("mac-b"), make_dev("mac-c")];
        let targets = vec![json!({
            "target": "mac-a:mac-a-inst:desktop",
            "capabilities": {"adapter": "rust-macos-native", "platform": "macos", "pad": "x".repeat(4_000)}
        })];
        let raw = targets_payload(devices, targets, None, "adapter-3");
        let mut pres = Presentation::default();
        let projected = pres.project("computer.targets", raw);
        let projected_bytes = serde_json::to_vec(&projected.data).unwrap().len();
        assert!(
            projected_bytes <= 16 * 1024,
            "oversized feature-array drift targets ({projected_bytes} B) exceeded 16 KiB"
        );
        let warnings = projected.data["version_drift_warnings"].as_array().unwrap();
        assert_eq!(warnings.len(), 3);
        assert!(
            warnings[0]["agent_only_features"].as_array().unwrap().len() <= 4,
            "stage-2 feature truncation should cap long feature arrays"
        );
        assert!(
            warnings[0]["agent_only_features_truncated_count"]
                .as_u64()
                .unwrap()
                > 0
        );
    }
}
