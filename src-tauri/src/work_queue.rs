//! A small, Tauri-neutral FIFO coordinator for background work.
//!
//! Enqueuing the first item immediately marks it as `working`; subsequent
//! items wait in FIFO order. Callers can block on [`WorkCoordinator::wait_for_turn`]
//! and must eventually call [`WorkCoordinator::complete`] or
//! [`WorkCoordinator::cancel`] so the next item can be promoted.

use serde::Serialize;
use std::{
    collections::VecDeque,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Condvar, Mutex, MutexGuard,
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tauri::{AppHandle, Emitter, State};

use crate::commands::AppState;

const CANCELLATION_POLL_INTERVAL: Duration = Duration::from_millis(50);
const MAX_QUEUE_ITEMS: usize = 64;
const MAX_ITEMS_PER_SOURCE: usize = 8;
pub const WORK_QUEUE_EVENT: &str = "work-queue-status";

/// Runtime vocabulary shared by queue items and queue-level status.
///
/// The coordinator itself uses `inactive` for an empty queue and `working`
/// for a queue with an owner. `active` is included so consumers can use the
/// same schema for an enabled-but-idle agent or automation, while individual
/// queued items use `waiting` and `working`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum WorkRuntimeState {
    Inactive,
    Active,
    Waiting,
    Working,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkQueueItem {
    pub id: String,
    pub kind: String,
    pub source_id: String,
    pub source_name: String,
    pub detail: String,
    pub runtime_state: WorkRuntimeState,
    /// One-based position. The working item is always position 1.
    pub queue_position: usize,
    pub queued_at_ms: u64,
    pub started_at_ms: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkQueueSnapshot {
    /// Monotonically increasing mutation counter. Consumers use it to ignore
    /// an older event that was delivered after a newer concurrent mutation.
    pub revision: u64,
    pub runtime_state: WorkRuntimeState,
    /// Ordered with the working item first, followed by FIFO waiters.
    pub items: Vec<WorkQueueItem>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EnqueuedWork {
    pub ticket_id: String,
    pub snapshot: WorkQueueSnapshot,
}

impl WorkQueueSnapshot {
    pub fn working_item(&self) -> Option<&WorkQueueItem> {
        self.items
            .iter()
            .find(|item| item.runtime_state == WorkRuntimeState::Working)
    }

    pub fn waiting_count(&self) -> usize {
        self.items
            .iter()
            .filter(|item| item.runtime_state == WorkRuntimeState::Waiting)
            .count()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum WaitForTurnOutcome {
    Acquired,
    Cancelled,
}

#[derive(Debug, Clone)]
struct QueueEntry {
    id: String,
    kind: String,
    source_id: String,
    source_name: String,
    detail: String,
    runtime_state: WorkRuntimeState,
    queued_at_ms: u64,
    started_at_ms: Option<u64>,
    /// Frontend automations are cancellable only until the chat command
    /// atomically adopts them. Backend-owned work never uses this flag.
    frontend_claimed: bool,
}

#[derive(Debug, Default)]
struct QueueInner {
    entries: VecDeque<QueueEntry>,
    revision: u64,
}

#[derive(Debug, Default)]
struct SharedQueue {
    inner: Mutex<QueueInner>,
    changed: Condvar,
}

/// Cloneable coordinator; every clone observes and mutates the same queue.
#[derive(Debug, Clone, Default)]
pub struct WorkCoordinator {
    shared: Arc<SharedQueue>,
}

impl WorkCoordinator {
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds an item and returns the complete post-enqueue status snapshot.
    ///
    /// Ticket IDs must be non-empty and unique among currently queued work.
    pub fn enqueue(
        &self,
        id: impl Into<String>,
        kind: impl Into<String>,
        source_id: impl Into<String>,
        source_name: impl Into<String>,
        detail: impl Into<String>,
    ) -> Result<WorkQueueSnapshot, String> {
        let id = id.into();
        if id.trim().is_empty() {
            return Err("Work ticket id cannot be empty.".to_string());
        }
        let kind = kind.into();
        let source_id = source_id.into();
        let source_name = source_name.into();
        let detail = detail.into();

        let mut inner = self.lock()?;
        if inner.entries.iter().any(|entry| entry.id == id) {
            return Err(format!("Work ticket '{id}' is already queued."));
        }
        if inner.entries.len() >= MAX_QUEUE_ITEMS {
            return Err(format!(
                "The local work queue is full ({MAX_QUEUE_ITEMS} items). Wait for earlier work to finish."
            ));
        }
        if inner
            .entries
            .iter()
            .filter(|entry| entry.source_id == source_id)
            .count()
            >= MAX_ITEMS_PER_SOURCE
        {
            return Err(format!(
                "This agent or automation already has {MAX_ITEMS_PER_SOURCE} queued items."
            ));
        }

        let is_first = inner.entries.is_empty();
        let now = unix_time_ms();
        inner.entries.push_back(QueueEntry {
            id,
            kind,
            source_id,
            source_name,
            detail,
            runtime_state: if is_first {
                WorkRuntimeState::Working
            } else {
                WorkRuntimeState::Waiting
            },
            queued_at_ms: now,
            started_at_ms: is_first.then_some(now),
            frontend_claimed: false,
        });

        // This also protects the one-working-item invariant if a caller
        // recovered from an earlier failed operation and reused the queue.
        normalize_states(&mut inner);
        inner.revision = inner.revision.saturating_add(1);
        let snapshot = snapshot_from(&inner);
        drop(inner);
        self.shared.changed.notify_all();
        Ok(snapshot)
    }

    /// Blocks until `ticket_id` owns the queue.
    ///
    /// When a cancellation flag is supplied, it is checked at short intervals.
    /// Cancelling while waiting removes the ticket and preserves FIFO order for
    /// the remaining work. An external call to [`Self::cancel`] also wakes this
    /// waiter and returns `Cancelled`.
    pub fn wait_for_turn(
        &self,
        ticket_id: &str,
        cancellation: Option<&AtomicBool>,
    ) -> Result<WaitForTurnOutcome, String> {
        let mut inner = self.lock()?;
        if !inner.entries.iter().any(|entry| entry.id == ticket_id) {
            // Cancellation can race with a worker entering this method. Treat
            // an already-removed ticket the same as one removed while blocked.
            return Ok(WaitForTurnOutcome::Cancelled);
        }

        loop {
            if cancellation
                .map(|flag| flag.load(Ordering::Relaxed))
                .unwrap_or(false)
            {
                remove_entry(&mut inner, ticket_id);
                normalize_states(&mut inner);
                inner.revision = inner.revision.saturating_add(1);
                drop(inner);
                self.shared.changed.notify_all();
                return Ok(WaitForTurnOutcome::Cancelled);
            }

            match inner.entries.iter().find(|entry| entry.id == ticket_id) {
                Some(entry) if entry.runtime_state == WorkRuntimeState::Working => {
                    return Ok(WaitForTurnOutcome::Acquired);
                }
                Some(_) => {}
                // Another thread explicitly cancelled this ticket.
                None => return Ok(WaitForTurnOutcome::Cancelled),
            }

            inner = if cancellation.is_some() {
                self.shared
                    .changed
                    .wait_timeout(inner, CANCELLATION_POLL_INTERVAL)
                    .map_err(|_| "Work queue mutex was poisoned while waiting.".to_string())?
                    .0
            } else {
                self.shared
                    .changed
                    .wait(inner)
                    .map_err(|_| "Work queue mutex was poisoned while waiting.".to_string())?
            };
        }
    }

    /// Finishes the current working item and promotes the next FIFO waiter.
    pub fn complete(&self, ticket_id: &str) -> Result<WorkQueueSnapshot, String> {
        let mut inner = self.lock()?;
        let Some(entry) = inner.entries.iter().find(|entry| entry.id == ticket_id) else {
            return Err(format!("Work ticket '{ticket_id}' is not queued."));
        };
        if entry.runtime_state != WorkRuntimeState::Working {
            return Err(format!(
                "Work ticket '{ticket_id}' is waiting and cannot be completed yet."
            ));
        }

        remove_entry(&mut inner, ticket_id);
        normalize_states(&mut inner);
        inner.revision = inner.revision.saturating_add(1);
        let snapshot = snapshot_from(&inner);
        drop(inner);
        self.shared.changed.notify_all();
        Ok(snapshot)
    }

    /// Removes either a waiting or working item. Cancelling the working item
    /// immediately promotes the next FIFO waiter.
    pub fn cancel(&self, ticket_id: &str) -> Result<WorkQueueSnapshot, String> {
        let mut inner = self.lock()?;
        if remove_entry(&mut inner, ticket_id).is_none() {
            return Err(format!("Work ticket '{ticket_id}' is not queued."));
        }

        normalize_states(&mut inner);
        inner.revision = inner.revision.saturating_add(1);
        let snapshot = snapshot_from(&inner);
        drop(inner);
        self.shared.changed.notify_all();
        Ok(snapshot)
    }

    pub fn snapshot(&self) -> Result<WorkQueueSnapshot, String> {
        let inner = self.lock()?;
        Ok(snapshot_from(&inner))
    }

    pub fn contains(&self, ticket_id: &str) -> Result<bool, String> {
        let inner = self.lock()?;
        Ok(inner.entries.iter().any(|entry| entry.id == ticket_id))
    }

    /// Atomically transfers a working frontend automation reservation to the
    /// Rust chat worker. Once claimed, the webview can no longer cancel it;
    /// the worker's completion guard is solely responsible for promotion.
    pub fn claim_frontend_automation(&self, ticket_id: &str) -> Result<WorkQueueSnapshot, String> {
        let mut inner = self.lock()?;
        let entry = inner
            .entries
            .iter_mut()
            .find(|entry| entry.id == ticket_id)
            .ok_or_else(|| format!("Work ticket '{ticket_id}' is not queued."))?;
        if entry.kind != "automation" {
            return Err("Backend-owned work cannot be claimed by the webview.".to_string());
        }
        if entry.runtime_state != WorkRuntimeState::Working {
            return Err("This automation is still waiting for its turn.".to_string());
        }
        if entry.frontend_claimed {
            return Err("This automation is already running.".to_string());
        }
        entry.frontend_claimed = true;
        inner.revision = inner.revision.saturating_add(1);
        let snapshot = snapshot_from(&inner);
        drop(inner);
        self.shared.changed.notify_all();
        Ok(snapshot)
    }

    /// Refreshes the orphan watchdog while a healthy webview is waiting for
    /// foreground chat/model activity to finish. This prevents a legitimate
    /// long local generation from expiring the next automation's reservation.
    pub fn keep_frontend_automation_alive(&self, ticket_id: &str) -> Result<(), String> {
        let mut inner = self.lock()?;
        let entry = inner
            .entries
            .iter_mut()
            .find(|entry| entry.id == ticket_id)
            .ok_or_else(|| format!("Work ticket '{ticket_id}' is not queued."))?;
        if entry.kind != "automation" {
            return Err("Backend-owned work does not use a frontend lease.".to_string());
        }
        if entry.runtime_state != WorkRuntimeState::Working {
            return Err("Only the current automation needs a frontend lease.".to_string());
        }
        if entry.frontend_claimed {
            return Err("This automation is already running.".to_string());
        }
        entry.started_at_ms = Some(unix_time_ms());
        Ok(())
    }

    /// Cancels a frontend reservation only before a Rust worker adopts it.
    /// This prevents a stale or compromised webview from promoting the next
    /// queue item while the current automation is actually still running.
    pub fn cancel_unclaimed_frontend_automation(
        &self,
        ticket_id: &str,
    ) -> Result<WorkQueueSnapshot, String> {
        let mut inner = self.lock()?;
        let entry = inner
            .entries
            .iter()
            .find(|entry| entry.id == ticket_id)
            .ok_or_else(|| format!("Work ticket '{ticket_id}' is not queued."))?;
        if entry.kind != "automation" {
            return Err("Backend-owned work cannot be changed from the webview.".to_string());
        }
        if entry.frontend_claimed {
            return Err("A running automation cannot be cancelled from the webview.".to_string());
        }
        remove_entry(&mut inner, ticket_id);
        normalize_states(&mut inner);
        inner.revision = inner.revision.saturating_add(1);
        let snapshot = snapshot_from(&inner);
        drop(inner);
        self.shared.changed.notify_all();
        Ok(snapshot)
    }

    /// `Some(true)` means a working frontend reservation has gone unclaimed
    /// for at least `max_age`. Waiting reservations never expire, so an
    /// automation may remain behind a long-running coding job for hours.
    /// `None` means the ticket is gone or has already been adopted.
    pub fn unclaimed_frontend_automation_expired(
        &self,
        ticket_id: &str,
        max_age: Duration,
    ) -> Result<Option<bool>, String> {
        let inner = self.lock()?;
        let Some(entry) = inner.entries.iter().find(|entry| entry.id == ticket_id) else {
            return Ok(None);
        };
        if entry.kind != "automation" || entry.frontend_claimed {
            return Ok(None);
        }
        if entry.runtime_state != WorkRuntimeState::Working {
            return Ok(Some(false));
        }
        let elapsed_ms =
            unix_time_ms().saturating_sub(entry.started_at_ms.unwrap_or(entry.queued_at_ms));
        Ok(Some(
            elapsed_ms >= max_age.as_millis().try_into().unwrap_or(u64::MAX),
        ))
    }

    fn lock(&self) -> Result<MutexGuard<'_, QueueInner>, String> {
        self.shared
            .inner
            .lock()
            .map_err(|_| "Work queue mutex is poisoned.".to_string())
    }
}

pub(crate) fn emit_snapshot(app: &AppHandle, coordinator: &WorkCoordinator) {
    if let Ok(snapshot) = coordinator.snapshot() {
        let _ = app.emit(WORK_QUEUE_EVENT, snapshot);
    }
}

pub(crate) fn enqueue_with_event(
    app: &AppHandle,
    coordinator: &WorkCoordinator,
    ticket_id: impl Into<String>,
    kind: impl Into<String>,
    source_id: impl Into<String>,
    source_name: impl Into<String>,
    detail: impl Into<String>,
) -> Result<WorkQueueSnapshot, String> {
    let snapshot = coordinator.enqueue(ticket_id, kind, source_id, source_name, detail)?;
    let _ = app.emit(WORK_QUEUE_EVENT, snapshot.clone());
    Ok(snapshot)
}

pub(crate) fn complete_with_event(
    app: &AppHandle,
    coordinator: &WorkCoordinator,
    ticket_id: &str,
) -> Result<WorkQueueSnapshot, String> {
    let snapshot = coordinator.complete(ticket_id)?;
    let _ = app.emit(WORK_QUEUE_EVENT, snapshot.clone());
    Ok(snapshot)
}

pub(crate) fn cancel_with_event(
    app: &AppHandle,
    coordinator: &WorkCoordinator,
    ticket_id: &str,
) -> Result<WorkQueueSnapshot, String> {
    let snapshot = coordinator.cancel(ticket_id)?;
    let _ = app.emit(WORK_QUEUE_EVENT, snapshot.clone());
    Ok(snapshot)
}

pub(crate) fn claim_frontend_automation_with_event(
    app: &AppHandle,
    coordinator: &WorkCoordinator,
    ticket_id: &str,
) -> Result<WorkQueueSnapshot, String> {
    let snapshot = coordinator.claim_frontend_automation(ticket_id)?;
    let _ = app.emit(WORK_QUEUE_EVENT, snapshot.clone());
    Ok(snapshot)
}

fn cancel_unclaimed_frontend_automation_with_event(
    app: &AppHandle,
    coordinator: &WorkCoordinator,
    ticket_id: &str,
) -> Result<WorkQueueSnapshot, String> {
    let snapshot = coordinator.cancel_unclaimed_frontend_automation(ticket_id)?;
    let _ = app.emit(WORK_QUEUE_EVENT, snapshot.clone());
    Ok(snapshot)
}

#[tauri::command]
pub fn get_work_queue_status(state: State<AppState>) -> Result<WorkQueueSnapshot, String> {
    state.work_queue.snapshot()
}

/// Reserve a FIFO turn for work executed by the webview, such as a saved
/// automation. The webview waits for its ticket to become `working`, then the
/// native chat command claims it and owns completion for the rest of the run.
#[tauri::command]
pub fn enqueue_work_item(
    kind: String,
    source_id: String,
    source_name: String,
    detail: String,
    state: State<AppState>,
    app: AppHandle,
) -> Result<EnqueuedWork, String> {
    if kind != "automation" {
        return Err("Only frontend automation reservations can use this command.".to_string());
    }
    if source_id.trim().is_empty() || source_name.trim().is_empty() {
        return Err("A work item needs a source id and name.".to_string());
    }
    let ticket_id = uuid::Uuid::new_v4().to_string();
    let snapshot = enqueue_with_event(
        &app,
        &state.work_queue,
        ticket_id.clone(),
        "automation",
        source_id,
        source_name,
        detail,
    )?;
    // If the webview disappears after reserving a turn but before it invokes
    // the chat command, no native work exists to finish that reservation.
    // Expire only that unclaimed state; claimed/running work is completed by
    // a Rust drop guard and is never timed out.
    let watchdog_app = app.clone();
    let watchdog_queue = state.work_queue.clone();
    let watchdog_ticket = ticket_id.clone();
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_secs(10));
        match watchdog_queue
            .unclaimed_frontend_automation_expired(&watchdog_ticket, Duration::from_secs(60))
        {
            Ok(Some(false)) => continue,
            Ok(Some(true)) => {
                let _ = cancel_unclaimed_frontend_automation_with_event(
                    &watchdog_app,
                    &watchdog_queue,
                    &watchdog_ticket,
                );
                break;
            }
            _ => break,
        }
    });
    Ok(EnqueuedWork {
        ticket_id,
        snapshot,
    })
}

#[tauri::command]
pub fn cancel_work_item(
    ticket_id: String,
    state: State<AppState>,
    app: AppHandle,
) -> Result<WorkQueueSnapshot, String> {
    cancel_unclaimed_frontend_automation_with_event(&app, &state.work_queue, &ticket_id)
}

#[tauri::command]
pub fn keep_work_item_alive(ticket_id: String, state: State<AppState>) -> Result<(), String> {
    state.work_queue.keep_frontend_automation_alive(&ticket_id)
}

fn remove_entry(inner: &mut QueueInner, ticket_id: &str) -> Option<QueueEntry> {
    let position = inner
        .entries
        .iter()
        .position(|entry| entry.id == ticket_id)?;
    inner.entries.remove(position)
}

fn normalize_states(inner: &mut QueueInner) {
    let now = unix_time_ms();
    for (index, entry) in inner.entries.iter_mut().enumerate() {
        if index == 0 {
            entry.runtime_state = WorkRuntimeState::Working;
            if entry.started_at_ms.is_none() {
                entry.started_at_ms = Some(now);
            }
        } else {
            entry.runtime_state = WorkRuntimeState::Waiting;
            entry.started_at_ms = None;
        }
    }
}

fn snapshot_from(inner: &QueueInner) -> WorkQueueSnapshot {
    let items = inner
        .entries
        .iter()
        .enumerate()
        .map(|(index, entry)| WorkQueueItem {
            id: entry.id.clone(),
            kind: entry.kind.clone(),
            source_id: entry.source_id.clone(),
            source_name: entry.source_name.clone(),
            detail: entry.detail.clone(),
            runtime_state: entry.runtime_state,
            queue_position: index + 1,
            queued_at_ms: entry.queued_at_ms,
            started_at_ms: entry.started_at_ms,
        })
        .collect::<Vec<_>>();

    WorkQueueSnapshot {
        revision: inner.revision,
        runtime_state: if items.is_empty() {
            WorkRuntimeState::Inactive
        } else {
            WorkRuntimeState::Working
        },
        items,
    }
}

fn unix_time_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
        .try_into()
        .unwrap_or(u64::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        sync::{
            atomic::AtomicBool,
            mpsc::{self, RecvTimeoutError},
        },
        thread,
        time::Duration,
    };

    #[test]
    fn promotes_work_strictly_in_fifo_order() {
        let queue = WorkCoordinator::new();
        queue
            .enqueue("one", "agent", "a", "Agent A", "first")
            .unwrap();
        queue
            .enqueue("two", "automation", "b", "Automation B", "second")
            .unwrap();
        let snapshot = queue
            .enqueue("three", "code", "c", "Coding C", "third")
            .unwrap();

        assert_eq!(snapshot.items.len(), 3);
        assert_eq!(snapshot.items[0].id, "one");
        assert_eq!(snapshot.items[0].runtime_state, WorkRuntimeState::Working);
        assert_eq!(snapshot.items[1].runtime_state, WorkRuntimeState::Waiting);
        assert_eq!(snapshot.items[2].queue_position, 3);

        let (tx, rx) = mpsc::channel();
        let second_queue = queue.clone();
        let second_tx = tx.clone();
        let second = thread::spawn(move || {
            let outcome = second_queue.wait_for_turn("two", None).unwrap();
            second_tx.send(("two", outcome)).unwrap();
        });

        let third_queue = queue.clone();
        let third = thread::spawn(move || {
            let outcome = third_queue.wait_for_turn("three", None).unwrap();
            tx.send(("three", outcome)).unwrap();
        });

        assert_eq!(
            rx.recv_timeout(Duration::from_millis(75)),
            Err(RecvTimeoutError::Timeout)
        );

        let after_first = queue.complete("one").unwrap();
        assert_eq!(after_first.items[0].id, "two");
        assert_eq!(
            rx.recv_timeout(Duration::from_secs(1)).unwrap(),
            ("two", WaitForTurnOutcome::Acquired)
        );
        assert_eq!(
            rx.recv_timeout(Duration::from_millis(75)),
            Err(RecvTimeoutError::Timeout)
        );

        let after_second = queue.complete("two").unwrap();
        assert_eq!(after_second.items[0].id, "three");
        assert_eq!(
            rx.recv_timeout(Duration::from_secs(1)).unwrap(),
            ("three", WaitForTurnOutcome::Acquired)
        );

        queue.complete("three").unwrap();
        assert_eq!(
            queue.snapshot().unwrap().runtime_state,
            WorkRuntimeState::Inactive
        );

        second.join().unwrap();
        third.join().unwrap();
    }

    #[test]
    fn cancellation_removes_waiter_without_disturbing_fifo_owner() {
        let queue = WorkCoordinator::new();
        queue
            .enqueue("owner", "agent", "a", "Agent A", "running")
            .unwrap();
        queue
            .enqueue("cancel-me", "agent", "b", "Agent B", "waiting")
            .unwrap();
        queue
            .enqueue("next", "automation", "c", "Automation C", "next")
            .unwrap();

        let cancelled = Arc::new(AtomicBool::new(false));
        let waiter_queue = queue.clone();
        let waiter_cancelled = cancelled.clone();
        let waiter = thread::spawn(move || {
            waiter_queue
                .wait_for_turn("cancel-me", Some(waiter_cancelled.as_ref()))
                .unwrap()
        });

        cancelled.store(true, Ordering::Relaxed);
        assert_eq!(waiter.join().unwrap(), WaitForTurnOutcome::Cancelled);

        let snapshot = queue.snapshot().unwrap();
        assert_eq!(
            snapshot
                .items
                .iter()
                .map(|item| item.id.as_str())
                .collect::<Vec<_>>(),
            vec!["owner", "next"]
        );
        assert_eq!(snapshot.items[0].runtime_state, WorkRuntimeState::Working);
        assert_eq!(snapshot.items[1].runtime_state, WorkRuntimeState::Waiting);

        let promoted = queue.complete("owner").unwrap();
        assert_eq!(promoted.items[0].id, "next");
        assert_eq!(promoted.items[0].runtime_state, WorkRuntimeState::Working);
    }

    #[test]
    fn external_cancel_wakes_a_blocked_waiter() {
        let queue = WorkCoordinator::new();
        queue
            .enqueue("owner", "agent", "a", "Agent A", "running")
            .unwrap();
        queue
            .enqueue("waiter", "agent", "b", "Agent B", "waiting")
            .unwrap();

        let waiter_queue = queue.clone();
        let waiter = thread::spawn(move || waiter_queue.wait_for_turn("waiter", None).unwrap());

        queue.cancel("waiter").unwrap();
        assert_eq!(waiter.join().unwrap(), WaitForTurnOutcome::Cancelled);
    }

    #[test]
    fn claimed_frontend_automation_cannot_be_cancelled_by_webview() {
        let queue = WorkCoordinator::new();
        let initial = queue
            .enqueue("auto", "automation", "a", "Automation", "run")
            .unwrap();
        assert_eq!(initial.revision, 1);

        let claimed = queue.claim_frontend_automation("auto").unwrap();
        assert_eq!(claimed.revision, 2);
        assert!(queue
            .cancel_unclaimed_frontend_automation("auto")
            .unwrap_err()
            .contains("running automation"));

        let finished = queue.complete("auto").unwrap();
        assert_eq!(finished.revision, 3);
        assert!(finished.items.is_empty());
    }

    #[test]
    fn frontend_lease_only_refreshes_the_current_unclaimed_automation() {
        let queue = WorkCoordinator::new();
        queue
            .enqueue("owner", "code", "code", "Code", "long task")
            .unwrap();
        queue
            .enqueue("auto", "automation", "a", "Automation", "run later")
            .unwrap();

        assert!(queue
            .keep_frontend_automation_alive("auto")
            .unwrap_err()
            .contains("current automation"));
        queue.complete("owner").unwrap();
        queue.keep_frontend_automation_alive("auto").unwrap();
        queue.claim_frontend_automation("auto").unwrap();
        assert!(queue
            .keep_frontend_automation_alive("auto")
            .unwrap_err()
            .contains("already running"));
    }

    #[test]
    fn frontend_watchdog_never_expires_a_waiting_automation() {
        let queue = WorkCoordinator::new();
        queue
            .enqueue("owner", "code", "code", "Code", "long task")
            .unwrap();
        queue
            .enqueue("auto", "automation", "a", "Automation", "run later")
            .unwrap();

        assert_eq!(
            queue
                .unclaimed_frontend_automation_expired("auto", Duration::ZERO)
                .unwrap(),
            Some(false)
        );
        queue.complete("owner").unwrap();
        assert_eq!(
            queue
                .unclaimed_frontend_automation_expired("auto", Duration::ZERO)
                .unwrap(),
            Some(true)
        );
    }
}
