//! Fail-closed, Docker-backed execution for project-controlled validation.
//!
//! This module never launches a project runner on the host. The only host
//! executable it starts is a locally resolved Docker CLI, and every Docker
//! invocation is represented as a fixed argv vector rather than a shell
//! command. The trusted sandbox image is selected by an immutable image ID
//! after its operating system, schema label, and bundled-content fingerprint
//! have been inspected.

use std::collections::HashSet;
use std::ffi::OsString;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc, Arc, Condvar, Mutex, OnceLock,
};
use std::time::{Duration, Instant, SystemTime};

use serde::Serialize;
use sha2::{Digest, Sha256};

const PROVIDER: &str = "docker";
const IMAGE_REPOSITORY: &str = "greencube-coding-sandbox";
const IMAGE_SCHEMA_LABEL: &str = "com.greencube.coding-sandbox.schema";
const IMAGE_CONTENT_LABEL: &str = "com.greencube.coding-sandbox.content";
const IMAGE_SCHEMA: &str = "2";
const CONTAINER_LABEL: &str = "com.greencube.coding-sandbox.container=1";
const VALIDATOR_ENTRYPOINT: &str = "/usr/local/bin/greencube-coding-sandbox";
const BUNDLED_DOCKERFILE: &str = include_str!("../../coding-sandbox/Dockerfile");
const BUNDLED_RUNNER_SOURCE: &str = include_str!("../../coding-sandbox/runner.rs");
const LEGACY_SNAPSHOT_DIRECTORY_PREFIX: &str = "greencube-coding-snapshot-";
const SNAPSHOT_DIRECTORY_PREFIX: &str = "greencube-coding-snapshot-v2-";
const CONTAINER_OWNER_LABEL_KEY: &str = "com.greencube.coding-sandbox.owner-pid";

const PROBE_TIMEOUT: Duration = Duration::from_secs(3);
const CONTROL_TIMEOUT: Duration = Duration::from_secs(5);
const VALIDATION_TIMEOUT: Duration = Duration::from_secs(180);
const CLEANUP_GATE_WAIT_TIMEOUT: Duration = Duration::from_secs(20);
const VALIDATION_POLL_INTERVAL: Duration = Duration::from_millis(50);
const ATTACH_DRAIN_TIMEOUT: Duration = Duration::from_secs(2);
const ATTACH_STOP_GRACE: Duration = Duration::from_secs(3);
const IMAGE_BUILD_TIMEOUT: Duration = Duration::from_secs(30 * 60);
const STALE_SNAPSHOT_MIN_AGE: Duration = Duration::from_secs(15 * 60);

