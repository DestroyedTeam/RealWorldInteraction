//! Advisory desktop leases shared by cooperating RWI processes.
//! Supports holder attribution and bounded cooperative FIFO turn negotiation
//! across concurrent RWI sessions while never preempting physical human input.
use crate::{Fault, Result, fault, id, operation};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::{
    collections::{BTreeMap, VecDeque},
    fs::{self, File, OpenOptions},
    path::{Path, PathBuf},
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicU64, Ordering},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

pub const MAX_WAIT_MS: u64 = 30_000;
const CROSS_PROCESS_POLL: Duration = Duration::from_millis(20);
static NEXT_TICKET: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LeaseHolder {
    pub pid: u32,
    pub target: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub holder: Option<String>,
    pub acquired_unix_ms: u64,
    pub expires_unix_ms: u64,
    pub ttl_ms: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ClaimGrant {
    pub token: String,
    pub waited_ms: u64,
    pub contended: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub previous_holder: Option<LeaseHolder>,
}

struct Lease {
    target: String,
    key: String,
    expires: Instant,
    meta: LeaseHolder,
    meta_path: PathBuf,
    _file: File,
}
impl Drop for Lease {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.meta_path);
        // Explicit unlock matters when another thread forks a child concurrently:
        // close alone can leave the inherited open-file description locked until exec.
        let _ = self._file.unlock();
    }
}

pub struct State {
    leases: BTreeMap<String, Lease>,
    queues: BTreeMap<String, VecDeque<u64>>,
    stopping: bool,
}
impl State {
    fn expire(&mut self) -> bool {
        let now = Instant::now();
        let before = self.leases.len();
        self.leases.retain(|_, l| l.expires > now);
        self.leases.len() != before
    }
    fn holder_for(&self, key: &str) -> Option<LeaseHolder> {
        self.leases
            .values()
            .find(|l| l.key == key)
            .map(|l| l.meta.clone())
    }
    fn queue_remove(&mut self, key: &str, ticket: u64) {
        if let Some(q) = self.queues.get_mut(key) {
            q.retain(|t| *t != ticket);
            if q.is_empty() {
                self.queues.remove(key);
            }
        }
    }
    pub(crate) fn require_idle_target(&mut self, target: &str) -> Result<()> {
        self.expire();
        if self.leases.values().any(|lease| lease.target == target) {
            return Err(fault(
                "target_leased",
                "Release this target's lease before detaching; no lease was released implicitly.",
            ));
        }
        Ok(())
    }
    pub fn check(&self, token: &str, target: &str, key: &str) -> Result<()> {
        match self.leases.get(token) {
            Some(l) if l.target == target && l.key == key && l.expires > Instant::now() => Ok(()),
            _ => Err(fault(
                "lease_required",
                "Claim this exact target before dispatch.",
            )),
        }
    }
    pub fn deadline(&self, token: &str, target: &str, key: &str) -> Result<Instant> {
        self.check(token, target, key)?;
        Ok(self.leases.get(token).expect("checked lease").expires)
    }
}

fn unix_ms_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn holder_path(root: &Path, key: &str) -> PathBuf {
    root.join(format!("{key}.holder.json"))
}

fn write_holder_metadata(path: &Path, meta: &LeaseHolder) {
    let seq = NEXT_TICKET.fetch_add(1, Ordering::Relaxed);
    let tmp = path.with_extension(format!("json.{}.{seq}.tmp", std::process::id()));
    if let Ok(bytes) = serde_json::to_vec(meta)
        && fs::write(&tmp, bytes).is_ok()
    {
        let _ = fs::rename(&tmp, path);
    }
}

fn read_holder_metadata(path: &Path) -> Option<LeaseHolder> {
    let bytes = fs::read(path).ok()?;
    serde_json::from_slice(&bytes).ok()
}

fn busy_fault(
    holder: Option<LeaseHolder>,
    waited_ms: u64,
    queue_depth: usize,
    cross_process: bool,
) -> Fault {
    let now_ms = unix_ms_now();
    let remaining_ms = holder
        .as_ref()
        .map(|h| h.expires_unix_ms.saturating_sub(now_ms));
    let message = match (&holder, remaining_ms) {
        (Some(h), Some(rem)) => format!(
            "Another cooperating RWI session (pid={}, target={}{}) owns this desktop (~{}ms remaining); wait for its turn or pass wait_ms on computer.claim.",
            h.pid,
            h.target,
            h.holder
                .as_deref()
                .map(|label| format!(", holder={label}"))
                .unwrap_or_default(),
            rem
        ),
        _ if cross_process => {
            "Another cooperating process owns this desktop; wait for its turn or pass wait_ms on computer.claim.".into()
        }
        _ => "Another lease owns this desktop; do not steal it.".into(),
    };
    let mut err = fault("desktop_busy", &message);
    err.diagnostic = Some(Box::new(json!({
        "contended_with": "cooperating_rwi_session",
        "cross_process": cross_process,
        "waited_ms": waited_ms,
        "queue_depth": queue_depth,
        "remaining_ms": remaining_ms,
        "holder": holder,
        "recommended_next": "Another cooperating RWI session owns this desktop (distinct from physical human input). Wait for its turn or pass wait_ms (up to 30000) on computer.claim to queue politely."
    })));
    err
}

