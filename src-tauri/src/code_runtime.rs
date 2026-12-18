//! Managed task execution for projects opened in the Code workspace.
//!
//! This module deliberately does not expose a shell, executable name, command
//! string, or argument list to the frontend. Frontend tasks are limited to
//! `install`, `dev`, `build`, and `test`; each supported project type maps
//! those names to a fixed executable and fixed arguments. The internal coding
//! agent validator can additionally select existing `check`/`typecheck`
//! scripts through an opaque allowlisted task, never caller-provided text.

use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::io::Read;
use std::net::{Ipv4Addr, TcpListener};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
#[cfg(test)]
use std::process::{ChildStderr, ChildStdout, ExitStatus};
#[cfg(test)]
use std::sync::mpsc;
use std::sync::{
    atomic::{AtomicBool, AtomicUsize, Ordering},
    Arc, Mutex, MutexGuard, OnceLock,
};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, State};

use crate::commands::AppState;
use crate::work_queue::{
    cancel_with_event, complete_with_event, emit_snapshot, enqueue_with_event, WaitForTurnOutcome,
    WorkCoordinator,
};

pub const OUTPUT_EVENT: &str = "code-task-output";
pub const EXIT_EVENT: &str = "code-task-exit";
pub const PREVIEW_EVENT: &str = "code-task-preview";

const MAX_OUTPUT_BYTES: usize = 512 * 1024;
const OUTPUT_CHUNK_BYTES: usize = 4 * 1024;
const PREVIEW_START_TIMEOUT: Duration = Duration::from_secs(35);
const PREVIEW_POLL_INTERVAL: Duration = Duration::from_millis(250);
const PREVIEW_REQUEST_TIMEOUT: Duration = Duration::from_secs(2);
const PREVIEW_HTML_MAX_BYTES: u64 = 2 * 1024 * 1024;
const PREVIEW_STATE_STARTING: &str = "starting";
const PREVIEW_STATE_READY: &str = "ready";
const PREVIEW_STATE_FAILED: &str = "failed";
const PREVIEW_STATE_STOPPED: &str = "stopped";
const VALIDATION_MANIFEST_MAX_BYTES: u64 = 1024 * 1024;
const DEPENDENCY_SCAN_MAX_ENTRIES: usize = 60_000;
const DEPENDENCY_SCAN_MAX_MANIFESTS: usize = 512;
const DEPENDENCY_SCAN_MAX_MANIFEST_BYTES: u64 = 8 * 1024 * 1024;
const DEPENDENCY_SCAN_MAX_DEPTH: usize = 64;
#[cfg(test)]
const CODING_AGENT_VALIDATION_MAX_OUTPUT_BYTES: usize = 128 * 1024;
#[cfg(test)]
const CODING_AGENT_VALIDATION_STDOUT_BYTES: usize = 48 * 1024;
#[cfg(test)]
const CODING_AGENT_VALIDATION_STDERR_BYTES: usize =
    CODING_AGENT_VALIDATION_MAX_OUTPUT_BYTES - CODING_AGENT_VALIDATION_STDOUT_BYTES;
#[cfg(test)]
const VALIDATION_POLL_INTERVAL: Duration = Duration::from_millis(50);
#[cfg(test)]
const VALIDATION_OUTPUT_DRAIN_TIMEOUT: Duration = Duration::from_secs(2);
#[cfg(test)]
const VALIDATION_TERMINATION_GRACE: Duration = Duration::from_secs(2);

#[cfg(all(test, windows))]
mod validation_job {
    use std::ffi::c_void;
    use std::os::windows::io::AsRawHandle;
    use std::process::Child;

    type RawHandle = isize;

    const JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE: u32 = 0x0000_2000;
    const JOB_OBJECT_BASIC_ACCOUNTING_INFORMATION: i32 = 1;
    const JOB_OBJECT_EXTENDED_LIMIT_INFORMATION: i32 = 9;

    #[repr(C)]
    #[derive(Default)]
    struct BasicAccountingInformation {
        total_user_time: i64,
        total_kernel_time: i64,
        this_period_total_user_time: i64,
        this_period_total_kernel_time: i64,
        total_page_fault_count: u32,
        total_processes: u32,
        active_processes: u32,
        total_terminated_processes: u32,
    }

    #[repr(C)]
    #[derive(Default)]
    struct BasicLimitInformation {
        per_process_user_time_limit: i64,
        per_job_user_time_limit: i64,
        limit_flags: u32,
        minimum_working_set_size: usize,
        maximum_working_set_size: usize,
        active_process_limit: u32,
        affinity: usize,
        priority_class: u32,
        scheduling_class: u32,
    }

    #[repr(C)]
    #[derive(Default)]
    struct IoCounters {
        read_operation_count: u64,
        write_operation_count: u64,
        other_operation_count: u64,
        read_transfer_count: u64,
        write_transfer_count: u64,
        other_transfer_count: u64,
    }

    #[repr(C)]
    #[derive(Default)]
    struct ExtendedLimitInformation {
        basic_limit_information: BasicLimitInformation,
        io_info: IoCounters,
        process_memory_limit: usize,
        job_memory_limit: usize,
        peak_process_memory_used: usize,
        peak_job_memory_used: usize,
    }