const CLI_OUTPUT_LIMIT: usize = 32 * 1024;
const BUILD_OUTPUT_LIMIT: usize = 2 * 1024 * 1024;
const OUTPUT_CHUNK_BYTES: usize = 4 * 1024;
const SNAPSHOT_COPY_CHUNK_BYTES: usize = 64 * 1024;
const STDOUT_LIMIT: usize = 64 * 1024;
const STDERR_LIMIT: usize = 64 * 1024;
const MAX_STALE_CONTAINERS: usize = 64;
const MAX_STALE_SNAPSHOT_SCAN: usize = 4_096;
const MAX_STALE_SNAPSHOT_REMOVALS: usize = 8;
const MAX_WORKSPACE_FILES: usize = 50_000;
const MAX_WORKSPACE_ENTRIES: usize = 60_000;
const MAX_WORKSPACE_BYTES: u64 = 2 * 1024 * 1024 * 1024;
const MAX_WORKSPACE_DEPTH: usize = 64;
const SNAPSHOT_EXCLUDED_DIRECTORIES: &[&str] = &[
    ".git",
    "node_modules",
    "target",
    "dist",
    "build",
    "out",
    ".next",
    ".nuxt",
    ".svelte-kit",
    "coverage",
    ".cache",
    "__pycache__",
    "__pypackages__",
    ".pytest_cache",
    ".mypy_cache",
    ".ruff_cache",
    ".venv",
    "venv",
    ".tox",
];

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CodingSandboxStatus {
    pub available: bool,
    pub provider: String,
    pub message: String,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SandboxOutput {
    /// Either `stdout` or `stderr`.
    pub stream: String,
    pub chunk: String,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SandboxResult {
    pub runner: String,
    pub task: String,
    pub success: bool,
    pub code: Option<i32>,
    pub timed_out: bool,
    pub stopped: bool,
    pub duration_ms: u64,
    pub stdout: String,
    pub stderr: String,
    pub output_truncated: bool,
    pub message: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SandboxRunner {
    Npm,
    Pnpm,
    Yarn,
    Bun,
    Cargo,
    Python,
}

impl SandboxRunner {
    fn parse(value: &str) -> Result<Self, String> {
        match value {
            "npm" => Ok(Self::Npm),
            "pnpm" => Ok(Self::Pnpm),
            "yarn" => Ok(Self::Yarn),
            "bun" => Ok(Self::Bun),
            "cargo" => Ok(Self::Cargo),
            "python" => Ok(Self::Python),
            _ => Err("Unsupported isolated validation runner.".to_string()),
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::Npm => "npm",
            Self::Pnpm => "pnpm",
            Self::Yarn => "yarn",
            Self::Bun => "bun",
            Self::Cargo => "cargo",
            Self::Python => "python",
        }
    }

    fn supports(self, task: SandboxTask) -> bool {
        match self {
            Self::Npm | Self::Pnpm | Self::Yarn | Self::Bun => true,
            Self::Cargo | Self::Python => {
                matches!(task, SandboxTask::Test | SandboxTask::Build)
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SandboxTask {
    Test,
    Build,
    Check,
    Typecheck,
    TypeCheck,
}

impl SandboxTask {
    fn parse(value: &str) -> Result<Self, String> {
        match value {
            "test" => Ok(Self::Test),
            "build" => Ok(Self::Build),
            "check" => Ok(Self::Check),
            "typecheck" => Ok(Self::Typecheck),
            "type-check" => Ok(Self::TypeCheck),
            _ => Err("Unsupported isolated validation task.".to_string()),
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::Test => "test",
            Self::Build => "build",
            Self::Check => "check",
            Self::Typecheck => "typecheck",
            Self::TypeCheck => "type-check",
        }
    }
}

#[derive(Clone, Debug)]
struct DockerProvider {
    executable: PathBuf,
    image_id: String,
}

#[derive(Debug)]
struct CliOutput {
    status: ExitStatus,
    stdout: Vec<u8>,
    stderr: Vec<u8>,
}

struct StreamReader {
    result: mpsc::Receiver<Vec<u8>>,
    handle: std::thread::JoinHandle<()>,
}

struct ContainerGuard {
    executable: PathBuf,
    reference: String,
    armed: bool,
}

#[derive(Debug)]
struct StagedWorkspace {
    path: PathBuf,
}

/// Holds a source directory open while it is enumerated.
///
/// On Unix, descendants are addressed through the already-open descriptor.
/// On Windows, the handle deliberately denies delete sharing, preventing the
/// directory from being renamed or replaced while `read_dir` uses its path.
struct SnapshotSourceDirectory {
    handle: File,
}

#[cfg(windows)]
struct PrivateWindowsSecurityDescriptor {
    descriptor: windows::Win32::Security::PSECURITY_DESCRIPTOR,
    attributes: windows::Win32::Security::SECURITY_ATTRIBUTES,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct SandboxIdentity {
    uid: u32,
    gid: u32,
}

#[derive(Clone, Copy)]
struct WorkspaceAuditLimits {
    max_files: usize,
    max_entries: usize,
    max_bytes: u64,
    max_depth: usize,
}

const WORKSPACE_AUDIT_LIMITS: WorkspaceAuditLimits = WorkspaceAuditLimits {
    max_files: MAX_WORKSPACE_FILES,
    max_entries: MAX_WORKSPACE_ENTRIES,
    max_bytes: MAX_WORKSPACE_BYTES,
    max_depth: MAX_WORKSPACE_DEPTH,
};

#[derive(Default)]
struct WorkspaceCopyBudget {
    files: usize,
    entries: usize,
    bytes: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
enum CleanupGateState {
    #[default]
    Idle,
    Running,
    Ready,
    Failed(String),
    ShuttingDown,
}

#[derive(Default)]
struct CleanupGate {
    state: Mutex<CleanupGateState>,
    changed: Condvar,
}

#[derive(Default)]
struct StagingGate {
    active: Mutex<bool>,
    changed: Condvar,
}

struct StagingPermit {
    gate: &'static StagingGate,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CleanupWaitOutcome {
    Ready,
    Stopped,
    TimedOut,
}

#[derive(Debug, Default, PartialEq, Eq)]
struct SnapshotCleanupReport {
    removed: usize,
    skipped_unsafe: usize,
    scan_truncated: bool,
    removal_truncated: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SnapshotOwner {
    Process(u32),
    Legacy,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct StaleContainer {
    id: String,
    state: String,
    owner_pid: Option<u32>,
}

struct StartupCleanupGuard {
    gate: &'static CleanupGate,
    completed: bool,
}

struct SnapshotCleanupRunningGuard;

static CLEANUP_GATE: OnceLock<CleanupGate> = OnceLock::new();
static STAGING_GATE: OnceLock<StagingGate> = OnceLock::new();
static SHUTDOWN_CLEANUP_STARTED: AtomicBool = AtomicBool::new(false);
static SNAPSHOT_CLEANUP_RUNNING: AtomicBool = AtomicBool::new(false);
static SANDBOX_CONTENT_FINGERPRINT: OnceLock<String> = OnceLock::new();

impl CleanupGate {
    fn begin_startup(&self) -> Result<bool, String> {
        let mut state = self
            .state
            .lock()
            .map_err(|_| "The isolated-runner cleanup gate is unavailable.".to_string())?;
        if !matches!(*state, CleanupGateState::Idle) {
            return Ok(false);
        }
        *state = CleanupGateState::Running;
        drop(state);
        self.changed.notify_all();
        Ok(true)
    }

    fn finish_startup(&self, result: Result<(), String>) {
        let Ok(mut state) = self.state.lock() else {
            return;
        };
        if matches!(*state, CleanupGateState::Running) {
            *state = match result {
                Ok(()) => CleanupGateState::Ready,
                Err(error) => CleanupGateState::Failed(error),
            };
        }
        drop(state);
        self.changed.notify_all();
    }

    fn begin_shutdown(&self) -> Result<(), String> {
        let mut state = self
            .state
            .lock()
            .map_err(|_| "The isolated-runner cleanup gate is unavailable.".to_string())?;
        *state = CleanupGateState::ShuttingDown;
        drop(state);
        self.changed.notify_all();
        Ok(())
    }

    fn wait(
        &self,
        stop: Option<&AtomicBool>,
        deadline: Instant,
    ) -> Result<CleanupWaitOutcome, String> {
        let mut state = self
            .state
            .lock()
            .map_err(|_| "The isolated-runner cleanup gate is unavailable.".to_string())?;
        loop {
            if stop
                .map(|flag| flag.load(Ordering::SeqCst))
                .unwrap_or(false)
            {
                return Ok(CleanupWaitOutcome::Stopped);
            }
            match &*state {
                CleanupGateState::Idle | CleanupGateState::Ready => {
                    return Ok(CleanupWaitOutcome::Ready);
                }
                CleanupGateState::Failed(error) => {
                    return Err(format!(
                        "Stale isolated-container cleanup failed closed: {error} Restart GreenCube after resolving the Docker problem. No project command was run on the host."
                    ));
                }
                CleanupGateState::Running | CleanupGateState::ShuttingDown => {}
            }
            let now = Instant::now();
            if now >= deadline {
                return Ok(CleanupWaitOutcome::TimedOut);
            }
            let remaining = deadline.saturating_duration_since(now);
            let interval = remaining.min(VALIDATION_POLL_INTERVAL);
            state = self
                .changed
                .wait_timeout(state, interval)
                .map_err(|_| {
                    "The isolated-runner cleanup gate became unavailable while waiting.".to_string()
                })?
                .0;
        }
    }
}

impl StagingGate {
    fn acquire(
        &'static self,
        stop: &AtomicBool,
        deadline: Instant,
    ) -> Result<StagingPermit, String> {
        let mut active = self
            .active
            .lock()
            .map_err(|_| "The isolated staging gate is unavailable.".to_string())?;
        loop {
            ensure_operation_active(stop, deadline)?;
            if !*active {
                *active = true;
                return Ok(StagingPermit { gate: self });
            }
            let remaining = deadline.saturating_duration_since(Instant::now());
            active = self
                .changed
                .wait_timeout(active, remaining.min(VALIDATION_POLL_INTERVAL))
                .map_err(|_| {
                    "The isolated staging gate became unavailable while waiting.".to_string()
                })?
                .0;
        }
    }

    fn release(&self) {
        let Ok(mut active) = self.active.lock() else {
            return;
        };
        *active = false;
        drop(active);
        self.changed.notify_all();
    }
}

impl Drop for StagingPermit {
    fn drop(&mut self) {
        self.gate.release();
    }
}

#[cfg(windows)]
impl PrivateWindowsSecurityDescriptor {
    fn new(directory: bool) -> Result<Self, String> {
        use windows::core::{BOOL, PCWSTR};
        use windows::Win32::Security::Authorization::{
            ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
        };
        use windows::Win32::Security::{PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES};

        // Protected DACL: only the object owner, LocalSystem, and the local
        // Administrators group receive full access. Directory ACEs inherit to
        // children, closing the permissive-%TEMP% inheritance gap atomically.
        let sddl = if directory {
            "D:P(A;OICI;FA;;;OW)(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)"
        } else {
            "D:P(A;;FA;;;OW)(A;;FA;;;SY)(A;;FA;;;BA)"
        };
        let encoded = sddl
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect::<Vec<_>>();
        let mut descriptor = PSECURITY_DESCRIPTOR::default();
        unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                PCWSTR(encoded.as_ptr()),
                SDDL_REVISION_1,
                &mut descriptor,
                None,
            )
        }
        .map_err(|error| {
            format!("Could not prepare private Windows snapshot permissions: {error}")
        })?;
        let attributes = SECURITY_ATTRIBUTES {
            nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: descriptor.0,
            bInheritHandle: BOOL(0),
        };
        Ok(Self {
            descriptor,
            attributes,
        })
    }
}

#[cfg(windows)]
impl Drop for PrivateWindowsSecurityDescriptor {
    fn drop(&mut self) {
        use windows::Win32::Foundation::{LocalFree, HLOCAL};

        if !self.descriptor.0.is_null() {
            unsafe {
                let _ = LocalFree(Some(HLOCAL(self.descriptor.0)));
            }
        }
    }
}

impl Drop for StartupCleanupGuard {
    fn drop(&mut self) {
        if !self.completed {
            self.gate.finish_startup(Err(
                "The stale-container cleanup worker ended unexpectedly.".to_string(),
            ));
        }
    }
}

impl StartupCleanupGuard {
    fn finish(&mut self, result: Result<(), String>) {
        self.gate.finish_startup(result);
        self.completed = true;
    }
}

impl Drop for SnapshotCleanupRunningGuard {
    fn drop(&mut self) {
        SNAPSHOT_CLEANUP_RUNNING.store(false, Ordering::SeqCst);
    }
}

fn cleanup_gate() -> &'static CleanupGate {
    CLEANUP_GATE.get_or_init(CleanupGate::default)
}

fn staging_gate() -> &'static StagingGate {
    STAGING_GATE.get_or_init(StagingGate::default)
}

impl ContainerGuard {
    fn new(executable: PathBuf, reference: String) -> Self {
        Self {
            executable,
            reference,
            armed: true,
        }
    }

    fn set_id(&mut self, id: String) {
        self.reference = id;
    }

    fn kill(&self) -> Result<(), String> {
        let output = run_cli(
            &self.executable,
            &os_args(&["container", "kill", &self.reference]),
            CONTROL_TIMEOUT,
            CLI_OUTPUT_LIMIT,
        )?;
        ensure_cli_success(output, "Docker could not stop the isolated validation").map(|_| ())
    }

    fn cleanup(&mut self) -> Result<(), String> {
        if !self.armed {
            return Ok(());
        }
        let output = run_cli(
            &self.executable,
            &os_args(&["container", "rm", "--force", "--volumes", &self.reference]),
            CONTROL_TIMEOUT,
            CLI_OUTPUT_LIMIT,
        )?;
        ensure_cli_success(output, "Docker could not remove the isolated validation")?;
        self.armed = false;
        Ok(())
    }
}

impl Drop for ContainerGuard {
    fn drop(&mut self) {
        let _ = self.cleanup();
    }
}

impl SnapshotSourceDirectory {
    fn open(path: &Path) -> Result<Self, String> {
        let mut options = OpenOptions::new();
        options.read(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.custom_flags(libc::O_CLOEXEC | libc::O_DIRECTORY | libc::O_NOFOLLOW);
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            const FILE_SHARE_READ: u32 = 0x0000_0001;
            const FILE_SHARE_WRITE: u32 = 0x0000_0002;
            const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
            const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
            options
                // Omitting FILE_SHARE_DELETE keeps this directory name bound
                // to the checked handle throughout recursive traversal.
                .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
                .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT);
        }
        let handle = options.open(path).map_err(|error| {
            format!("Could not safely open a validation source folder: {error}")
        })?;
        let metadata = handle.metadata().map_err(|error| {
            format!("Could not safely inspect a validation source folder: {error}")
        })?;
        if metadata_has_reparse_point(&metadata)
            || metadata.file_type().is_symlink()
            || !metadata.file_type().is_dir()
        {
            return Err(
                "The validation workspace contains a redirected or non-directory source folder."
                    .to_string(),
            );
        }
        Ok(Self { handle })
    }

    #[cfg(unix)]
    fn read_dir(&self, _original_path: &Path) -> Result<fs::ReadDir, String> {
        use std::os::fd::AsRawFd;

        #[cfg(any(target_os = "linux", target_os = "android"))]
        let handle_path = PathBuf::from(format!("/proc/self/fd/{}", self.handle.as_raw_fd()));
        #[cfg(not(any(target_os = "linux", target_os = "android")))]
        let handle_path = PathBuf::from(format!("/dev/fd/{}", self.handle.as_raw_fd()));
        fs::read_dir(handle_path).map_err(|error| {
            format!("Failed to read the handle-bound validation workspace: {error}")
        })
    }

    #[cfg(windows)]
    fn read_dir(&self, original_path: &Path) -> Result<fs::ReadDir, String> {
        // `handle` stays alive and denies delete sharing for this entire
        // iterator, so `original_path` cannot be renamed or replaced here.
        let _ = &self.handle;
        fs::read_dir(original_path)
            .map_err(|error| format!("Failed to read the validation workspace: {error}"))
    }

    #[cfg(not(any(unix, windows)))]
    fn read_dir(&self, original_path: &Path) -> Result<fs::ReadDir, String> {
        let _ = &self.handle;
        fs::read_dir(original_path)
            .map_err(|error| format!("Failed to read the validation workspace: {error}"))
    }
}

impl StagedWorkspace {
    fn create_controlled(
        source: &Path,
        stop: &AtomicBool,
        deadline: Instant,
    ) -> Result<Self, String> {
        ensure_operation_active(stop, deadline)?;
        let permit = staging_gate().acquire(stop, deadline)?;
        let path = std::env::temp_dir().join(format!(
            "{SNAPSHOT_DIRECTORY_PREFIX}{}-{}",
            std::process::id(),
            uuid::Uuid::new_v4()
        ));
        let source = source.to_path_buf();
        let worker_stop = Arc::new(AtomicBool::new(false));
        let worker_control = worker_stop.clone();
        let (sender, receiver) = mpsc::sync_channel(1);
        let worker = std::thread::Builder::new()
            .name("greencube-snapshot-staging".to_string())
            .spawn(move || {
                let _permit = permit;
                let result = Self::create_controlled_at(&source, path, &worker_control, deadline);
                let _ = sender.send(result);
            })
            .map_err(|error| format!("Could not start isolated snapshot staging: {error}"))?;
        wait_for_staging_result(receiver, worker, worker_stop, stop, deadline)
    }

    fn create_controlled_at(
        source: &Path,
        path: PathBuf,
        stop: &AtomicBool,
        deadline: Instant,
    ) -> Result<Self, String> {
        ensure_operation_active(stop, deadline)?;
        create_snapshot_directory(&path)?;
        let path = path.canonicalize().map_err(|error| {
            let _ = fs::remove_dir_all(&path);
            format!("Could not secure the isolated project snapshot: {error}")
        })?;
        let staged = Self { path };
        set_snapshot_directory_permissions(&staged.path)?;
        let mut budget = WorkspaceCopyBudget::default();
        copy_workspace_snapshot(
            source,
            &staged.path,
            Path::new(""),
            0,
            WORKSPACE_AUDIT_LIMITS,
            &mut budget,
            stop,
            deadline,
        )?;
        set_snapshot_directory_permissions(&staged.path)?;
        audit_workspace_controlled(&staged.path, stop, deadline)?;
        Ok(staged)
    }

    #[cfg(test)]
    fn create(source: &Path) -> Result<Self, String> {
        let stop = AtomicBool::new(false);
        Self::create_controlled(source, &stop, Instant::now() + VALIDATION_TIMEOUT)
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for StagedWorkspace {
    fn drop(&mut self) {
        let Ok(metadata) = fs::symlink_metadata(&self.path) else {
            return;
        };
        if metadata.file_type().is_dir()
            && !metadata.file_type().is_symlink()
            && !metadata_has_reparse_point(&metadata)
        {
            let _ = fs::remove_dir_all(&self.path);
        }
    }
}

/// Waits on a dedicated staging worker so a single host filesystem syscall
/// cannot pin the validation caller past its stop/deadline.
///
/// Rust cannot safely cancel a thread blocked inside the operating system.
/// On interruption we therefore signal the worker and detach it; the staging
/// permit stays with that worker, preventing another staging pass until it
/// unwinds and its private partial snapshot is removed.
fn wait_for_staging_result<T>(
    receiver: mpsc::Receiver<Result<T, String>>,
    worker: std::thread::JoinHandle<()>,
    worker_stop: Arc<AtomicBool>,
    stop: &AtomicBool,
    deadline: Instant,
) -> Result<T, String> {
    loop {
        if stop.load(Ordering::SeqCst) {
            worker_stop.store(true, Ordering::SeqCst);
            return Err("Isolated validation was stopped while staging the project.".to_string());
        }
        let now = Instant::now();
        if now >= deadline {
            worker_stop.store(true, Ordering::SeqCst);
            return Err("Isolated validation timed out while staging the project.".to_string());
        }
        let wait = deadline
            .saturating_duration_since(now)
            .min(VALIDATION_POLL_INTERVAL);
        match receiver.recv_timeout(wait) {
            Ok(result) => {
                if worker.join().is_err() {
                    return Err(
                        "The isolated snapshot staging worker ended unexpectedly.".to_string()
                    );
                }
                return result;
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                let _ = worker.join();
                return Err("The isolated snapshot staging worker ended unexpectedly.".to_string());
            }
        }
    }
}

/// Starts bounded stale-container cleanup without delaying Tauri setup.
///
/// The cleanup gate is marked before the worker is spawned, so validation
/// cannot create a fresh container while the worker is enumerating old ones.
/// Stale source snapshots are cleaned afterward and do not share names with
/// live validations.
pub fn start_stale_cleanup_background() {
    let gate = cleanup_gate();
    match gate.begin_startup() {
        Ok(true) => {}
        Ok(false) => return,
        Err(error) => {
            log::warn!("{error}");
            return;
        }
    }

    let spawn = std::thread::Builder::new()
        .name("greencube-container-cleanup".to_string())
        .spawn(move || {
            let mut guard = StartupCleanupGuard {
                gate,
                completed: false,
            };
            let cleanup = cleanup_stale_containers(false);
            match &cleanup {
                Ok(removed) if *removed > 0 => {
                    log::info!("Removed {removed} stale isolated coding validation container(s)");
                }
                Ok(_) => {}
                // No Docker on this machine: nothing can have been left
                // behind. It was a warning in every log (a friend's 0.1.42 log,
                // 2026-10-01), reading like a fault on a machine with none.
                Err(error) if docker_not_in_use(&error) => {
                    log::debug!("No stale isolated containers to clean: {error}");
                }
                Err(error) => {
                    log::warn!("Could not finish stale isolated-container cleanup: {error}");
                }
            }
            // Fresh validations can now start. Snapshot cleanup only considers
            // old, UUID-named directories and therefore cannot race with them.
            guard.finish(cleanup.map(|_| ()));
            drop(guard);
            schedule_stale_snapshot_cleanup();
        });
    if let Err(error) = spawn {
        gate.finish_startup(Err(format!(
            "Could not start the stale-container cleanup worker: {error}"
        )));
        log::warn!("Could not start isolated-container cleanup: {error}");
    }
}

fn schedule_stale_snapshot_cleanup() {
    if SNAPSHOT_CLEANUP_RUNNING
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return;
    }
    let spawn = std::thread::Builder::new()
        .name("greencube-snapshot-cleanup".to_string())
        .spawn(|| {
            let _running = SnapshotCleanupRunningGuard;
            match cleanup_stale_snapshots() {
                Ok(report) => {
                    if report.removed > 0 {
                        log::info!(
                            "Removed {} stale isolated coding snapshot(s)",
                            report.removed
                        );
                    }
                    if report.skipped_unsafe > 0
                        || report.scan_truncated
                        || report.removal_truncated
                    {
                        log::warn!(
                            "Stale snapshot cleanup skipped {} unsafe item(s); scan_truncated={}, removal_truncated={}",
                            report.skipped_unsafe,
                            report.scan_truncated,
                            report.removal_truncated
                        );
                    }
                }
                Err(error) => {
                    log::warn!("Could not finish stale isolated-snapshot cleanup: {error}");
                }
            }
        });
    if let Err(error) = spawn {
        SNAPSHOT_CLEANUP_RUNNING.store(false, Ordering::SeqCst);
        log::warn!("Could not start isolated-snapshot cleanup: {error}");
    }
}

/// Prevents any new validation from crossing the cleanup gate during quit.
///
/// Returns false after the first caller so repeated tray events cannot spawn
/// competing shutdown workers.
pub fn begin_shutdown_cleanup() -> bool {
    if SHUTDOWN_CLEANUP_STARTED
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return false;
    }
    if let Err(error) = cleanup_gate().begin_shutdown() {
        log::warn!("{error}");
    }
    true
}

/// Performs only the bounded Docker portion needed before process exit.
///
/// Stale snapshots are source-only and are handled on the next startup; doing
/// recursive filesystem cleanup here would make the tray callback unbounded.
pub fn cleanup_for_shutdown() -> Result<usize, String> {
    cleanup_stale_containers(true)
}

/// Reports whether the local, immutable Docker sandbox is ready.
///
/// Detection is deliberately fail-closed. It never pulls or builds an image,
/// accepts a mutable tag as the execution identity, or falls back to running a
/// project command directly on the host.
pub fn status() -> CodingSandboxStatus {
    match cleanup_gate().wait(None, Instant::now() + CLEANUP_GATE_WAIT_TIMEOUT) {
        Ok(CleanupWaitOutcome::Ready) => {}
        Ok(CleanupWaitOutcome::Stopped) => {
            return CodingSandboxStatus {
                available: false,
                provider: PROVIDER.to_string(),
                message:
                    "Isolated validation cleanup was interrupted. No project command was run on the host."
                        .to_string(),
            };
        }
        Ok(CleanupWaitOutcome::TimedOut) => {
            return CodingSandboxStatus {
                available: false,
                provider: PROVIDER.to_string(),
                message:
                    "Isolated validation is waiting for bounded stale-container cleanup. No project command was run on the host."
                        .to_string(),
            };
        }
        Err(message) => {
            return CodingSandboxStatus {
                available: false,
                provider: PROVIDER.to_string(),
                message,
            };
        }
    }
    match probe_provider() {
        Ok(provider) => CodingSandboxStatus {
            available: true,
            provider: PROVIDER.to_string(),
            message: format!(
                "Isolated validation is ready (image {}).",
                short_image_id(&provider.image_id)
            ),
        },
        Err(message) => CodingSandboxStatus {
            available: false,
            provider: PROVIDER.to_string(),
            message,
        },
    }
}

/// Explicitly builds the trusted local runner image bundled with GreenCube.
///
/// This is never called during startup or task execution. The user must choose
/// setup in the UI, because Docker may need to download the digest-pinned base
/// image and toolchain packages.
pub fn prepare_image() -> Result<CodingSandboxStatus, String> {
    match cleanup_gate().wait(None, Instant::now() + CLEANUP_GATE_WAIT_TIMEOUT)? {
        CleanupWaitOutcome::Ready => {}
        CleanupWaitOutcome::Stopped => {
            return Err("Isolated-runner cleanup was interrupted before setup.".to_string());
        }
        CleanupWaitOutcome::TimedOut => {
            return Err(
                "Wait for stale isolated-container cleanup to finish before setting up the runner."
                    .to_string(),
            );
        }
    }
    let executable = find_docker_executable()?;
    probe_linux_server(&executable)?;

    let context = TemporaryBuildContext::create()?;
    let build_args = build_image_args(&context.path);
    let output = run_cli(
        &executable,
        &build_args,
        IMAGE_BUILD_TIMEOUT,
        BUILD_OUTPUT_LIMIT,
    )?;
    ensure_cli_success(
        output,
        "Docker could not build the GreenCube coding sandbox",
    )?;
    let image_id = inspect_image(&executable)?;
    Ok(CodingSandboxStatus {
        available: true,
        provider: PROVIDER.to_string(),
        message: format!(
            "Isolated validation is ready (image {}).",
            short_image_id(&image_id)
        ),
    })
}

fn build_image_args(context: &Path) -> Vec<OsString> {
    vec![
        OsString::from("image"),
        OsString::from("build"),
        OsString::from("--pull"),
        OsString::from("--build-arg"),
        OsString::from(format!(
            "GREENCUBE_SANDBOX_CONTENT={}",
            sandbox_content_fingerprint()
        )),
        OsString::from("--tag"),
        OsString::from(sandbox_image_tag()),
        OsString::from("--file"),
        context.join("Dockerfile").into_os_string(),
        context.to_path_buf().into_os_string(),
    ]
}

/// Runs one fixed validation task in a constrained Linux container.
///
/// The image's trusted entrypoint owns the mapping from the runner/task enums
/// to actual in-container executables and arguments. Project-controlled text is
/// never used as a host command, executable, or shell fragment.
pub fn run_validation(
    root: &Path,
    runner: &str,
    task: &str,
    stop: &AtomicBool,
    observer: Option<&dyn Fn(SandboxOutput)>,
) -> Result<SandboxResult, String> {
    let started = Instant::now();
    let deadline = started + VALIDATION_TIMEOUT;
    let runner = SandboxRunner::parse(runner)?;
    let task = SandboxTask::parse(task)?;
    if !runner.supports(task) {
        return Err(format!(
            "The '{}' task is not available for the '{}' isolated runner.",
            task.as_str(),
            runner.as_str()
        ));
    }
    if stop.load(Ordering::SeqCst) {
        return Ok(stopped_before_start_result(runner, task, started));
    }
    match cleanup_gate().wait(Some(stop), deadline)? {
        CleanupWaitOutcome::Ready => {}
        CleanupWaitOutcome::Stopped => {
            return Ok(stopped_before_start_result(runner, task, started));
        }
        CleanupWaitOutcome::TimedOut => {
            return Ok(timed_out_before_start_result(runner, task, started));
        }
    }
    schedule_stale_snapshot_cleanup();

    let root = canonical_project_root(root)?;
    let provider = probe_provider()?;
    if let Some(result) = interrupted_before_start_result(runner, task, stop, deadline, started) {
        return Ok(result);
    }
    let staged_workspace = match StagedWorkspace::create_controlled(&root, stop, deadline) {
        Ok(staged) => staged,
        Err(error) => {
            if let Some(result) =
                interrupted_before_start_result(runner, task, stop, deadline, started)
            {
                return Ok(result);
            }
            return Err(error);
        }
    };
    let bind_source = docker_bind_source(staged_workspace.path())?;

    let run_id = uuid::Uuid::new_v4().to_string();
    let container_name = format!("greencube-validation-{run_id}");
    let create_args = build_create_args(
        &container_name,
        &bind_source,
        &provider.image_id,
        sandbox_identity(),
        runner,
        task,
    );
    // The guard starts with the unique name so a create timeout or malformed
    // create response still has a precise cleanup target.
    let mut container = ContainerGuard::new(provider.executable.clone(), container_name.clone());
    let create = run_cli(
        &provider.executable,
        &create_args,
        CONTROL_TIMEOUT,
        CLI_OUTPUT_LIMIT,
    )?;
    let create = ensure_cli_success(create, "Docker could not create the isolated validation")?;
    let container_id = parse_container_id(&String::from_utf8_lossy(&create.stdout))?;
    container.set_id(container_id.clone());

    // Recheck the app-owned filtered snapshot immediately before Docker
    // resolves the bind mount. The live workspace is never mounted.
    if let Err(error) = audit_workspace_controlled(staged_workspace.path(), stop, deadline) {
        if let Some(result) = interrupted_before_start_result(runner, task, stop, deadline, started)
        {
            let cleanup = container.cleanup();
            cleanup?;
            return Ok(result);
        }
        return Err(error);
    }
    if let Some(result) = interrupted_before_start_result(runner, task, stop, deadline, started) {
        let cleanup = container.cleanup();
        cleanup?;
        return Ok(result);
    }

    let mut attach = docker_command(&provider.executable);
    attach
        .args(os_args(&["container", "start", "--attach", &container_id]))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut attach = attach
        .spawn()
        .map_err(|error| format!("Docker could not start isolated validation: {error}"))?;
    let stdout = attach.stdout.take().ok_or_else(|| {
        let _ = attach.kill();
        "Docker did not expose isolated validation stdout.".to_string()
    })?;
    let stderr = attach.stderr.take().ok_or_else(|| {
        let _ = attach.kill();
        "Docker did not expose isolated validation stderr.".to_string()
    })?;

    let output_truncated = Arc::new(AtomicBool::new(false));
    let (event_tx, event_rx) = mpsc::channel();
    let stdout_reader = spawn_stream_reader(
        stdout,
        "stdout",
        STDOUT_LIMIT,
        output_truncated.clone(),
        event_tx.clone(),
    );
    let stderr_reader = spawn_stream_reader(
        stderr,
        "stderr",
        STDERR_LIMIT,
        output_truncated.clone(),
        event_tx,
    );

    let mut stopped = false;
    let mut timed_out = false;
    let mut termination_requested_at = None;
    let attach_status = loop {
        emit_output_events(&event_rx, observer);
        if !stopped && stop.load(Ordering::SeqCst) {
            stopped = true;
            termination_requested_at = Some(Instant::now());
            let _ = container.kill();
        } else if !timed_out && Instant::now() >= deadline {
            timed_out = true;
            termination_requested_at = Some(Instant::now());
            let _ = container.kill();
        }

        match attach
            .try_wait()
            .map_err(|error| format!("Failed to monitor isolated validation: {error}"))?
        {
            Some(status) => break status,
            None => {
                if termination_requested_at
                    .is_some_and(|requested| requested.elapsed() >= ATTACH_STOP_GRACE)
                {
                    // This only stops the local Docker attach client. The guard
                    // still force-removes the daemon-owned container below.
                    let _ = attach.kill();
                }
                std::thread::sleep(VALIDATION_POLL_INTERVAL);
            }
        }
    };

    emit_output_events(&event_rx, observer);
    let (stdout, stdout_complete) = finish_stream_reader(stdout_reader);
    let (stderr, stderr_complete) = finish_stream_reader(stderr_reader);
    emit_output_events(&event_rx, observer);
    if !stdout_complete || !stderr_complete {
        output_truncated.store(true, Ordering::Relaxed);
    }

    let inspected_exit = inspect_container_exit(&provider.executable, &container_id);
    let cleanup = container.cleanup();
    if let Err(cleanup_error) = cleanup {
        return Err(match inspected_exit {
            Err(inspect_error) => {
                format!("{inspect_error}; additionally, {cleanup_error}")
            }
            Ok(_) => cleanup_error,
        });
    }

    let code = if stopped || timed_out {
        inspected_exit.ok().or_else(|| attach_status.code())
    } else {
        Some(inspected_exit?)
    };
    let success = code == Some(0) && !stopped && !timed_out;
    let message = if stopped {
        "Isolated project validation stopped.".to_string()
    } else if timed_out {
        format!(
            "Isolated project validation timed out after {} seconds.",
            VALIDATION_TIMEOUT.as_secs()
        )
    } else if success {
        "Isolated project validation passed.".to_string()
    } else {
        format!(
            "Isolated project validation exited with {}.",
            code.map(|value| format!("code {value}"))
                .unwrap_or_else(|| "no exit code".to_string())
        )
    };

    Ok(SandboxResult {
        runner: runner.as_str().to_string(),
        task: task.as_str().to_string(),
        success,
        code,
        timed_out,
        stopped,
        duration_ms: elapsed_ms(started),
        stdout: String::from_utf8_lossy(&stdout).into_owned(),
        stderr: String::from_utf8_lossy(&stderr).into_owned(),
        output_truncated: output_truncated.load(Ordering::Relaxed),
        message,
    })
}

/// Synchronously removes old containers and snapshots.
///
/// Normal app lifecycle code uses the non-blocking startup/shutdown entry
/// points above. This helper remains useful for diagnostics and focused tests.
pub fn cleanup_stale() -> Result<usize, String> {
    let removed = cleanup_stale_containers(false)?;
    let _ = cleanup_stale_snapshots()?;
    Ok(removed)
}

/// No Docker, or Docker installed and not running: either way nothing of ours
/// can be left behind, and a warning on every start and close (Hector's log,
/// Docker Desktop installed but stopped) reads like a fault.
pub fn docker_not_in_use(error: &str) -> bool {
    find_docker_executable().is_err() || error.contains("Docker service is unavailable")
}

fn cleanup_stale_containers(remove_current_process: bool) -> Result<usize, String> {
    let executable = find_docker_executable()?;
    probe_linux_server(&executable)?;
    let format =
        format!("{{{{.ID}}}}|{{{{.State}}}}|{{{{.Label \"{CONTAINER_OWNER_LABEL_KEY}\"}}}}");
    let output = run_cli(
        &executable,
        &[
            OsString::from("container"),
            OsString::from("ls"),
            OsString::from("--all"),
            OsString::from("--no-trunc"),
            OsString::from("--filter"),
            OsString::from(format!("label={CONTAINER_LABEL}")),
            OsString::from("--format"),
            OsString::from(format),
        ],
        CONTROL_TIMEOUT,
        CLI_OUTPUT_LIMIT,
    )?;
    let output = ensure_cli_success(output, "Docker could not inspect stale validations")?;
    let containers = String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(parse_stale_container)
        .collect::<Result<Vec<_>, _>>()?;
    if containers.len() > MAX_STALE_CONTAINERS {
        return Err(format!(
            "Docker reported too many stale isolated validations (maximum {MAX_STALE_CONTAINERS})."
        ));
    }
    let owner_pids = containers
        .iter()
        .filter_map(|container| container.owner_pid)
        .collect::<HashSet<_>>();
    let live_owners = live_process_ids(&owner_pids);
    let current_pid = std::process::id();
    let ids = containers
        .into_iter()
        .filter(|container| {
            container_is_safe_to_remove(
                container,
                &live_owners,
                current_pid,
                remove_current_process,
            )
        })
        .map(|container| container.id)
        .collect::<Vec<_>>();
    if ids.is_empty() {
        return Ok(0);
    }

    let arguments = stale_container_removal_args(&ids);
    let output = run_cli(&executable, &arguments, CONTROL_TIMEOUT, CLI_OUTPUT_LIMIT)?;
    ensure_cli_success(output, "Docker could not remove stale isolated validations")?;
    Ok(ids.len())
}

fn parse_stale_container(value: &str) -> Result<StaleContainer, String> {
    let mut fields = value.split('|');
    let id = fields
        .next()
        .ok_or_else(|| "Docker returned an invalid stale-container description.".to_string())
        .and_then(parse_container_id)?;
    let state = fields
        .next()
        .map(str::trim)
        .filter(|state| {
            matches!(
                *state,
                "created" | "running" | "paused" | "restarting" | "removing" | "exited" | "dead"
            )
        })
        .ok_or_else(|| "Docker returned an invalid stale-container state.".to_string())?
        .to_string();
    let owner = fields
        .next()
        .ok_or_else(|| "Docker returned an invalid stale-container owner.".to_string())?
        .trim();
    if fields.next().is_some() {
        return Err("Docker returned an invalid stale-container description.".to_string());
    }
    let owner_pid = if owner.is_empty() {
        None
    } else {
        let parsed = owner
            .parse::<u32>()
            .ok()
            .filter(|pid| *pid > 0 && pid.to_string() == owner)
            .ok_or_else(|| "Docker returned an invalid stale-container owner.".to_string())?;
        Some(parsed)
    };
    Ok(StaleContainer {
        id,
        state,
        owner_pid,
    })
}

fn live_process_ids(pids: &HashSet<u32>) -> HashSet<u32> {
    if pids.is_empty() {
        return HashSet::new();
    }
    let system = sysinfo::System::new_all();
    let mut live = pids
        .iter()
        .copied()
        .filter(|pid| system.process(sysinfo::Pid::from_u32(*pid)).is_some())
        .collect::<HashSet<_>>();
    let current_pid = std::process::id();
    if pids.contains(&current_pid) {
        // Never let a process-enumeration quirk make this instance delete its
        // own active validation or snapshot during startup cleanup.
        live.insert(current_pid);
    }
    live
}

fn container_is_safe_to_remove(
    container: &StaleContainer,
    live_owners: &HashSet<u32>,
    current_pid: u32,
    remove_current_process: bool,
) -> bool {
    match container.owner_pid {
        Some(owner) if remove_current_process && owner == current_pid => true,
        Some(owner) => !live_owners.contains(&owner),
        None => matches!(container.state.as_str(), "exited" | "dead"),
    }
}

fn stale_container_removal_args(ids: &[String]) -> Vec<OsString> {
    let mut arguments = os_args(&["container", "rm", "--force", "--volumes"]);
    arguments.extend(ids.iter().map(OsString::from));
    arguments
}

fn cleanup_stale_snapshots() -> Result<SnapshotCleanupReport, String> {
    let base = std::env::temp_dir().canonicalize().map_err(|error| {
        format!("Could not resolve the temporary folder for snapshot cleanup: {error}")
    })?;
    cleanup_stale_snapshots_in(
        &base,
        SystemTime::now(),
        STALE_SNAPSHOT_MIN_AGE,
        MAX_STALE_SNAPSHOT_SCAN,
        MAX_STALE_SNAPSHOT_REMOVALS,
    )
}

fn cleanup_stale_snapshots_in(
    base: &Path,
    now: SystemTime,
    minimum_age: Duration,
    max_scan: usize,
    max_removals: usize,
) -> Result<SnapshotCleanupReport, String> {
    let base = base.canonicalize().map_err(|error| {
        format!("Could not resolve the temporary folder for snapshot cleanup: {error}")
    })?;
    let entries = fs::read_dir(&base)
        .map_err(|error| format!("Could not inspect stale coding snapshots: {error}"))?;
    let mut candidates = Vec::new();
    let mut report = SnapshotCleanupReport::default();
    // Only our own folders count toward the limit: the temp folder is shared
    // with every program, and counting all of it (5,635 entries on the laptop)
    // stopped the scan before it reached ours, every start (2026-10-18).
    let mut examined = 0usize;
    for entry in entries {
        let entry =
            entry.map_err(|error| format!("Could not inspect a stale snapshot entry: {error}"))?;
        let Some((name, owner)) = valid_snapshot_directory_name(&entry.file_name()) else {
            continue;
        };
        if examined >= max_scan {
            report.scan_truncated = true;
            break;
        }
        examined += 1;
        let metadata = match fs::symlink_metadata(entry.path()) {
            Ok(metadata) => metadata,
            Err(_) => {
                report.skipped_unsafe = report.skipped_unsafe.saturating_add(1);
                continue;
            }
        };
        if !metadata.file_type().is_dir()
            || metadata.file_type().is_symlink()
            || metadata_has_reparse_point(&metadata)
        {
            report.skipped_unsafe = report.skipped_unsafe.saturating_add(1);
            continue;
        }
        let Ok(modified) = metadata.modified() else {
            report.skipped_unsafe = report.skipped_unsafe.saturating_add(1);
            continue;
        };
        let Ok(age) = now.duration_since(modified) else {
            continue;
        };
        if age < minimum_age {
            continue;
        }
        candidates.push((modified, entry.path(), name, owner));
    }
    let owner_pids = candidates
        .iter()
        .filter_map(|(_, _, _, owner)| match owner {
            SnapshotOwner::Process(pid) => Some(*pid),
            SnapshotOwner::Legacy => None,
        })
        .collect::<HashSet<_>>();
    let live_owners = live_process_ids(&owner_pids);
    candidates.retain(|(_, _, _, owner)| match owner {
        SnapshotOwner::Process(pid) => !live_owners.contains(pid),
        SnapshotOwner::Legacy => true,
    });
    candidates.sort_by_key(|(modified, _, _, _)| *modified);
    if candidates.len() > max_removals {
        report.removal_truncated = true;
        candidates.truncate(max_removals);
    }

    for (_, candidate, expected_name, _) in candidates {
        let canonical =
            match validate_stale_snapshot_candidate(&base, &candidate, expected_name.as_os_str()) {
                Ok(canonical) => canonical,
                Err(_) => {
                    report.skipped_unsafe = report.skipped_unsafe.saturating_add(1);
                    continue;
                }
            };
        match fs::remove_dir_all(&canonical) {
            Ok(()) => report.removed = report.removed.saturating_add(1),
            Err(_) => report.skipped_unsafe = report.skipped_unsafe.saturating_add(1),
        }
    }
    Ok(report)
}

fn valid_snapshot_directory_name(
    name: &std::ffi::OsStr,
) -> Option<(std::ffi::OsString, SnapshotOwner)> {
    let name_text = name.to_str()?;
    if let Some(suffix) = name_text.strip_prefix(SNAPSHOT_DIRECTORY_PREFIX) {
        let (pid, uuid) = suffix.split_once('-')?;
        let pid = pid
            .parse::<u32>()
            .ok()
            .filter(|value| *value > 0 && value.to_string() == pid)?;
        let parsed = uuid::Uuid::parse_str(uuid).ok()?;
        if parsed.hyphenated().to_string() != uuid {
            return None;
        }
        return Some((name.to_os_string(), SnapshotOwner::Process(pid)));
    }
    let suffix = name_text.strip_prefix(LEGACY_SNAPSHOT_DIRECTORY_PREFIX)?;
    let parsed = uuid::Uuid::parse_str(suffix).ok()?;
    if parsed.hyphenated().to_string() != suffix {
        return None;
    }
    Some((name.to_os_string(), SnapshotOwner::Legacy))
}

fn validate_stale_snapshot_candidate(
    canonical_base: &Path,
    candidate: &Path,
    expected_name: &std::ffi::OsStr,
) -> Result<PathBuf, String> {
    let metadata = fs::symlink_metadata(candidate)
        .map_err(|error| format!("Could not inspect a stale coding snapshot: {error}"))?;
    if !metadata.file_type().is_dir()
        || metadata.file_type().is_symlink()
        || metadata_has_reparse_point(&metadata)
    {
        return Err("A stale coding snapshot is redirected or is not a directory.".to_string());
    }
    let canonical = candidate
        .canonicalize()
        .map_err(|error| format!("Could not resolve a stale coding snapshot: {error}"))?;
    if canonical.parent() != Some(canonical_base) || canonical.file_name() != Some(expected_name) {
        return Err("A stale coding snapshot resolves outside the temporary folder.".to_string());
    }
    // Refuse recursive deletion if the crashed snapshot was replaced or
    // modified to contain redirects, special entries, or an unbounded tree.
    audit_workspace(&canonical)?;
    Ok(canonical)
}

struct TemporaryBuildContext {
    path: PathBuf,
}

impl TemporaryBuildContext {
    fn create() -> Result<Self, String> {
        let path = std::env::temp_dir().join(format!(
            "greencube-coding-sandbox-build-{}",
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir(&path)
            .map_err(|error| format!("Could not create the sandbox build folder: {error}"))?;
        let context = Self { path };
        std::fs::write(context.path.join("Dockerfile"), BUNDLED_DOCKERFILE)
            .map_err(|error| format!("Could not prepare the sandbox Dockerfile: {error}"))?;
        std::fs::write(context.path.join("runner.rs"), BUNDLED_RUNNER_SOURCE)
            .map_err(|error| format!("Could not prepare the sandbox runner: {error}"))?;
        Ok(context)
    }
}

impl Drop for TemporaryBuildContext {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

fn probe_provider() -> Result<DockerProvider, String> {
    let executable = find_docker_executable()?;
    probe_linux_server(&executable)?;
    let image_id = inspect_image(&executable)?;
    Ok(DockerProvider {
        executable,
        image_id,
    })
}

fn probe_linux_server(executable: &Path) -> Result<(), String> {
    let output = run_cli(
        executable,
        &os_args(&["version", "--format", "{{.Server.Os}}"]),
        PROBE_TIMEOUT,
        CLI_OUTPUT_LIMIT,
    )?;
    let output = ensure_cli_success(output, "The local Docker service is unavailable")?;
    let server_os = String::from_utf8_lossy(&output.stdout);
    if server_os.trim() != "linux" {
        return Err(
            "Isolated validation requires a running local Linux Docker service.".to_string(),
        );
    }
    Ok(())
}

fn inspect_image(executable: &Path) -> Result<String, String> {
    let image_tag = sandbox_image_tag();
    let format = format!(
        "{{{{.Id}}}}|{{{{index .Config.Labels \"{IMAGE_SCHEMA_LABEL}\"}}}}|{{{{index .Config.Labels \"{IMAGE_CONTENT_LABEL}\"}}}}|{{{{.Os}}}}"
    );
    let output = run_cli(
        executable,
        &[
            OsString::from("image"),
            OsString::from("inspect"),
            OsString::from("--format"),
            OsString::from(format),
            OsString::from(image_tag),
        ],
        PROBE_TIMEOUT,
        CLI_OUTPUT_LIMIT,
    )?;
    let output = ensure_cli_success(
        output,
        "The local GreenCube coding-sandbox image is unavailable",
    )?;
    parse_image_inspect(&String::from_utf8_lossy(&output.stdout))
}

fn parse_image_inspect(value: &str) -> Result<String, String> {
    let fields = value.trim().split('|').collect::<Vec<_>>();
    if fields.len() != 4 {
        return Err("Docker returned an invalid coding-sandbox image description.".to_string());
    }
    let image_id = fields[0].trim();
    if !is_sha256_image_id(image_id) {
        return Err(
            "The coding-sandbox image did not resolve to an immutable SHA-256 ID.".to_string(),
        );
    }
    if fields[1].trim() != IMAGE_SCHEMA {
        return Err(format!(
            "The coding-sandbox image has an incompatible schema label (expected {IMAGE_SCHEMA})."
        ));
    }
    let expected_content = sandbox_content_fingerprint();
    if fields[2].trim() != expected_content {
        return Err(
            "The local coding-sandbox image does not match this GreenCube build. Set up the secure runner again before validation."
                .to_string(),
        );
    }
    if fields[3].trim() != "linux" {
        return Err("The coding-sandbox image must be a Linux image.".to_string());
    }
    Ok(image_id.to_ascii_lowercase())
}

fn is_sha256_image_id(value: &str) -> bool {
    let Some(digest) = value.strip_prefix("sha256:") else {
        return false;
    };
    digest.len() == 64
        && digest
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
}

fn short_image_id(image_id: &str) -> &str {
    image_id.get(..19).unwrap_or(image_id)
}

fn sandbox_content_fingerprint() -> &'static str {
    SANDBOX_CONTENT_FINGERPRINT
        .get_or_init(|| {
            let mut hasher = Sha256::new();
            hasher.update(b"greencube-coding-sandbox-content-v1\0");
            for content in [
                BUNDLED_DOCKERFILE.as_bytes(),
                BUNDLED_RUNNER_SOURCE.as_bytes(),
            ] {
                hasher.update((content.len() as u64).to_be_bytes());
                hasher.update(content);
            }
            format!("{:x}", hasher.finalize())
        })
        .as_str()
}

fn sandbox_image_tag() -> String {
    format!(
        "{IMAGE_REPOSITORY}:{IMAGE_SCHEMA}-{}",
        sandbox_content_fingerprint()
    )
}

#[cfg(windows)]
fn windows_docker_candidates() -> Vec<PathBuf> {
    let mut candidates = Vec::new();
    // Docker's recommended per-user installation avoids a privileged system
    // service and lives outside Program Files. Keep this as an explicit
    // trusted location rather than consulting caller-controlled PATH entries.
    if let Some(local_app_data) = std::env::var_os("LOCALAPPDATA") {
        candidates.push(
            PathBuf::from(local_app_data)
                .join("Programs")
                .join("DockerDesktop")
                .join("resources")
                .join("bin")
                .join("docker.exe"),
        );
    }
    for variable in ["ProgramFiles", "ProgramW6432"] {
        if let Some(program_files) = std::env::var_os(variable) {
            candidates.push(
                PathBuf::from(program_files)
                    .join("Docker")
                    .join("Docker")
                    .join("resources")
                    .join("bin")
                    .join("docker.exe"),
            );
        }
    }
    candidates
}

fn find_docker_executable() -> Result<PathBuf, String> {
    let mut candidates = Vec::new();
    #[cfg(windows)]
    {
        candidates.extend(windows_docker_candidates());
    }
    #[cfg(not(windows))]
    {
        candidates.extend([
            PathBuf::from("/usr/bin/docker"),
            PathBuf::from("/usr/local/bin/docker"),
            PathBuf::from("/opt/homebrew/bin/docker"),
            PathBuf::from("/Applications/Docker.app/Contents/Resources/bin/docker"),
        ]);
    }

    // Do not discover Docker through PATH. Coding projects can contain
    // executable names of their own, and automatic verification must never
    // turn a caller-controlled search path into host code execution.
    for candidate in candidates {
        let Ok(metadata) = std::fs::metadata(&candidate) else {
            continue;
        };
        if !metadata.is_file() {
            continue;
        }
        if let Ok(canonical) = candidate.canonicalize() {
            return Ok(canonical);
        }
    }
    Err(
        "Isolated validation is unavailable: install Docker Desktop and the local GreenCube coding-sandbox image. No project command was run on the host."
            .to_string(),
    )
}

fn docker_command(executable: &Path) -> Command {
    let mut command = Command::new(executable);
    command.env_clear();
    for key in ["SystemRoot", "WINDIR", "TEMP", "TMP"] {
        if let Some(value) = std::env::var_os(key) {
            command.env(key, value);
        }
    }
    // Never honor a caller's Docker context, remote host, TLS endpoint, proxy,
    // or credential-helper environment. Validation is local-only.
    #[cfg(windows)]
    command.env("DOCKER_HOST", "npipe:////./pipe/docker_engine");
    #[cfg(not(windows))]
    command.env("DOCKER_HOST", "unix:///var/run/docker.sock");

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}

fn run_cli(
    executable: &Path,
    args: &[OsString],
    timeout: Duration,
    output_limit: usize,
) -> Result<CliOutput, String> {
    let mut command = docker_command(executable);
    command
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = command
        .spawn()
        .map_err(|error| format!("Failed to start the local Docker service client: {error}"))?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| "Docker stdout was unavailable.".to_string())?;
    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| "Docker stderr was unavailable.".to_string())?;
    let (stdout_tx, stdout_rx) = mpsc::channel();
    let stdout_thread = std::thread::spawn(move || {
        let _ = stdout_tx.send(read_bounded(stdout, output_limit));
    });
    let (stderr_tx, stderr_rx) = mpsc::channel();
    let stderr_thread = std::thread::spawn(move || {
        let _ = stderr_tx.send(read_bounded(stderr, output_limit));
    });

    let deadline = Instant::now() + timeout;
    let status = loop {
        if let Some(status) = child
            .try_wait()
            .map_err(|error| format!("Failed to monitor the local Docker client: {error}"))?
        {
            break status;
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            return Err(format!(
                "The local Docker service did not respond within {} seconds.",
                timeout.as_secs()
            ));
        }
        std::thread::sleep(VALIDATION_POLL_INTERVAL);
    };

    let stdout = stdout_rx
        .recv_timeout(ATTACH_DRAIN_TIMEOUT)
        .unwrap_or_else(|_| (Vec::new(), true));
    let stderr = stderr_rx
        .recv_timeout(ATTACH_DRAIN_TIMEOUT)
        .unwrap_or_else(|_| (Vec::new(), true));
    if !stdout.1 {
        let _ = stdout_thread.join();
    }
    if !stderr.1 {
        let _ = stderr_thread.join();
    }
    Ok(CliOutput {
        status,
        stdout: stdout.0,
        stderr: stderr.0,
    })
}

fn read_bounded<R: Read>(mut reader: R, limit: usize) -> (Vec<u8>, bool) {
    let mut output = Vec::new();
    let mut truncated = false;
    let mut buffer = [0_u8; OUTPUT_CHUNK_BYTES];
    loop {
        let count = match reader.read(&mut buffer) {
            Ok(0) => break,
            Ok(count) => count,
            Err(_) => {
                truncated = true;
                break;
            }
        };
        let granted = count.min(limit.saturating_sub(output.len()));
        output.extend_from_slice(&buffer[..granted]);
        if granted < count {
            truncated = true;
        }
        // Continue draining after the capture limit so the child cannot block
        // indefinitely on a full pipe.
    }
    (output, truncated)
}

fn ensure_cli_success(output: CliOutput, context: &str) -> Result<CliOutput, String> {
    if output.status.success() {
        return Ok(output);
    }
    let detail = if output.stderr.is_empty() {
        &output.stdout
    } else {
        &output.stderr
    };
    let detail = one_line_detail(detail);
    Err(if detail.is_empty() {
        format!(
            "{context} (exit code {}).",
            output
                .status
                .code()
                .map(|code| code.to_string())
                .unwrap_or_else(|| "unknown".to_string())
        )
    } else {
        format!("{context}: {detail}")
    })
}

fn one_line_detail(value: &[u8]) -> String {
    let mut detail = String::from_utf8_lossy(value)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if detail.len() > 500 {
        detail.truncate(500);
    }
    detail
}

fn canonical_project_root(root: &Path) -> Result<PathBuf, String> {
    let metadata = std::fs::symlink_metadata(root)
        .map_err(|error| format!("Failed to inspect the isolated validation project: {error}"))?;
    if metadata_has_reparse_point(&metadata) || metadata.file_type().is_symlink() {
        return Err(
            "The isolated validation project root cannot be a symbolic link or reparse point."
                .to_string(),
        );
    }
    if !metadata.file_type().is_dir() {
        return Err("The isolated validation project root is not a folder.".to_string());
    }
    root.canonicalize()
        .map_err(|error| format!("Failed to resolve the isolated validation project: {error}"))
}

fn ensure_operation_active(stop: &AtomicBool, deadline: Instant) -> Result<(), String> {
    if stop.load(Ordering::SeqCst) {
        return Err("Isolated validation was stopped while staging the project.".to_string());
    }
    if Instant::now() >= deadline {
        return Err("Isolated validation timed out while staging the project.".to_string());
    }
    Ok(())
}

#[cfg(unix)]
fn create_snapshot_directory(path: &Path) -> Result<(), String> {
    use std::os::unix::fs::DirBuilderExt;

    let mut builder = fs::DirBuilder::new();
    builder.mode(0o700);
    builder
        .create(path)
        .map_err(|error| format!("Could not create an isolated snapshot directory: {error}"))?;
    if let Err(error) = set_snapshot_directory_permissions(path) {
        let _ = fs::remove_dir(path);
        return Err(error);
    }
    Ok(())
}

#[cfg(windows)]
fn create_snapshot_directory(path: &Path) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    use windows::core::PCWSTR;
    use windows::Win32::Storage::FileSystem::CreateDirectoryW;

    let security = PrivateWindowsSecurityDescriptor::new(true)?;
    let encoded = path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect::<Vec<_>>();
    unsafe { CreateDirectoryW(PCWSTR(encoded.as_ptr()), Some(&security.attributes)) }
        .map_err(|error| format!("Could not create a private snapshot directory: {error}"))?;
    if let Err(error) = set_snapshot_directory_permissions(path) {
        let _ = fs::remove_dir(path);
        return Err(error);
    }
    Ok(())
}

#[cfg(not(any(unix, windows)))]
fn create_snapshot_directory(path: &Path) -> Result<(), String> {
    fs::create_dir(path)
        .map_err(|error| format!("Could not create an isolated snapshot directory: {error}"))
}

#[cfg(not(windows))]
fn create_snapshot_file(path: &Path) -> Result<File, String> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options
        .open(path)
        .map_err(|error| format!("Could not create an isolated snapshot file: {error}"))
}

#[cfg(windows)]
fn create_snapshot_file(path: &Path) -> Result<File, String> {
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::io::FromRawHandle;
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::GENERIC_WRITE;
    use windows::Win32::Storage::FileSystem::{
        CreateFileW, CREATE_NEW, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_READ, FILE_SHARE_WRITE,
    };

    let security = PrivateWindowsSecurityDescriptor::new(false)?;
    let encoded = path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect::<Vec<_>>();
    let handle = unsafe {
        CreateFileW(
            PCWSTR(encoded.as_ptr()),
            GENERIC_WRITE.0,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            Some(&security.attributes),
            CREATE_NEW,
            FILE_ATTRIBUTE_NORMAL,
            None,
        )
    }
    .map_err(|error| format!("Could not create a private snapshot file: {error}"))?;
    let file = unsafe { File::from_raw_handle(handle.0) };
    apply_private_windows_acl(path, false)?;
    Ok(file)
}

fn copy_snapshot_file_bounded<R: Read, W: Write>(
    source: &mut R,
    destination: &mut W,
    remaining: u64,
    stop: &AtomicBool,
    deadline: Instant,
) -> Result<u64, String> {
    let mut copied = 0_u64;
    let mut buffer = [0_u8; SNAPSHOT_COPY_CHUNK_BYTES];
    loop {
        ensure_operation_active(stop, deadline)?;
        let count = source
            .read(&mut buffer)
            .map_err(|error| format!("Could not read a validation source file: {error}"))?;
        if count == 0 {
            return Ok(copied);
        }
        ensure_operation_active(stop, deadline)?;
        let count = count as u64;
        if count > remaining.saturating_sub(copied) {
            return Err("The validation workspace is too large for isolated staging.".to_string());
        }
        destination
            .write_all(&buffer[..count as usize])
            .map_err(|error| format!("Could not write an isolated snapshot file: {error}"))?;
        copied = copied
            .checked_add(count)
            .ok_or_else(|| "The validation workspace size overflowed.".to_string())?;
    }
}

fn copy_workspace_snapshot(
    source: &Path,
    destination: &Path,
    relative: &Path,
    depth: usize,
    limits: WorkspaceAuditLimits,
    budget: &mut WorkspaceCopyBudget,
    stop: &AtomicBool,
    deadline: Instant,
) -> Result<(), String> {
    ensure_operation_active(stop, deadline)?;
    let source_directory = SnapshotSourceDirectory::open(source)?;
    let entries = source_directory.read_dir(source)?;
    for entry in entries {
        ensure_operation_active(stop, deadline)?;
        let entry =
            entry.map_err(|error| format!("Failed to inspect a workspace entry: {error}"))?;
        let name = entry.file_name();
        if snapshot_entry_is_excluded(&name) {
            continue;
        }

        let relative_path = relative.join(&name);
        if sensitive_workspace_file(&relative_path) {
            return Err(format!(
                "Isolated validation cannot stage sensitive configuration `{}`. Remove it from the coding-agent workspace or replace it with a non-secret example/template file. No project command was run.",
                relative_path.to_string_lossy()
            ));
        }

        budget.entries = budget
            .entries
            .checked_add(1)
            .ok_or_else(|| "The validation workspace entry count overflowed.".to_string())?;
        if budget.entries > limits.max_entries {
            return Err(format!(
                "The validation workspace has too many entries (maximum {}).",
                limits.max_entries
            ));
        }

        let source_path = entry.path();
        let metadata = fs::symlink_metadata(&source_path)
            .map_err(|error| format!("Failed to inspect a workspace entry: {error}"))?;
        let file_type = metadata.file_type();
        if metadata_has_reparse_point(&metadata) || file_type.is_symlink() {
            return Err(format!(
                "The validation workspace contains a redirected source path (`{}`).",
                relative_path.to_string_lossy()
            ));
        }

        let destination_path = destination.join(&name);
        if file_type.is_dir() {
            let child_depth = depth.checked_add(1).ok_or_else(|| {
                "The validation workspace directory depth overflowed.".to_string()
            })?;
            if child_depth > limits.max_depth {
                return Err(format!(
                    "The validation workspace is nested too deeply (maximum depth {}).",
                    limits.max_depth
                ));
            }
            create_snapshot_directory(&destination_path)?;
            copy_workspace_snapshot(
                &source_path,
                &destination_path,
                &relative_path,
                child_depth,
                limits,
                budget,
                stop,
                deadline,
            )?;
            set_snapshot_directory_permissions(&destination_path)?;
            continue;
        }
        if !file_type.is_file() {
            return Err(format!(
                "The validation workspace contains a non-regular source entry (`{}`).",
                relative_path.to_string_lossy()
            ));
        }

        budget.files = budget
            .files
            .checked_add(1)
            .ok_or_else(|| "The validation workspace file count overflowed.".to_string())?;
        if budget.files > limits.max_files {
            return Err(format!(
                "The validation workspace has too many files (maximum {}).",
                limits.max_files
            ));
        }

        let (mut source_file, opened_metadata) = open_snapshot_source_file(&source_path)?;
        let mut destination_file = create_snapshot_file(&destination_path)?;
        let remaining = limits.max_bytes.saturating_sub(budget.bytes);
        let copied = copy_snapshot_file_bounded(
            &mut source_file,
            &mut destination_file,
            remaining,
            stop,
            deadline,
        )
        .map_err(|error| {
            format!(
                "Could not copy `{}` into the isolated snapshot: {error}",
                relative_path.to_string_lossy()
            )
        })?;
        budget.bytes = budget
            .bytes
            .checked_add(copied)
            .ok_or_else(|| "The validation workspace size overflowed.".to_string())?;
        set_snapshot_file_permissions(&destination_path, &opened_metadata)?;
    }
    Ok(())
}

fn snapshot_entry_is_excluded(name: &std::ffi::OsStr) -> bool {
    let normalized = name.to_string_lossy().to_ascii_lowercase();
    SNAPSHOT_EXCLUDED_DIRECTORIES
        .iter()
        .any(|excluded| normalized == *excluded)
}

fn sensitive_workspace_file(relative: &Path) -> bool {
    let components = relative
        .components()
        .filter_map(|component| match component {
            std::path::Component::Normal(value) => {
                Some(value.to_string_lossy().to_ascii_lowercase())
            }
            _ => None,
        })
        .collect::<Vec<_>>();
    let Some(name) = components.last().map(String::as_str) else {
        return false;
    };
    if matches!(
        name,
        ".envrc"
            | ".netrc"
            | ".npmrc"
            | ".pypirc"
            | ".yarnrc"
            | ".yarnrc.yml"
            | ".pnpmrc"
            | "pip.conf"
            | "pip.ini"
            | "bunfig.toml"
    ) {
        return true;
    }
    if name == ".env" {
        return true;
    }
    if let Some(suffix) = name.strip_prefix(".env.") {
        let is_template = matches!(suffix, "example" | "sample" | "template")
            || suffix.ends_with(".example")
            || suffix.ends_with(".sample")
            || suffix.ends_with(".template");
        if !is_template {
            return true;
        }
    }
    matches!(name, "credentials" | "credentials.toml")
        && components[..components.len().saturating_sub(1)]
            .iter()
            .any(|component| component == ".cargo")
}

fn open_snapshot_source_file(path: &Path) -> Result<(File, fs::Metadata), String> {
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_CLOEXEC | libc::O_NOFOLLOW);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_SHARE_READ: u32 = 0x0000_0001;
        const FILE_SHARE_WRITE: u32 = 0x0000_0002;
        const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
        options
            // Keep the checked file identity stable until copying completes.
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT);
    }
    let file = options
        .open(path)
        .map_err(|error| format!("Could not safely open a validation source file: {error}"))?;
    let metadata = file
        .metadata()
        .map_err(|error| format!("Could not safely inspect a validation source file: {error}"))?;
    if metadata_has_reparse_point(&metadata)
        || metadata.file_type().is_symlink()
        || !metadata.file_type().is_file()
    {
        return Err(
            "The validation workspace contains a redirected or non-regular source file."
                .to_string(),
        );
    }
    Ok((file, metadata))
}

#[cfg(unix)]
fn set_snapshot_directory_permissions(path: &Path) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(0o700))
        .map_err(|error| format!("Could not secure an isolated snapshot directory: {error}"))
}

