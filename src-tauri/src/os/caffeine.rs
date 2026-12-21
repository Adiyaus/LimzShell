use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Mutex, OnceLock};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use tauri::{AppHandle, Emitter};
use windows::Win32::System::Power::{
    SetThreadExecutionState, ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED,
};

use crate::models::{CaffeinePreset, CaffeineStatus};

pub const CAFFEINE_STATUS_CHANGED_EVENT: &str = "caffeine-status-changed";

enum CaffeineCommand {
    GetStatus {
        reply: Sender<CaffeineStatus>,
    },
    SetPreset {
        preset: CaffeinePreset,
        reply: Sender<CaffeineStatus>,
    },
    Shutdown,
}

struct CaffeineWorker {
    tx: Sender<CaffeineCommand>,
    join_handle: Option<JoinHandle<()>>,
}

static CAFFEINE_WORKER: OnceLock<Mutex<Option<CaffeineWorker>>> = OnceLock::new();

fn worker_cell() -> &'static Mutex<Option<CaffeineWorker>> {
    CAFFEINE_WORKER.get_or_init(|| Mutex::new(None))
}

pub fn preset_duration(preset: CaffeinePreset) -> Option<Duration> {
    match preset {
        CaffeinePreset::Off | CaffeinePreset::Indefinite => None,
        CaffeinePreset::M30 => Some(Duration::from_secs(30 * 60)),
        CaffeinePreset::H1 => Some(Duration::from_secs(60 * 60)),
        CaffeinePreset::H2 => Some(Duration::from_secs(120 * 60)),
    }
}

fn now_epoch_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis().min(u64::MAX as u128) as u64)
        .unwrap_or(0)
}

#[derive(Debug, Default)]
pub struct CaffeineStateMachine {
    status: CaffeineStatus,
    deadline: Option<Instant>,
}

impl CaffeineStateMachine {
    pub fn status(&self) -> CaffeineStatus {
        self.status
    }

    /// Applies a new preset and returns `(new_status, should_keep_awake)`.
    pub fn apply_preset(
        &mut self,
        preset: CaffeinePreset,
        now_mono: Instant,
        now_ms: u64,
    ) -> (CaffeineStatus, bool) {
        match preset {
            CaffeinePreset::Off => {
                self.deadline = None;
                self.status = CaffeineStatus {
                    active: false,
                    preset: CaffeinePreset::Off,
                    expires_at_ms: None,
                };
                (self.status, false)
            }
            CaffeinePreset::Indefinite => {
                self.deadline = None;
                self.status = CaffeineStatus {
                    active: true,
                    preset: CaffeinePreset::Indefinite,
                    expires_at_ms: None,
                };
                (self.status, true)
            }
            timed => {
                let dur = preset_duration(timed).unwrap_or(Duration::from_secs(30 * 60));
                let dur_ms = dur.as_millis().min(u64::MAX as u128) as u64;
                self.deadline = now_mono.checked_add(dur);
                self.status = CaffeineStatus {
                    active: true,
                    preset: timed,
                    expires_at_ms: Some(now_ms.saturating_add(dur_ms)),
                };
                (self.status, true)
            }
        }
    }

    pub fn next_timeout(&self, now_mono: Instant) -> Option<Duration> {
        self.deadline
            .map(|dl| dl.saturating_duration_since(now_mono))
    }

    /// Transitions back to `Off` if a timed deadline has elapsed, returning `Some(off_status)`.
    pub fn poll_expiry(&mut self, now_mono: Instant) -> Option<CaffeineStatus> {
        let dl = self.deadline?;
        if now_mono >= dl {
            self.deadline = None;
            self.status = CaffeineStatus {
                active: false,
                preset: CaffeinePreset::Off,
                expires_at_ms: None,
            };
            Some(self.status)
        } else {
            None
        }
    }
}

fn apply_win32_execution_state(keep_awake: bool) {
    let flags = if keep_awake {
        ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED
    } else {
        ES_CONTINUOUS
    };
    unsafe {
        let prev = SetThreadExecutionState(flags);
        if prev.0 == 0 {
            tracing::warn!(
                target: "limzshell::caffeine",
                keep_awake,
                "SetThreadExecutionState returned 0"
            );
        }
    }
}