    #[allow(non_snake_case)]
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn CreateJobObjectW(attributes: *const c_void, name: *const u16) -> RawHandle;
        fn SetInformationJobObject(
            job: RawHandle,
            information_class: i32,
            information: *const c_void,
            information_length: u32,
        ) -> i32;
        fn AssignProcessToJobObject(job: RawHandle, process: RawHandle) -> i32;
        fn TerminateJobObject(job: RawHandle, exit_code: u32) -> i32;
        fn QueryInformationJobObject(
            job: RawHandle,
            information_class: i32,
            information: *mut c_void,
            information_length: u32,
            return_length: *mut u32,
        ) -> i32;
        fn CloseHandle(handle: RawHandle) -> i32;
    }

    // std::process closes the primary thread handle before returning Child.
    // NtResumeProcess lets us keep the process suspended until it is safely
    // assigned to the kill-on-close job. It is present on supported NT-based
    // Windows releases; failure is handled by closing the job and failing
    // closed rather than running an uncontained process.
    #[allow(non_snake_case)]
    #[link(name = "ntdll")]
    unsafe extern "system" {
        fn NtResumeProcess(process: RawHandle) -> i32;
    }

    pub(super) struct Job {
        handle: RawHandle,
    }

    impl Job {
        pub(super) fn new() -> Result<Self, String> {
            let handle = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
            if handle == 0 {
                return Err(format!(
                    "Failed to create the validation Job Object: {}",
                    std::io::Error::last_os_error()
                ));
            }

            let mut limits = ExtendedLimitInformation::default();
            limits.basic_limit_information.limit_flags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            let configured = unsafe {
                SetInformationJobObject(
                    handle,
                    JOB_OBJECT_EXTENDED_LIMIT_INFORMATION,
                    (&raw const limits).cast(),
                    std::mem::size_of::<ExtendedLimitInformation>() as u32,
                )
            };
            if configured == 0 {
                let error = std::io::Error::last_os_error();
                unsafe {
                    CloseHandle(handle);
                }
                return Err(format!(
                    "Failed to configure validation process containment: {error}"
                ));
            }
            Ok(Self { handle })
        }

        pub(super) fn assign(&self, child: &Child) -> Result<(), String> {
            let process = child.as_raw_handle() as RawHandle;
            if unsafe { AssignProcessToJobObject(self.handle, process) } == 0 {
                return Err(format!(
                    "Failed to assign validation to its Job Object: {}",
                    std::io::Error::last_os_error()
                ));
            }
            Ok(())
        }

        pub(super) fn resume(&self, child: &Child) -> Result<(), String> {
            let status = unsafe { NtResumeProcess(child.as_raw_handle() as RawHandle) };
            if status < 0 {
                return Err(format!(
                    "Failed to resume contained validation (NTSTATUS 0x{:08X}).",
                    status as u32
                ));
            }
            Ok(())
        }

        pub(super) fn terminate(&self) -> Result<(), String> {
            if unsafe { TerminateJobObject(self.handle, 1) } == 0 {
                return Err(format!(
                    "Failed to terminate the validation Job Object: {}",
                    std::io::Error::last_os_error()
                ));
            }
            Ok(())
        }

        pub(super) fn is_empty(&self) -> Result<bool, String> {
            let mut accounting = BasicAccountingInformation::default();
            let queried = unsafe {
                QueryInformationJobObject(
                    self.handle,
                    JOB_OBJECT_BASIC_ACCOUNTING_INFORMATION,
                    (&raw mut accounting).cast(),
                    std::mem::size_of::<BasicAccountingInformation>() as u32,
                    std::ptr::null_mut(),
                )
            };
            if queried == 0 {
                return Err(format!(
                    "Failed to inspect the validation Job Object: {}",
                    std::io::Error::last_os_error()
                ));
            }
            Ok(accounting.active_processes == 0)
        }
    }

    impl Drop for Job {
        fn drop(&mut self) {
            // KILL_ON_JOB_CLOSE is the final fail-safe for all assigned
            // descendants, including panic and early-return paths.
            unsafe {
                CloseHandle(self.handle);
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AllowedTask {
    Install,
    Dev,
    Build,
    Test,
}

impl AllowedTask {
    fn parse(value: &str) -> Result<Self, String> {
        match value.trim() {
            "install" => Ok(Self::Install),
            "dev" => Ok(Self::Dev),
            "build" => Ok(Self::Build),
            "test" => Ok(Self::Test),
            _ => Err(
                "Unsupported project task. Allowed tasks are install, dev, build, and test."
                    .to_string(),
            ),
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::Install => "install",
            Self::Dev => "dev",
            Self::Build => "build",
            Self::Test => "test",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PackageManager {
    Npm,
    Pnpm,
    Yarn,
    Bun,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ProjectRunner {
    JavaScript(PackageManager),
    Cargo,
    Python,
}

impl ProjectRunner {
    fn label(self) -> &'static str {
        match self {
            Self::JavaScript(manager) => manager.as_str(),
            Self::Cargo => "cargo",
            Self::Python => "python",
        }
    }

    #[cfg(windows)]
    fn executable(self) -> &'static str {
        match self {
            Self::JavaScript(manager) => package_manager_executable(manager),
            Self::Cargo => "cargo.exe",
            Self::Python => "python.exe",
        }
    }

    #[cfg(not(windows))]
    fn executable(self) -> &'static str {
        match self {
            Self::JavaScript(manager) => package_manager_executable(manager),
            Self::Cargo => "cargo",
            Self::Python => "python3",
        }
    }

    fn args(self, task: AllowedTask) -> Result<Vec<&'static str>, String> {
        match (self, task) {
            (Self::JavaScript(manager), task) => Ok(manager.args(task)),
            (Self::Cargo, AllowedTask::Dev) => Ok(vec!["run"]),
            (Self::Cargo, AllowedTask::Build) => Ok(vec!["build"]),
            (Self::Cargo, AllowedTask::Test) => Ok(vec!["test"]),
            (Self::Python, AllowedTask::Build) => Ok(vec!["-m", "compileall", "."]),
            (Self::Python, AllowedTask::Test) => Ok(vec!["-m", "pytest"]),
            _ => Err(format!(
                "The '{}' task is not available for this project type.",
                task.as_str()
            )),
        }
    }
}

impl PackageManager {
    fn as_str(self) -> &'static str {
        match self {
            Self::Npm => "npm",
            Self::Pnpm => "pnpm",
            Self::Yarn => "yarn",
            Self::Bun => "bun",
        }
    }

    fn from_name(value: &str) -> Option<Self> {
        match value.trim().split('@').next().unwrap_or_default() {
            "npm" => Some(Self::Npm),
            "pnpm" => Some(Self::Pnpm),
            "yarn" => Some(Self::Yarn),
            "bun" => Some(Self::Bun),
            _ => None,
        }
    }

    fn args(self, task: AllowedTask) -> Vec<&'static str> {
        match (self, task) {
            (Self::Npm, AllowedTask::Install) => {
                vec!["install", "--ignore-scripts", "--no-audit", "--no-fund"]
            }
            (Self::Pnpm, AllowedTask::Install) => vec!["install", "--ignore-scripts"],
            (Self::Yarn, AllowedTask::Install) => vec!["install", "--ignore-scripts"],
            (Self::Bun, AllowedTask::Install) => vec!["install", "--ignore-scripts"],
            (Self::Npm, AllowedTask::Dev) => vec!["--ignore-scripts", "run", "dev"],
            (Self::Npm, AllowedTask::Build) => vec!["--ignore-scripts", "run", "build"],
            (Self::Npm, AllowedTask::Test) => vec!["--ignore-scripts", "run", "test"],
            (_, AllowedTask::Dev) => vec!["run", "dev"],
            (_, AllowedTask::Build) => vec!["run", "build"],
            (_, AllowedTask::Test) => vec!["run", "test"],
        }
    }
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct CodeProjectScript {
    pub name: String,
    pub command: String,
    /// Only these scripts can be passed to `run_code_project_task`.
    pub runnable: bool,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct CodeProjectTasks {
    pub folder_path: String,
    pub package_name: Option<String>,
    pub package_manager: String,
    pub has_node_modules: bool,
    /// The fixed, allowlisted tasks available for this project type.
    pub available_tasks: Vec<String>,
    /// Human-readable commands. For JavaScript projects all package scripts
    /// are visible, but only entries with `runnable: true` can be launched.
    pub scripts: Vec<CodeProjectScript>,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct CodeTaskStart {
    pub run_id: String,
    pub task: String,
    pub folder_path: String,
    pub preview: Option<CodeTaskPreview>,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct CodeTaskStatus {
    pub active: bool,
    pub stopping: bool,
    pub run_id: Option<String>,
    pub task: Option<String>,
    pub folder_path: Option<String>,
    pub started_at_ms: Option<u64>,
    pub preview: Option<CodeTaskPreview>,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct CodeTaskPreview {
    pub run_id: String,
    pub folder_path: String,
    pub url: String,
    /// `starting`, `ready`, `failed`, or `stopped`.
    pub state: String,
    pub revision: u64,
    pub http_status: Option<u16>,
    pub document_title: Option<String>,
    pub message: String,
    pub updated_at_ms: u64,
}

#[derive(Clone, Debug, Serialize)]
pub struct CodeTaskOutputEvent {
    pub run_id: String,
    pub task: String,
    /// Either `stdout` or `stderr`.
    pub stream: String,
    /// A UTF-8-lossy chunk of at most 4 KiB. Total emitted output is capped.
    pub chunk: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct CodeTaskExitEvent {
    pub run_id: String,
    pub task: String,
    pub success: bool,
    pub code: Option<i32>,
    pub stopped: bool,
    pub message: String,
}

/// An opaque validation task selected from a project's existing, fixed
/// allowlist. The executable and arguments remain private so callers cannot
/// turn validation into arbitrary shell execution.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CodingAgentValidationTask {
    kind: CodingAgentValidationTaskKind,
    pub task: String,
    pub runner: String,
    /// A safe display label such as `npm run test`, not manifest-controlled
    /// script contents.
    pub command: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CodingAgentValidationTaskKind {
    Test,
    Build,
    Check,
    Typecheck,
    TypeCheck,
}

impl CodingAgentValidationTaskKind {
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CodingAgentValidationPlan {
    /// Ordered validation tasks. Agents should run these in order and stop at
    /// the first failure: tests first, then build/check/typecheck.
    pub tasks: Vec<CodingAgentValidationTask>,
    /// Present when validation is intentionally skipped rather than failing
    /// to inspect or execute the project.
    pub skipped_reason: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CodingAgentValidationOutput {
    /// Either `stdout` or `stderr`.
    pub stream: String,
    /// A UTF-8-lossy output chunk within that stream's capture budget.
    pub chunk: String,
}

/// The terminal result of one selected validation command.
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub(crate) struct CodingAgentValidationResult {
    pub task: String,
    pub runner: String,
    pub success: bool,
    pub code: Option<i32>,
    pub timed_out: bool,
    pub stopped: bool,
    pub duration_ms: u64,
    pub stdout: String,
    pub stderr: String,
    /// True when either stream exceeded its reserved capture budget.
    pub output_truncated: bool,
    pub message: String,
}

#[derive(Deserialize)]
struct PackageJson {
    #[serde(default)]
    name: Option<String>,
    #[serde(default, rename = "packageManager")]
    package_manager: Option<String>,
    #[serde(default)]
    scripts: BTreeMap<String, serde_json::Value>,
    #[serde(default)]
    dependencies: BTreeMap<String, serde_json::Value>,
    #[serde(default, rename = "devDependencies")]
    dev_dependencies: BTreeMap<String, serde_json::Value>,
    #[serde(default, rename = "peerDependencies")]
    peer_dependencies: BTreeMap<String, serde_json::Value>,
    #[serde(default, rename = "optionalDependencies")]
    optional_dependencies: BTreeMap<String, serde_json::Value>,
}

#[derive(Clone)]
struct ActiveTask {
    run_id: String,
    task: String,
    folder_path: String,
    started_at_ms: Option<u64>,
    child: Option<Arc<Mutex<Child>>>,
    stop_requested: Arc<AtomicBool>,
    queue_ticket: String,
    coordinator: WorkCoordinator,
    preview: Option<CodeTaskPreview>,
    /// Keeps the advertised loopback port unavailable to other processes while
    /// this task waits in the shared queue. The worker releases it immediately
    /// before spawning the dev server.
    preview_port_reservation: Option<Arc<TcpListener>>,
}

#[cfg(all(test, windows))]
struct ValidationContainment {
    job: validation_job::Job,
}

#[cfg(all(test, not(windows)))]
struct ValidationContainment {
    process_group_id: i32,
}

#[cfg(test)]
struct ActiveValidationProcess {
    child: Mutex<Child>,
    containment: ValidationContainment,
}

#[cfg(test)]
struct ActiveValidationGuard {
    process: Arc<ActiveValidationProcess>,
    armed: bool,
}

static ACTIVE_TASK: OnceLock<Mutex<Option<ActiveTask>>> = OnceLock::new();
#[cfg(test)]
static ACTIVE_VALIDATION: OnceLock<Mutex<Option<Arc<ActiveValidationProcess>>>> = OnceLock::new();
#[cfg(test)]
static VALIDATION_SHUTTING_DOWN: AtomicBool = AtomicBool::new(false);

fn active_task_slot() -> &'static Mutex<Option<ActiveTask>> {
    ACTIVE_TASK.get_or_init(|| Mutex::new(None))
}

fn lock_active_task() -> Result<MutexGuard<'static, Option<ActiveTask>>, String> {
    active_task_slot()
        .lock()
        .map_err(|_| "The project task runner state is unavailable.".to_string())
}

fn new_code_task_preview(run_id: &str, folder_path: &str, port: u16) -> CodeTaskPreview {
    CodeTaskPreview {
        run_id: run_id.to_string(),
        folder_path: folder_path.to_string(),
        url: format!("http://{}:{port}/", Ipv4Addr::LOCALHOST),
        state: PREVIEW_STATE_STARTING.to_string(),
        revision: 0,
        http_status: None,
        document_title: None,
        message: "Starting the local development preview.".to_string(),
        updated_at_ms: now_ms(),
    }
}

fn replace_preview_state(
    preview: &mut CodeTaskPreview,
    state: &str,
    http_status: Option<u16>,
    document_title: Option<String>,
    message: impl Into<String>,
) {
    preview.state = state.to_string();
    preview.revision = preview.revision.saturating_add(1);
    preview.http_status = http_status;
    preview.document_title = document_title;
    preview.message = message.into();
    preview.updated_at_ms = now_ms();
}

fn finish_preview_state(preview: &mut CodeTaskPreview, state: &str, message: impl Into<String>) {
    preview.state = state.to_string();
    preview.revision = preview.revision.saturating_add(1);
    preview.message = message.into();
    preview.updated_at_ms = now_ms();
}

fn finish_preview_in_slot(
    slot: &mut Option<ActiveTask>,
    run_id: &str,
    state: &str,
    message: impl Into<String>,
) -> Option<CodeTaskPreview> {
    let active = slot.as_mut().filter(|active| active.run_id == run_id)?;
    let preview = active.preview.as_mut()?;
    finish_preview_state(preview, state, message);
    Some(preview.clone())
}

fn update_starting_preview(
    run_id: &str,
    state: &str,
    http_status: Option<u16>,
    document_title: Option<String>,
    message: impl Into<String>,
) -> Option<CodeTaskPreview> {
    let mut slot = lock_active_task().ok()?;
    let active = slot.as_mut().filter(|active| active.run_id == run_id)?;
    let preview = active.preview.as_mut()?;
    if preview.state != PREVIEW_STATE_STARTING {
        return None;
    }
    replace_preview_state(preview, state, http_status, document_title, message);
    Some(preview.clone())
}

fn emit_preview(app: &AppHandle, preview: &CodeTaskPreview) {
    let _ = app.emit(PREVIEW_EVENT, preview);
}

fn finish_active_preview(app: &AppHandle, run_id: &str, state: &str, message: impl Into<String>) {
    let preview = lock_active_task()
        .ok()
        .and_then(|mut slot| finish_preview_in_slot(&mut slot, run_id, state, message));
    if let Some(preview) = preview {
        emit_preview(app, &preview);
    }
}

#[cfg(test)]
fn active_validation_slot() -> &'static Mutex<Option<Arc<ActiveValidationProcess>>> {
    ACTIVE_VALIDATION.get_or_init(|| Mutex::new(None))
}

#[cfg(test)]
fn lock_active_validation(
) -> Result<MutexGuard<'static, Option<Arc<ActiveValidationProcess>>>, String> {
    active_validation_slot()
        .lock()
        .map_err(|_| "The validation process registry is unavailable.".to_string())
}

#[cfg(test)]
fn clear_active_validation(process: &Arc<ActiveValidationProcess>) {
    if let Ok(mut slot) = lock_active_validation() {
        if slot
            .as_ref()
            .is_some_and(|active| Arc::ptr_eq(active, process))
        {
            *slot = None;
        }
    }
}

fn canonical_project_folder(folder_path: &str) -> Result<PathBuf, String> {
    let folder_path = folder_path.trim();
    if folder_path.is_empty() {
        return Err("Project folder cannot be empty.".to_string());
    }
    let folder = Path::new(folder_path);
    if !folder.is_dir() {
        return Err(format!("'{folder_path}' is not a folder."));
    }
    folder
        .canonicalize()
        .map_err(|error| format!("Failed to resolve project folder '{folder_path}': {error}"))
}

#[cfg(windows)]
fn metadata_is_redirected(metadata: &std::fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;

    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
    metadata.file_type().is_symlink()
        || metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
}

#[cfg(not(windows))]
fn metadata_is_redirected(metadata: &std::fs::Metadata) -> bool {
    metadata.file_type().is_symlink()
}

fn safe_project_manifest(root: &Path, file_name: &str) -> Result<PathBuf, String> {
    let manifest_path = root.join(file_name);
    let metadata = std::fs::symlink_metadata(&manifest_path)
        .map_err(|error| format!("Failed to inspect {file_name}: {error}"))?;
    if metadata_is_redirected(&metadata) {
        return Err(format!(
            "A symbolic-link or redirected {file_name} is not allowed in the Code workspace."
        ));
    }
    if !metadata.is_file() {
        return Err(format!("{file_name} is not a regular file."));
    }
    if metadata.len() > VALIDATION_MANIFEST_MAX_BYTES {
        return Err(format!(
            "{file_name} is too large to inspect (maximum 1 MB)."
        ));
    }
    let canonical = manifest_path
        .canonicalize()
        .map_err(|error| format!("Failed to resolve {file_name}: {error}"))?;
    if !canonical.starts_with(root) {
        return Err(format!(
            "{file_name} resolves outside the selected project folder."
        ));
    }
    Ok(canonical)
}

fn read_package_json(root: &Path) -> Result<PackageJson, String> {
    let package_path = safe_project_manifest(root, "package.json")?;
    let source = std::fs::read_to_string(&package_path)
        .map_err(|error| format!("Failed to read package.json: {error}"))?;
    serde_json::from_str(&source)
        .map_err(|error| format!("package.json is not valid JSON: {error}"))
}

fn package_json_declares_dependencies(package: &PackageJson) -> bool {
    !package.dependencies.is_empty()
        || !package.dev_dependencies.is_empty()
        || !package.peer_dependencies.is_empty()
        || !package.optional_dependencies.is_empty()
}

fn skipped_validation_plan(reason: impl Into<String>) -> CodingAgentValidationPlan {
    CodingAgentValidationPlan {
        tasks: Vec::new(),
        skipped_reason: Some(reason.into()),
    }
}

fn dependency_skip_reason(ecosystem: &str, detail: &str) -> String {
    format!(
        "{ecosystem} validation was skipped because {detail}. The isolated sandbox does not \
         provision project dependencies, so the result remains Unverified."
    )
}

#[cfg(windows)]
fn file_name_matches(name: &OsStr, expected: &str) -> bool {
    name.to_string_lossy().eq_ignore_ascii_case(expected)
}

#[cfg(not(windows))]
fn file_name_matches(name: &OsStr, expected: &str) -> bool {
    name == OsStr::new(expected)
}

fn is_generated_dependency_scan_directory(name: &OsStr) -> bool {
    const GENERATED_DIRECTORIES: &[&str] = &[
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
    GENERATED_DIRECTORIES
        .iter()
        .any(|expected| file_name_matches(name, expected))
}

fn strip_toml_comment(line: &str) -> &str {
    let mut quote = None;
    let mut escaped = false;
    for (index, character) in line.char_indices() {
        match quote {
            Some('"') if escaped => escaped = false,
            Some('"') if character == '\\' => escaped = true,
            Some(active) if character == active => quote = None,
            Some(_) => {}
            None if character == '"' || character == '\'' => quote = Some(character),
            None if character == '#' => return &line[..index],
            None => {}
        }
    }
    line
}

fn split_toml_assignment(line: &str) -> Option<(&str, &str)> {
    let mut quote = None;
    let mut escaped = false;
    for (index, character) in line.char_indices() {
        match quote {
            Some('"') if escaped => escaped = false,
            Some('"') if character == '\\' => escaped = true,
            Some(active) if character == active => quote = None,
            Some(_) => {}
            None if character == '"' || character == '\'' => quote = Some(character),
            None if character == '=' => return Some((&line[..index], &line[index + 1..])),
            None => {}
        }
    }
    None
}

fn normalize_toml_key(value: &str) -> String {
    value
        .chars()
        .filter(|character| {
            !character.is_ascii_whitespace()
                && *character != '"'
                && *character != '\''
                && *character != '['
                && *character != ']'
        })
        .flat_map(char::to_lowercase)
        .collect()
}

fn toml_table_name(line: &str) -> Option<String> {
    let trimmed = line.trim();
    (trimmed.starts_with('[') && trimmed.ends_with(']'))
        .then(|| normalize_toml_key(trimmed))
        .filter(|table| !table.is_empty())
}

fn toml_value_is_obviously_empty(value: &str) -> bool {
    let compact = value
        .chars()
        .filter(|character| !character.is_ascii_whitespace())
        .collect::<String>();
    matches!(compact.as_str(), "[]" | "{}")
}

fn cargo_dependency_segment(segment: &str) -> bool {
    matches!(
        segment,
        "dependencies" | "dev-dependencies" | "build-dependencies"
    )
}

fn cargo_manifest_declares_dependencies(source: &str) -> bool {
    let mut in_dependency_table = false;
    for raw_line in source.lines() {
        let line = strip_toml_comment(raw_line).trim();
        if line.is_empty() {
            continue;
        }
        if let Some(table) = toml_table_name(line) {
            let segments = table.split('.').collect::<Vec<_>>();
            let dependency_index = segments
                .iter()
                .position(|segment| cargo_dependency_segment(segment));
            in_dependency_table = dependency_index.is_some();
            if dependency_index.is_some_and(|index| index + 1 < segments.len()) {
                return true;
            }
            continue;
        }
        let Some((key, value)) = split_toml_assignment(line) else {
            continue;
        };
        if in_dependency_table {
            return true;
        }
        let key = normalize_toml_key(key);
        let segments = key.split('.').collect::<Vec<_>>();
        if let Some(index) = segments
            .iter()
            .position(|segment| cargo_dependency_segment(segment))
        {
            if index + 1 < segments.len() || !toml_value_is_obviously_empty(value) {
                return true;
            }
        }
    }
    false
}

fn read_dependency_scan_manifest(
    root: &Path,
    path: &Path,
    total_manifest_bytes: &mut u64,
) -> Result<String, String> {
    let metadata = std::fs::symlink_metadata(path)
        .map_err(|_| "a manifest could not be inspected safely".to_string())?;
    if metadata_is_redirected(&metadata) || !metadata.is_file() {
        return Err("a manifest is redirected or is not a regular file".to_string());
    }
    if metadata.len() > VALIDATION_MANIFEST_MAX_BYTES {
        return Err("a manifest exceeds the dependency-inspection size limit".to_string());
    }
    *total_manifest_bytes = total_manifest_bytes
        .checked_add(metadata.len())
        .filter(|total| *total <= DEPENDENCY_SCAN_MAX_MANIFEST_BYTES)
        .ok_or_else(|| "the manifests exceed the dependency-inspection byte budget".to_string())?;
    let canonical = path
        .canonicalize()
        .map_err(|_| "a manifest could not be resolved safely".to_string())?;
    if !canonical.starts_with(root) {
        return Err("a manifest resolves outside the selected project".to_string());
    }
    std::fs::read_to_string(canonical)
        .map_err(|_| "a manifest is not readable UTF-8 text".to_string())
}

fn cargo_source_tree_declares_dependencies(root: &Path) -> Result<bool, String> {
    let mut stack = vec![(root.to_path_buf(), 0usize)];
    let mut entries_seen = 0usize;
    let mut manifests_seen = 0usize;
    let mut manifest_bytes = 0u64;

    while let Some((directory, depth)) = stack.pop() {
        if depth > DEPENDENCY_SCAN_MAX_DEPTH {
            return Err(
                "the source tree exceeds the dependency-inspection depth limit".to_string(),
            );
        }
        let entries = std::fs::read_dir(&directory)
            .map_err(|_| "a source directory could not be inspected safely".to_string())?;
        for entry in entries {
            let entry =
                entry.map_err(|_| "a source entry could not be inspected safely".to_string())?;
            entries_seen = entries_seen.saturating_add(1);
            if entries_seen > DEPENDENCY_SCAN_MAX_ENTRIES {
                return Err(
                    "the source tree exceeds the dependency-inspection entry limit".to_string(),
                );
            }

            let name = entry.file_name();
            let path = entry.path();
            let metadata = std::fs::symlink_metadata(&path)
                .map_err(|_| "a source entry could not be inspected safely".to_string())?;
            if is_generated_dependency_scan_directory(&name)
                && (metadata.is_dir() || metadata_is_redirected(&metadata))
            {
                continue;
            }
            if metadata_is_redirected(&metadata) {
                return Err(
                    "the source tree contains a link or redirected filesystem entry".to_string(),
                );
            }
            if metadata.is_dir() {
                stack.push((path, depth.saturating_add(1)));
            } else if metadata.is_file() {
                if file_name_matches(&name, "Cargo.toml") {
                    manifests_seen = manifests_seen.saturating_add(1);
                    if manifests_seen > DEPENDENCY_SCAN_MAX_MANIFESTS {
                        return Err(
                            "the source tree exceeds the dependency-manifest limit".to_string()
                        );
                    }
                    let source = read_dependency_scan_manifest(root, &path, &mut manifest_bytes)?;
                    if cargo_manifest_declares_dependencies(&source) {
                        return Ok(true);
                    }
                }
            } else {
                return Err("the source tree contains a non-regular filesystem entry".to_string());
            }
        }
    }
    Ok(false)
}

fn cargo_dependency_skip_reason(root: &Path) -> Option<String> {
    match cargo_source_tree_declares_dependencies(root) {
        Ok(false) => None,
        Ok(true) => Some(dependency_skip_reason(
            "Cargo",
            "a Cargo.toml in the source tree declares dependencies",
        )),
        Err(_) => Some(dependency_skip_reason(
            "Cargo",
            "the source tree could not be inspected safely within the dependency-scan limits",
        )),
    }
}

fn python_dependency_segment(segment: &str) -> bool {
    matches!(
        segment,
        "dependencies" | "dev-dependencies" | "optional-dependencies" | "dependency-groups"
    )
}

fn pyproject_declares_dependencies(source: &str) -> bool {
    let mut table = String::new();
    let mut in_dependency_table = false;
    for raw_line in source.lines() {
        let line = strip_toml_comment(raw_line).trim();
        if line.is_empty() {
            continue;
        }
        if let Some(next_table) = toml_table_name(line) {
            table = next_table;
            let segments = table.split('.').collect::<Vec<_>>();
            let dependency_index = segments
                .iter()
                .position(|segment| python_dependency_segment(segment));
            in_dependency_table = dependency_index.is_some();
            if dependency_index.is_some_and(|index| index + 1 < segments.len()) {
                return true;
            }
            continue;
        }
        let Some((key, value)) = split_toml_assignment(line) else {
            continue;
        };
        if in_dependency_table {
            return true;
        }
        let key = normalize_toml_key(key);
        let qualified_key = if table.is_empty() {
            key.clone()
        } else {
            format!("{table}.{key}")
        };
        let segments = key.split('.').collect::<Vec<_>>();
        if let Some(index) = segments
            .iter()
            .position(|segment| python_dependency_segment(segment))
        {
            if index + 1 < segments.len() || !toml_value_is_obviously_empty(value) {
                return true;
            }
        }
        if qualified_key == "build-system.requires" && !toml_value_is_obviously_empty(value) {
            return true;
        }
        if qualified_key == "project.dynamic" && normalize_toml_key(value).contains("dependencies")
        {
            return true;
        }
    }
    false
}

fn python_dependency_skip_reason(root: &Path) -> Option<String> {
    if manifest_exists(root, "requirements.txt") {
        let requirements = safe_project_manifest(root, "requirements.txt").and_then(|path| {
            std::fs::read_to_string(path)
                .map_err(|error| format!("Failed to read requirements.txt: {error}"))
        });
        match requirements {
            Ok(source)
                if source
                    .lines()
                    .any(|line| !line.trim().is_empty() && !line.trim().starts_with('#')) =>
            {
                return Some(dependency_skip_reason(
                    "Python",
                    "requirements.txt contains dependency entries",
                ));
            }
            Ok(_) => {}
            Err(_) => {
                return Some(dependency_skip_reason(
                    "Python",
                    "requirements.txt could not be inspected safely",
                ));
            }
        }
    }

    if manifest_exists(root, "pyproject.toml") {
        let pyproject = safe_project_manifest(root, "pyproject.toml").and_then(|path| {
            std::fs::read_to_string(path)
                .map_err(|error| format!("Failed to read pyproject.toml: {error}"))
        });
        match pyproject {
            Ok(source) if pyproject_declares_dependencies(&source) => {
                return Some(dependency_skip_reason(
                    "Python",
                    "pyproject.toml declares dependencies or build requirements",
                ));
            }
            Ok(_) => {}
            Err(_) => {
                return Some(dependency_skip_reason(
                    "Python",
                    "pyproject.toml could not be inspected safely",
                ));
            }
        }
    }
    None
}

fn detect_package_manager(root: &Path, declared: Option<&str>) -> PackageManager {
    if let Some(manager) = declared.and_then(PackageManager::from_name) {
        return manager;
    }
    if root.join("pnpm-lock.yaml").is_file() {
        PackageManager::Pnpm
    } else if root.join("yarn.lock").is_file() {
        PackageManager::Yarn
    } else if root.join("bun.lock").is_file() || root.join("bun.lockb").is_file() {
        PackageManager::Bun
    } else {
        PackageManager::Npm
    }
}

fn inspect_node_project(root: &Path) -> Result<CodeProjectTasks, String> {
    let package = read_package_json(root)?;
    let package_manager = detect_package_manager(root, package.package_manager.as_deref());
    let mut scripts = package
        .scripts
        .into_iter()
        .filter_map(|(name, value)| {
            let command = value.as_str()?.to_string();
            Some(CodeProjectScript {
                runnable: matches!(name.as_str(), "dev" | "build" | "test"),
                name,
                command,
            })
        })
        .collect::<Vec<_>>();
    scripts.sort_by(|left, right| left.name.cmp(&right.name));

    let mut available_tasks = vec!["install".to_string()];
    for name in ["dev", "build", "test"] {
        if scripts.iter().any(|script| script.name == name) {
            available_tasks.push(name.to_string());
        }
    }

    Ok(CodeProjectTasks {
        folder_path: root.to_string_lossy().into_owned(),
        package_name: package.name,
        package_manager: package_manager.as_str().to_string(),
        has_node_modules: root.join("node_modules").is_dir(),
        available_tasks,
        scripts,
    })
}

fn cargo_package_name(source: &str) -> Option<String> {
    let mut in_package = false;
    for line in source.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            in_package = trimmed == "[package]";
            continue;
        }
        if in_package && trimmed.starts_with("name") {
            let value = trimmed.split_once('=')?.1.trim().trim_matches(['"', '\'']);
            if !value.is_empty() {
                return Some(value.to_string());
            }
        }
    }
    None
}

fn inspect_cargo_project(root: &Path) -> Result<CodeProjectTasks, String> {
    let manifest = safe_project_manifest(root, "Cargo.toml")?;
    let source = std::fs::read_to_string(&manifest)
        .map_err(|error| format!("Failed to read Cargo.toml: {error}"))?;
    Ok(CodeProjectTasks {
        folder_path: root.to_string_lossy().into_owned(),
        package_name: cargo_package_name(&source),
        package_manager: "cargo".to_string(),
        has_node_modules: false,
        available_tasks: vec!["dev".to_string(), "build".to_string(), "test".to_string()],
        scripts: vec![
            CodeProjectScript {
                name: "dev".to_string(),
                command: "cargo run".to_string(),
                runnable: true,
            },
            CodeProjectScript {
                name: "build".to_string(),
                command: "cargo build".to_string(),
                runnable: true,
            },
            CodeProjectScript {
                name: "test".to_string(),
                command: "cargo test".to_string(),
                runnable: true,
            },
        ],
    })
}

fn inspect_python_project(root: &Path) -> Result<CodeProjectTasks, String> {
    let manifest_name = if manifest_exists(root, "pyproject.toml") {
        "pyproject.toml"
    } else {
        "requirements.txt"
    };
    safe_project_manifest(root, manifest_name)?;
    Ok(CodeProjectTasks {
        folder_path: root.to_string_lossy().into_owned(),
        package_name: root
            .file_name()
            .map(|name| name.to_string_lossy().into_owned()),
        package_manager: "python".to_string(),
        has_node_modules: false,
        available_tasks: vec!["build".to_string(), "test".to_string()],
        scripts: vec![
            CodeProjectScript {
                name: "build".to_string(),
                command: "python -m compileall .".to_string(),
                runnable: true,
            },
            CodeProjectScript {
                name: "test".to_string(),
                command: "python -m pytest".to_string(),
                runnable: true,
            },
        ],
    })
}

fn manifest_exists(root: &Path, file_name: &str) -> bool {
    std::fs::symlink_metadata(root.join(file_name)).is_ok()
}

fn project_runner(root: &Path) -> Result<ProjectRunner, String> {
    if manifest_exists(root, "package.json") {
        let package = read_package_json(root)?;
        return Ok(ProjectRunner::JavaScript(detect_package_manager(
            root,
            package.package_manager.as_deref(),
        )));
    }
    if manifest_exists(root, "Cargo.toml") {
        return Ok(ProjectRunner::Cargo);
    }
    if manifest_exists(root, "pyproject.toml") || manifest_exists(root, "requirements.txt") {
        return Ok(ProjectRunner::Python);
    }
    Err("No supported project manifest was found (package.json, Cargo.toml, pyproject.toml, or requirements.txt).".to_string())
}

fn inspect_project(root: &Path) -> Result<CodeProjectTasks, String> {
    match project_runner(root)? {
        ProjectRunner::JavaScript(_) => inspect_node_project(root),
        ProjectRunner::Cargo => inspect_cargo_project(root),
        ProjectRunner::Python => inspect_python_project(root),
    }
}

fn validation_task_args(
    runner: ProjectRunner,
    task: CodingAgentValidationTaskKind,
) -> Result<Vec<&'static str>, String> {
    match task {
        CodingAgentValidationTaskKind::Test => runner.args(AllowedTask::Test),
        CodingAgentValidationTaskKind::Build => runner.args(AllowedTask::Build),
        CodingAgentValidationTaskKind::Check
        | CodingAgentValidationTaskKind::Typecheck
        | CodingAgentValidationTaskKind::TypeCheck => match runner {
            ProjectRunner::JavaScript(PackageManager::Npm) => {
                Ok(vec!["--ignore-scripts", "run", task.as_str()])
            }
            ProjectRunner::JavaScript(_) => Ok(vec!["run", task.as_str()]),
            _ => Err(format!(
                "The '{}' validation task is not available for this project type.",
                task.as_str()
            )),
        },
    }
}

fn selected_validation_task(
    runner: ProjectRunner,
    kind: CodingAgentValidationTaskKind,
) -> Result<CodingAgentValidationTask, String> {
    let args = validation_task_args(runner, kind)?;
    let command_runner = match runner {
        ProjectRunner::Python => "python3",
        _ => runner.label(),
    };
    Ok(CodingAgentValidationTask {
        kind,
        task: kind.as_str().to_string(),
        runner: runner.label().to_string(),
        command: std::iter::once(command_runner)
            .chain(args)
            .collect::<Vec<_>>()
            .join(" "),
    })
}

fn validation_plan_for_root(root: &Path) -> Result<CodingAgentValidationPlan, String> {
    if manifest_exists(root, "package.json") {
        let package = read_package_json(root)?;
        let runner = ProjectRunner::JavaScript(detect_package_manager(
            root,
            package.package_manager.as_deref(),
        ));
        if package_json_declares_dependencies(&package) {
            return Ok(skipped_validation_plan(dependency_skip_reason(
                "JavaScript",
                "package.json declares project dependencies",
            )));
        }

        let has_script = |name: &str| {
            package
                .scripts
                .get(name)
                .is_some_and(serde_json::Value::is_string)
        };
        let mut kinds = Vec::new();
        for kind in [
            CodingAgentValidationTaskKind::Test,
            CodingAgentValidationTaskKind::Build,
            CodingAgentValidationTaskKind::Check,
        ] {
            if has_script(kind.as_str()) {
                kinds.push(kind);
            }
        }
        if has_script(CodingAgentValidationTaskKind::Typecheck.as_str()) {
            kinds.push(CodingAgentValidationTaskKind::Typecheck);
        } else if has_script(CodingAgentValidationTaskKind::TypeCheck.as_str()) {
            kinds.push(CodingAgentValidationTaskKind::TypeCheck);
        }

        let tasks = kinds
            .into_iter()
            .map(|kind| selected_validation_task(runner, kind))
            .collect::<Result<Vec<_>, _>>()?;
        return Ok(CodingAgentValidationPlan {
            skipped_reason: tasks.is_empty().then(|| {
                "No test, build, check, or typecheck script is defined; validation was skipped."
                    .to_string()
            }),
            tasks,
        });
    }

    if manifest_exists(root, "Cargo.toml") {
        if let Some(reason) = cargo_dependency_skip_reason(root) {
            return Ok(skipped_validation_plan(reason));
        }
        // Validate the manifest before selecting fixed Cargo commands.
        inspect_cargo_project(root)?;
        let runner = ProjectRunner::Cargo;
        return Ok(CodingAgentValidationPlan {
            tasks: [
                CodingAgentValidationTaskKind::Test,
                CodingAgentValidationTaskKind::Build,
            ]
            .into_iter()
            .map(|kind| selected_validation_task(runner, kind))
            .collect::<Result<Vec<_>, _>>()?,
            skipped_reason: None,
        });
    }

    if manifest_exists(root, "pyproject.toml") || manifest_exists(root, "requirements.txt") {
        if let Some(reason) = python_dependency_skip_reason(root) {
            return Ok(skipped_validation_plan(reason));
        }
        // Validate the manifest before selecting fixed Python commands.
        inspect_python_project(root)?;
        let runner = ProjectRunner::Python;
        return Ok(CodingAgentValidationPlan {
            tasks: [
                CodingAgentValidationTaskKind::Test,
                CodingAgentValidationTaskKind::Build,
            ]
            .into_iter()
            .map(|kind| selected_validation_task(runner, kind))
            .collect::<Result<Vec<_>, _>>()?,
            skipped_reason: None,
        });
    }

    Ok(CodingAgentValidationPlan {
        tasks: Vec::new(),
        skipped_reason: Some(
            "No supported project manifest was found; validation was skipped.".to_string(),
        ),
    })
}

/// Returns the ordered, fixed validation tasks available for a coding-agent
/// project. Missing manifests, dependencies, or scripts are represented as an
/// intentional skipped plan rather than an execution error.
pub(crate) fn detect_coding_agent_validation_tasks(
    folder_path: &str,
) -> Result<CodingAgentValidationPlan, String> {
    let root = canonical_project_folder(folder_path)?;
    validation_plan_for_root(&root)
}

#[tauri::command]
pub fn inspect_code_project_tasks(folder_path: String) -> Result<CodeProjectTasks, String> {
    let root = canonical_project_folder(&folder_path)?;
    inspect_project(&root)
}

fn ensure_task_is_available(root: &Path, task: AllowedTask) -> Result<(), String> {
    let task_name = task.as_str();
    let project = inspect_project(root)?;
    if project
        .available_tasks
        .iter()
        .any(|available| available == task_name)
    {
        Ok(())
    } else {
        Err(format!(
            "This project does not define an available '{task_name}' task."
        ))
    }
}

#[cfg(windows)]
fn package_manager_executable(manager: PackageManager) -> &'static str {
    match manager {
        PackageManager::Npm => "npm.cmd",
        PackageManager::Pnpm => "pnpm.cmd",
        PackageManager::Yarn => "yarn.cmd",
        PackageManager::Bun => "bun.exe",
    }
}

#[cfg(not(windows))]
fn package_manager_executable(manager: PackageManager) -> &'static str {
    manager.as_str()
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
        .try_into()
        .unwrap_or(u64::MAX)
}

fn reserve_preview_port() -> Result<(u16, Arc<TcpListener>), String> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .map_err(|error| format!("Could not reserve a local preview port: {error}"))?;
    let port = listener
        .local_addr()
        .map(|address| address.port())
        .map_err(|error| format!("Could not inspect the reserved preview port: {error}"))?;
    Ok((port, Arc::new(listener)))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DevServerCliStyle {
    Unsupported,
    EnvironmentOnly,
    HostAndPort,
    HostnameAndPort,
}

fn dev_command_tokens(command: &str) -> Vec<String> {
    command
        .split(|character: char| {
            character.is_whitespace()
                || matches!(
                    character,
                    '"' | '\'' | '`' | '(' | ')' | '[' | ']' | '{' | '}' | '&' | '|' | ';'
                )
        })
        .filter(|token| !token.is_empty())
        .map(|token| {
            token
                .rsplit(['/', '\\'])
                .next()
                .unwrap_or(token)
                .trim_end_matches(".cmd")
                .trim_end_matches(".exe")
                .to_ascii_lowercase()
        })
        .collect()
}

fn dev_server_cli_style(root: &Path) -> DevServerCliStyle {
    let command = read_package_json(root)
        .ok()
        .and_then(|package| package.scripts.get("dev").cloned())
        .and_then(|value| value.as_str().map(str::to_ascii_lowercase))
        .unwrap_or_default();
    let tokens = dev_command_tokens(&command);
    let has_token = |tool: &str| tokens.iter().any(|token| token == tool);

    if has_token("next") {
        DevServerCliStyle::HostnameAndPort
    } else if has_token("react-scripts") {
        DevServerCliStyle::EnvironmentOnly
    } else if [
        "vite",
        "astro",
        "nuxt",
        "nuxi",
        "webpack",
        "webpack-dev-server",
        "parcel",
        "gatsby",
    ]
    .iter()
    .any(|tool| has_token(tool))
        || ((has_token("ng") || has_token("vue-cli-service")) && has_token("serve"))
    {
        DevServerCliStyle::HostAndPort
    } else {
        DevServerCliStyle::Unsupported
    }
}

fn append_dev_server_arguments(arguments: &mut Vec<String>, style: DevServerCliStyle, port: u16) {
    let port = port.to_string();
    match style {
        DevServerCliStyle::Unsupported | DevServerCliStyle::EnvironmentOnly => {}
        DevServerCliStyle::HostAndPort => arguments.extend([
            "--".to_string(),
            "--host".to_string(),
            Ipv4Addr::LOCALHOST.to_string(),
            "--port".to_string(),
            port,
        ]),
        DevServerCliStyle::HostnameAndPort => arguments.extend([
            "--".to_string(),
            "--hostname".to_string(),
            Ipv4Addr::LOCALHOST.to_string(),
            "--port".to_string(),
            port,
        ]),
    }
}

fn configure_dev_server_environment(command: &mut Command, port: u16) {
    let port = port.to_string();
    command
        .env("HOST", Ipv4Addr::LOCALHOST.to_string())
        .env("PORT", &port)
        .env("VITE_HOST", Ipv4Addr::LOCALHOST.to_string())
        .env("VITE_PORT", &port)
        .env("BROWSER", "none")
        .env("NO_OPEN", "1")
        .env("NEXT_TELEMETRY_DISABLED", "1");
}

fn preview_document_title(html: &str) -> Option<String> {
    let document = scraper::Html::parse_document(html);
    let selector = scraper::Selector::parse("title").ok()?;
    let title = document
        .select(&selector)
        .next()?
        .text()
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    (!title.is_empty()).then_some(title.chars().take(160).collect())
}

fn active_preview_is_starting(run_id: &str) -> bool {
    lock_active_task()
        .ok()
        .and_then(|slot| {
            slot.as_ref()
                .filter(|active| {
                    active.run_id == run_id && !active.stop_requested.load(Ordering::SeqCst)
                })
                .and_then(|active| active.preview.as_ref())
                .map(|preview| preview.state == PREVIEW_STATE_STARTING)
        })
        .unwrap_or(false)
}

fn spawn_preview_probe(app: AppHandle, run_id: String, url: String) {
    let failure_app = app.clone();
    let failure_run_id = run_id.clone();
    let spawn_result = std::thread::Builder::new()
        .name(format!("code-preview-{}", &run_id[..run_id.len().min(8)]))
        .spawn(move || {
            let client = match reqwest::blocking::Client::builder()
                .no_proxy()
                .redirect(reqwest::redirect::Policy::none())
                .connect_timeout(PREVIEW_REQUEST_TIMEOUT)
                .timeout(PREVIEW_REQUEST_TIMEOUT)
                .build()
            {
                Ok(client) => client,
                Err(error) => {
                    finish_active_preview(
                        &app,
                        &run_id,
                        PREVIEW_STATE_FAILED,
                        format!("Could not prepare the local preview health check: {error}"),
                    );
                    return;
                }
            };

            let started = Instant::now();
            let mut last_detail = "Waiting for the dev server to answer.".to_string();
            while started.elapsed() < PREVIEW_START_TIMEOUT {
                if !active_preview_is_starting(&run_id) {
                    return;
                }

                match client
                    .get(&url)
                    .header(reqwest::header::USER_AGENT, "GreenCube-Local-Preview/1")
                    .send()
                {
                    Ok(response) if response.status().is_success() => {
                        let status = response.status().as_u16();
                        let content_type = response
                            .headers()
                            .get(reqwest::header::CONTENT_TYPE)
                            .and_then(|value| value.to_str().ok())
                            .unwrap_or_default()
                            .to_ascii_lowercase();
                        let mut body = Vec::new();
                        let read_result = response
                            .take(PREVIEW_HTML_MAX_BYTES.saturating_add(1))
                            .read_to_end(&mut body);
                        if let Err(error) = read_result {
                            last_detail = format!("The preview answered but could not be read: {error}");
                        } else if body.len() as u64 > PREVIEW_HTML_MAX_BYTES {
                            finish_active_preview(
                                &app,
                                &run_id,
                                PREVIEW_STATE_FAILED,
                                "The preview document is larger than the 2 MB safety limit.",
                            );
                            return;
                        } else {
                            let html = String::from_utf8_lossy(&body);
                            let looks_like_html = content_type.contains("text/html")
                                || content_type.contains("application/xhtml")
                                || html.contains("<html")
                                || html.contains("<!DOCTYPE html")
                                || html.contains("<!doctype html");
                            if looks_like_html && !html.trim().is_empty() {
                                if let Some(preview) = update_starting_preview(
                                    &run_id,
                                    PREVIEW_STATE_READY,
                                    Some(status),
                                    preview_document_title(&html),
                                    "Live preview is ready.",
                                ) {
                                    emit_preview(&app, &preview);
                                }
                                return;
                            }
                            last_detail =
                                "The preview port answered without an HTML document.".to_string();
                        }
                    }
                    Ok(response) => {
                        last_detail =
                            format!("The dev server returned HTTP {}.", response.status().as_u16());
                    }
                    Err(error) => {
                        last_detail = if error.is_connect() {
                            "Waiting for the dev server to accept connections.".to_string()
                        } else if error.is_timeout() {
                            "The dev server has not answered the health check yet.".to_string()
                        } else {
                            format!("The preview health check is waiting: {error}")
                        };
                    }
                }
                std::thread::sleep(PREVIEW_POLL_INTERVAL);
            }

            if active_preview_is_starting(&run_id) {
                finish_active_preview(
                    &app,
                    &run_id,
                    PREVIEW_STATE_FAILED,
                    format!(
                        "The dev server did not become ready on GreenCube's reserved local port. {last_detail}"
                    ),
                );
            }
        });
    if let Err(error) = spawn_result {
        finish_active_preview(
            &failure_app,
            &failure_run_id,
            PREVIEW_STATE_FAILED,
            format!("Could not start the local preview health check: {error}"),
        );
    }
}

fn apply_sanitized_environment(command: &mut Command) {
    const SAFE_ENVIRONMENT_KEYS: &[&str] = &[
        "PATH",
        "PATHEXT",
        "SystemRoot",
        "WINDIR",
        "COMSPEC",
        "TEMP",
        "TMP",
        "USERPROFILE",
        "APPDATA",
        "LOCALAPPDATA",
        "HOME",
        "LANG",
        "LC_ALL",
    ];
    let preserved = SAFE_ENVIRONMENT_KEYS
        .iter()
        .filter_map(|key| std::env::var_os(key).map(|value| (*key, value)))
        .collect::<Vec<_>>();
    command.env_clear();
    for (key, value) in preserved {
        command.env(key, value);
    }
    command.env("NO_COLOR", "1").env("CI", "1");
}

fn reserve_output_bytes_with_limit(counter: &AtomicUsize, requested: usize, limit: usize) -> usize {
    loop {
        let used = counter.load(Ordering::Relaxed);
        if used >= limit {
            return 0;
        }
        let granted = requested.min(limit - used);
        if counter
            .compare_exchange_weak(used, used + granted, Ordering::Relaxed, Ordering::Relaxed)
            .is_ok()
        {
            return granted;
        }
    }
}

fn reserve_output_bytes(counter: &AtomicUsize, requested: usize) -> usize {
    reserve_output_bytes_with_limit(counter, requested, MAX_OUTPUT_BYTES)
}

#[cfg(test)]
fn capture_validation_output<R: Read + Send>(
    mut reader: R,
    stream: &'static str,
    captured_bytes: Arc<AtomicUsize>,
    max_output_bytes: usize,
    output_truncated: Arc<AtomicBool>,
    event_sender: mpsc::Sender<CodingAgentValidationOutput>,
) -> Vec<u8> {
    let mut captured = Vec::new();
    let mut buffer = [0_u8; OUTPUT_CHUNK_BYTES];
    loop {
        let count = match reader.read(&mut buffer) {
            Ok(0) => break,
            Ok(count) => count,
            Err(_) => break,
        };
        let granted = reserve_output_bytes_with_limit(&captured_bytes, count, max_output_bytes);
        if granted < count {
            output_truncated.store(true, Ordering::Relaxed);
        }
        if granted == 0 {
            // Continue draining so a noisy child cannot block on a full pipe
            // after the agent-facing output budget is exhausted.
            continue;
        }
        captured.extend_from_slice(&buffer[..granted]);
        let _ = event_sender.send(CodingAgentValidationOutput {
            stream: stream.to_string(),
            chunk: String::from_utf8_lossy(&buffer[..granted]).into_owned(),
        });
    }
    captured
}

#[cfg(test)]
fn emit_validation_output_events(
    receiver: &mpsc::Receiver<CodingAgentValidationOutput>,
    observer: Option<&dyn Fn(CodingAgentValidationOutput)>,
) {
    while let Ok(event) = receiver.try_recv() {
        if let Some(observer) = observer {
            // Progress rendering must never be able to abort validation or
            // strand its child process.
            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| observer(event)));
        }
    }
}