#[cfg(windows)]
fn set_snapshot_directory_permissions(path: &Path) -> Result<(), String> {
    apply_private_windows_acl(path, true)
}

#[cfg(not(any(unix, windows)))]
fn set_snapshot_directory_permissions(_path: &Path) -> Result<(), String> {
    Err("Private snapshot permissions are unavailable on this platform.".to_string())
}

#[cfg(unix)]
fn set_snapshot_file_permissions(path: &Path, source: &fs::Metadata) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    let executable = if source.permissions().mode() & 0o111 == 0 {
        0
    } else {
        0o100
    };
    fs::set_permissions(path, fs::Permissions::from_mode(0o600 | executable))
        .map_err(|error| format!("Could not secure an isolated snapshot file: {error}"))
}

#[cfg(windows)]
fn set_snapshot_file_permissions(path: &Path, _source: &fs::Metadata) -> Result<(), String> {
    apply_private_windows_acl(path, false)
}

#[cfg(not(any(unix, windows)))]
fn set_snapshot_file_permissions(_path: &Path, _source: &fs::Metadata) -> Result<(), String> {
    Err("Private snapshot permissions are unavailable on this platform.".to_string())
}

#[cfg(windows)]
fn apply_private_windows_acl(path: &Path, directory: bool) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    use windows::core::PCWSTR;
    use windows::Win32::Security::{
        SetFileSecurityW, DACL_SECURITY_INFORMATION, PROTECTED_DACL_SECURITY_INFORMATION,
    };

    let security = PrivateWindowsSecurityDescriptor::new(directory)?;
    let encoded = path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect::<Vec<_>>();
    let information = DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION;
    unsafe { SetFileSecurityW(PCWSTR(encoded.as_ptr()), information, security.descriptor).ok() }
        .map_err(|error| format!("Could not enforce private Windows snapshot permissions: {error}"))
}