pub struct LeaseBook {
    root: PathBuf,
    state: Arc<Mutex<State>>,
    wake: Arc<Condvar>,
    worker: Option<JoinHandle<()>>,
}
impl LeaseBook {
    pub fn new(root: PathBuf) -> Self {
        let state = Arc::new(Mutex::new(State {
            leases: BTreeMap::new(),
            queues: BTreeMap::new(),
            stopping: false,
        }));
        let wake = Arc::new(Condvar::new());
        let s = state.clone();
        let w = wake.clone();
        let worker = thread::spawn(move || {
            let Ok(mut g) = s.lock() else { return };
            loop {
                if g.expire() {
                    w.notify_all();
                }
                if g.stopping {
                    return;
                }
                let wait = g
                    .leases
                    .values()
                    .map(|l| l.expires.saturating_duration_since(Instant::now()))
                    .min();
                g = match wait {
                    Some(d) => match w.wait_timeout(g, d) {
                        Ok((g, _)) => g,
                        Err(_) => return,
                    },
                    None => match w.wait(g) {
                        Ok(g) => g,
                        Err(_) => return,
                    },
                };
            }
        });
        Self {
            root: root.join("leases"),
            state,
            wake,
            worker: Some(worker),
        }
    }
    pub fn shared(&self) -> Arc<Mutex<State>> {
        self.state.clone()
    }
    pub fn claim(&mut self, target: &str, key: &str, ttl_ms: u64) -> Result<String> {
        self.claim_cooperative(target, key, ttl_ms, 0, None)
            .map(|grant| grant.token)
    }
    pub fn claim_cooperative(
        &mut self,
        target: &str,
        key: &str,
        ttl_ms: u64,
        wait_ms: u64,
        holder: Option<&str>,
    ) -> Result<ClaimGrant> {
        if !(100..=60_000).contains(&ttl_ms) {
            return Err(fault("invalid_lease_ttl", "Use 100..60000 milliseconds."));
        }
        if wait_ms > MAX_WAIT_MS {
            return Err(fault(
                "invalid_lease_wait",
                "Use 0..30000 milliseconds for cooperative lease wait_ms.",
            ));
        }
        let holder = holder
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| s.chars().take(128).collect::<String>());
        fs::create_dir_all(&self.root)?;
        let lock_path = self.root.join(format!("{key}.lock"));
        let meta_path = holder_path(&self.root, key);
        let started = Instant::now();
        let deadline = started + Duration::from_millis(wait_ms);
        let ticket = NEXT_TICKET.fetch_add(1, Ordering::Relaxed);
        let mut contended = false;
        let mut previous_holder: Option<LeaseHolder> = None;

        if wait_ms > 0 {
            let mut state = self
                .state
                .lock()
                .map_err(|_| fault("lease_error", "Restart the server."))?;
            state
                .queues
                .entry(key.into())
                .or_default()
                .push_back(ticket);
        }

        let attempt = (|| -> Result<ClaimGrant> {
            loop {
                operation::checkpoint("lease_queue_wait")?;
                let mut state = self
                    .state
                    .lock()
                    .map_err(|_| fault("lease_error", "Restart the server."))?;
                if state.expire() {
                    self.wake.notify_all();
                }
                let my_turn = wait_ms == 0
                    || state
                        .queues
                        .get(key)
                        .and_then(|q| q.front().copied())
                        .is_none_or(|front| front == ticket);
                let in_process_holder = state.holder_for(key);
                if my_turn && in_process_holder.is_none() {
                    // Lock files are never unlinked: replacing an inode could split lock ownership.
                    let file = OpenOptions::new()
                        .read(true)
                        .write(true)
                        .create(true)
                        .truncate(false)
                        .open(&lock_path)?;
                    match file.try_lock() {
                        Ok(()) => {
                            let now_ms = unix_ms_now();
                            let meta = LeaseHolder {
                                pid: std::process::id(),
                                target: target.into(),
                                holder: holder.clone(),
                                acquired_unix_ms: now_ms,
                                expires_unix_ms: now_ms.saturating_add(ttl_ms),
                                ttl_ms,
                            };
                            write_holder_metadata(&meta_path, &meta);
                            let token = id();
                            state.leases.insert(
                                token.clone(),
                                Lease {
                                    target: target.into(),
                                    key: key.into(),
                                    expires: Instant::now() + Duration::from_millis(ttl_ms),
                                    meta,
                                    meta_path: meta_path.clone(),
                                    _file: file,
                                },
                            );
                            if wait_ms > 0 {
                                state.queue_remove(key, ticket);
                            }
                            self.wake.notify_all();
                            return Ok(ClaimGrant {
                                token,
                                waited_ms: started.elapsed().as_millis() as u64,
                                contended,
                                previous_holder,
                            });
                        }
                        Err(_) => {
                            contended = true;
                            let cross_holder = read_holder_metadata(&meta_path);
                            if previous_holder.is_none() {
                                previous_holder = cross_holder.clone();
                            }
                            let queue_depth = state.queues.get(key).map_or(0, VecDeque::len);
                            let Some(remaining) = deadline.checked_duration_since(Instant::now())
                            else {
                                return Err(busy_fault(
                                    cross_holder,
                                    started.elapsed().as_millis() as u64,
                                    queue_depth,
                                    true,
                                ));
                            };
                            let step = remaining.min(CROSS_PROCESS_POLL);
                            let _ = self
                                .wake
                                .wait_timeout(state, step)
                                .map_err(|_| fault("lease_error", "Restart the server."))?;
                        }
                    }
                } else {
                    contended = true;
                    if previous_holder.is_none() {
                        previous_holder = in_process_holder.clone();
                    }
                    let queue_depth = state.queues.get(key).map_or(0, VecDeque::len);
                    let Some(remaining) = deadline.checked_duration_since(Instant::now()) else {
                        return Err(busy_fault(
                            in_process_holder,
                            started.elapsed().as_millis() as u64,
                            queue_depth,
                            false,
                        ));
                    };
                    let step = remaining.min(CROSS_PROCESS_POLL);
                    let _ = self
                        .wake
                        .wait_timeout(state, step)
                        .map_err(|_| fault("lease_error", "Restart the server."))?;
                }
            }
        })();