#[cfg(test)]
fn validation_child_status(
    process: &ActiveValidationProcess,
) -> Result<Option<ExitStatus>, String> {
    process
        .child
        .lock()
        .map_err(|_| "The validation process state became unavailable.".to_string())?
        .try_wait()
        .map_err(|error| format!("Failed to monitor project validation: {error}"))
}

#[cfg(all(test, windows))]
fn terminate_validation_containment(
    process: &ActiveValidationProcess,
    _force: bool,
) -> Result<(), String> {
    process.containment.job.terminate()
}

#[cfg(all(test, not(windows)))]
fn terminate_validation_containment(
    process: &ActiveValidationProcess,
    force: bool,
) -> Result<(), String> {
    // A process group contains normal descendants, but intentionally
    // daemonized children can escape with setsid()/double-fork. Preventing
    // that requires an OS sandbox/cgroup outside this runtime module.
    let signal = if force { libc::SIGKILL } else { libc::SIGTERM };
    let result = unsafe { libc::kill(-process.containment.process_group_id, signal) };
    if result == 0 {
        return Ok(());
    }
    let error = std::io::Error::last_os_error();
    if error.raw_os_error() == Some(libc::ESRCH) {
        Ok(())
    } else {
        Err(format!(
            "Failed to signal validation process group: {error}"
        ))
    }
}