#[cfg(all(test, windows))]
fn windows_path_has_protected_dacl(path: &Path) -> Result<bool, String> {
    use std::os::windows::ffi::OsStrExt;
    use windows::core::PCWSTR;
    use windows::Win32::Security::{
        GetFileSecurityW, GetSecurityDescriptorControl, DACL_SECURITY_INFORMATION,
        PSECURITY_DESCRIPTOR, SE_DACL_PROTECTED,
    };

    let encoded = path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect::<Vec<_>>();
    let mut needed = 0_u32;
    unsafe {
        let _ = GetFileSecurityW(
            PCWSTR(encoded.as_ptr()),
            DACL_SECURITY_INFORMATION.0,
            None,
            0,
            &mut needed,
        );
    }
    if needed == 0 {
        return Err("Windows did not report a snapshot security descriptor size.".to_string());
    }
    let word = std::mem::size_of::<usize>();
    let mut storage = vec![0_usize; (needed as usize).div_ceil(word)];
    let descriptor = PSECURITY_DESCRIPTOR(storage.as_mut_ptr().cast());
    unsafe {
        GetFileSecurityW(
            PCWSTR(encoded.as_ptr()),
            DACL_SECURITY_INFORMATION.0,
            Some(descriptor),
            needed,
            &mut needed,
        )
        .ok()
    }
    .map_err(|error| format!("Could not read Windows snapshot permissions: {error}"))?;
    let mut control = 0_u16;
    let mut revision = 0_u32;
    unsafe { GetSecurityDescriptorControl(descriptor, &mut control, &mut revision) }
        .map_err(|error| format!("Could not inspect Windows snapshot permissions: {error}"))?;
    Ok(control & SE_DACL_PROTECTED.0 != 0)
}