/// Runs the dedicated single-thread Caffeine loop.
/// Every `apply_execution_state` call (activate, expire, deactivate, shutdown) executes on this thread.
fn run_worker_loop<FApply, FEmit, FNowMs>(
    rx: Receiver<CaffeineCommand>,
    mut apply_execution_state: FApply,
    mut emit_status: FEmit,
    mut current_epoch_ms: FNowMs,
) where
    FApply: FnMut(bool),
    FEmit: FnMut(CaffeineStatus),
    FNowMs: FnMut() -> u64,
{
    let mut machine = CaffeineStateMachine::default();

    loop {
        let now_mono = Instant::now();
        if let Some(expired_status) = machine.poll_expiry(now_mono) {
            apply_execution_state(false);
            emit_status(expired_status);
        }

        let cmd_result = match machine.next_timeout(Instant::now()) {
            Some(wait) => rx.recv_timeout(wait),
            None => rx.recv().map_err(|_| RecvTimeoutError::Disconnected),
        };

        match cmd_result {
            Ok(CaffeineCommand::GetStatus { reply }) => {
                if let Some(expired_status) = machine.poll_expiry(Instant::now()) {
                    apply_execution_state(false);
                    emit_status(expired_status);
                }
                let _ = reply.send(machine.status());
            }
            Ok(CaffeineCommand::SetPreset { preset, reply }) => {
                let (next_status, keep_awake) =
                    machine.apply_preset(preset, Instant::now(), current_epoch_ms());
                apply_execution_state(keep_awake);
                emit_status(next_status);
                let _ = reply.send(next_status);
            }
            Ok(CaffeineCommand::Shutdown) | Err(RecvTimeoutError::Disconnected) => {
                apply_execution_state(false);
                break;
            }
            Err(RecvTimeoutError::Timeout) => {
                if let Some(expired_status) = machine.poll_expiry(Instant::now()) {
                    apply_execution_state(false);
                    emit_status(expired_status);
                }
            }
        }
    }
}

/// Starts the dedicated `limzshell-caffeine` OS worker thread.
pub fn init_caffeine_subsystem(app: &AppHandle) {
    let Ok(mut guard) = worker_cell().lock() else {
        return;
    };
    if guard.is_some() {
        return;
    }

    let (tx, rx) = mpsc::channel::<CaffeineCommand>();
    let app_handle = app.clone();
    let spawn_result = thread::Builder::new()
        .name(String::from("limzshell-caffeine"))
        .spawn(move || {
            run_worker_loop(
                rx,
                apply_win32_execution_state,
                move |status| {
                    let _ = app_handle.emit(CAFFEINE_STATUS_CHANGED_EVENT, &status);
                },
                now_epoch_ms,
            );
        });

    match spawn_result {
        Ok(join_handle) => {
            *guard = Some(CaffeineWorker {
                tx,
                join_handle: Some(join_handle),
            });
        }
        Err(err) => {
            tracing::warn!(
                target: "limzshell::caffeine",
                "Failed to spawn limzshell-caffeine worker thread: {err}"
            );
        }
    }
}

/// Resets `SetThreadExecutionState(ES_CONTINUOUS)` on the dedicated worker thread and joins it cleanly.
pub fn shutdown_caffeine() {
    let worker = worker_cell().lock().ok().and_then(|mut g| g.take());
    if let Some(mut w) = worker {
        let _ = w.tx.send(CaffeineCommand::Shutdown);
        if let Some(handle) = w.join_handle.take() {
            let _ = handle.join();
        }
    }
}

fn send_caffeine_command<T>(
    app: &AppHandle,
    make_cmd: impl FnOnce(Sender<T>) -> CaffeineCommand,
) -> Result<T, String> {
    init_caffeine_subsystem(app);
    let tx = worker_cell()
        .lock()
        .map_err(|_| String::from("caffeine worker lock poisoned"))?
        .as_ref()
        .map(|w| w.tx.clone())
        .ok_or_else(|| String::from("caffeine worker unavailable"))?;

    let (reply_tx, reply_rx) = mpsc::channel();
    tx.send(make_cmd(reply_tx))
        .map_err(|_| String::from("caffeine worker channel closed"))?;
    reply_rx
        .recv_timeout(Duration::from_secs(2))
        .map_err(|_| String::from("caffeine worker response timed out"))
}

/// Returns the current Keep-Awake (Caffeine) status.
#[tauri::command]
pub fn get_caffeine_status(app: AppHandle) -> CaffeineStatus {
    send_caffeine_command(&app, |reply| CaffeineCommand::GetStatus { reply }).unwrap_or_default()
}