#[cfg(all(test, windows))]
fn validation_containment_empty(process: &ActiveValidationProcess) -> Result<bool, String> {
    process.containment.job.is_empty()
}

#[cfg(all(test, not(windows)))]
fn validation_containment_empty(process: &ActiveValidationProcess) -> Result<bool, String> {
    let result = unsafe { libc::kill(-process.containment.process_group_id, 0) };
    if result == 0 {
        return Ok(false);
    }
    let error = std::io::Error::last_os_error();
    match error.raw_os_error() {
        Some(libc::ESRCH) => Ok(true),
        Some(libc::EPERM) => Ok(false),
        _ => Err(format!(
            "Failed to inspect validation process group: {error}"
        )),
    }
}

#[cfg(test)]
fn wait_for_validation_cleanup(
    process: &ActiveValidationProcess,
    status: &mut Option<ExitStatus>,
    deadline: Instant,
) -> Result<bool, String> {
    loop {
        if status.is_none() {
            *status = validation_child_status(process)?;
        }
        if status.is_some() && validation_containment_empty(process)? {
            return Ok(true);
        }
        if Instant::now() >= deadline {
            return Ok(false);
        }
        std::thread::sleep(VALIDATION_POLL_INTERVAL);
    }
}

#[cfg(test)]
fn terminate_validation_process(
    process: &ActiveValidationProcess,
    known_status: Option<ExitStatus>,
) -> Result<ExitStatus, String> {
    let mut status = known_status;
    let mut errors = Vec::new();
    if let Err(error) = terminate_validation_containment(process, false) {
        errors.push(error);
    }
    match wait_for_validation_cleanup(
        process,
        &mut status,
        Instant::now() + VALIDATION_TERMINATION_GRACE,
    ) {
        Ok(true) => return Ok(status.expect("cleanup requires child status")),
        Ok(false) => {}
        Err(error) => errors.push(error),
    }

    if let Err(error) = terminate_validation_containment(process, true) {
        errors.push(error);
    }
    if status.is_none() {
        let kill_result = process
            .child
            .lock()
            .map_err(|_| "The validation process state became unavailable.".to_string())?
            .kill();
        if let Err(error) = kill_result {
            errors.push(format!(
                "Failed to force-stop the validation parent: {error}"
            ));
        }
    }
    match wait_for_validation_cleanup(
        process,
        &mut status,
        Instant::now() + VALIDATION_TERMINATION_GRACE,
    ) {
        Ok(true) => Ok(status.expect("cleanup requires child status")),
        Ok(false) => Err(format!(
            "Validation containment did not become empty within the bounded termination period{}",
            if errors.is_empty() {
                String::new()
            } else {
                format!(": {}", errors.join("; "))
            }
        )),
        Err(error) => {
            errors.push(error);
            Err(format!(
                "Failed to confirm validation cleanup: {}",
                errors.join("; ")
            ))
        }
    }
}

