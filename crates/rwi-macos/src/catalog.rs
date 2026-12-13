//! Bounded, context-local on-screen catalog. Fingerprints are not window birth IDs.
#[cfg(test)]
use crate::geometry::Rect;
use crate::native::Window;
use rwi_core::{DiscoveryQuery, Identity, Result, WindowRelation, WindowSelection, digest, fault};
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

pub(crate) const CATALOG_TTL_MS: u64 = 90_000;
const TTL: Duration = Duration::from_millis(CATALOG_TTL_MS);

/// Strip volatile parenthetical memory-usage readouts (e.g. ` (9.6 MiB)`) from titles.
pub(crate) fn normalize_volatile_title(title: &str) -> String {
    let mut out = String::with_capacity(title.len());
    let mut rest = title;
    while let Some(open) = rest.find('(') {
        if let Some(rel_close) = rest[open + 1..].find(')') {
            let inner = rest[open + 1..open + 1 + rel_close].trim();
            if is_memory_usage_tag(inner) {
                out.push_str(rest[..open].trim_end_matches(' '));
                rest = &rest[open + 1 + rel_close + 1..];
                continue;
            }
        }
        out.push_str(&rest[..open + 1]);
        rest = &rest[open + 1..];
    }
    out.push_str(rest);
    out
}

fn is_memory_usage_tag(text: &str) -> bool {
    let mut parts = text.split_whitespace();
    let (Some(num), Some(unit), None) = (parts.next(), parts.next(), parts.next()) else {
        return false;
    };
    let valid_unit = matches!(unit, "B" | "KB" | "MB" | "GB" | "KiB" | "MiB" | "GiB");
    valid_unit
        && !num.is_empty()
        && num
            .bytes()
            .all(|b| b.is_ascii_digit() || matches!(b, b'.' | b','))
        && num.bytes().any(|b| b.is_ascii_digit())
}
const PAGE_ROWS: usize = 8;
const PAGE_BYTES: usize = 12 * 1024;
const MAX_SNAPSHOTS: usize = 8;
const MAX_TOTAL_ROWS: usize = 2048;
static NEXT_CONTEXT: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Debug, Serialize)]
#[cfg_attr(test, derive(PartialEq))]
pub(crate) struct WindowRecord {
    pub window: String,
    pub pid: u32,
    pub process_start: String,
    pub native_epoch: String,
    pub bounds: [f64; 4],
    pub title: Option<String>,
    pub title_truncated: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub owner_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bundle_id: Option<String>,
    /// Single unrotated active display containing this window (`built_in` separates laptop panel).
    pub display: Option<DisplayRecord>,
    /// No capture/pixel input authority; only advertised AX actions.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub semantic_only: bool,
}

fn bound_utf8(text: &str, max_bytes: usize) -> String {
    let mut end = text.len().min(max_bytes);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text[..end].to_owned()
}