fn audit_workspace(root: &Path) -> Result<(), String> {
    audit_workspace_with_limits(root, WORKSPACE_AUDIT_LIMITS)
}

fn audit_workspace_controlled(
    root: &Path,
    stop: &AtomicBool,
    deadline: Instant,
) -> Result<(), String> {
    audit_workspace_with_limits_controlled(root, WORKSPACE_AUDIT_LIMITS, Some((stop, deadline)))
}

fn audit_workspace_with_limits(root: &Path, limits: WorkspaceAuditLimits) -> Result<(), String> {
    audit_workspace_with_limits_controlled(root, limits, None)
}

fn audit_workspace_with_limits_controlled(
    root: &Path,
    limits: WorkspaceAuditLimits,
    control: Option<(&AtomicBool, Instant)>,
) -> Result<(), String> {
    if let Some((stop, deadline)) = control {
        ensure_operation_active(stop, deadline)?;
    }
    let root_metadata = std::fs::symlink_metadata(root)
        .map_err(|error| format!("Failed to inspect the validation workspace: {error}"))?;
    if metadata_has_reparse_point(&root_metadata) || root_metadata.file_type().is_symlink() {
        return Err(
            "The validation workspace contains a symbolic link, junction, or reparse point."
                .to_string(),
        );
    }
    if !root_metadata.file_type().is_dir() {
        return Err("The validation workspace root is not a regular directory.".to_string());
    }

    let mut directories = vec![(root.to_path_buf(), 0_usize)];
    let mut entries = 0_usize;
    let mut files = 0_usize;
    let mut bytes = 0_u64;
    while let Some((directory, depth)) = directories.pop() {
        if let Some((stop, deadline)) = control {
            ensure_operation_active(stop, deadline)?;
        }
        let children = std::fs::read_dir(&directory)
            .map_err(|error| format!("Failed to read the validation workspace: {error}"))?;
        for child in children {
            if let Some((stop, deadline)) = control {
                ensure_operation_active(stop, deadline)?;
            }
            let child =
                child.map_err(|error| format!("Failed to inspect a workspace entry: {error}"))?;
            entries = entries
                .checked_add(1)
                .ok_or_else(|| "The validation workspace entry count overflowed.".to_string())?;
            if entries > limits.max_entries {
                return Err(format!(
                    "The validation workspace has too many entries (maximum {}).",
                    limits.max_entries
                ));
            }

            let path = child.path();
            let metadata = std::fs::symlink_metadata(&path)
                .map_err(|error| format!("Failed to inspect a workspace entry: {error}"))?;
            let file_type = metadata.file_type();
            if metadata_has_reparse_point(&metadata) || file_type.is_symlink() {
                return Err(
                    "The validation workspace contains a symbolic link, junction, or reparse point."
                        .to_string(),
                );
            }
            if file_type.is_dir() {
                let child_depth = depth.checked_add(1).ok_or_else(|| {
                    "The validation workspace directory depth overflowed.".to_string()
                })?;
                if child_depth > limits.max_depth {
                    return Err(format!(
                        "The validation workspace is nested too deeply (maximum depth {}).",
                        limits.max_depth
                    ));
                }
                directories.push((path, child_depth));
                continue;
            }
            if !file_type.is_file() {
                return Err(
                    "The validation workspace contains a non-regular filesystem entry.".to_string(),
                );
            }

            files = files
                .checked_add(1)
                .ok_or_else(|| "The validation workspace file count overflowed.".to_string())?;
            if files > limits.max_files {
                return Err(format!(
                    "The validation workspace has too many files (maximum {}).",
                    limits.max_files
                ));
            }
            bytes = bytes
                .checked_add(metadata.len())
                .ok_or_else(|| "The validation workspace size overflowed.".to_string())?;
            if bytes > limits.max_bytes {
                return Err(format!(
                    "The validation workspace is too large (maximum {} bytes).",
                    limits.max_bytes
                ));
            }
        }
    }
    Ok(())
}