#[cfg(test)]
impl ActiveValidationGuard {
    fn new(process: Arc<ActiveValidationProcess>) -> Self {
        Self {
            process,
            armed: true,
        }
    }

    fn finish(&mut self, known_status: Option<ExitStatus>) -> Result<ExitStatus, String> {
        let result = terminate_validation_process(&self.process, known_status);
        if result.is_ok() {
            clear_active_validation(&self.process);
            self.armed = false;
        }
        result
    }
}

#[cfg(test)]
impl Drop for ActiveValidationGuard {
    fn drop(&mut self) {
        if !self.armed {
            return;
        }
        let _ = terminate_validation_process(&self.process, None);
        clear_active_validation(&self.process);
        self.armed = false;
    }
}

#[cfg(test)]
fn spawn_registered_validation(
    command: &mut Command,
    runner_label: &str,
) -> Result<(ActiveValidationGuard, ChildStdout, ChildStderr), String> {
    #[cfg(windows)]
    let containment = {
        use std::os::windows::process::CommandExt;
        const CREATE_SUSPENDED: u32 = 0x0000_0004;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW | CREATE_SUSPENDED);
        ValidationContainment {
            job: validation_job::Job::new()?,
        }
    };
    #[cfg(not(windows))]
    {
        use std::os::unix::process::CommandExt;
        // setpgid(0, 0) is applied in the child before exec, so ordinary
        // descendants are contained from their first instruction.
        command.process_group(0);
    }

    // Holding the registry lock across spawn and registration closes the
    // shutdown race: shutdown either marks the runtime first (preventing
    // spawn) or waits until this child is visible and then terminates it.
    let mut slot = lock_active_validation()?;
    if VALIDATION_SHUTTING_DOWN.load(Ordering::SeqCst) {
        return Err("Project validation cannot start while the app is shutting down.".to_string());
    }
    if slot.is_some() {
        return Err("Another project validation is already active.".to_string());
    }

    let mut child = command
        .spawn()
        .map_err(|error| format!("Failed to start {runner_label} validation: {error}"))?;

    #[cfg(windows)]
    if let Err(error) = containment.job.assign(&child) {
        // The process is still suspended and therefore cannot have created
        // descendants. Fail closed if Job assignment is unavailable.
        let _ = child.kill();
        let _ = child.wait();
        return Err(error);
    }
    #[cfg(not(windows))]
    let containment = ValidationContainment {
        process_group_id: child.id() as i32,
    };

    let stdout = match child.stdout.take() {
        Some(stdout) => stdout,
        None => {
            let process = ActiveValidationProcess {
                child: Mutex::new(child),
                containment,
            };
            let _ = terminate_validation_process(&process, None);
            return Err(format!(
                "Failed to capture {runner_label} validation stdout."
            ));
        }
    };
    let stderr = match child.stderr.take() {
        Some(stderr) => stderr,
        None => {
            let process = ActiveValidationProcess {
                child: Mutex::new(child),
                containment,
            };
            let _ = terminate_validation_process(&process, None);
            return Err(format!(
                "Failed to capture {runner_label} validation stderr."
            ));
        }
    };

    let process = Arc::new(ActiveValidationProcess {
        child: Mutex::new(child),
        containment,
    });
    *slot = Some(process.clone());
    drop(slot);
    Ok((ActiveValidationGuard::new(process), stdout, stderr))
}

#[cfg(all(test, windows))]
fn resume_registered_validation(process: &ActiveValidationProcess) -> Result<(), String> {
    let child = process
        .child
        .lock()
        .map_err(|_| "The validation process state became unavailable.".to_string())?;
    process.containment.job.resume(&child)
}

#[cfg(all(test, not(windows)))]
fn resume_registered_validation(_process: &ActiveValidationProcess) -> Result<(), String> {
    Ok(())
}

#[cfg(test)]
fn validation_duration_ms(started: Instant) -> u64 {
    started.elapsed().as_millis().try_into().unwrap_or(u64::MAX)
}

#[cfg(test)]
fn run_selected_coding_agent_validation(
    root: &Path,
    selected: &CodingAgentValidationTask,
    stop_flag: &AtomicBool,
    observer: Option<&dyn Fn(CodingAgentValidationOutput)>,
    timeout: Duration,
) -> Result<CodingAgentValidationResult, String> {
    let started = Instant::now();
    if stop_flag.load(Ordering::SeqCst) {
        return Ok(CodingAgentValidationResult {
            task: selected.task.clone(),
            runner: selected.runner.clone(),
            success: false,
            code: None,
            timed_out: false,
            stopped: true,
            duration_ms: validation_duration_ms(started),
            stdout: String::new(),
            stderr: String::new(),
            output_truncated: false,
            message: "Project validation stopped before it started.".to_string(),
        });
    }

    let runner = project_runner(root)?;
    if runner.label() != selected.runner {
        return Err("The selected validation runner is no longer available.".to_string());
    }
    let args = validation_task_args(runner, selected.kind)?;
    let mut command = Command::new(runner.executable());
    command
        .args(args)
        .current_dir(root)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    apply_sanitized_environment(&mut command);

    let (mut validation, stdout, stderr) =
        spawn_registered_validation(&mut command, runner.label())?;
    if stop_flag.load(Ordering::SeqCst) || VALIDATION_SHUTTING_DOWN.load(Ordering::SeqCst) {
        let status = validation.finish(None)?;
        return Ok(CodingAgentValidationResult {
            task: selected.task.clone(),
            runner: selected.runner.clone(),
            success: false,
            code: status.code(),
            timed_out: false,
            stopped: true,
            duration_ms: validation_duration_ms(started),
            stdout: String::new(),
            stderr: String::new(),
            output_truncated: false,
            message: "Project validation stopped before it started.".to_string(),
        });
    }
    resume_registered_validation(&validation.process)?;
    let stdout_captured_bytes = Arc::new(AtomicUsize::new(0));
    let stderr_captured_bytes = Arc::new(AtomicUsize::new(0));
    let output_truncated = Arc::new(AtomicBool::new(false));
    let (output_event_tx, output_event_rx) = mpsc::channel();
    let (stdout_tx, stdout_rx) = mpsc::channel();
    let stdout_thread = {
        let captured_bytes = stdout_captured_bytes;
        let output_truncated = output_truncated.clone();
        let output_event_tx = output_event_tx.clone();
        std::thread::spawn(move || {
            let output = capture_validation_output(
                stdout,
                "stdout",
                captured_bytes,
                CODING_AGENT_VALIDATION_STDOUT_BYTES,
                output_truncated,
                output_event_tx,
            );
            let _ = stdout_tx.send(output);
        })
    };
    let (stderr_tx, stderr_rx) = mpsc::channel();
    let stderr_thread = {
        let captured_bytes = stderr_captured_bytes;
        let output_truncated = output_truncated.clone();
        std::thread::spawn(move || {
            let output = capture_validation_output(
                stderr,
                "stderr",
                captured_bytes,
                CODING_AGENT_VALIDATION_STDERR_BYTES,
                output_truncated,
                output_event_tx,
            );
            let _ = stderr_tx.send(output);
        })
    };

    let mut timed_out = false;
    let mut stopped = false;
    let status = loop {
        emit_validation_output_events(&output_event_rx, observer);
        if stop_flag.load(Ordering::SeqCst) || VALIDATION_SHUTTING_DOWN.load(Ordering::SeqCst) {
            stopped = true;
            break validation.finish(None);
        }
        if started.elapsed() >= timeout {
            timed_out = true;
            break validation.finish(None);
        }
        match validation_child_status(&validation.process) {
            Ok(Some(status)) => break validation.finish(Some(status)),
            Ok(None) => std::thread::sleep(VALIDATION_POLL_INTERVAL),
            Err(error) => {
                let termination = validation.finish(None);
                break match termination {
                    Ok(_) => Err(error),
                    Err(termination_error) => {
                        Err(format!("{error}; additionally, {termination_error}"))
                    }
                };
            }
        }
    };

    let (status, terminal_error) = match status {
        Ok(status) => (Some(status), None),
        Err(error) => (None, Some(error)),
    };
    // Drop the registry guard before draining. On an error its Drop retries
    // cleanup and, on Windows, closes the kill-on-close Job handle.
    drop(validation);
    // Descendants can accidentally retain inherited pipe handles even after
    // the selected command exits. Bound the final drain as well as execution.
    let drain_deadline = Instant::now() + VALIDATION_OUTPUT_DRAIN_TIMEOUT;
    let stdout = stdout_rx.recv_timeout(drain_deadline.saturating_duration_since(Instant::now()));
    let stderr = stderr_rx.recv_timeout(drain_deadline.saturating_duration_since(Instant::now()));
    emit_validation_output_events(&output_event_rx, observer);
    let reader_error = if stdout.is_err() || stderr.is_err() {
        Some(
            "Validation output readers did not stop after process containment was terminated."
                .to_string(),
        )
    } else {
        None
    };
    if stdout.is_ok() {
        let _ = stdout_thread.join();
    }
    if stderr.is_ok() {
        let _ = stderr_thread.join();
    }
    if let Some(error) = terminal_error {
        return Err(match reader_error {
            Some(reader_error) => format!("{error}; additionally, {reader_error}"),
            None => error,
        });
    }
    if let Some(error) = reader_error {
        return Err(error);
    }
    let stdout = String::from_utf8_lossy(&stdout.expect("successful reader result checked above"))
        .into_owned();
    let stderr = String::from_utf8_lossy(&stderr.expect("successful reader result checked above"))
        .into_owned();
    let status = status.expect("terminal error checked above");
    let success = status.success() && !timed_out && !stopped;
    let code = status.code();
    let message = if stopped {
        "Project validation stopped.".to_string()
    } else if timed_out {
        format!(
            "Project validation timed out after {} seconds.",
            timeout.as_secs()
        )
    } else if success {
        "Project validation passed.".to_string()
    } else {
        format!(
            "Project validation exited with {}.",
            code.map(|code| format!("code {code}"))
                .unwrap_or_else(|| "no exit code".to_string())
        )
    };

    Ok(CodingAgentValidationResult {
        task: selected.task.clone(),
        runner: selected.runner.clone(),
        success,
        code,
        timed_out,
        stopped,
        duration_ms: validation_duration_ms(started),
        stdout,
        stderr,
        output_truncated: output_truncated.load(Ordering::Relaxed),
        message,
    })
}

/// Runs one opaque task returned by
/// [`detect_coding_agent_validation_tasks`]. The task is revalidated against
/// the current manifest before launch. This intentionally bypasses the Code
/// workspace queue because the calling coding job already owns that lease.
pub(crate) fn run_coding_agent_validation_task(
    folder_path: &str,
    selected: &CodingAgentValidationTask,
    stop_flag: &AtomicBool,
    observer: Option<&dyn Fn(CodingAgentValidationOutput)>,
) -> Result<CodingAgentValidationResult, String> {
    let root = canonical_project_folder(folder_path)?;
    let plan = validation_plan_for_root(&root)?;
    if !plan.tasks.iter().any(|candidate| candidate == selected) {
        return Err(format!(
            "The selected '{}' validation task is no longer available.",
            selected.task
        ));
    }
    let relay = |output: crate::code_sandbox::SandboxOutput| {
        if let Some(observer) = observer {
            observer(CodingAgentValidationOutput {
                stream: output.stream,
                chunk: output.chunk,
            });
        }
    };
    let result = crate::code_sandbox::run_validation(
        &root,
        &selected.runner,
        &selected.task,
        stop_flag,
        Some(&relay),
    )?;
    Ok(CodingAgentValidationResult {
        task: result.task,
        runner: result.runner,
        success: result.success,
        code: result.code,
        timed_out: result.timed_out,
        stopped: result.stopped,
        duration_ms: result.duration_ms,
        stdout: result.stdout,
        stderr: result.stderr,
        output_truncated: result.output_truncated,
        message: result.message,
    })
}

fn stream_output<R: Read + Send + 'static>(
    mut reader: R,
    app: AppHandle,
    run_id: String,
    task: String,
    stream: &'static str,
    emitted_bytes: Arc<AtomicUsize>,
) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        let mut buffer = [0_u8; OUTPUT_CHUNK_BYTES];
        loop {
            let count = match reader.read(&mut buffer) {
                Ok(0) => break,
                Ok(count) => count,
                Err(_) => break,
            };
            let granted = reserve_output_bytes(&emitted_bytes, count);
            if granted == 0 {
                // Keep draining the pipe after the UI output budget is
                // exhausted. Otherwise a chatty child can fill the OS pipe
                // buffer and deadlock while the task runner waits for exit.
                continue;
            }
            let chunk = String::from_utf8_lossy(&buffer[..granted]).into_owned();
            let _ = app.emit(
                OUTPUT_EVENT,
                CodeTaskOutputEvent {
                    run_id: run_id.clone(),
                    task: task.clone(),
                    stream: stream.to_string(),
                    chunk,
                },
            );
            // Any bytes beyond the shared per-run budget are intentionally
            // discarded, but the reader remains alive to drain the pipe.
        }
    })
}

fn clear_active_task(run_id: &str) -> bool {
    if let Ok(mut slot) = lock_active_task() {
        if slot.as_ref().map(|active| active.run_id.as_str()) == Some(run_id) {
            *slot = None;
            return true;
        }
    }
    false
}