fn clean_opt_label(value: Option<&str>) -> Option<String> {
    value
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| bound_utf8(s, 256))
}
#[derive(Clone, Debug, PartialEq, Serialize)]
pub(crate) struct DisplayRecord {
    pub id: u32,
    /// ColorSync UUID when available (stable across virtual-display reconnects).
    pub uuid: Option<String>,
    pub built_in: bool,
    pub bounds: [f64; 4],
    pub pixels: [u64; 2],
    pub rotation: f64,
}
/// Optional call-site policy: a window may only be bound when its containing
/// display matches. Windows without an unambiguous display never match.
#[derive(Clone, Copy, Debug)]
pub struct AuthorizedDisplay {
    pub built_in: bool,
    pub id: Option<u32>,
    /// Whether binding may implicitly move a window onto the authorized display (off by default).
    pub place_on_bind: bool,
}
impl AuthorizedDisplay {
    pub(crate) fn allows(&self, display: Option<&DisplayRecord>) -> bool {
        display.is_some_and(|display| {
            display.built_in == self.built_in && self.id.is_none_or(|id| display.id == id)
        })
    }
}
impl DisplayRecord {
    pub(crate) fn from_native(display: &crate::native::Display) -> Self {
        Self {
            id: display.id,
            uuid: display.uuid.clone(),
            built_in: display.built_in,
            bounds: [
                display.rect.x,
                display.rect.y,
                display.rect.w,
                display.rect.h,
            ],
            pixels: display.pixels,
            rotation: display.rotation,
        }
    }
}
impl WindowRecord {
    pub(crate) fn from_native(
        identity: &Identity,
        w: &Window,
        process: String,
        display: Option<&crate::native::Display>,
    ) -> Result<Self> {
        if !w.rect.valid() || !w.alpha.is_finite() {
            return Err(fault(
                "window_geometry_unknown",
                "Window geometry cannot be safely catalogued.",
            ));
        }
        let display = display.map(DisplayRecord::from_native);
        let normalized_title = w.title.as_deref().map(normalize_volatile_title);
        // Display reconnection, scale or placement changes invalidate the same
        // observed window just like geometry/title/process changes do.
        let native_epoch = digest(
            format!(
                "{}:{process}:{}:{:?}:{}:{:?}:{display:?}",
                identity.key(),
                w.id,
                w.rect,
                w.alpha,
                normalized_title
            )
            .as_bytes(),
        );
        let title = w.title.as_deref().map(|t| bound_utf8(t, 1024));
        let owner_name = clean_opt_label(w.owner_name.as_deref());
        Ok(Self {
            window: format!("cgwindow:{}", w.id),
            pid: w.pid,
            process_start: process,
            native_epoch,
            bounds: [w.rect.x, w.rect.y, w.rect.w, w.rect.h],
            title_truncated: w.title.as_ref().is_some_and(|t| t.len() > 1024),
            title,
            owner_name,
            bundle_id: None,
            display,
            semantic_only: false,
        })
    }
    pub(crate) fn with_app_identity(
        mut self,
        fallback_owner: Option<&str>,
        bundle_id: Option<&str>,
    ) -> Self {
        if self.owner_name.is_none() {
            self.owner_name = clean_opt_label(fallback_owner);
        }
        if self.bundle_id.is_none() {
            self.bundle_id = clean_opt_label(bundle_id);
        }
        self
    }
    pub(crate) fn logical(mut self) -> Self {
        self.semantic_only = true;
        self.native_epoch = digest(format!("{}:focused_ax_dialog", self.native_epoch).as_bytes());
        self
    }
    /// Compares authoritative native observation fields while ignoring
    /// discovery-only app-identity enrichment (`owner_name`, `bundle_id`).
    pub(crate) fn same_authoritative_observation(&self, current: &Self) -> bool {
        self.window == current.window
            && self.pid == current.pid
            && self.process_start == current.process_start
            && self.native_epoch == current.native_epoch
            && self.bounds == current.bounds
            && self.title == current.title
            && self.title_truncated == current.title_truncated
            && self.display == current.display
            && self.semantic_only == current.semantic_only
    }
    pub(crate) fn require_same(&self, current: &Self) -> Result<()> {
        if !self.same_authoritative_observation(current) {
            return Err(fault(
                "window_epoch_changed",
                "Observed CGWindowID/PID/process/bounds/title/display fingerprint changed; discover and select explicitly.",
            ));
        }
        Ok(())
    }
    #[cfg(test)]
    pub(crate) fn rect(&self) -> Rect {
        let [x, y, w, h] = self.bounds;
        Rect { x, y, w, h }
    }
}

