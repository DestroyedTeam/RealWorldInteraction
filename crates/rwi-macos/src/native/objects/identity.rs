//! Bounded, non-private explanation of the existing identity comparison only.
use rwi_core::{Fault, Result, digest, fault};
use serde::Serialize;

#[derive(Clone, Debug, Serialize)]
pub(crate) struct ReadStatus {
    availability: &'static str,
    native_error: Option<i64>,
}
impl ReadStatus {
    pub(crate) fn observed() -> Self {
        Self {
            availability: "observed",
            native_error: None,
        }
    }
    pub(crate) fn failed(code: Option<i64>) -> Self {
        Self {
            availability: "failed",
            native_error: code,
        }
    }
    pub(crate) fn from_read<T>(read: &Result<T>, name: &str) -> Self {
        match read {
            Ok(_) => Self::observed(),
            Err(error) => {
                let code = error
                    .diagnostic
                    .as_ref()
                    .and_then(|d| d["ax_error"].as_i64());
                if crate::ffi::attribute_is_absent(error, name) {
                    Self {
                        availability: "absent",
                        native_error: code,
                    }
                } else {
                    Self::failed(code)
                }
            }
        }
    }
}
#[derive(Clone)]
pub(crate) struct Evidence {
    hashes: [String; 4],
    rect: [f64; 4],
    subrole_read: ReadStatus,
    identifier_read: ReadStatus,
}
impl Evidence {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new(
        owner: &str,
        identifier: &str,
        role: &str,
        subrole: Option<&str>,
        rect: [f64; 4],
        subrole_read: ReadStatus,
        identifier_read: ReadStatus,
    ) -> Self {
        Self {
            hashes: [
                digest(owner.as_bytes()),
                digest(identifier.as_bytes()),
                digest(role.as_bytes()),
                digest(format!("{subrole:?}").as_bytes()),
            ],
            rect,
            subrole_read,
            identifier_read,
        }
    }
    /// True when two observations have identical non-geometry identity and dimensions
    /// (`w`, `h`), differing only in `(x, y)` origin (e.g. Chromium `AXWebArea` transient offset).
    pub(crate) fn pure_translation_from(&self, other: &Self) -> bool {
        self.hashes == other.hashes
            && (self.rect[2] - other.rect[2]).abs() <= 0.5
            && (self.rect[3] - other.rect[3]).abs() <= 0.5
            && self.rect != other.rect
    }
}
#[derive(Clone)]
pub(crate) struct Snapshot {
    pub(crate) evidence: Option<Evidence>,
    pub(crate) serial: u64,
}
pub(crate) fn changed_fault(before: Option<&Snapshot>, after: Option<&Snapshot>) -> Fault {
    let mut error = fault(
        "semantic_target_changed",
        "The retained object's current identity/geometry changed; no substitution.",
    );
    let diff=before.zip(after).and_then(|(a,b)|a.evidence.as_ref().zip(b.evidence.as_ref()).map(|(x,y)| {
        serde_json::json!({"changed":{"owner_epoch":x.hashes[0]!=y.hashes[0],"identifier":x.hashes[1]!=y.hashes[1],"role":x.hashes[2]!=y.hashes[2],"subrole":x.hashes[3]!=y.hashes[3],"geometry":x.rect!=y.rect,"object_serial":a.serial!=b.serial,"pure_translation":y.pure_translation_from(x),"pure_geometry_shift":x.hashes==y.hashes && x.rect!=y.rect},
            "before":{"bounds":x.rect,"subrole_read":x.subrole_read,"identifier_read":x.identifier_read},
            "after":{"bounds":y.rect,"subrole_read":y.subrole_read,"identifier_read":y.identifier_read}})
    }));
    error.diagnostic = Some(Box::new(
        serde_json::json!({"scope":"retained_semantic_identity_redescription","identity_evidence_available":diff.is_some(),"difference":diff,"raw_private_values_included":false,"native_dispatch_entered":false,"replay_allowed":false}),
    ));
    error
}
#[cfg(test)]
mod tests {
    use super::*;
    fn state(rect: [f64; 4], serial: u64, identifier: &str, status: ReadStatus) -> Snapshot {
        Snapshot {
            evidence: Some(Evidence::new(
                "epoch",
                identifier,
                "AXMenuItem",
                Some(""),
                rect,
                ReadStatus::observed(),
                status,
            )),
            serial,
        }
    }
    #[test]
    fn f413_semantic_diff_reports_geometry_and_real_error_without_private_values() {
        let a = state(
            [0., 0., 100., 50.],
            1,
            "PRIVATE_NATIVE_ID",
            ReadStatus::observed(),
        );
        let b = state([0., 1., 100., 50.], 2, "", ReadStatus::failed(Some(-25204)));
        let d = changed_fault(Some(&a), Some(&b)).diagnostic.unwrap();
        assert_eq!(d["difference"]["changed"]["geometry"], true);
        assert_eq!(d["difference"]["changed"]["identifier"], true);
        assert_eq!(
            d["difference"]["after"]["identifier_read"]["native_error"],
            -25204
        );
        assert!(!d.to_string().contains("PRIVATE_NATIVE_ID"));
        assert!(!d.to_string().contains("AXMenuItem"));
        assert_eq!(d["replay_allowed"], false);
        assert_eq!(d["native_dispatch_entered"], false);
    }
    #[test]
    fn f413_unknown_evidence_is_unknown_not_fabricated_success() {
        let d = changed_fault(None, None).diagnostic.unwrap();
        assert_eq!(d["identity_evidence_available"], false);
        assert!(d["difference"].is_null());
        assert_eq!(
            serde_json::to_value(ReadStatus::failed(None)).unwrap()["native_error"],
            serde_json::Value::Null
        );
    }
}