fn monitor_child(
    app: AppHandle,
    run_id: String,
    task: String,
    child: Arc<Mutex<Child>>,
    stop_requested: Arc<AtomicBool>,
    output_threads: Vec<std::thread::JoinHandle<()>>,
    queue_ticket: String,
    coordinator: WorkCoordinator,
) {
    std::thread::spawn(move || {
        let result = loop {
            let status = match child.lock() {
                Ok(mut child) => child.try_wait(),
                Err(_) => {
                    break Err("The project task process state became unavailable.".to_string());
                }
            };
            match status {
                Ok(Some(status)) => break Ok(status),
                Ok(None) => std::thread::sleep(Duration::from_millis(100)),
                Err(error) => break Err(format!("Failed to monitor the project task: {error}")),
            }
        };

        if result.is_ok() {
            // The child's pipe handles close after a confirmed exit. Wait for
            // both readers to drain so output cannot arrive after the terminal
            // event during the normal path.
            for thread in output_threads {
                let _ = thread.join();
            }
        } else {
            // A monitor/mutex error does not prove the child exited. Do not
            // block forever waiting for its still-open pipes; make a best-
            // effort tree termination and detach the readers. The frontend
            // ignores later chunks after seeing this run's terminal event.
            let _ = terminate_process_tree(&child);
        }

        let stopped = stop_requested.load(Ordering::SeqCst);
        let event = match result {
            Ok(status) => CodeTaskExitEvent {
                run_id: run_id.clone(),
                task: task.clone(),
                success: status.success() && !stopped,
                code: status.code(),
                stopped,
                message: if stopped {
                    "Project task stopped.".to_string()
                } else if status.success() {
                    "Project task completed.".to_string()
                } else {
                    format!(
                        "Project task exited with {}.",
                        status
                            .code()
                            .map(|code| format!("code {code}"))
                            .unwrap_or_else(|| "no exit code".to_string())
                    )
                },
            },
            Err(message) => CodeTaskExitEvent {
                run_id: run_id.clone(),
                task: task.clone(),
                success: false,
                code: None,
                stopped,
                message,
            },
        };
        if stopped {
            finish_active_preview(
                &app,
                &run_id,
                PREVIEW_STATE_STOPPED,
                "Local preview stopped.",
            );
        } else if event.success {
            finish_active_preview(
                &app,
                &run_id,
                PREVIEW_STATE_STOPPED,
                "Local preview stopped because the development task completed.",
            );
        } else {
            finish_active_preview(
                &app,
                &run_id,
                PREVIEW_STATE_FAILED,
                format!("Local preview ended: {}", event.message),
            );
        }
        clear_active_task(&run_id);
        let _ = app.emit(EXIT_EVENT, event);
        let _ = complete_with_event(&app, &coordinator, &queue_ticket);
    });
}

#[tauri::command]
pub fn run_code_project_task(
    folder_path: String,
    task: String,
    state: State<AppState>,
    app: AppHandle,
) -> Result<CodeTaskStart, String> {
    let root = canonical_project_folder(&folder_path)?;
    let allowed_task = AllowedTask::parse(&task)?;
    ensure_task_is_available(&root, allowed_task)?;
    let runner = project_runner(&root)?;
    let mut runner_args = runner
        .args(allowed_task)?
        .into_iter()
        .map(str::to_string)
        .collect::<Vec<_>>();
    let preview_cli_style = if allowed_task == AllowedTask::Dev {
        let style = dev_server_cli_style(&root);
        (style != DevServerCliStyle::Unsupported).then_some(style)
    } else {
        None
    };

    let run_id = uuid::Uuid::new_v4().to_string();
    let task_name = allowed_task.as_str().to_string();
    let canonical_folder = root.to_string_lossy().into_owned();
    let queue_ticket = format!("code-runtime:{run_id}");
    let coordinator = state.work_queue.clone();
    let stop_requested = Arc::new(AtomicBool::new(false));
    let mut slot = lock_active_task()?;
    if let Some(active) = slot.as_ref() {
        return Err(format!(
            "The '{}' project task is already active.",
            active.task
        ));
    }

    let (preview, preview_port_reservation, preview_port) = if let Some(style) = preview_cli_style {
        let (port, reservation) = reserve_preview_port()?;
        append_dev_server_arguments(&mut runner_args, style, port);
        (
            Some(new_code_task_preview(&run_id, &canonical_folder, port)),
            Some(reservation),
            Some(port),
        )
    } else {
        (None, None, None)
    };

    enqueue_with_event(
        &app,
        &coordinator,
        queue_ticket.clone(),
        "code",
        "code-workspace",
        "Code workspace",
        format!("{task_name}: {canonical_folder}"),
    )?;
    *slot = Some(ActiveTask {
        run_id: run_id.clone(),
        task: task_name.clone(),
        folder_path: canonical_folder.clone(),
        started_at_ms: None,
        child: None,
        stop_requested: stop_requested.clone(),
        queue_ticket: queue_ticket.clone(),
        coordinator: coordinator.clone(),
        preview: preview.clone(),
        preview_port_reservation,
    });
    drop(slot);
    if let Some(preview) = preview.as_ref() {
        emit_preview(&app, preview);
    }

    let thread_app = app.clone();
    let thread_run_id = run_id.clone();
    let thread_task_name = task_name.clone();
    let thread_queue_ticket = queue_ticket.clone();
    let thread_preview = preview.clone();
    let spawn_result = std::thread::Builder::new()
        .name(format!("code-task-{task_name}"))
        .spawn(move || {
            match coordinator.wait_for_turn(&thread_queue_ticket, None) {
                Ok(WaitForTurnOutcome::Acquired) => {}
                Ok(WaitForTurnOutcome::Cancelled) => {
                    emit_snapshot(&thread_app, &coordinator);
                    finish_active_preview(
                        &thread_app,
                        &thread_run_id,
                        PREVIEW_STATE_STOPPED,
                        "Local preview cancelled while waiting to start.",
                    );
                    if clear_active_task(&thread_run_id) {
                        let _ = thread_app.emit(
                            EXIT_EVENT,
                            CodeTaskExitEvent {
                                run_id: thread_run_id,
                                task: thread_task_name,
                                success: false,
                                code: None,
                                stopped: true,
                                message: "Project task cancelled while waiting.".to_string(),
                            },
                        );
                    }
                    return;
                }
                Err(message) => {
                    let _ = cancel_with_event(&thread_app, &coordinator, &thread_queue_ticket);
                    finish_active_preview(
                        &thread_app,
                        &thread_run_id,
                        PREVIEW_STATE_FAILED,
                        format!("Local preview could not start: {message}"),
                    );
                    if clear_active_task(&thread_run_id) {
                        let _ = thread_app.emit(
                            EXIT_EVENT,
                            CodeTaskExitEvent {
                                run_id: thread_run_id,
                                task: thread_task_name,
                                success: false,
                                code: None,
                                stopped: false,
                                message,
                            },
                        );
                    }
                    return;
                }
            }

            let mut command = Command::new(runner.executable());
            command
                .args(runner_args)
                .current_dir(&root)
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped());
            apply_sanitized_environment(&mut command);
            if let Some(port) = preview_port {
                configure_dev_server_environment(&mut command, port);
            }

            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                const CREATE_NO_WINDOW: u32 = 0x0800_0000;
                command.creation_flags(CREATE_NO_WINDOW);
            }
            #[cfg(unix)]
            {
                use std::os::unix::process::CommandExt;
                command.process_group(0);
            }

            // Keep the active-task lock across the process transition. A stop
            // request can therefore either cancel a childless queued task or
            // terminate a fully registered child, but can never slip between
            // the cancellation check and process registration.
            let mut slot = match lock_active_task() {
                Ok(slot) => slot,
                Err(message) => {
                    let _ = complete_with_event(&thread_app, &coordinator, &thread_queue_ticket);
                    if let Some(mut preview) = thread_preview.clone() {
                        finish_preview_state(
                            &mut preview,
                            PREVIEW_STATE_FAILED,
                            format!("Local preview could not start: {message}"),
                        );
                        emit_preview(&thread_app, &preview);
                    }
                    let _ = thread_app.emit(
                        EXIT_EVENT,
                        CodeTaskExitEvent {
                            run_id: thread_run_id,
                            task: thread_task_name,
                            success: false,
                            code: None,
                            stopped: false,
                            message,
                        },
                    );
                    return;
                }
            };
            let can_start = slot.as_ref().is_some_and(|active| {
                active.run_id == thread_run_id && !active.stop_requested.load(Ordering::SeqCst)
            });
            if !can_start {
                drop(slot);
                if coordinator.contains(&thread_queue_ticket).unwrap_or(false) {
                    let _ = cancel_with_event(&thread_app, &coordinator, &thread_queue_ticket);
                }
                return;
            }

            let preview_port_reservation = slot
                .as_mut()
                .and_then(|active| active.preview_port_reservation.take());
            if preview_port.is_some() && preview_port_reservation.is_none() {
                let message =
                    "The reserved local preview port became unavailable before launch.".to_string();
                let terminal_preview = finish_preview_in_slot(
                    &mut slot,
                    &thread_run_id,
                    PREVIEW_STATE_FAILED,
                    &message,
                );
                *slot = None;
                drop(slot);
                if let Some(preview) = terminal_preview {
                    emit_preview(&thread_app, &preview);
                }
                let _ = thread_app.emit(
                    EXIT_EVENT,
                    CodeTaskExitEvent {
                        run_id: thread_run_id,
                        task: thread_task_name,
                        success: false,
                        code: None,
                        stopped: false,
                        message,
                    },
                );
                let _ = complete_with_event(&thread_app, &coordinator, &thread_queue_ticket);
                return;
            }
            // Keep the port bound until the last possible moment, then release
            // it so the child can claim exactly the advertised address.
            drop(preview_port_reservation);
            let mut child = match command.spawn() {
                Ok(child) => child,
                Err(error) => {
                    let message = format!("Failed to start {}: {error}", runner.label());
                    let terminal_preview = finish_preview_in_slot(
                        &mut slot,
                        &thread_run_id,
                        PREVIEW_STATE_FAILED,
                        format!("Local preview could not start: {message}"),
                    );
                    *slot = None;
                    drop(slot);
                    if let Some(preview) = terminal_preview {
                        emit_preview(&thread_app, &preview);
                    }
                    let _ = thread_app.emit(
                        EXIT_EVENT,
                        CodeTaskExitEvent {
                            run_id: thread_run_id,
                            task: thread_task_name,
                            success: false,
                            code: None,
                            stopped: false,
                            message,
                        },
                    );
                    let _ = complete_with_event(&thread_app, &coordinator, &thread_queue_ticket);
                    return;
                }
            };
            let stdout = match child.stdout.take() {
                Some(stdout) => stdout,
                None => {
                    let _ = child.kill();
                    let _ = child.wait();
                    let message = format!("Failed to capture {} stdout.", runner.label());
                    let terminal_preview = finish_preview_in_slot(
                        &mut slot,
                        &thread_run_id,
                        PREVIEW_STATE_FAILED,
                        format!("Local preview could not start: {message}"),
                    );
                    *slot = None;
                    drop(slot);
                    if let Some(preview) = terminal_preview {
                        emit_preview(&thread_app, &preview);
                    }
                    let _ = thread_app.emit(
                        EXIT_EVENT,
                        CodeTaskExitEvent {
                            run_id: thread_run_id,
                            task: thread_task_name,
                            success: false,
                            code: None,
                            stopped: false,
                            message,
                        },
                    );
                    let _ = complete_with_event(&thread_app, &coordinator, &thread_queue_ticket);
                    return;
                }
            };
            let stderr = match child.stderr.take() {
                Some(stderr) => stderr,
                None => {
                    let _ = child.kill();
                    let _ = child.wait();
                    let message = format!("Failed to capture {} stderr.", runner.label());
                    let terminal_preview = finish_preview_in_slot(
                        &mut slot,
                        &thread_run_id,
                        PREVIEW_STATE_FAILED,
                        format!("Local preview could not start: {message}"),
                    );
                    *slot = None;
                    drop(slot);
                    if let Some(preview) = terminal_preview {
                        emit_preview(&thread_app, &preview);
                    }
                    let _ = thread_app.emit(
                        EXIT_EVENT,
                        CodeTaskExitEvent {
                            run_id: thread_run_id,
                            task: thread_task_name,
                            success: false,
                            code: None,
                            stopped: false,
                            message,
                        },
                    );
                    let _ = complete_with_event(&thread_app, &coordinator, &thread_queue_ticket);
                    return;
                }
            };
            let child = Arc::new(Mutex::new(child));
            if let Some(active) = slot.as_mut() {
                active.started_at_ms = Some(now_ms());
                active.child = Some(child.clone());
            }
            drop(slot);

            if let Some(preview) = thread_preview.as_ref() {
                spawn_preview_probe(
                    thread_app.clone(),
                    thread_run_id.clone(),
                    preview.url.clone(),
                );
            }

            let emitted_bytes = Arc::new(AtomicUsize::new(0));
            let stdout_thread = stream_output(
                stdout,
                thread_app.clone(),
                thread_run_id.clone(),
                thread_task_name.clone(),
                "stdout",
                emitted_bytes.clone(),
            );
            let stderr_thread = stream_output(
                stderr,
                thread_app.clone(),
                thread_run_id.clone(),
                thread_task_name.clone(),
                "stderr",
                emitted_bytes,
            );
            monitor_child(
                thread_app,
                thread_run_id,
                thread_task_name,
                child,
                stop_requested,
                vec![stdout_thread, stderr_thread],
                thread_queue_ticket,
                coordinator,
            );
        });

    if let Err(error) = spawn_result {
        finish_active_preview(
            &app,
            &run_id,
            PREVIEW_STATE_FAILED,
            format!("Local preview worker could not start: {error}"),
        );
        clear_active_task(&run_id);
        let _ = cancel_with_event(&app, &state.work_queue, &queue_ticket);
        return Err(format!("Failed to start the project task worker: {error}"));
    }

    Ok(CodeTaskStart {
        run_id,
        task: task_name,
        folder_path: canonical_folder,
        preview,
    })
}

#[tauri::command]
pub fn get_code_project_task_status() -> Result<CodeTaskStatus, String> {
    let slot = lock_active_task()?;
    Ok(match slot.as_ref() {
        Some(active) => CodeTaskStatus {
            active: true,
            stopping: active.stop_requested.load(Ordering::SeqCst),
            run_id: Some(active.run_id.clone()),
            task: Some(active.task.clone()),
            folder_path: Some(active.folder_path.clone()),
            started_at_ms: active.started_at_ms,
            preview: active.preview.clone(),
        },
        None => CodeTaskStatus {
            active: false,
            stopping: false,
            run_id: None,
            task: None,
            folder_path: None,
            started_at_ms: None,
            preview: None,
        },
    })
}

#[cfg(windows)]
fn terminate_process_tree(child: &Arc<Mutex<Child>>) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let process_id = child
        .lock()
        .map_err(|_| "The project task process state is unavailable.".to_string())?
        .id();
    let status = Command::new("taskkill.exe")
        .args(["/PID", &process_id.to_string(), "/T", "/F"])
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    match status {
        Ok(status) if status.success() => Ok(()),
        _ => child
            .lock()
            .map_err(|_| "The project task process state is unavailable.".to_string())?
            .kill()
            .map_err(|error| format!("Failed to stop the project task: {error}")),
    }
}

#[cfg(not(windows))]
fn terminate_process_tree(child: &Arc<Mutex<Child>>) -> Result<(), String> {
    let process_id = child
        .lock()
        .map_err(|_| "The project task process state is unavailable.".to_string())?
        .id() as i32;
    let killed_group = unsafe { libc::kill(-process_id, libc::SIGTERM) } == 0;
    if killed_group {
        Ok(())
    } else {
        child
            .lock()
            .map_err(|_| "The project task process state is unavailable.".to_string())?
            .kill()
            .map_err(|error| format!("Failed to stop the project task: {error}"))
    }
}