struct Snapshot {
    rows: Vec<WindowRecord>,
    at: Instant,
    id: String,
    header: Value,
}
impl Snapshot {
    fn fresh(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.at) <= TTL
    }
    fn page(&self, offset: usize) -> Result<Value> {
        if offset > self.rows.len() || (offset == self.rows.len() && offset != 0) {
            return Err(fault(
                "invalid_catalog_cursor",
                "Cursor is outside this bounded catalog.",
            ));
        }
        let mut count = (self.rows.len() - offset).min(PAGE_ROWS);
        loop {
            let mut page = self.header.clone();
            let end = offset + count;
            page["windows"] = json!(&self.rows[offset..end]);
            page["catalog_id"] = json!(self.id);
            page["next_cursor"] = if end < self.rows.len() {
                json!(format!("{}/{end}", self.id))
            } else {
                Value::Null
            };
            page["matching_windows"] = json!(self.rows.len());
            page["complete"] = json!(
                offset == 0 && end == self.rows.len() && page["enumeration_complete"] == true
            );
            page["catalog_ttl_ms"] = json!(TTL.as_millis() as u64);
            page["catalog_cache"] = json!({
                "mode": "multi_snapshot",
                "max_snapshots": MAX_SNAPSHOTS,
                "max_total_rows": MAX_TOTAL_ROWS,
                "per_snapshot_ttl_ms": TTL.as_millis() as u64,
            });
            if serde_json::to_vec(&page)
                .map_err(|_| fault("catalog_encoding", "Invalid native catalog metadata."))?
                .len()
                <= PAGE_BYTES
            {
                return Ok(page);
            }
            if count <= 1 {
                return Err(fault(
                    "catalog_page_budget",
                    "One catalog record/header exceeds the public 12 KiB budget.",
                ));
            }
            count -= 1;
        }
    }
}