        if wait_ms > 0
            && attempt.is_err()
            && let Ok(mut state) = self.state.lock()
        {
            state.queue_remove(key, ticket);
            self.wake.notify_all();
        }
        attempt
    }
    pub fn release(&mut self, token: &str) -> Result<()> {
        let mut state = self
            .state
            .lock()
            .map_err(|_| fault("lease_error", "Restart the server."))?;
        if state.leases.remove(token).is_none() {
            return Err(fault(
                "unknown_lease",
                "Lease expired or belongs to another connection.",
            ));
        }
        self.wake.notify_all();
        Ok(())
    }
    pub fn active(&self) -> usize {
        self.state
            .lock()
            .map(|mut s| {
                s.expire();
                s.leases.len()
            })
            .unwrap_or(0)
    }
}
impl Drop for LeaseBook {
    fn drop(&mut self) {
        if let Ok(mut s) = self.state.lock() {
            s.stopping = true;
            s.leases.clear();
            s.queues.clear();
        }
        self.wake.notify_all();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cooperative_wait_negotiates_turns_across_separate_lease_books() {
        let dir = std::env::temp_dir().join(format!("rwi-lease-coop-{}", id()));
        let mut a = LeaseBook::new(dir.clone());
        let mut b = LeaseBook::new(dir.clone());
        let grant_a = a
            .claim_cooperative("target-a", "desktop-1", 5_000, 0, Some("session-a"))
            .unwrap();
        assert!(!grant_a.contended);

        // Immediate non-waiting claim fails with structured holder attribution.
        let err = b
            .claim_cooperative("target-b", "desktop-1", 5_000, 0, Some("session-b"))
            .unwrap_err();
        assert_eq!(err.code, "desktop_busy");
        let diag = err.diagnostic.expect("busy diagnostic");
        assert_eq!(diag["contended_with"], "cooperating_rwi_session");
        assert_eq!(diag["holder"]["target"], "target-a");
        assert_eq!(diag["holder"]["holder"], "session-a");

        // Waiting session B politely acquires as soon as session A releases.
        let releaser = thread::spawn(move || {
            thread::sleep(Duration::from_millis(80));
            a.release(&grant_a.token).unwrap();
        });
        let grant_b = b
            .claim_cooperative("target-b", "desktop-1", 5_000, 2_000, Some("session-b"))
            .unwrap();
        releaser.join().unwrap();
        assert!(grant_b.contended);
        assert!(grant_b.waited_ms >= 50);
        assert_eq!(
            grant_b
                .previous_holder
                .as_ref()
                .and_then(|h| h.holder.as_deref()),
            Some("session-a")
        );
        b.release(&grant_b.token).unwrap();
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn cooperative_wait_timeout_surfaces_holder_without_stealing() {
        let dir = std::env::temp_dir().join(format!("rwi-lease-timeout-{}", id()));
        let mut a = LeaseBook::new(dir.clone());
        let mut b = LeaseBook::new(dir.clone());
        let grant_a = a
            .claim_cooperative("target-a", "desktop-2", 5_000, 0, Some("agent-1"))
            .unwrap();
        let err = b
            .claim_cooperative("target-b", "desktop-2", 5_000, 90, Some("agent-2"))
            .unwrap_err();
        assert_eq!(err.code, "desktop_busy");
        let diag = err.diagnostic.unwrap();
        assert!(diag["waited_ms"].as_u64().unwrap_or(0) >= 70);
        assert_eq!(diag["holder"]["holder"], "agent-1");
        a.release(&grant_a.token).unwrap();
        let _ = fs::remove_dir_all(dir);
    }
}