pub fn stop_active_task_for_shutdown() {
    let Ok(mut slot) = lock_active_task() else {
        return;
    };
    let Some(active) = slot.as_ref().cloned() else {
        return;
    };
    active.stop_requested.store(true, Ordering::SeqCst);
    if let Some(child) = active.child.as_ref() {
        drop(slot);
        let _ = terminate_process_tree(child);
    } else {
        // A queued task has no OS process to terminate. Remove its reservation
        // so its waiter wakes instead of starting during application shutdown.
        let _ = active.coordinator.cancel(&active.queue_ticket);
        let _ = finish_preview_in_slot(
            &mut slot,
            &active.run_id,
            PREVIEW_STATE_STOPPED,
            "Local preview stopped during application shutdown.",
        );
        *slot = None;
    }
}

#[tauri::command]
pub fn stop_code_project_task(app: AppHandle) -> Result<CodeTaskStatus, String> {
    let (active, cancelled_while_queued, terminal_preview) = {
        let mut slot = lock_active_task()?;
        let active = slot
            .as_ref()
            .cloned()
            .ok_or_else(|| "No project task is active.".to_string())?;
        active.stop_requested.store(true, Ordering::SeqCst);
        if active.child.is_none() {
            // Keep ACTIVE_TASK locked while cancelling. The queue worker must
            // take this same lock before spawning, so it cannot race from
            // "queued" to an untracked running process underneath Stop.
            let _ = cancel_with_event(&app, &active.coordinator, &active.queue_ticket);
            let terminal_preview = finish_preview_in_slot(
                &mut slot,
                &active.run_id,
                PREVIEW_STATE_STOPPED,
                "Local preview cancelled while waiting to start.",
            );
            *slot = None;
            (active, true, terminal_preview)
        } else {
            (active, false, None)
        }
    };

    if cancelled_while_queued {
        if let Some(preview) = terminal_preview {
            emit_preview(&app, &preview);
        }
        let _ = app.emit(
            EXIT_EVENT,
            CodeTaskExitEvent {
                run_id: active.run_id,
                task: active.task,
                success: false,
                code: None,
                stopped: true,
                message: "Project task cancelled while waiting.".to_string(),
            },
        );
        return get_code_project_task_status();
    }

    let child = active
        .child
        .as_ref()
        .ok_or_else(|| "The project task process is unavailable.".to_string())?;
    let kill_result = terminate_process_tree(child);
    if let Err(error) = kill_result {
        // The monitor may have observed a natural exit between the status
        // check and this kill request. Do not report that benign race as a
        // stop failure when the active slot has already cleared.
        if lock_active_task()?.is_some() {
            return Err(format!("Failed to stop the project task: {error}"));
        }
    }
    get_code_project_task_status()
}

#[cfg(test)]
mod tests {
    use super::*;

    static ACTIVE_TASK_TEST_LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    static VALIDATION_EXECUTION_TEST_LOCK: OnceLock<Mutex<()>> = OnceLock::new();