/// Discovery queries retain separate snapshots in this desktop context. Neither
/// a later query nor a page read refreshes the original snapshot's authority.
pub(crate) struct Catalog {
    snapshots: VecDeque<Snapshot>,
    context: String,
    sequence: u64,
}
impl Default for Catalog {
    fn default() -> Self {
        Self {
            snapshots: VecDeque::new(),
            context: digest(
                format!(
                    "{:?}:{}",
                    std::time::SystemTime::now(),
                    NEXT_CONTEXT.fetch_add(1, Ordering::Relaxed)
                )
                .as_bytes(),
            ),
            sequence: 0,
        }
    }
}
fn attach_modals_within_budget(page: &mut Value, modals: &[Value]) {
    for count in (1..=modals.len()).rev() {
        page["desktop_system_modals"] = json!(&modals[..count]);
        if serde_json::to_vec(page).is_ok_and(|b| b.len() <= PAGE_BYTES) {
            return;
        }
    }
    if let Some(obj) = page.as_object_mut() {
        obj.remove("desktop_system_modals");
    }
}
impl Catalog {
    #[cfg(test)]
    pub(crate) fn replace(&mut self, rows: Vec<WindowRecord>, header: Value) -> Result<Value> {
        self.replace_with_modals(rows, header, &[])
    }
    pub(crate) fn replace_with_modals(
        &mut self,
        rows: Vec<WindowRecord>,
        header: Value,
        desktop_modals: &[Value],
    ) -> Result<Value> {
        if rows.len() > MAX_TOTAL_ROWS
            || rows
                .iter()
                .enumerate()
                .any(|(i, w)| rows[..i].iter().any(|p| p.window == w.window))
        {
            return Err(fault(
                "catalog_identity_ambiguous",
                "Native catalog exceeds its bound or repeats a CGWindowID; no binding is accepted.",
            ));
        }
        if !header.is_object() {
            return Err(fault(
                "catalog_encoding",
                "Native catalog metadata must be an object.",
            ));
        }
        if serde_json::to_vec(&header)
            .map_err(|_| fault("catalog_encoding", "Invalid native catalog metadata."))?
            .len()
            > PAGE_BYTES
        {
            return Err(fault(
                "catalog_page_budget",
                "Native catalog metadata exceeds the public 12 KiB budget.",
            ));
        }
        let sequence = self.sequence.checked_add(1).ok_or_else(|| {
            fault(
                "catalog_sequence_exhausted",
                "Create a new desktop context before discovering again.",
            )
        })?;
        let now = Instant::now();
        let candidate = Snapshot {
            rows,
            at: now,
            id: digest(format!("{}:{sequence}", self.context).as_bytes()),
            header,
        };
        // Validate before pruning/eviction so refused metadata never destroys
        // a previously returned cursor or selectable observation.
        let mut page = candidate.page(0)?;
        attach_modals_within_budget(&mut page, desktop_modals);
        self.snapshots.retain(|snapshot| snapshot.fresh(now));
        let mut retained_rows: usize = self.snapshots.iter().map(|s| s.rows.len()).sum();
        while self.snapshots.len() >= MAX_SNAPSHOTS
            || retained_rows + candidate.rows.len() > MAX_TOTAL_ROWS
        {
            if let Some(oldest) = self.snapshots.pop_front() {
                retained_rows -= oldest.rows.len();
            }
        }
        self.snapshots.push_back(candidate);
        self.sequence = sequence;
        Ok(page)
    }
    pub(crate) fn page(&self, cursor: Option<&str>) -> Result<Value> {
        let now = Instant::now();
        let (snapshot, offset) = if let Some(cursor) = cursor {
            let (id, offset) = cursor
                .split_once('/')
                .ok_or_else(|| fault("invalid_catalog_cursor", "Use the returned next_cursor."))?;
            let offset = offset
                .parse::<usize>()
                .map_err(|_| fault("invalid_catalog_cursor", "Use the returned next_cursor."))?;
            let snapshot = self
                .snapshots
                .iter()
                .find(|snapshot| snapshot.id == id && snapshot.fresh(now))
                .ok_or_else(|| {
                    fault(
                        "cursor_expired",
                        "This discovery cursor expired, was evicted, or belongs to another context; discover again.",
                    )
                })?;
            (snapshot, offset)
        } else {
            let snapshot = self
                .snapshots
                .back()
                .filter(|snapshot| snapshot.fresh(now))
                .ok_or_else(Self::expired)?;
            (snapshot, 0)
        };
        snapshot.page(offset)
    }
    fn expired() -> rwi_core::Fault {
        fault(
            "catalog_expired",
            "Discover again before selecting; cached window rows are not current facts.",
        )
    }
    pub(crate) fn select(&self, selection: &WindowSelection) -> Result<WindowRecord> {
        let now = Instant::now();
        if !self.snapshots.iter().any(|snapshot| snapshot.fresh(now)) {
            return Err(Self::expired());
        }
        if !matches!(selection.relation, WindowRelation::Initial) {
            return Err(fault(
                "capability_unavailable",
                "Native macOS owner-chain transitions are not implemented. Use a fresh explicit initial selection under the same authorized desktop; this does not activate it.",
            ));
        }
        let mut matches = self
            .snapshots
            .iter()
            .filter(|snapshot| snapshot.fresh(now))
            .flat_map(|snapshot| &snapshot.rows)
            .filter(|w| {
                w.window == selection.window
                    && w.pid == selection.pid
                    && w.native_epoch == selection.native_epoch
            });
        let found = matches.next().ok_or_else(|| {
            fault(
                "window_not_discovered",
                "Select an exact fresh catalog entry, never a title/PID substitute.",
            )
        })?;
        if matches.any(|other| !other.same_authoritative_observation(found)) {
            return Err(fault(
                "catalog_identity_ambiguous",
                "Matching CGWindowID/PID/epoch observations disagree; wait for expiry or open a fresh context, then discover and select explicitly.",
            ));
        }
        Ok(found.clone())
    }
}

/// Computes the exact sanitized `(owner_name, bundle_id)` that `WindowRecord::with_app_identity`
/// will emit so discovery filtering and returned row fields can never disagree.
pub(crate) fn effective_app_identity(
    cg_owner: Option<&str>,
    fallback_owner: Option<&str>,
    bundle_id: Option<&str>,
) -> (Option<String>, Option<String>) {
    let owner = clean_opt_label(cg_owner).or_else(|| clean_opt_label(fallback_owner));
    let bundle = clean_opt_label(bundle_id);
    (owner, bundle)
}