/// Sets the active Keep-Awake (Caffeine) preset on the dedicated Win32 execution-state thread.
#[tauri::command]
pub fn set_caffeine_preset(
    app: AppHandle,
    preset: CaffeinePreset,
) -> Result<CaffeineStatus, String> {
    send_caffeine_command(&app, |reply| CaffeineCommand::SetPreset { preset, reply })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn preset_duration_matches_expected_intervals() {
        assert_eq!(preset_duration(CaffeinePreset::Off), None);
        assert_eq!(preset_duration(CaffeinePreset::Indefinite), None);
        assert_eq!(
            preset_duration(CaffeinePreset::M30),
            Some(Duration::from_secs(1800))
        );
        assert_eq!(
            preset_duration(CaffeinePreset::H1),
            Some(Duration::from_secs(3600))
        );
        assert_eq!(
            preset_duration(CaffeinePreset::H2),
            Some(Duration::from_secs(7200))
        );
    }

    #[test]
    fn state_machine_handles_transitions_and_auto_expiry() {
        let mut machine = CaffeineStateMachine::default();
        let t0 = Instant::now();
        let epoch0 = 1_700_000_000_000u64;

        let (st, awake) = machine.apply_preset(CaffeinePreset::M30, t0, epoch0);
        assert!(awake);
        assert!(st.active);
        assert_eq!(st.preset, CaffeinePreset::M30);
        assert_eq!(st.expires_at_ms, Some(epoch0 + 1_800_000));
        assert!(machine.next_timeout(t0).is_some());

        // Before deadline: still active.
        let t_mid = t0 + Duration::from_secs(600);
        assert_eq!(machine.poll_expiry(t_mid), None);
        assert!(machine.status().active);

        // At/after deadline: expires back to Off.
        let t_end = t0 + Duration::from_secs(1800);
        let expired = machine.poll_expiry(t_end);
        assert_eq!(
            expired,
            Some(CaffeineStatus {
                active: false,
                preset: CaffeinePreset::Off,
                expires_at_ms: None,
            })
        );
        assert!(!machine.status().active);
        assert_eq!(machine.next_timeout(t_end), None);

        // Indefinite has no deadline and stays active until manually turned off.
        let (st_inf, awake_inf) = machine.apply_preset(CaffeinePreset::Indefinite, t_end, epoch0);
        assert!(awake_inf);
        assert!(st_inf.active);
        assert_eq!(st_inf.expires_at_ms, None);
        assert_eq!(machine.next_timeout(t_end), None);

        let (st_off, awake_off) = machine.apply_preset(CaffeinePreset::Off, t_end, epoch0);
        assert!(!awake_off);
        assert!(!st_off.active);
        assert_eq!(st_off.preset, CaffeinePreset::Off);
    }

    #[test]
    fn worker_loop_runs_all_state_calls_on_single_thread_and_resets_on_shutdown() {
        let (tx, rx) = mpsc::channel::<CaffeineCommand>();
        let thread_ids = Arc::new(Mutex::new(Vec::<thread::ThreadId>::new()));
        let applied_states = Arc::new(Mutex::new(Vec::<bool>::new()));
        let emitted = Arc::new(Mutex::new(Vec::<CaffeineStatus>::new()));

        let tids_clone = Arc::clone(&thread_ids);
        let states_clone = Arc::clone(&applied_states);
        let emitted_clone = Arc::clone(&emitted);

        let handle = thread::spawn(move || {
            run_worker_loop(
                rx,
                move |awake| {
                    tids_clone.lock().unwrap().push(thread::current().id());
                    states_clone.lock().unwrap().push(awake);
                },
                move |status| {
                    emitted_clone.lock().unwrap().push(status);
                },
                || 1_700_000_000_000,
            );
        });

        let (r1_tx, r1_rx) = mpsc::channel();
        tx.send(CaffeineCommand::SetPreset {
            preset: CaffeinePreset::Indefinite,
            reply: r1_tx,
        })
        .unwrap();
        let st1 = r1_rx.recv().unwrap();
        assert!(st1.active);
        assert_eq!(st1.preset, CaffeinePreset::Indefinite);

        let (r2_tx, r2_rx) = mpsc::channel();
        tx.send(CaffeineCommand::GetStatus { reply: r2_tx })
            .unwrap();
        assert_eq!(r2_rx.recv().unwrap(), st1);

        tx.send(CaffeineCommand::Shutdown).unwrap();
        handle.join().unwrap();

        let states = applied_states.lock().unwrap().clone();
        assert_eq!(states, vec![true, false]);

        let tids = thread_ids.lock().unwrap().clone();
        assert_eq!(tids.len(), 2);
        assert_eq!(tids[0], tids[1]);

        let events = emitted.lock().unwrap().clone();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0], st1);
    }
}