#[cfg(windows)]
fn metadata_has_reparse_point(metadata: &std::fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;

    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0000_0400;
    metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
}

#[cfg(not(windows))]
fn metadata_has_reparse_point(_metadata: &std::fs::Metadata) -> bool {
    false
}

fn docker_bind_source(root: &Path) -> Result<String, String> {
    let raw = root.to_str().ok_or_else(|| {
        "The isolated validation project path is not valid Unicode for Docker.".to_string()
    })?;
    #[cfg(windows)]
    let raw = {
        let without_extended_prefix = raw.strip_prefix(r"\\?\").unwrap_or(raw);
        if without_extended_prefix.starts_with("UNC\\")
            || without_extended_prefix.starts_with(r"\\")
        {
            return Err(
                "Network project folders cannot be mounted into isolated validation.".to_string(),
            );
        }
        without_extended_prefix
    };
    if raw
        .chars()
        .any(|character| matches!(character, ',' | '\r' | '\n'))
    {
        return Err(
            "The project path contains characters that Docker cannot mount safely.".to_string(),
        );
    }
    Ok(raw.to_string())
}

#[cfg(unix)]
fn sandbox_identity() -> SandboxIdentity {
    SandboxIdentity {
        uid: unsafe { libc::geteuid() },
        gid: unsafe { libc::getegid() },
    }
}

#[cfg(not(unix))]
fn sandbox_identity() -> SandboxIdentity {
    // Docker Desktop file sharing maps the current user's private temp ACL
    // into its VM. Keep the in-container command on the image's unprivileged
    // account rather than using a Windows host SID as a numeric UID.
    SandboxIdentity {
        uid: 65_532,
        gid: 65_532,
    }
}

fn build_create_args(
    container_name: &str,
    bind_source: &str,
    image_id: &str,
    identity: SandboxIdentity,
    runner: SandboxRunner,
    task: SandboxTask,
) -> Vec<OsString> {
    let bind = format!("type=bind,source={bind_source},target=/input,readonly");
    let owner_label = format!("{CONTAINER_OWNER_LABEL_KEY}={}", std::process::id());
    let user = format!("--user={}:{}", identity.uid, identity.gid);
    let work_tmpfs = format!(
        "--tmpfs=/work:rw,nosuid,nodev,exec,size=2147483648,uid={},gid={},mode=0700",
        identity.uid, identity.gid
    );
    let temp_tmpfs = format!(
        "--tmpfs=/tmp:rw,nosuid,nodev,noexec,size=67108864,uid={},gid={},mode=0700",
        identity.uid, identity.gid
    );
    os_args(&[
        "container",
        "create",
        "--name",
        container_name,
        "--label",
        CONTAINER_LABEL,
        "--label",
        &owner_label,
        "--pull=never",
        "--platform=linux",
        "--network=none",
        "--read-only",
        "--cap-drop=ALL",
        "--security-opt=no-new-privileges:true",
        "--pids-limit=256",
        "--memory=2g",
        "--memory-swap=2g",
        "--cpus=2.0",
        "--ipc=none",
        "--shm-size=64m",
        "--ulimit=nofile=1024:1024",
        "--ulimit=nproc=256:256",
        "--restart=no",
        "--stop-timeout=1",
        "--no-healthcheck",
        &user,
        "--workdir=/work",
        "--env=CI=1",
        "--env=NO_COLOR=1",
        "--env=HOME=/tmp",
        &work_tmpfs,
        &temp_tmpfs,
        "--mount",
        &bind,
        "--entrypoint",
        VALIDATOR_ENTRYPOINT,
        image_id,
        "validate",
        runner.as_str(),
        task.as_str(),
    ])
}

fn parse_container_id(value: &str) -> Result<String, String> {
    let id = value.trim();
    if !(12..=64).contains(&id.len())
        || !id
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
    {
        return Err("Docker returned an invalid isolated-validation container ID.".to_string());
    }
    Ok(id.to_string())
}

fn inspect_container_exit(executable: &Path, container_id: &str) -> Result<i32, String> {
    let output = run_cli(
        executable,
        &os_args(&[
            "container",
            "inspect",
            "--format",
            "{{.State.Status}}|{{.State.ExitCode}}",
            container_id,
        ]),
        CONTROL_TIMEOUT,
        CLI_OUTPUT_LIMIT,
    )?;
    let output = ensure_cli_success(output, "Docker could not inspect isolated validation")?;
    let value = String::from_utf8_lossy(&output.stdout);
    let Some((state, code)) = value.trim().split_once('|') else {
        return Err("Docker returned an invalid isolated-validation exit status.".to_string());
    };
    if !matches!(state, "exited" | "dead") {
        return Err(format!(
            "The isolated-validation container ended in unexpected state '{state}'."
        ));
    }
    code.parse::<i32>()
        .map_err(|_| "Docker returned an invalid isolated-validation exit code.".to_string())
}

fn spawn_stream_reader<R: Read + Send + 'static>(
    mut reader: R,
    stream: &'static str,
    limit: usize,
    output_truncated: Arc<AtomicBool>,
    event_sender: mpsc::Sender<SandboxOutput>,
) -> StreamReader {
    let (result_sender, result) = mpsc::channel();
    let handle = std::thread::spawn(move || {
        let mut captured = Vec::new();
        let mut buffer = [0_u8; OUTPUT_CHUNK_BYTES];
        loop {
            let count = match reader.read(&mut buffer) {
                Ok(0) => break,
                Ok(count) => count,
                Err(_) => {
                    output_truncated.store(true, Ordering::Relaxed);
                    break;
                }
            };
            let granted = count.min(limit.saturating_sub(captured.len()));
            if granted < count {
                output_truncated.store(true, Ordering::Relaxed);
            }
            if granted == 0 {
                continue;
            }
            captured.extend_from_slice(&buffer[..granted]);
            let _ = event_sender.send(SandboxOutput {
                stream: stream.to_string(),
                chunk: String::from_utf8_lossy(&buffer[..granted]).into_owned(),
            });
        }
        let _ = result_sender.send(captured);
    });
    StreamReader { result, handle }
}

fn finish_stream_reader(reader: StreamReader) -> (Vec<u8>, bool) {
    match reader.result.recv_timeout(ATTACH_DRAIN_TIMEOUT) {
        Ok(output) => {
            let _ = reader.handle.join();
            (output, true)
        }
        Err(_) => (Vec::new(), false),
    }
}

fn emit_output_events(
    receiver: &mpsc::Receiver<SandboxOutput>,
    observer: Option<&dyn Fn(SandboxOutput)>,
) {
    while let Ok(output) = receiver.try_recv() {
        if let Some(observer) = observer {
            // Display/progress code must not be able to strand a container.
            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| observer(output)));
        }
    }
}

fn stopped_before_start_result(
    runner: SandboxRunner,
    task: SandboxTask,
    started: Instant,
) -> SandboxResult {
    SandboxResult {
        runner: runner.as_str().to_string(),
        task: task.as_str().to_string(),
        success: false,
        code: None,
        timed_out: false,
        stopped: true,
        duration_ms: elapsed_ms(started),
        stdout: String::new(),
        stderr: String::new(),
        output_truncated: false,
        message: "Isolated project validation stopped before it started.".to_string(),
    }
}

fn timed_out_before_start_result(
    runner: SandboxRunner,
    task: SandboxTask,
    started: Instant,
) -> SandboxResult {
    SandboxResult {
        runner: runner.as_str().to_string(),
        task: task.as_str().to_string(),
        success: false,
        code: None,
        timed_out: true,
        stopped: false,
        duration_ms: elapsed_ms(started),
        stdout: String::new(),
        stderr: String::new(),
        output_truncated: false,
        message: format!(
            "Isolated project validation timed out after {} seconds before the project command started.",
            VALIDATION_TIMEOUT.as_secs()
        ),
    }
}

fn interrupted_before_start_result(
    runner: SandboxRunner,
    task: SandboxTask,
    stop: &AtomicBool,
    deadline: Instant,
    started: Instant,
) -> Option<SandboxResult> {
    if stop.load(Ordering::SeqCst) {
        Some(stopped_before_start_result(runner, task, started))
    } else if Instant::now() >= deadline {
        Some(timed_out_before_start_result(runner, task, started))
    } else {
        None
    }
}

fn elapsed_ms(started: Instant) -> u64 {
    started.elapsed().as_millis().try_into().unwrap_or(u64::MAX)
}