pub(crate) fn matches_effective_query(
    window: &Window,
    fallback_owner: Option<&str>,
    bundle_id: Option<&str>,
    query: &DiscoveryQuery,
) -> bool {
    let (effective_owner, effective_bundle) =
        effective_app_identity(window.owner_name.as_deref(), fallback_owner, bundle_id);
    query.pid.is_none_or(|pid| pid == window.pid)
        && query.title_contains.as_ref().is_none_or(|title| {
            window
                .title
                .as_ref()
                .is_some_and(|v| v.to_lowercase().contains(&title.to_lowercase()))
        })
        && query.owner_contains.as_ref().is_none_or(|owner| {
            let needle = owner.to_lowercase();
            effective_owner
                .as_deref()
                .is_some_and(|v| v.to_lowercase().contains(&needle))
                || effective_bundle
                    .as_deref()
                    .is_some_and(|b| b.to_lowercase().contains(&needle))
        })
}

#[cfg(test)]
pub(crate) fn matches_query_with_bundle(
    window: &Window,
    bundle_id: Option<&str>,
    query: &DiscoveryQuery,
) -> bool {
    matches_effective_query(window, None, bundle_id, query)
}

#[cfg(test)]
pub(crate) fn matches_query(window: &Window, query: &DiscoveryQuery) -> bool {
    matches_effective_query(window, None, None, query)
}

type IdentityPair = (Option<String>, Option<String>);
type IdentityCache = std::collections::HashMap<(u32, String), IdentityPair>;

fn lookup_pid_identity(cache: &mut IdentityCache, pid: u32, process: &str) -> IdentityPair {
    cache
        .entry((pid, process.to_owned()))
        .or_insert_with(|| crate::native::app_icon::process_identity_for_pid(pid))
        .clone()
}

pub(crate) fn build_discovery_rows(
    identity: &Identity,
    native: Vec<Window>,
    display_list: Option<&[crate::native::Display]>,
    query: &DiscoveryQuery,
    invalid_rows: usize,
) -> Result<(Vec<WindowRecord>, usize, usize)> {
    let mut rows = Vec::new();
    let mut unknown = invalid_rows;
    let mut missing_owners = 0usize;
    let mut pid_identities = IdentityCache::new();
    for window in native {
        rwi_core::operation::checkpoint("macos_discovery_row")?;
        let cg_owner = clean_opt_label(window.owner_name.as_deref());
        let mut cached: Option<(String, IdentityPair)> = None;
        if cg_owner.is_none() {
            if query.owner_contains.is_some() {
                match crate::native::process_epoch(window.pid) {
                    Ok(process) => {
                        let pair = lookup_pid_identity(&mut pid_identities, window.pid, &process);
                        let (eff_owner, _eff_bundle) =
                            effective_app_identity(None, pair.0.as_deref(), pair.1.as_deref());
                        if eff_owner.is_none() {
                            missing_owners += 1;
                        }
                        cached = Some((process, pair));
                    }
                    Err(error) if error.code == "process_user_mismatch" => continue,
                    Err(_) => {
                        missing_owners += 1;
                        unknown += 1;
                        continue;
                    }
                }
            } else {
                missing_owners += 1;
            }
        }
        if query.pid.is_some_and(|pid| pid != window.pid)
            || query.title_contains.as_ref().is_some_and(|title| {
                !window
                    .title
                    .as_ref()
                    .is_some_and(|v| v.to_lowercase().contains(&title.to_lowercase()))
            })
        {
            continue;
        }
        let (process, id_pair) = match cached {
            Some(entry) => entry,
            None => match crate::native::process_epoch(window.pid) {
                Ok(p) => {
                    let pair = lookup_pid_identity(&mut pid_identities, window.pid, &p);
                    (p, pair)
                }
                Err(error) if error.code == "process_user_mismatch" => continue,
                Err(_) => {
                    unknown += 1;
                    continue;
                }
            },
        };
        if query.owner_contains.is_some()
            && !matches_effective_query(&window, id_pair.0.as_deref(), id_pair.1.as_deref(), query)
        {
            continue;
        }
        let display =
            display_list.and_then(|list| crate::native::containing_display(list, window.rect));
        match WindowRecord::from_native(identity, &window, process, display) {
            Ok(row) => rows.push(row.with_app_identity(id_pair.0.as_deref(), id_pair.1.as_deref())),
            Err(_) => unknown += 1,
        }
    }
    Ok((rows, unknown, missing_owners))
}

#[cfg(test)]
mod registry_tests;
#[cfg(test)]
mod tests;