    fn lock_active_task_test() -> MutexGuard<'static, ()> {
        ACTIVE_TASK_TEST_LOCK
            .get_or_init(|| Mutex::new(()))
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn lock_validation_execution_test() -> MutexGuard<'static, ()> {
        VALIDATION_EXECUTION_TEST_LOCK
            .get_or_init(|| Mutex::new(()))
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn test_project(package_json: &str) -> PathBuf {
        let root =
            std::env::temp_dir().join(format!("greencube-code-runtime-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).expect("create test project");
        std::fs::write(root.join("package.json"), package_json).expect("write package.json");
        root.canonicalize().expect("canonicalize test project")
    }

    #[test]
    fn task_allowlist_rejects_arbitrary_commands() {
        assert_eq!(AllowedTask::parse("install").unwrap(), AllowedTask::Install);
        assert_eq!(AllowedTask::parse("dev").unwrap(), AllowedTask::Dev);
        assert_eq!(AllowedTask::parse("build").unwrap(), AllowedTask::Build);
        assert_eq!(AllowedTask::parse("test").unwrap(), AllowedTask::Test);
        assert!(AllowedTask::parse("start").is_err());
        assert!(AllowedTask::parse("npm run dangerous").is_err());
        assert!(AllowedTask::parse("build -- --watch").is_err());
    }

    #[test]
    fn preview_configuration_is_limited_to_recognized_dev_servers() {
        let vite = test_project(r#"{"scripts":{"dev":"vite"}}"#);
        assert_eq!(dev_server_cli_style(&vite), DevServerCliStyle::HostAndPort);
        let mut arguments = PackageManager::Npm
            .args(AllowedTask::Dev)
            .into_iter()
            .map(str::to_string)
            .collect();
        append_dev_server_arguments(&mut arguments, DevServerCliStyle::HostAndPort, 43123);
        assert_eq!(
            &arguments[arguments.len() - 5..],
            ["--", "--host", "127.0.0.1", "--port", "43123"]
        );

        let next = test_project(r#"{"scripts":{"dev":"next dev"}}"#);
        assert_eq!(
            dev_server_cli_style(&next),
            DevServerCliStyle::HostnameAndPort
        );
        let react_scripts = test_project(r#"{"scripts":{"dev":"react-scripts start"}}"#);
        assert_eq!(
            dev_server_cli_style(&react_scripts),
            DevServerCliStyle::EnvironmentOnly
        );
        let unknown = test_project(r#"{"scripts":{"dev":"vitest --watch"}}"#);
        assert_eq!(
            dev_server_cli_style(&unknown),
            DevServerCliStyle::Unsupported,
            "tool names that merely contain 'vite' must not advertise a preview"
        );

        for root in [vite, next, react_scripts, unknown] {
            std::fs::remove_dir_all(root).expect("remove preview test project");
        }
    }

    #[test]
    fn preview_port_stays_reserved_until_the_worker_releases_it() {
        let (port, reservation) = reserve_preview_port().expect("reserve preview port");
        assert!(
            TcpListener::bind((Ipv4Addr::LOCALHOST, port)).is_err(),
            "another process must not be able to claim a queued preview port"
        );
        drop(reservation);
        TcpListener::bind((Ipv4Addr::LOCALHOST, port))
            .expect("released preview port should become available");
    }

    #[test]
    fn preview_updates_are_run_scoped_and_cannot_overwrite_a_terminal_state() {
        let _test_guard = lock_active_task_test();
        let run_id = "current-preview-run";
        {
            let mut slot = lock_active_task().expect("lock active task");
            *slot = Some(ActiveTask {
                run_id: run_id.to_string(),
                task: "dev".to_string(),
                folder_path: "C:\\preview-project".to_string(),
                started_at_ms: None,
                child: None,
                stop_requested: Arc::new(AtomicBool::new(false)),
                queue_ticket: "preview-test-ticket".to_string(),
                coordinator: WorkCoordinator::new(),
                preview: Some(new_code_task_preview(run_id, "C:\\preview-project", 43124)),
                preview_port_reservation: None,
            });
        }

        let stale = update_starting_preview(
            "stale-preview-run",
            PREVIEW_STATE_READY,
            Some(200),
            Some("Wrong run".to_string()),
            "must not apply",
        );
        let ready = update_starting_preview(
            run_id,
            PREVIEW_STATE_READY,
            Some(200),
            Some("Preview title".to_string()),
            "ready",
        );
        let late_probe = update_starting_preview(
            run_id,
            PREVIEW_STATE_FAILED,
            None,
            None,
            "late probe must not apply",
        );
        let stored = {
            let mut slot = lock_active_task().expect("lock active task for cleanup");
            let stored = slot
                .as_ref()
                .and_then(|active| active.preview.clone())
                .expect("stored preview");
            *slot = None;
            stored
        };

        assert!(stale.is_none());
        assert_eq!(
            ready.as_ref().map(|preview| preview.state.as_str()),
            Some(PREVIEW_STATE_READY)
        );
        assert!(late_probe.is_none());
        assert_eq!(stored.state, PREVIEW_STATE_READY);
        assert_eq!(stored.revision, 1);
        assert_eq!(stored.http_status, Some(200));
        assert_eq!(stored.document_title.as_deref(), Some("Preview title"));
    }

    #[test]
    fn terminal_preview_keeps_last_verified_document_metadata() {
        let mut preview = new_code_task_preview("run", "C:\\preview-project", 43125);
        replace_preview_state(
            &mut preview,
            PREVIEW_STATE_READY,
            Some(200),
            Some("Project preview".to_string()),
            "ready",
        );
        finish_preview_state(&mut preview, PREVIEW_STATE_STOPPED, "stopped");

        assert_eq!(preview.state, PREVIEW_STATE_STOPPED);
        assert_eq!(preview.revision, 2);
        assert_eq!(preview.http_status, Some(200));
        assert_eq!(preview.document_title.as_deref(), Some("Project preview"));
    }

    #[test]
    fn preview_document_title_is_normalized_and_bounded() {
        let oversized = "word ".repeat(100);
        let html = format!("<html><head><title>  Hello\n {oversized} </title></head></html>");
        let title = preview_document_title(&html).expect("document title");
        assert!(title.starts_with("Hello word"));
        assert!(!title.contains('\n'));
        assert_eq!(title.chars().count(), 160);
        assert_eq!(preview_document_title("<html></html>"), None);
    }

    #[test]
    fn inspection_exposes_all_scripts_but_only_allows_known_tasks() {
        let root = test_project(
            r#"{
                "name": "sample",
                "scripts": {
                    "dev": "vite",
                    "build": "vite build",
                    "deploy": "upload-everything"
                }
            }"#,
        );
        let inspected = inspect_project(&root).expect("inspect project");
        assert_eq!(inspected.package_name.as_deref(), Some("sample"));
        assert_eq!(inspected.available_tasks, vec!["install", "dev", "build"]);
        assert_eq!(inspected.scripts.len(), 3);
        assert!(inspected
            .scripts
            .iter()
            .find(|script| script.name == "deploy")
            .is_some_and(|script| !script.runnable));
        std::fs::remove_dir_all(&root).expect("remove test project");
    }

    #[test]
    fn inspection_honors_declared_package_manager() {
        let root = test_project(
            r#"{
                "name": "sample",
                "packageManager": "pnpm@9.15.0",
                "scripts": {"build": "vite build"}
            }"#,
        );
        let inspected = inspect_project(&root).expect("inspect project");
        assert_eq!(inspected.package_manager, "pnpm");
        assert_eq!(
            PackageManager::Pnpm.args(AllowedTask::Install),
            vec!["install", "--ignore-scripts"]
        );
        std::fs::remove_dir_all(&root).expect("remove test project");
    }

    #[test]
    fn missing_allowlisted_script_cannot_run() {
        let root = test_project(r#"{"scripts":{"dev":"vite"}}"#);
        assert!(ensure_task_is_available(&root, AllowedTask::Dev).is_ok());
        assert!(ensure_task_is_available(&root, AllowedTask::Build).is_err());
        assert!(ensure_task_is_available(&root, AllowedTask::Install).is_ok());
        std::fs::remove_dir_all(&root).expect("remove test project");
    }

    #[test]
    fn output_budget_is_atomic_and_bounded() {
        let counter = AtomicUsize::new(MAX_OUTPUT_BYTES - 2);
        assert_eq!(reserve_output_bytes(&counter, 10), 2);
        assert_eq!(reserve_output_bytes(&counter, 10), 0);
        assert_eq!(counter.load(Ordering::Relaxed), MAX_OUTPUT_BYTES);

        let validation_counter = AtomicUsize::new(7);
        assert_eq!(
            reserve_output_bytes_with_limit(&validation_counter, 10, 9),
            2
        );
        assert_eq!(
            reserve_output_bytes_with_limit(&validation_counter, 1, 9),
            0
        );
        assert_eq!(validation_counter.load(Ordering::Relaxed), 9);
    }

    #[test]
    fn coding_agent_validation_reserves_a_separate_stderr_budget() {
        let truncated = Arc::new(AtomicBool::new(false));
        let (event_tx, _event_rx) = mpsc::channel();
        let stdout = capture_validation_output(
            std::io::Cursor::new(vec![
                b'o';
                CODING_AGENT_VALIDATION_STDOUT_BYTES
                    + OUTPUT_CHUNK_BYTES
            ]),
            "stdout",
            Arc::new(AtomicUsize::new(0)),
            CODING_AGENT_VALIDATION_STDOUT_BYTES,
            truncated.clone(),
            event_tx.clone(),
        );
        let stderr = capture_validation_output(
            std::io::Cursor::new(vec![
                b'e';
                CODING_AGENT_VALIDATION_STDERR_BYTES
                    + OUTPUT_CHUNK_BYTES
            ]),
            "stderr",
            Arc::new(AtomicUsize::new(0)),
            CODING_AGENT_VALIDATION_STDERR_BYTES,
            truncated.clone(),
            event_tx,
        );

        assert_eq!(stdout.len(), CODING_AGENT_VALIDATION_STDOUT_BYTES);
        assert_eq!(stderr.len(), CODING_AGENT_VALIDATION_STDERR_BYTES);
        assert_eq!(
            stdout.len() + stderr.len(),
            CODING_AGENT_VALIDATION_MAX_OUTPUT_BYTES
        );
        assert!(truncated.load(Ordering::Relaxed));
    }

    #[test]
    fn coding_agent_validation_tasks_are_ordered_and_fixed() {
        let root = test_project(
            r#"{
                "name": "validated",
                "scripts": {
                    "typecheck": "tsc --noEmit",
                    "check": "eslint .",
                    "build": "vite build",
                    "test": "vitest run",
                    "deploy": "upload-everything"
                }
            }"#,
        );

        let plan = detect_coding_agent_validation_tasks(&root.to_string_lossy())
            .expect("detect validation tasks");
        assert_eq!(plan.skipped_reason, None);
        assert_eq!(
            plan.tasks
                .iter()
                .map(|task| task.task.as_str())
                .collect::<Vec<_>>(),
            vec!["test", "build", "check", "typecheck"]
        );
        assert!(plan
            .tasks
            .iter()
            .all(|task| !task.command.contains("upload-everything")));
        assert_eq!(
            plan.tasks
                .iter()
                .map(|task| task.command.as_str())
                .collect::<Vec<_>>(),
            vec![
                "npm --ignore-scripts run test",
                "npm --ignore-scripts run build",
                "npm --ignore-scripts run check",
                "npm --ignore-scripts run typecheck"
            ]
        );

        std::fs::remove_dir_all(&root).expect("remove test project");
    }

    #[test]
    fn coding_agent_validation_skips_all_javascript_dependency_buckets() {
        for dependency_bucket in [
            "dependencies",
            "devDependencies",
            "peerDependencies",
            "optionalDependencies",
        ] {
            let package = format!(
                r#"{{"scripts":{{"test":"node --test"}},"{dependency_bucket}":{{"fixture":"1.0.0"}}}}"#
            );
            let root = test_project(&package);
            let plan = detect_coding_agent_validation_tasks(&root.to_string_lossy())
                .expect("inspect JavaScript dependency declarations");
            assert!(plan.tasks.is_empty(), "{dependency_bucket}");
            assert!(
                plan.skipped_reason
                    .as_deref()
                    .is_some_and(|reason| reason.contains("result remains Unverified")),
                "{dependency_bucket}"
            );
            std::fs::remove_dir_all(root).expect("remove test project");
        }
    }

    #[test]
    fn coding_agent_validation_skips_missing_manifests() {
        let root = test_project("{}");
        std::fs::remove_file(root.join("package.json")).expect("remove package manifest");

        let plan = detect_coding_agent_validation_tasks(&root.to_string_lossy())
            .expect("detect missing manifest");
        assert!(plan.tasks.is_empty());
        assert!(plan
            .skipped_reason
            .as_deref()
            .is_some_and(|reason| reason.contains("No supported project manifest")));

        std::fs::remove_dir_all(&root).expect("remove test project");
    }

    #[test]
    fn coding_agent_validation_honors_precancel_without_launching() {
        let root = test_project(r#"{"scripts":{"test":"this-command-must-never-run"}}"#);
        std::fs::create_dir(root.join("node_modules")).expect("create dependencies folder");
        let plan = detect_coding_agent_validation_tasks(&root.to_string_lossy())
            .expect("detect validation tasks");
        let selected = plan.tasks.first().expect("selected test task");
        let stop_flag = AtomicBool::new(true);

        let result =
            run_coding_agent_validation_task(&root.to_string_lossy(), selected, &stop_flag, None)
                .expect("return stopped result");
        assert!(result.stopped);
        assert!(!result.success);
        assert!(!result.timed_out);
        assert_eq!(result.code, None);
        assert!(result.stdout.is_empty());
        assert!(result.stderr.is_empty());

        std::fs::remove_dir_all(&root).expect("remove test project");
    }

    #[test]
    fn coding_agent_validation_revalidates_opaque_task_before_launch() {
        let root = test_project(r#"{"scripts":{"test":"this-command-must-never-run"}}"#);
        std::fs::create_dir(root.join("node_modules")).expect("create dependencies folder");
        let plan = detect_coding_agent_validation_tasks(&root.to_string_lossy())
            .expect("detect validation tasks");
        let selected = plan.tasks.first().expect("selected test task").clone();
        std::fs::write(
            root.join("package.json"),
            r#"{"scripts":{"build":"this-command-must-never-run"}}"#,
        )
        .expect("replace package scripts");
        let stop_flag = AtomicBool::new(true);

        let error =
            run_coding_agent_validation_task(&root.to_string_lossy(), &selected, &stop_flag, None)
                .expect_err("stale task must be rejected");
        assert!(error.contains("no longer available"));

        std::fs::remove_dir_all(&root).expect("remove test project");
    }

    #[test]
    fn contained_validation_helper_runs_a_fixed_task_and_relays_output() {
        let _execution_guard = lock_validation_execution_test();
        let root = std::env::temp_dir().join(format!(
            "greencube-agent-validation-{}",
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(root.join("src")).expect("create Cargo project");
        std::fs::write(
            root.join("Cargo.toml"),
            "[package]\nname = \"agent_validation\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
        )
        .expect("write Cargo manifest");
        std::fs::write(
            root.join("src").join("lib.rs"),
            "pub fn answer() -> u8 { 42 }\n",
        )
        .expect("write Cargo source");
        let root = root.canonicalize().expect("canonicalize Cargo project");
        let plan = detect_coding_agent_validation_tasks(&root.to_string_lossy())
            .expect("detect Cargo validation");
        let selected = plan
            .tasks
            .iter()
            .find(|task| task.task == "build")
            .expect("fixed build task");
        let output = Mutex::new(String::new());
        let observer = |event: CodingAgentValidationOutput| {
            output.lock().expect("lock output").push_str(&event.chunk);
        };

        let result = run_selected_coding_agent_validation(
            &root,
            selected,
            &AtomicBool::new(false),
            Some(&observer),
            Duration::from_secs(60),
        )
        .expect("run fixed contained validation helper");
        assert!(result.success, "{}", result.message);
        assert!(!result.stopped);
        assert!(!result.timed_out);
        assert_eq!(result.code, Some(0));
        assert!(!output.lock().expect("lock output").is_empty());

        std::fs::remove_dir_all(&root).expect("remove Cargo validation project");
    }

    #[test]
    fn coding_agent_validation_timeout_cleans_process_registry() {
        let _execution_guard = lock_validation_execution_test();
        let root = std::env::temp_dir().join(format!(
            "greencube-agent-validation-timeout-{}",
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(root.join("src")).expect("create Cargo project");
        std::fs::write(
            root.join("Cargo.toml"),
            "[package]\nname = \"agent_validation_timeout\"\nversion = \"0.1.0\"\nedition = \"2021\"\nbuild = \"build.rs\"\n",
        )
        .expect("write Cargo manifest");
        std::fs::write(
            root.join("build.rs"),
            "fn main() { std::thread::sleep(std::time::Duration::from_secs(30)); }\n",
        )
        .expect("write slow build script");
        std::fs::write(root.join("src").join("lib.rs"), "pub fn ready() {}\n")
            .expect("write Cargo source");
        let root = root.canonicalize().expect("canonicalize Cargo project");
        let plan = detect_coding_agent_validation_tasks(&root.to_string_lossy())
            .expect("detect Cargo validation");
        let selected = plan
            .tasks
            .iter()
            .find(|task| task.task == "build")
            .expect("fixed build task");

        let result = run_selected_coding_agent_validation(
            &root,
            selected,
            &AtomicBool::new(false),
            None,
            Duration::from_millis(150),
        )
        .expect("return bounded timeout");
        assert!(result.timed_out);
        assert!(!result.success);
        assert!(!result.stopped);
        assert!(
            lock_active_validation()
                .expect("lock validation registry")
                .is_none(),
            "timed-out validation must clear its process registry"
        );

        std::fs::remove_dir_all(&root).expect("remove timed-out Cargo project");
    }

    #[test]
    fn cargo_dependency_detection_is_conservative() {
        assert!(!cargo_manifest_declares_dependencies(
            "[package]\nname = \"clean\"\n[dependencies]\n# intentionally empty\n"
        ));
        assert!(cargo_manifest_declares_dependencies(
            "[target.'cfg(unix)'.dependencies]\nlibc = \"0.2\"\n"
        ));
        assert!(cargo_manifest_declares_dependencies(
            "dependencies.serde = { version = \"1\" }\n"
        ));
        assert!(cargo_manifest_declares_dependencies(
            "[workspace.dependencies.serde]\nversion = \"1\"\n"
        ));
    }

    #[test]
    fn cargo_validation_scans_nested_manifests_and_excludes_generated_directories() {
        let root = std::env::temp_dir().join(format!(
            "greencube-cargo-dependency-scan-{}",
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(root.join("src")).expect("create Cargo source");
        std::fs::write(
            root.join("Cargo.toml"),
            "[package]\nname = \"dependency_scan\"\nversion = \"0.1.0\"\n",
        )
        .expect("write root Cargo.toml");
        std::fs::write(root.join("src").join("lib.rs"), "pub fn ready() {}\n")
            .expect("write Cargo source");
        std::fs::create_dir_all(root.join("target")).expect("create generated target");
        std::fs::write(
            root.join("target").join("Cargo.toml"),
            "[dependencies]\nignored = \"1\"\n",
        )
        .expect("write generated Cargo.toml");
        let root = root.canonicalize().expect("canonicalize Cargo project");

        let clean_plan = detect_coding_agent_validation_tasks(&root.to_string_lossy())
            .expect("inspect dependency-free Cargo project");
        assert_eq!(
            clean_plan
                .tasks
                .iter()
                .map(|task| task.command.as_str())
                .collect::<Vec<_>>(),
            vec!["cargo test", "cargo build"]
        );

        std::fs::create_dir_all(root.join("crates").join("member")).expect("create nested crate");
        std::fs::write(
            root.join("crates").join("member").join("Cargo.toml"),
            "[package]\nname = \"member\"\nversion = \"0.1.0\"\n\
             [build-dependencies]\ncc = \"1\"\n",
        )
        .expect("write dependent nested Cargo.toml");
        let dependent_plan = detect_coding_agent_validation_tasks(&root.to_string_lossy())
            .expect("inspect nested Cargo dependency");
        assert!(dependent_plan.tasks.is_empty());
        assert!(dependent_plan
            .skipped_reason
            .as_deref()
            .is_some_and(|reason| reason.contains("result remains Unverified")));

        std::fs::remove_dir_all(root).expect("remove Cargo dependency scan project");
    }

    #[test]
    fn python_validation_requires_dependency_free_manifests() {
        let root = std::env::temp_dir().join(format!(
            "greencube-python-dependency-scan-{}",
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&root).expect("create Python project");
        std::fs::write(
            root.join("pyproject.toml"),
            "[project]\nname = \"clean\"\ndependencies = []\n\
             [build-system]\nrequires = []\n",
        )
        .expect("write dependency-free pyproject.toml");
        std::fs::write(
            root.join("requirements.txt"),
            "# No project dependencies.\n\n",
        )
        .expect("write empty requirements.txt");
        let root = root.canonicalize().expect("canonicalize Python project");

        let clean_plan = detect_coding_agent_validation_tasks(&root.to_string_lossy())
            .expect("inspect dependency-free Python project");
        assert_eq!(
            clean_plan
                .tasks
                .iter()
                .map(|task| task.command.as_str())
                .collect::<Vec<_>>(),
            vec!["python3 -m pytest", "python3 -m compileall ."]
        );

        std::fs::write(root.join("requirements.txt"), "requests==2.32.0\n")
            .expect("write Python requirement");
        let requirements_plan = detect_coding_agent_validation_tasks(&root.to_string_lossy())
            .expect("inspect Python requirements");
        assert!(requirements_plan.tasks.is_empty());

        std::fs::write(root.join("requirements.txt"), "# empty again\n")
            .expect("clear Python requirements");
        for pyproject in [
            "[project]\nname = \"dependent\"\ndependencies = [\"requests\"]\n",
            "[build-system]\nrequires = [\"setuptools\"]\n",
            "build-system.requires = [\"setuptools\"]\n",
            "[tool.poetry.dependencies]\npython = \"^3.11\"\n",
            "[project]\ndynamic = [\"dependencies\"]\n",
            "project.dynamic = [\"dependencies\"]\n",
        ] {
            std::fs::write(root.join("pyproject.toml"), pyproject)
                .expect("write dependent pyproject.toml");
            let plan = detect_coding_agent_validation_tasks(&root.to_string_lossy())
                .expect("inspect pyproject dependency declaration");
            assert!(plan.tasks.is_empty(), "{pyproject}");
            assert!(
                plan.skipped_reason
                    .as_deref()
                    .is_some_and(|reason| reason.contains("result remains Unverified")),
                "{pyproject}"
            );
        }

        std::fs::remove_dir_all(root).expect("remove Python dependency scan project");
    }

    #[test]
    fn cargo_projects_expose_only_fixed_cargo_tasks() {
        let root =
            std::env::temp_dir().join(format!("greencube-code-runtime-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(root.join("src")).expect("create Cargo project");
        std::fs::write(
            root.join("Cargo.toml"),
            "[package]\nname = \"sample-cargo\"\nversion = \"0.1.0\"\n",
        )
        .expect("write Cargo.toml");
        let root = root.canonicalize().expect("canonicalize Cargo project");

        let inspected = inspect_project(&root).expect("inspect Cargo project");
        assert_eq!(inspected.package_manager, "cargo");
        assert_eq!(inspected.package_name.as_deref(), Some("sample-cargo"));
        assert_eq!(inspected.available_tasks, vec!["dev", "build", "test"]);
        assert!(ensure_task_is_available(&root, AllowedTask::Install).is_err());
        assert_eq!(
            ProjectRunner::Cargo.args(AllowedTask::Build).unwrap(),
            vec!["build"]
        );

        std::fs::remove_dir_all(&root).expect("remove Cargo project");
    }

    #[test]
    fn python_projects_expose_compile_and_test_tasks() {
        let root =
            std::env::temp_dir().join(format!("greencube-code-runtime-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).expect("create Python project");
        std::fs::write(
            root.join("pyproject.toml"),
            "[project]\nname = \"sample-python\"\n",
        )
        .expect("write pyproject.toml");
        let root = root.canonicalize().expect("canonicalize Python project");

        let inspected = inspect_project(&root).expect("inspect Python project");
        assert_eq!(inspected.package_manager, "python");
        assert_eq!(inspected.available_tasks, vec!["build", "test"]);
        assert!(ensure_task_is_available(&root, AllowedTask::Dev).is_err());
        assert_eq!(
            ProjectRunner::Python.args(AllowedTask::Test).unwrap(),
            vec!["-m", "pytest"]
        );
        assert_eq!(
            ProjectRunner::Python.args(AllowedTask::Build).unwrap(),
            vec!["-m", "compileall", "."]
        );

        std::fs::remove_dir_all(&root).expect("remove Python project");
    }

    #[test]
    fn project_runner_uses_manifest_precedence_and_rejects_unknown_projects() {
        let root =
            std::env::temp_dir().join(format!("greencube-code-runtime-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).expect("create mixed project");
        std::fs::write(
            root.join("package.json"),
            r#"{"scripts":{"build":"vite build"}}"#,
        )
        .expect("write package.json");
        std::fs::write(
            root.join("Cargo.toml"),
            "[package]\nname = \"secondary\"\nversion = \"0.1.0\"\n",
        )
        .expect("write Cargo.toml");
        let root = root.canonicalize().expect("canonicalize mixed project");

        assert_eq!(
            project_runner(&root).expect("select project runner"),
            ProjectRunner::JavaScript(PackageManager::Npm)
        );

        std::fs::remove_file(root.join("package.json")).expect("remove package.json");
        assert_eq!(
            project_runner(&root).expect("select Cargo runner"),
            ProjectRunner::Cargo
        );

        std::fs::remove_file(root.join("Cargo.toml")).expect("remove Cargo.toml");
        assert!(project_runner(&root).is_err());
        std::fs::remove_dir_all(&root).expect("remove mixed project");
    }

    #[test]
    fn unsafe_or_oversized_cargo_manifests_are_rejected() {
        let root =
            std::env::temp_dir().join(format!("greencube-code-runtime-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(root.join("Cargo.toml")).expect("create manifest directory");
        let root = root
            .canonicalize()
            .expect("canonicalize invalid Cargo project");

        assert!(inspect_project(&root)
            .expect_err("directory manifest must fail")
            .contains("not a regular file"));

        std::fs::remove_dir_all(root.join("Cargo.toml")).expect("remove manifest directory");
        std::fs::write(root.join("Cargo.toml"), vec![b'x'; 1024 * 1024 + 1])
            .expect("write oversized manifest");
        assert!(inspect_project(&root)
            .expect_err("oversized manifest must fail")
            .contains("too large"));

        std::fs::remove_dir_all(&root).expect("remove invalid Cargo project");
    }
}