fn os_args(values: &[&str]) -> Vec<OsString> {
    values.iter().map(OsString::from).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn audit_test_root() -> PathBuf {
        let root =
            std::env::temp_dir().join(format!("greencube-sandbox-audit-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).expect("create audit test root");
        root
    }

    fn audit_limits(
        max_files: usize,
        max_entries: usize,
        max_bytes: u64,
        max_depth: usize,
    ) -> WorkspaceAuditLimits {
        WorkspaceAuditLimits {
            max_files,
            max_entries,
            max_bytes,
            max_depth,
        }
    }

    #[test]
    fn status_serializes_with_camel_case_fields() {
        let value = serde_json::to_value(CodingSandboxStatus {
            available: false,
            provider: "docker".to_string(),
            message: "not ready".to_string(),
        })
        .expect("serialize status");
        assert_eq!(value["available"], false);
        assert_eq!(value["provider"], "docker");
        assert_eq!(value["message"], "not ready");
    }

    #[test]
    fn runner_and_task_values_are_fixed_and_cross_checked() {
        assert_eq!(SandboxRunner::parse("cargo").unwrap(), SandboxRunner::Cargo);
        assert_eq!(SandboxTask::parse("test").unwrap(), SandboxTask::Test);
        assert!(SandboxRunner::parse("cargo.exe").is_err());
        assert!(SandboxRunner::parse(" cargo").is_err());
        assert!(SandboxTask::parse("test -- --ignored").is_err());
        assert!(!SandboxRunner::Cargo.supports(SandboxTask::Typecheck));
        assert!(!SandboxRunner::Python.supports(SandboxTask::Check));
        assert!(SandboxRunner::Npm.supports(SandboxTask::TypeCheck));
    }

    #[test]
    fn image_inspection_requires_linux_schema_content_and_immutable_lowercase_id() {
        let digest = format!("sha256:{}", "a".repeat(64));
        let content = sandbox_content_fingerprint();
        assert_eq!(
            parse_image_inspect(&format!("{digest}|{IMAGE_SCHEMA}|{content}|linux")).unwrap(),
            digest
        );
        assert!(parse_image_inspect(&format!(
            "greencube-coding-sandbox:2|{IMAGE_SCHEMA}|{content}|linux"
        ))
        .is_err());
        assert!(
            parse_image_inspect(&format!("sha256:{}|1|{content}|linux", "a".repeat(64))).is_err()
        );
        assert!(parse_image_inspect(&format!(
            "sha256:{}|{IMAGE_SCHEMA}|{}|linux",
            "a".repeat(64),
            "0".repeat(64)
        ))
        .is_err());
        assert!(parse_image_inspect(&format!(
            "sha256:{}|{IMAGE_SCHEMA}|{content}|windows",
            "a".repeat(64)
        ))
        .is_err());
        assert!(parse_image_inspect(&format!(
            "sha256:{}|{IMAGE_SCHEMA}|{content}|linux",
            "A".repeat(64)
        ))
        .is_err());
    }

    #[test]
    fn sandbox_fingerprint_is_sha256_and_content_qualifies_the_tag() {
        let fingerprint = sandbox_content_fingerprint();
        assert_eq!(fingerprint.len(), 64);
        assert!(fingerprint
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase()));
        assert_eq!(
            sandbox_image_tag(),
            format!("{IMAGE_REPOSITORY}:{IMAGE_SCHEMA}-{fingerprint}")
        );

        let mut changed = Sha256::new();
        changed.update(b"greencube-coding-sandbox-content-v1\0");
        changed.update((BUNDLED_DOCKERFILE.len() as u64).to_be_bytes());
        changed.update(BUNDLED_DOCKERFILE.as_bytes());
        changed.update(((BUNDLED_RUNNER_SOURCE.len() + 1) as u64).to_be_bytes());
        changed.update(BUNDLED_RUNNER_SOURCE.as_bytes());
        changed.update(b"x");
        assert_ne!(format!("{:x}", changed.finalize()), fingerprint);

        let context = Path::new("/private/build-context");
        let arguments = build_image_args(context)
            .into_iter()
            .map(|value| value.to_string_lossy().into_owned())
            .collect::<Vec<_>>();
        assert!(arguments
            .iter()
            .any(|value| value == &format!("GREENCUBE_SANDBOX_CONTENT={fingerprint}")));
        assert!(arguments.iter().any(|value| value == &sandbox_image_tag()));
    }

    #[test]
    fn create_argv_has_required_isolation_and_no_host_shell() {
        let image_id = format!("sha256:{}", "b".repeat(64));
        let args = build_create_args(
            "greencube-validation-safe",
            "/safe/project with spaces",
            &image_id,
            SandboxIdentity {
                uid: 65_532,
                gid: 65_532,
            },
            SandboxRunner::Cargo,
            SandboxTask::Test,
        );
        let args = args
            .iter()
            .map(|value| value.to_string_lossy().into_owned())
            .collect::<Vec<_>>();

        for required in [
            "--pull=never",
            "--network=none",
            "--read-only",
            "--cap-drop=ALL",
            "--security-opt=no-new-privileges:true",
            "--pids-limit=256",
            "--memory=2g",
            "--memory-swap=2g",
            "--cpus=2.0",
            "--user=65532:65532",
        ] {
            assert!(args.iter().any(|arg| arg == required), "missing {required}");
        }
        assert!(args.iter().any(|arg| {
            arg == "type=bind,source=/safe/project with spaces,target=/input,readonly"
        }));
        assert!(args
            .iter()
            .any(|arg| { arg == &format!("{CONTAINER_OWNER_LABEL_KEY}={}", std::process::id()) }));
        assert!(args.iter().any(|arg| arg.starts_with("--tmpfs=/work:rw,")));
        assert!(args.iter().any(|arg| arg.starts_with("--tmpfs=/tmp:rw,")));
        assert!(!args
            .iter()
            .any(|arg| matches!(arg.as_str(), "sh" | "bash" | "-c")));
        assert_eq!(
            &args[args.len() - 4..],
            &[
                image_id,
                "validate".to_string(),
                "cargo".to_string(),
                "test".to_string(),
            ][..]
        );
    }

    #[test]
    fn docker_mount_syntax_cannot_be_extended_by_a_project_path() {
        assert!(docker_bind_source(Path::new("/safe/project,readonly=false")).is_err());
        assert!(docker_bind_source(Path::new("/safe/project\n--privileged")).is_err());
        assert_eq!(
            docker_bind_source(Path::new("/safe/project with spaces")).unwrap(),
            "/safe/project with spaces"
        );
    }

    #[test]
    fn staged_snapshot_copies_source_but_excludes_git_dependencies_and_outputs() {
        let root = audit_test_root();
        std::fs::create_dir_all(root.join("src")).expect("create source folder");
        std::fs::write(root.join("src").join("main.rs"), b"fn main() {}").expect("write source");
        std::fs::write(root.join(".env.example"), b"API_TOKEN=replace-me")
            .expect("write safe environment template");
        std::fs::write(root.join(".env.production.sample"), b"API_TOKEN=replace-me")
            .expect("write safe environment sample");
        for excluded in [".git", "node_modules", "target", "dist", "__pypackages__"] {
            std::fs::create_dir_all(root.join(excluded)).expect("create excluded folder");
            std::fs::write(
                root.join(excluded).join("private.txt"),
                b"must not be staged",
            )
            .expect("write excluded file");
        }

        let staged = StagedWorkspace::create(&root).expect("stage regular source");
        assert_eq!(
            std::fs::read(staged.path().join("src").join("main.rs")).expect("read staged source"),
            b"fn main() {}"
        );
        assert!(staged.path().join(".env.example").is_file());
        assert!(staged.path().join(".env.production.sample").is_file());
        for excluded in [".git", "node_modules", "target", "dist", "__pypackages__"] {
            assert!(
                !staged.path().join(excluded).exists(),
                "{excluded} must not enter the snapshot"
            );
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                std::fs::metadata(staged.path())
                    .expect("snapshot metadata")
                    .permissions()
                    .mode()
                    & 0o777,
                0o700
            );
            assert_eq!(
                std::fs::metadata(staged.path().join("src").join("main.rs"))
                    .expect("staged file metadata")
                    .permissions()
                    .mode()
                    & 0o777,
                0o600
            );
        }
        #[cfg(windows)]
        {
            assert!(
                windows_path_has_protected_dacl(staged.path())
                    .expect("inspect snapshot directory DACL"),
                "snapshot directory must have a protected DACL"
            );
            assert!(
                windows_path_has_protected_dacl(&staged.path().join("src").join("main.rs"))
                    .expect("inspect snapshot file DACL"),
                "snapshot file must have a protected DACL"
            );
        }

        let staged_path = staged.path().to_path_buf();
        drop(staged);
        assert!(!staged_path.exists(), "snapshot must be removed on drop");
        std::fs::remove_dir_all(&root).expect("remove source tree");
    }

    #[test]
    fn staged_snapshot_rejects_sensitive_configuration_in_any_source_folder() {
        for relative in [
            ".env",
            ".env.local",
            ".envrc",
            ".netrc",
            ".npmrc",
            ".pypirc",
            ".yarnrc",
            ".yarnrc.yml",
            ".pnpmrc",
            "pip.conf",
            "pip.ini",
            "bunfig.toml",
            ".cargo/credentials",
            ".cargo/credentials.toml",
            "nested/.ENV.production",
        ] {
            let root = audit_test_root();
            let path = root.join(relative);
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent).expect("create sensitive file parent");
            }
            std::fs::write(&path, b"secret=value").expect("write sensitive file");
            let error = StagedWorkspace::create(&root)
                .expect_err("sensitive configuration must fail closed");
            assert!(
                error.contains("sensitive configuration"),
                "unexpected error for {relative}: {error}"
            );
            assert!(error.contains("No project command was run"));
            std::fs::remove_dir_all(&root).expect("remove sensitive test tree");
        }
    }

    #[test]
    fn controlled_staging_removes_partial_snapshot_on_failure() {
        let root = audit_test_root();
        std::fs::write(root.join("main.rs"), b"fn main() {}").expect("write source");
        std::fs::write(root.join(".env"), b"TOKEN=private").expect("write secret");
        let destination = std::env::temp_dir().join(format!(
            "{SNAPSHOT_DIRECTORY_PREFIX}{}-{}",
            std::process::id(),
            uuid::Uuid::new_v4()
        ));
        let stop = AtomicBool::new(false);
        let error = StagedWorkspace::create_controlled_at(
            &root,
            destination.clone(),
            &stop,
            Instant::now() + Duration::from_secs(10),
        )
        .expect_err("sensitive workspace must fail");
        assert!(error.contains("sensitive configuration"));
        assert!(
            !destination.exists(),
            "partial controlled snapshot must be removed"
        );
        std::fs::remove_dir_all(root).expect("remove staging source");
    }

    #[test]
    fn bounded_snapshot_copy_checks_stop_between_chunks() {
        struct StopDuringRead<'a> {
            stop: &'a AtomicBool,
            emitted: bool,
        }
        impl Read for StopDuringRead<'_> {
            fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
                if self.emitted {
                    return Ok(0);
                }
                self.emitted = true;
                let count = buffer.len().min(32);
                buffer[..count].fill(b'x');
                self.stop.store(true, Ordering::SeqCst);
                Ok(count)
            }
        }

        let stop = AtomicBool::new(false);
        let mut source = StopDuringRead {
            stop: &stop,
            emitted: false,
        };
        let mut destination = Vec::new();
        let error = copy_snapshot_file_bounded(
            &mut source,
            &mut destination,
            1_024,
            &stop,
            Instant::now() + Duration::from_secs(10),
        )
        .expect_err("stop must interrupt copy");
        assert!(error.contains("stopped"));
        assert!(destination.is_empty());
    }

    #[test]
    fn controlled_copy_and_audit_honor_expired_deadline() {
        let stop = AtomicBool::new(false);
        let mut source = std::io::Cursor::new(vec![b'x'; 128]);
        let mut destination = Vec::new();
        let error =
            copy_snapshot_file_bounded(&mut source, &mut destination, 1_024, &stop, Instant::now())
                .expect_err("expired copy must time out");
        assert!(error.contains("timed out"));

        let root = audit_test_root();
        std::fs::write(root.join("main.rs"), b"fn main() {}").expect("write audit source");
        let error = audit_workspace_controlled(&root, &stop, Instant::now())
            .expect_err("expired audit must time out");
        assert!(error.contains("timed out"));
        std::fs::remove_dir_all(root).expect("remove audit source");
    }

    #[test]
    fn staging_worker_wait_returns_at_deadline_when_worker_is_blocked() {
        let caller_stop = AtomicBool::new(false);
        let worker_stop = Arc::new(AtomicBool::new(false));
        let worker_control = worker_stop.clone();
        let (sender, receiver) = mpsc::sync_channel::<Result<(), String>>(1);
        let worker = std::thread::spawn(move || {
            while !worker_control.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(1));
            }
            drop(sender);
        });
        let started = Instant::now();
        let error = wait_for_staging_result(
            receiver,
            worker,
            worker_stop.clone(),
            &caller_stop,
            started + Duration::from_millis(25),
        )
        .expect_err("blocked staging worker must not pin the caller");
        assert!(error.contains("timed out"));
        assert!(worker_stop.load(Ordering::SeqCst));
        assert!(started.elapsed() < Duration::from_secs(1));
    }

    #[test]
    fn docker_create_mounts_only_the_staged_snapshot_path() {
        let root = audit_test_root();
        std::fs::write(root.join("Cargo.toml"), b"[package]").expect("write source manifest");
        let staged = StagedWorkspace::create(&root).expect("stage source");
        let staged_bind = docker_bind_source(staged.path()).expect("resolve staged bind");
        let live_bind = docker_bind_source(&root).expect("resolve live bind");
        let image_id = format!("sha256:{}", "c".repeat(64));
        let args = build_create_args(
            "greencube-validation-staged",
            &staged_bind,
            &image_id,
            SandboxIdentity {
                uid: 65_532,
                gid: 65_532,
            },
            SandboxRunner::Cargo,
            SandboxTask::Test,
        )
        .into_iter()
        .map(|argument| argument.to_string_lossy().into_owned())
        .collect::<Vec<_>>();
        let mount = args
            .iter()
            .find(|argument| argument.starts_with("type=bind,source="))
            .expect("snapshot bind mount");
        assert!(mount.contains(&staged_bind));
        assert!(!mount.contains(&live_bind));

        drop(staged);
        std::fs::remove_dir_all(&root).expect("remove source tree");
    }

    #[test]
    fn workspace_audit_accepts_a_bounded_regular_tree() {
        let root = audit_test_root();
        std::fs::create_dir_all(root.join("src").join("nested")).expect("create regular tree");
        std::fs::write(root.join("Cargo.toml"), b"[package]").expect("write manifest");
        std::fs::write(
            root.join("src").join("nested").join("lib.rs"),
            b"fn ok() {}",
        )
        .expect("write source");

        audit_workspace_with_limits(&root, audit_limits(2, 4, 64, 2))
            .expect("regular tree should pass");
        std::fs::remove_dir_all(&root).expect("remove regular audit tree");
    }

    #[test]
    fn workspace_audit_bounds_files_bytes_entries_and_depth() {
        let root = audit_test_root();
        std::fs::write(root.join("one"), b"1234").expect("write first file");
        std::fs::write(root.join("two"), b"5678").expect("write second file");
        assert!(
            audit_workspace_with_limits(&root, audit_limits(1, 10, 100, 10))
                .expect_err("file limit must fail")
                .contains("too many files")
        );
        assert!(
            audit_workspace_with_limits(&root, audit_limits(10, 10, 7, 10))
                .expect_err("byte limit must fail")
                .contains("too large")
        );
        assert!(
            audit_workspace_with_limits(&root, audit_limits(10, 1, 100, 10))
                .expect_err("entry limit must fail")
                .contains("too many entries")
        );

        std::fs::create_dir_all(root.join("a").join("b")).expect("create deep tree");
        assert!(
            audit_workspace_with_limits(&root, audit_limits(10, 10, 100, 1))
                .expect_err("depth limit must fail")
                .contains("nested too deeply")
        );
        std::fs::remove_dir_all(&root).expect("remove bounded audit tree");
    }

    #[test]
    fn workspace_audit_rejects_symbolic_links_and_reparse_points() {
        let root = audit_test_root();
        let target = root.join("target.txt");
        let link = root.join("linked.txt");
        std::fs::write(&target, b"host data").expect("write link target");
        #[cfg(windows)]
        let linked = std::os::windows::fs::symlink_file(&target, &link);
        #[cfg(unix)]
        let linked = std::os::unix::fs::symlink(&target, &link);

        // Windows may require Developer Mode or SeCreateSymbolicLinkPrivilege.
        // When creation succeeds, both FileType::is_symlink and the Windows
        // reparse-point attribute are exercised.
        if linked.is_ok() {
            let error = audit_workspace_with_limits(&root, audit_limits(10, 10, 100, 10))
                .expect_err("links must fail closed");
            assert!(error.contains("symbolic link") || error.contains("reparse point"));
            let staged_error =
                StagedWorkspace::create(&root).expect_err("snapshot links must fail closed");
            assert!(
                staged_error.contains("redirected")
                    || staged_error.contains("symbolic link")
                    || staged_error.contains("reparse point")
            );
            std::fs::remove_file(&link).expect("remove audit link");
        }
        std::fs::remove_dir_all(&root).expect("remove link audit tree");
    }

    #[cfg(windows)]
    #[test]
    fn pinned_source_directory_cannot_be_renamed_during_traversal() {
        let root = audit_test_root();
        let source = root.join("source");
        let renamed = root.join("renamed");
        std::fs::create_dir(&source).expect("create pinned source");
        let pinned = SnapshotSourceDirectory::open(&source).expect("pin source directory");
        assert!(
            std::fs::rename(&source, &renamed).is_err(),
            "the no-delete-sharing handle must prevent source replacement"
        );
        drop(pinned);
        std::fs::rename(&source, &renamed).expect("rename after releasing source pin");
        std::fs::remove_dir_all(root).expect("remove pinned source test root");
    }

    #[cfg(unix)]
    #[test]
    fn workspace_audit_rejects_non_regular_filesystem_entries() {
        use std::ffi::CString;
        use std::os::unix::ffi::OsStrExt;

        let root = audit_test_root();
        let fifo = root.join("project.pipe");
        let fifo_path = CString::new(fifo.as_os_str().as_bytes()).expect("fifo path");
        assert_eq!(unsafe { libc::mkfifo(fifo_path.as_ptr(), 0o600) }, 0);
        let error = audit_workspace_with_limits(&root, audit_limits(10, 10, 100, 10))
            .expect_err("fifo must fail closed");
        assert!(error.contains("non-regular"));
        std::fs::remove_file(&fifo).expect("remove fifo");
        std::fs::remove_dir_all(&root).expect("remove nonregular audit tree");
    }

    #[test]
    fn container_ids_cannot_be_cli_options_or_extra_arguments() {
        assert_eq!(
            parse_container_id("0123456789abcdef").unwrap(),
            "0123456789abcdef"
        );
        assert!(parse_container_id("--all").is_err());
        assert!(parse_container_id("0123456789ab\n--force").is_err());
        assert!(parse_container_id(&"a".repeat(65)).is_err());
        assert!(parse_container_id("ABCDEF012345").is_err());
    }

    #[test]
    fn stale_container_cleanup_preserves_live_and_active_legacy_owners() {
        let live = parse_stale_container("0123456789abcdef|running|42").unwrap();
        let dead = parse_stale_container("1123456789abcdef|running|43").unwrap();
        let legacy_running = parse_stale_container("2123456789abcdef|running|").unwrap();
        let legacy_exited = parse_stale_container("3123456789abcdef|exited|").unwrap();
        let live_owners = HashSet::from([42_u32]);

        assert!(!container_is_safe_to_remove(&live, &live_owners, 99, false));
        assert!(container_is_safe_to_remove(&dead, &live_owners, 99, false));
        assert!(!container_is_safe_to_remove(
            &legacy_running,
            &live_owners,
            99,
            false
        ));
        assert!(container_is_safe_to_remove(
            &legacy_exited,
            &live_owners,
            99,
            false
        ));
        assert!(container_is_safe_to_remove(&live, &live_owners, 42, true));
        assert!(parse_stale_container("0123456789abcdef|running|0042").is_err());
        assert!(parse_stale_container("0123456789abcdef|unknown|42").is_err());
    }

    #[test]
    fn stale_container_removal_is_one_fixed_argv_batch() {
        let ids = vec![
            "0123456789abcdef".to_string(),
            "1123456789abcdef".to_string(),
        ];
        let arguments = stale_container_removal_args(&ids)
            .into_iter()
            .map(|value| value.to_string_lossy().into_owned())
            .collect::<Vec<_>>();
        assert_eq!(
            arguments,
            vec![
                "container",
                "rm",
                "--force",
                "--volumes",
                "0123456789abcdef",
                "1123456789abcdef",
            ]
        );
    }

    #[test]
    fn stale_snapshot_cleanup_is_age_owner_and_shape_bounded() {
        let base = audit_test_root();
        let legacy = base.join(format!(
            "{LEGACY_SNAPSHOT_DIRECTORY_PREFIX}{}",
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir(&legacy).expect("create stale legacy snapshot");
        std::fs::write(legacy.join("main.rs"), b"fn main() {}").expect("write snapshot source");

        let live = base.join(format!(
            "{SNAPSHOT_DIRECTORY_PREFIX}{}-{}",
            std::process::id(),
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir(&live).expect("create live snapshot");
        std::fs::write(live.join("main.rs"), b"fn main() {}").expect("write live source");

        let unsafe_file = base.join(format!(
            "{LEGACY_SNAPSHOT_DIRECTORY_PREFIX}{}",
            uuid::Uuid::new_v4()
        ));
        std::fs::write(&unsafe_file, b"not a directory").expect("write unsafe snapshot shape");
        let malformed = base.join(format!("{LEGACY_SNAPSHOT_DIRECTORY_PREFIX}not-a-uuid"));
        std::fs::create_dir(&malformed).expect("create malformed snapshot");

        let modified = std::fs::metadata(&legacy)
            .and_then(|metadata| metadata.modified())
            .expect("snapshot modified time");
        let recent = cleanup_stale_snapshots_in(&base, modified, Duration::from_secs(60), 100, 10)
            .expect("scan recent snapshots");
        assert_eq!(recent.removed, 0);
        assert!(legacy.exists());

        let old = cleanup_stale_snapshots_in(
            &base,
            modified + Duration::from_secs(61),
            Duration::from_secs(60),
            100,
            10,
        )
        .expect("clean old snapshots");
        assert_eq!(old.removed, 1);
        assert!(old.skipped_unsafe >= 1);
        assert!(!legacy.exists());
        assert!(live.exists(), "a live owner's snapshot must be preserved");
        assert!(unsafe_file.exists());
        assert!(malformed.exists());

        std::fs::remove_dir_all(base).expect("remove snapshot cleanup root");
    }

    /// The temp folder is shared with every other program: on the laptop it
    /// held 5,635 entries, the scan stopped at the first 4,096 of them every
    /// start, and snapshots past that point were never removed (2026-10-18).
    /// Only snapshot folders count toward the limit.
    #[test]
    fn other_programs_files_do_not_use_up_the_scan() {
        let base = audit_test_root();
        for i in 0..20 {
            std::fs::write(base.join(format!("aaa-other-program-{i:02}.tmp")), b"x").expect("write other file");
        }
        let stale = base.join(format!("{LEGACY_SNAPSHOT_DIRECTORY_PREFIX}{}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&stale).expect("create stale snapshot");
        let modified = std::fs::metadata(&stale).and_then(|m| m.modified()).expect("modified");
        let report =
            cleanup_stale_snapshots_in(&base, modified + Duration::from_secs(61), Duration::from_secs(60), 5, 10)
                .expect("clean");
        assert_eq!(report.removed, 1, "the snapshot after 20 other files must still be found");
        assert!(!report.scan_truncated);
        std::fs::remove_dir_all(base).expect("remove root");
    }

    #[test]
    fn cleanup_gate_waits_cancels_and_stays_closed_for_shutdown() {
        let gate = CleanupGate::default();
        assert_eq!(
            gate.wait(None, Instant::now()).unwrap(),
            CleanupWaitOutcome::Ready
        );
        assert!(gate.begin_startup().unwrap());
        assert_eq!(
            gate.wait(None, Instant::now()).unwrap(),
            CleanupWaitOutcome::TimedOut
        );
        let stop = AtomicBool::new(true);
        assert_eq!(
            gate.wait(Some(&stop), Instant::now() + Duration::from_secs(1))
                .unwrap(),
            CleanupWaitOutcome::Stopped
        );
        gate.finish_startup(Ok(()));
        assert_eq!(
            gate.wait(None, Instant::now()).unwrap(),
            CleanupWaitOutcome::Ready
        );
        gate.begin_shutdown().unwrap();
        assert_eq!(
            gate.wait(None, Instant::now()).unwrap(),
            CleanupWaitOutcome::TimedOut
        );
        gate.finish_startup(Ok(()));
        assert_eq!(
            gate.wait(None, Instant::now()).unwrap(),
            CleanupWaitOutcome::TimedOut,
            "startup completion must not reopen a shutdown gate"
        );

        let failed = CleanupGate::default();
        assert!(failed.begin_startup().unwrap());
        failed.finish_startup(Err("cleanup proof failed".to_string()));
        let error = failed
            .wait(None, Instant::now() + Duration::from_secs(1))
            .expect_err("failed startup cleanup must keep validation closed");
        assert!(error.contains("failed closed"));
        assert!(error.contains("cleanup proof failed"));
    }

    #[test]
    fn bounded_reader_drains_but_captures_only_the_budget() {
        let input = std::io::Cursor::new(vec![b'x'; OUTPUT_CHUNK_BYTES * 3]);
        let (captured, truncated) = read_bounded(input, OUTPUT_CHUNK_BYTES + 7);
        assert_eq!(captured.len(), OUTPUT_CHUNK_BYTES + 7);
        assert!(truncated);
    }

    #[test]
    fn bundled_runner_image_is_pinned_and_matches_the_runtime_contract() {
        let pinned_images = BUNDLED_DOCKERFILE
            .lines()
            .filter(|line| line.starts_with("FROM "))
            .collect::<Vec<_>>();
        assert_eq!(pinned_images.len(), 2);
        assert!(pinned_images[0].starts_with("FROM rust:1.97.1-bookworm@sha256:"));
        assert!(pinned_images[1].starts_with("FROM node:22-bookworm-slim@sha256:"));
        for image in pinned_images {
            let digest = image
                .split_once("@sha256:")
                .map(|(_, suffix)| suffix.split_whitespace().next().unwrap_or_default());
            assert_eq!(digest.map(str::len), Some(64));
        }
        assert!(BUNDLED_DOCKERFILE.contains(&format!(
            "LABEL com.greencube.coding-sandbox.schema=\"{IMAGE_SCHEMA}\""
        )));
        assert!(BUNDLED_DOCKERFILE.contains("ARG GREENCUBE_SANDBOX_CONTENT"));
        assert!(BUNDLED_DOCKERFILE.contains(&format!(
            "{IMAGE_CONTENT_LABEL}=\"${{GREENCUBE_SANDBOX_CONTENT}}\""
        )));
        assert!(
            BUNDLED_DOCKERFILE.contains("ENTRYPOINT [\"/usr/local/bin/greencube-coding-sandbox\"]")
        );
        assert!(!BUNDLED_DOCKERFILE.contains("curl "));
        assert!(!BUNDLED_DOCKERFILE.contains("wget "));
        for value in [
            "\"validate\"",
            "\"npm\"",
            "\"cargo\"",
            "\"python\"",
            "\"type-check\"",
            "COMMAND_TIMEOUT",
            "setpgid",
            "sensitive_project_file",
            "\".npmrc\"",
        ] {
            assert!(
                BUNDLED_RUNNER_SOURCE.contains(value),
                "runner contract is missing {value}"
            );
        }
    }

    #[test]
    fn a_missing_docker_binary_never_reports_a_provider() {
        let missing =
            std::env::temp_dir().join(format!("greencube-missing-docker-{}", uuid::Uuid::new_v4()));
        let error = probe_linux_server(&missing).expect_err("missing Docker must fail closed");
        assert!(error.contains("Failed to start"));
    }

    #[cfg(windows)]
    #[test]
    fn per_user_docker_desktop_is_a_fixed_trusted_candidate() {
        let Some(local_app_data) = std::env::var_os("LOCALAPPDATA") else {
            return;
        };
        let expected = PathBuf::from(local_app_data)
            .join("Programs")
            .join("DockerDesktop")
            .join("resources")
            .join("bin")
            .join("docker.exe");
        assert!(windows_docker_candidates().contains(&expected));
        assert!(expected.is_absolute());
    }
}
