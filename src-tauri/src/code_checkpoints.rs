//! Private Git-backed checkpoints for dedicated coding-agent workspaces.
//!
//! Checkpoints deliberately live outside normal branches under
//! `refs/greencube/checkpoints/`.  The implementation never checks out a
//! branch, runs a hook, invokes a shell, or uses `git reset`.  A private index
//! is rebuilt for every snapshot so the user's normal Git index is not
//! touched.

use crate::no_window::NoConsoleWindow;
use serde::Serialize;
use std::{
    env,
    ffi::{OsStr, OsString},
    fs::{self, OpenOptions},
    io::{self, Read, Write},
    path::{Component, Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        atomic::{AtomicU64, Ordering},
        Mutex, MutexGuard, OnceLock,
    },
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const CHECKPOINT_REF_PREFIX: &str = "refs/greencube/checkpoints/";
const CHECKPOINT_ID_PREFIX: &str = "cp-";
const CHECKPOINT_ID_HEX_LENGTH: usize = 32;
const MAX_LABEL_CHARS: usize = 120;
const MAX_CHECKPOINTS: usize = 200;
const MAX_COMMAND_STDOUT_BYTES: usize = 4 * 1024 * 1024;
const MAX_COMMAND_STDERR_BYTES: usize = 64 * 1024;
const MAX_DIFF_BYTES: usize = 512 * 1024;
const MAX_DIFF_FILE_BYTES: usize = 256 * 1024;
const MAX_DIFF_FILES: usize = 2_000;
const MAX_AUDITED_PATHS: usize = 100_000;
const GIT_TIMEOUT: Duration = Duration::from_secs(60);

static CHECKPOINT_SEQUENCE: AtomicU64 = AtomicU64::new(0);
static CHECKPOINT_OPERATION_LOCK: OnceLock<Mutex<()>> = OnceLock::new();
static GIT_EXECUTABLE: OnceLock<Result<PathBuf, String>> = OnceLock::new();
static EMPTY_GLOBAL_CONFIG: OnceLock<Result<PathBuf, String>> = OnceLock::new();

fn lock_checkpoint_operation() -> Result<MutexGuard<'static, ()>, String> {
    CHECKPOINT_OPERATION_LOCK
        .get_or_init(|| Mutex::new(()))
        .lock()
        .map_err(|_| "Checkpoint history is temporarily unavailable.".to_string())
}

/// Metadata for one immutable coding-agent checkpoint.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodeCheckpoint {
    pub(crate) id: String,
    pub(crate) commit_id: String,
    pub(crate) label: String,
    pub(crate) created_at: String,
    pub(crate) file_count: usize,
}

/// A bounded, source-only patch between two checkpoints or a checkpoint and
/// the current workspace. `to_checkpoint_id == None` denotes the workspace.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodeCheckpointDiff {
    pub(crate) from_checkpoint_id: Option<String>,
    pub(crate) to_checkpoint_id: Option<String>,
    pub(crate) files: Vec<String>,
    pub(crate) patch: String,
    pub(crate) truncated: bool,
}

/// Result of restoring a checkpoint.
///
/// `safety_checkpoint` captures the complete source state immediately before
/// any restore mutation, so the caller can always offer a one-click rollback.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodeCheckpointRestore {
    pub(crate) restored_checkpoint_id: String,
    pub(crate) safety_checkpoint: CodeCheckpoint,
    pub(crate) files_restored: usize,
    pub(crate) files_removed: usize,
}

struct CheckpointRepository {
    workspace: PathBuf,
    git_dir: PathBuf,
    index_file: PathBuf,
    no_hooks_dir: PathBuf,
    empty_global_config: PathBuf,
}

struct GitOutput {
    stdout: Vec<u8>,
    stdout_truncated: bool,
}

struct BoundedRead {
    bytes: Vec<u8>,
    truncated: bool,
}

/// Create an immutable checkpoint of source files in `workspace_path`.
///
/// The workspace must already exist and be a directory. If it has no local
/// `.git` directory, a repository is initialized *inside that directory*.
/// Parent repositories are never discovered or modified.
pub(crate) fn create_code_checkpoint(
    workspace_path: &str,
    label: Option<&str>,
) -> Result<CodeCheckpoint, String> {
    let _operation = lock_checkpoint_operation()?;
    let repository = open_checkpoint_repository(workspace_path)?;
    create_checkpoint_in_repository(&repository, label)
}

/// List up to 200 checkpoints, newest first.
pub(crate) fn list_code_checkpoints(workspace_path: &str) -> Result<Vec<CodeCheckpoint>, String> {
    let _operation = lock_checkpoint_operation()?;
    let repository = open_checkpoint_repository(workspace_path)?;
    list_checkpoints_in_repository(&repository)
}

/// Diff a checkpoint against the current source state in the workspace.
///
/// The returned patch is capped at 512 KiB and never includes common build or
/// dependency directories.
pub(crate) fn diff_code_checkpoint(
    workspace_path: &str,
    checkpoint_id: &str,
) -> Result<CodeCheckpointDiff, String> {
    let _operation = lock_checkpoint_operation()?;
    let repository = open_checkpoint_repository(workspace_path)?;
    let from_commit = resolve_checkpoint(&repository, checkpoint_id)?;
    let current_tree = snapshot_source_tree(&repository)?;

    diff_treeish(
        &repository,
        &from_commit,
        &current_tree,
        Some(checkpoint_id.to_owned()),
        None,
    )
}

/// Diff two immutable checkpoints.
#[cfg(test)]
pub(crate) fn diff_code_checkpoints(
    workspace_path: &str,
    from_checkpoint_id: &str,
    to_checkpoint_id: &str,
) -> Result<CodeCheckpointDiff, String> {
    let _operation = lock_checkpoint_operation()?;
    let repository = open_checkpoint_repository(workspace_path)?;
    let from_commit = resolve_checkpoint(&repository, from_checkpoint_id)?;
    let to_commit = resolve_checkpoint(&repository, to_checkpoint_id)?;

    diff_treeish(
        &repository,
        &from_commit,
        &to_commit,
        Some(from_checkpoint_id.to_owned()),
        Some(to_checkpoint_id.to_owned()),
    )
}

/// Restore source files from an immutable checkpoint without changing a
/// branch.
///
/// A safety checkpoint is created before the first worktree mutation. Ignored
/// files and common generated directories remain untouched. This function
/// uses a private index plus `checkout-index`; it never invokes `git reset`.
pub(crate) fn restore_code_checkpoint(
    workspace_path: &str,
    checkpoint_id: &str,
) -> Result<CodeCheckpointRestore, String> {
    let _operation = lock_checkpoint_operation()?;
    let repository = open_checkpoint_repository(workspace_path)?;
    let target_commit = resolve_checkpoint(&repository, checkpoint_id)?;
    // Validate every target entry before creating a safety ref or touching the
    // worktree. Checkpoint restores only materialize regular blobs.
    let target_paths = tree_paths(&repository, &target_commit)?;

    // This must happen before any deletion or checkout.
    let safety_checkpoint =
        create_checkpoint_in_repository(&repository, Some("Safety snapshot before restore"))?;

    let deleted_paths = changed_paths(
        &repository,
        &safety_checkpoint.commit_id,
        &target_commit,
        Some("D"),
    )?;
    let restored_paths = changed_paths(
        &repository,
        &safety_checkpoint.commit_id,
        &target_commit,
        Some("ACMRTUXB"),
    )?;

    for path in target_paths.iter().chain(deleted_paths.iter()) {
        preflight_restore_path(&repository.workspace, path)
            .map_err(|error| restore_error(&safety_checkpoint.id, error))?;
    }

    // Delete only individual source files that existed in the safety tree and
    // are absent from the target. Never recursively remove a directory.
    let mut files_removed = 0;
    for relative in &deleted_paths {
        let absolute = repository.workspace.join(relative);
        match fs::symlink_metadata(&absolute) {
            Ok(metadata) if metadata.file_type().is_symlink() || metadata.is_file() => {
                fs::remove_file(&absolute).map_err(|error| {
                    restore_error(
                        &safety_checkpoint.id,
                        format!("could not remove `{relative}`: {error}"),
                    )
                })?;
                files_removed += 1;
                remove_empty_source_parents(&repository.workspace, &absolute);
            }
            Ok(metadata) if metadata.is_dir() => {
                return Err(restore_error(
                    &safety_checkpoint.id,
                    format!("refusing to recursively remove directory `{relative}` during restore"),
                ));
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => {
                return Err(restore_error(
                    &safety_checkpoint.id,
                    format!("could not inspect `{relative}`: {error}"),
                ));
            }
            Ok(_) => {}
        }
    }

    run_git_checked(
        &repository,
        os_args(&["read-tree", &target_commit]),
        MAX_COMMAND_STDOUT_BYTES,
        "prepare checkpoint restore",
    )
    .map_err(|error| restore_error(&safety_checkpoint.id, error))?;

    // Recheck after deletions so a concurrent junction/reparse replacement
    // cannot be silently traversed by checkout-index.
    for path in &target_paths {
        preflight_restore_path(&repository.workspace, path)
            .map_err(|error| restore_error(&safety_checkpoint.id, error))?;
    }

    run_git_checked(
        &repository,
        os_args(&["checkout-index", "--all", "--force", "--"]),
        MAX_COMMAND_STDOUT_BYTES,
        "restore checkpoint files",
    )
    .map_err(|error| restore_error(&safety_checkpoint.id, error))?;

    Ok(CodeCheckpointRestore {
        restored_checkpoint_id: checkpoint_id.to_owned(),
        safety_checkpoint,
        files_restored: restored_paths.len(),
        files_removed,
    })
}

fn open_checkpoint_repository(workspace_path: &str) -> Result<CheckpointRepository, String> {
    if workspace_path.trim().is_empty() {
        return Err("Checkpoint workspace path is empty.".to_owned());
    }

    let supplied = Path::new(workspace_path);
    let workspace = git_compatible_path(
        fs::canonicalize(supplied)
            .map_err(|error| format!("Could not open the checkpoint workspace: {error}"))?,
    );
    if !workspace.is_dir() {
        return Err("Checkpoint workspace must be an existing directory.".to_owned());
    }

    let git_dir = workspace.join(".git");
    match fs::symlink_metadata(&git_dir) {
        Ok(metadata) => {
            if is_redirected_metadata(&metadata) || !metadata.is_dir() {
                return Err(
                    "The dedicated workspace must use its own local `.git` directory.".to_owned(),
                );
            }
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            initialize_repository(&workspace)?;
        }
        Err(error) => {
            return Err(format!(
                "Could not inspect the workspace Git directory: {error}"
            ));
        }
    }

    let canonical_git_dir = git_compatible_path(
        fs::canonicalize(&git_dir)
            .map_err(|error| format!("Could not open the workspace Git directory: {error}"))?,
    );
    if !canonical_git_dir.starts_with(&workspace) {
        return Err("The workspace Git directory resolves outside the workspace.".to_owned());
    }

    let private_dir = canonical_git_dir.join("greencube");
    ensure_private_directory(&private_dir)?;
    let no_hooks_dir = private_dir.join("no-hooks");
    ensure_private_directory(&no_hooks_dir)?;

    let repository = CheckpointRepository {
        workspace,
        git_dir: canonical_git_dir,
        index_file: private_dir.join("checkpoint-index"),
        no_hooks_dir,
        empty_global_config: empty_global_git_config()?,
    };

    validate_repository_storage(&repository)?;
    validate_local_repository_config(&repository)?;
    run_git_checked(
        &repository,
        os_args(&["rev-parse", "--is-inside-work-tree"]),
        1_024,
        "validate checkpoint repository",
    )?;

    Ok(repository)
}

#[cfg(windows)]
fn git_compatible_path(path: PathBuf) -> PathBuf {
    // `std::fs::canonicalize` returns Win32 verbatim paths. Git for Windows
    // rejects those when they are passed to `--git-dir`, even though ordinary
    // filesystem APIs accept them.
    let value = path.to_string_lossy();
    if let Some(unc) = value.strip_prefix(r"\\?\UNC\") {
        PathBuf::from(format!(r"\\{unc}"))
    } else if let Some(ordinary) = value.strip_prefix(r"\\?\") {
        PathBuf::from(ordinary)
    } else {
        path
    }
}

#[cfg(not(windows))]
fn git_compatible_path(path: PathBuf) -> PathBuf {
    path
}

#[cfg(windows)]
fn is_redirected_metadata(metadata: &fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0000_0400;
    metadata.file_type().is_symlink()
        || metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
}

#[cfg(not(windows))]
fn is_redirected_metadata(metadata: &fs::Metadata) -> bool {
    metadata.file_type().is_symlink()
}

fn resolve_git_executable() -> Result<PathBuf, String> {
    GIT_EXECUTABLE.get_or_init(find_git_executable).clone()
}

fn find_git_executable() -> Result<PathBuf, String> {
    let search_path = env::var_os("PATH")
        .ok_or_else(|| "Git is unavailable because PATH is empty.".to_owned())?;

    #[cfg(windows)]
    const CANDIDATES: &[&str] = &["git.exe"];
    #[cfg(not(windows))]
    const CANDIDATES: &[&str] = &["git"];

    for directory in env::split_paths(&search_path) {
        // Relative and empty PATH entries resolve against the agent-controlled
        // working directory, so they are intentionally ignored.
        if !directory.is_absolute() {
            continue;
        }
        for candidate_name in CANDIDATES {
            let candidate = directory.join(candidate_name);
            let Ok(canonical) = fs::canonicalize(&candidate) else {
                continue;
            };
            let canonical = git_compatible_path(canonical);
            let Ok(metadata) = fs::metadata(&canonical) else {
                continue;
            };
            if !metadata.is_file() || !is_executable_file(&metadata) {
                continue;
            }
            if canonical.is_absolute() {
                return Ok(canonical);
            }
        }
    }

    Err("Git executable was not found in an absolute PATH directory.".to_owned())
}

#[cfg(unix)]
fn is_executable_file(metadata: &fs::Metadata) -> bool {
    use std::os::unix::fs::PermissionsExt;
    metadata.permissions().mode() & 0o111 != 0
}

#[cfg(not(unix))]
fn is_executable_file(_metadata: &fs::Metadata) -> bool {
    true
}

fn empty_global_git_config() -> Result<PathBuf, String> {
    EMPTY_GLOBAL_CONFIG
        .get_or_init(create_empty_global_git_config)
        .clone()
}

fn create_empty_global_git_config() -> Result<PathBuf, String> {
    let base = env::temp_dir();
    for attempt in 0_u64..32 {
        let timestamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let directory = base.join(format!(
            "greencube-git-config-{}-{timestamp:032x}-{attempt:02x}",
            std::process::id()
        ));
        match fs::create_dir(&directory) {
            Ok(()) => {
                set_private_directory_permissions(&directory)?;
                let config = directory.join("empty.gitconfig");
                let mut file = OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(&config)
                    .map_err(|error| {
                        format!("Could not create the private Git configuration: {error}")
                    })?;
                file.write_all(b"# GreenCube isolated Git configuration\n")
                    .map_err(|error| {
                        format!("Could not initialize the private Git configuration: {error}")
                    })?;
                set_private_file_permissions(&config)?;
                return fs::canonicalize(config)
                    .map(git_compatible_path)
                    .map_err(|error| {
                        format!("Could not secure the private Git configuration: {error}")
                    });
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => {
                return Err(format!(
                    "Could not create private Git configuration storage: {error}"
                ));
            }
        }
    }
    Err("Could not allocate private Git configuration storage.".to_owned())
}

#[cfg(unix)]
fn set_private_directory_permissions(path: &Path) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(0o700))
        .map_err(|error| format!("Could not protect private Git configuration storage: {error}"))
}

#[cfg(not(unix))]
fn set_private_directory_permissions(_path: &Path) -> Result<(), String> {
    Ok(())
}

#[cfg(unix)]
fn set_private_file_permissions(path: &Path) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(0o600))
        .map_err(|error| format!("Could not protect the private Git configuration: {error}"))
}

#[cfg(not(unix))]
fn set_private_file_permissions(_path: &Path) -> Result<(), String> {
    Ok(())
}

fn initialize_repository(workspace: &Path) -> Result<(), String> {
    let git_executable = resolve_git_executable()?;
    let empty_global_config = empty_global_git_config()?;
    let mut command = Command::new(git_executable);
    command.no_console_window();
    apply_safe_git_environment(&mut command, &empty_global_config);
    command
        .args([
            OsStr::new("init"),
            OsStr::new("--quiet"),
            OsStr::new("--initial-branch=greencube-workspace"),
            OsStr::new("--template="),
            OsStr::new("--"),
            OsStr::new("."),
        ])
        .current_dir(workspace);

    run_command(
        command,
        MAX_COMMAND_STDOUT_BYTES,
        "initialize checkpoint repository",
    )
    .map(|_| ())
}

fn ensure_private_directory(path: &Path) -> Result<(), String> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if is_redirected_metadata(&metadata) || !metadata.is_dir() => {
            Err("Checkpoint metadata contains an unsafe redirected path.".to_owned())
        }
        Ok(_) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => fs::create_dir(path)
            .map_err(|error| format!("Could not create checkpoint metadata: {error}")),
        Err(error) => Err(format!("Could not inspect checkpoint metadata: {error}")),
    }
}

fn validate_repository_storage(repository: &CheckpointRepository) -> Result<(), String> {
    for redirected in ["commondir", "config.worktree", "objects/info/alternates"] {
        match fs::symlink_metadata(repository.git_dir.join(redirected)) {
            Ok(_) => {
                return Err(format!(
                    "Checkpoint repository uses unsupported redirected Git state `{redirected}`."
                ));
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => {
                return Err(format!(
                    "Could not inspect redirected Git state `{redirected}`: {error}"
                ));
            }
        }
    }

    for local_path in ["config", "objects", "refs"] {
        let path = repository.git_dir.join(local_path);
        match fs::symlink_metadata(&path) {
            Ok(metadata) if is_redirected_metadata(&metadata) => {
                return Err(format!(
                    "Checkpoint repository contains redirected Git path `{local_path}`."
                ));
            }
            Ok(metadata) if local_path == "config" && !metadata.is_file() => {
                return Err("Checkpoint repository configuration is not a regular file.".to_owned());
            }
            Ok(metadata) if local_path != "config" && !metadata.is_dir() => {
                return Err(format!(
                    "Checkpoint repository path `{local_path}` is not a directory."
                ));
            }
            Ok(_) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return Err(format!(
                    "Checkpoint repository is missing required Git path `{local_path}`."
                ));
            }
            Err(error) => {
                return Err(format!(
                    "Could not inspect checkpoint repository path `{local_path}`: {error}"
                ));
            }
        }
    }

    for (path, description) in [
        (
            repository
                .index_file
                .parent()
                .unwrap_or(&repository.git_dir),
            "private checkpoint metadata",
        ),
        (&repository.no_hooks_dir, "disabled hooks directory"),
    ] {
        let canonical = git_compatible_path(fs::canonicalize(path).map_err(|error| {
            format!("Could not resolve {description} inside the Git directory: {error}")
        })?);
        if !canonical.starts_with(&repository.git_dir) {
            return Err(format!("{description} resolves outside the Git directory."));
        }
    }

    audit_git_metadata_tree(repository)?;
    Ok(())
}

fn audit_git_metadata_tree(repository: &CheckpointRepository) -> Result<(), String> {
    let mut pending = vec![repository.git_dir.clone()];
    let mut audited = 0_usize;

    while let Some(directory) = pending.pop() {
        let entries = fs::read_dir(&directory)
            .map_err(|error| format!("Could not audit checkpoint Git metadata: {error}"))?;
        for entry in entries {
            let entry = entry
                .map_err(|error| format!("Could not audit checkpoint Git metadata: {error}"))?;
            audited += 1;
            if audited > MAX_AUDITED_PATHS {
                return Err(
                    "Checkpoint Git metadata contains too many paths to audit safely.".to_owned(),
                );
            }

            let path = entry.path();
            let metadata = fs::symlink_metadata(&path)
                .map_err(|error| format!("Could not inspect checkpoint Git metadata: {error}"))?;
            if is_redirected_metadata(&metadata) {
                let relative = path.strip_prefix(&repository.git_dir).unwrap_or(&path);
                return Err(format!(
                    "Checkpoint repository contains redirected Git metadata `{}`.",
                    relative.to_string_lossy()
                ));
            }

            let canonical =
                git_compatible_path(fs::canonicalize(&path).map_err(|error| {
                    format!("Could not resolve checkpoint Git metadata: {error}")
                })?);
            if !canonical.starts_with(&repository.git_dir) {
                return Err("Checkpoint Git metadata resolves outside its repository.".to_owned());
            }

            if metadata.is_dir() {
                pending.push(path);
            } else if !metadata.is_file() {
                return Err(
                    "Checkpoint repository contains unsupported special Git metadata.".to_owned(),
                );
            }
        }
    }
    Ok(())
}

fn validate_local_repository_config(repository: &CheckpointRepository) -> Result<(), String> {
    let output = run_git_checked(
        repository,
        os_args(&[
            "config",
            "--local",
            "--null",
            "--name-only",
            "--list",
            "--no-includes",
        ]),
        MAX_COMMAND_STDOUT_BYTES,
        "inspect local Git configuration",
    )?;

    for raw_key in split_nul(&output.stdout) {
        let key = std::str::from_utf8(raw_key)
            .map_err(|_| "Local Git configuration contains an invalid key.".to_owned())?;
        if is_unsafe_local_config_key(key) {
            return Err(format!(
                "Checkpoint repository contains unsafe local Git configuration `{key}`."
            ));
        }
    }
    Ok(())
}

fn is_unsafe_local_config_key(key: &str) -> bool {
    let key = key.to_ascii_lowercase();
    key.starts_with("include.")
        || key.starts_with("includeif.")
        || key.starts_with("filter.")
        || key.starts_with("alias.")
        || key.starts_with("difftool.")
        || key.starts_with("mergetool.")
        || key.starts_with("pager.")
        || key == "diff.external"
        || (key.starts_with("diff.") && (key.ends_with(".command") || key.ends_with(".textconv")))
        || (key.starts_with("merge.") && key.ends_with(".driver"))
        || key == "interactive.difffilter"
        || key == "credential.helper"
        || key == "core.fsmonitor"
        || key == "core.hookspath"
        || key == "core.attributesfile"
        || key == "core.excludesfile"
        || key == "core.worktree"
        || key == "core.alternaterefscommand"
        || key == "core.sshcommand"
        || key == "core.askpass"
        || key == "core.editor"
        || key == "core.pager"
        || key == "core.gitproxy"
        || key == "extensions.worktreeconfig"
        || key == "sequence.editor"
        || key == "gpg.program"
        || (key.starts_with("gpg.") && key.ends_with(".program"))
        || (key.starts_with("submodule.") && key.ends_with(".update"))
}

fn create_checkpoint_in_repository(
    repository: &CheckpointRepository,
    label: Option<&str>,
) -> Result<CodeCheckpoint, String> {
    let tree_id = snapshot_source_tree(repository)?;
    let normalized_label = normalize_label(label);

    let output = run_git_checked(
        repository,
        os_args(&["commit-tree", &tree_id, "-m", &normalized_label]),
        1_024,
        "create checkpoint commit",
    )?;
    let commit_id = single_line(&output.stdout, "checkpoint commit id")?;
    validate_object_id(&commit_id)?;

    let checkpoint_id = next_checkpoint_id();
    validate_checkpoint_id(&checkpoint_id)?;
    let reference = checkpoint_ref(&checkpoint_id)?;

    run_git_checked(
        repository,
        vec![
            OsString::from("update-ref"),
            OsString::from("--create-reflog"),
            OsString::from(&reference),
            OsString::from(&commit_id),
            OsString::new(),
        ],
        1_024,
        "publish checkpoint reference",
    )?;

    checkpoint_metadata(repository, &checkpoint_id)
}

fn snapshot_source_tree(repository: &CheckpointRepository) -> Result<String, String> {
    audit_workspace_source(&repository.workspace)?;
    run_git_checked(
        repository,
        os_args(&["read-tree", "--empty"]),
        1_024,
        "prepare checkpoint index",
    )?;

    // This private recovery history intentionally includes ignored source.
    // Explicit pathspec exclusions below, rather than `.gitignore`, are the
    // boundary that keeps dependency and build output out of checkpoints.
    let mut add_arguments = os_args(&["add", "--all", "--force", "--", "."]);
    for directory in GENERATED_DIRECTORIES {
        add_arguments.push(OsString::from(format!(":(glob,exclude){directory}")));
        add_arguments.push(OsString::from(format!(":(glob,exclude){directory}/**")));
        add_arguments.push(OsString::from(format!(":(glob,exclude)**/{directory}")));
        add_arguments.push(OsString::from(format!(":(glob,exclude)**/{directory}/**")));
    }
    for file_pattern in GENERATED_FILE_PATTERNS {
        add_arguments.push(OsString::from(format!(":(glob,exclude)**/{file_pattern}")));
    }

    run_git_checked(
        repository,
        add_arguments,
        MAX_COMMAND_STDOUT_BYTES,
        "stage checkpoint source",
    )?;

    let output = run_git_checked(
        repository,
        os_args(&["write-tree"]),
        1_024,
        "write checkpoint tree",
    )?;
    let tree_id = single_line(&output.stdout, "checkpoint tree id")?;
    validate_object_id(&tree_id)?;
    Ok(tree_id)
}

fn audit_workspace_source(workspace: &Path) -> Result<(), String> {
    let mut pending = vec![workspace.to_path_buf()];
    let mut audited = 0_usize;

    while let Some(directory) = pending.pop() {
        let entries = fs::read_dir(&directory)
            .map_err(|error| format!("Could not audit checkpoint source paths: {error}"))?;
        for entry in entries {
            let entry = entry
                .map_err(|error| format!("Could not audit checkpoint source paths: {error}"))?;
            audited += 1;
            if audited > MAX_AUDITED_PATHS {
                return Err(
                    "Workspace contains too many source paths to checkpoint safely.".to_owned(),
                );
            }

            let name = entry.file_name();
            if name
                .to_str()
                .is_some_and(|value| value.eq_ignore_ascii_case(".git"))
            {
                if directory == workspace {
                    continue;
                }
                return Err("Nested Git repositories cannot be checkpointed safely.".to_owned());
            }
            if name.to_str().is_some_and(is_generated_directory_name) {
                continue;
            }

            let path = entry.path();
            let metadata = fs::symlink_metadata(&path)
                .map_err(|error| format!("Could not inspect checkpoint source path: {error}"))?;
            if is_redirected_metadata(&metadata) {
                let relative = path.strip_prefix(workspace).unwrap_or(&path);
                return Err(format!(
                    "Workspace source contains redirected path `{}`.",
                    relative.to_string_lossy()
                ));
            }
            if metadata.is_dir() {
                pending.push(path);
            } else if !metadata.is_file() {
                return Err("Workspace contains an unsupported special source file.".to_owned());
            }
        }
    }
    Ok(())
}

#[cfg(windows)]
fn is_generated_directory_name(name: &str) -> bool {
    GENERATED_DIRECTORIES
        .iter()
        .any(|generated| name.eq_ignore_ascii_case(generated))
}

#[cfg(not(windows))]
fn is_generated_directory_name(name: &str) -> bool {
    GENERATED_DIRECTORIES
        .iter()
        .any(|generated| name == *generated)
}

const GENERATED_DIRECTORIES: &[&str] = &[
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
    ".pytest_cache",
    ".mypy_cache",
    ".ruff_cache",
    ".venv",
    "venv",
    ".tox",
];

const GENERATED_FILE_PATTERNS: &[&str] = &["*.pyc", "*.pyo", "*.class", ".DS_Store"];

fn list_checkpoints_in_repository(
    repository: &CheckpointRepository,
) -> Result<Vec<CodeCheckpoint>, String> {
    let count = format!("--count={MAX_CHECKPOINTS}");
    let output = run_git_checked(
        repository,
        os_args(&[
            "for-each-ref",
            &count,
            "--sort=-refname",
            "--sort=-creatordate",
            "--format=%(refname)%09%(objectname)%09%(creatordate:iso-strict)%09%(subject)",
            CHECKPOINT_REF_PREFIX,
        ]),
        MAX_COMMAND_STDOUT_BYTES,
        "list checkpoints",
    )?;
    let text = String::from_utf8(output.stdout)
        .map_err(|_| "Git returned invalid text while listing checkpoints.".to_owned())?;

    let mut checkpoints = Vec::new();
    for line in text.lines().filter(|line| !line.is_empty()) {
        let mut fields = line.splitn(4, '\t');
        let reference = fields
            .next()
            .ok_or_else(|| "Git returned malformed checkpoint metadata.".to_owned())?;
        let commit_id = fields
            .next()
            .ok_or_else(|| "Git returned malformed checkpoint metadata.".to_owned())?;
        let created_at = fields
            .next()
            .ok_or_else(|| "Git returned malformed checkpoint metadata.".to_owned())?;
        let label = fields
            .next()
            .ok_or_else(|| "Git returned malformed checkpoint metadata.".to_owned())?;

        let id = reference
            .strip_prefix(CHECKPOINT_REF_PREFIX)
            .ok_or_else(|| "Git returned a checkpoint outside the private namespace.".to_owned())?;
        validate_checkpoint_id(id)?;
        validate_object_id(commit_id)?;

        checkpoints.push(CodeCheckpoint {
            id: id.to_owned(),
            commit_id: commit_id.to_owned(),
            label: label.to_owned(),
            created_at: created_at.to_owned(),
            file_count: count_tree_files(repository, commit_id)?,
        });
    }
    Ok(checkpoints)
}

fn checkpoint_metadata(
    repository: &CheckpointRepository,
    checkpoint_id: &str,
) -> Result<CodeCheckpoint, String> {
    let checkpoints = list_checkpoints_in_repository(repository)?;
    checkpoints
        .into_iter()
        .find(|checkpoint| checkpoint.id == checkpoint_id)
        .ok_or_else(|| "The checkpoint was created but its metadata could not be read.".to_owned())
}

fn count_tree_files(repository: &CheckpointRepository, treeish: &str) -> Result<usize, String> {
    let output = run_git_checked(
        repository,
        os_args(&["ls-tree", "-r", "--name-only", "-z", treeish, "--"]),
        MAX_COMMAND_STDOUT_BYTES,
        "count checkpoint files",
    )?;
    Ok(split_nul(&output.stdout).count())
}

fn resolve_checkpoint(
    repository: &CheckpointRepository,
    checkpoint_id: &str,
) -> Result<String, String> {
    let reference = checkpoint_ref(checkpoint_id)?;
    let commit_spec = format!("{reference}^{{commit}}");
    let output = run_git_checked(
        repository,
        os_args(&["rev-parse", "--verify", "--end-of-options", &commit_spec]),
        1_024,
        "resolve checkpoint",
    )
    .map_err(|_| format!("Checkpoint `{checkpoint_id}` does not exist."))?;
    let commit_id = single_line(&output.stdout, "checkpoint commit id")?;
    validate_object_id(&commit_id)?;
    Ok(commit_id)
}

fn diff_treeish(
    repository: &CheckpointRepository,
    from_treeish: &str,
    to_treeish: &str,
    from_checkpoint_id: Option<String>,
    to_checkpoint_id: Option<String>,
) -> Result<CodeCheckpointDiff, String> {
    validate_object_id(from_treeish)?;
    validate_object_id(to_treeish)?;

    let file_output = run_git_checked_allow_truncated(
        repository,
        os_args(&[
            "diff",
            "--name-only",
            "-z",
            "--no-ext-diff",
            "--no-textconv",
            from_treeish,
            to_treeish,
            "--",
        ]),
        MAX_DIFF_FILE_BYTES,
        "list checkpoint changes",
    )?;
    let (files, file_count_truncated) = parse_bounded_paths(&file_output.stdout)?;

    let patch_output = run_git_checked_allow_truncated(
        repository,
        os_args(&[
            "diff",
            "--no-color",
            "--no-ext-diff",
            "--no-textconv",
            "--text",
            "--unified=3",
            "--src-prefix=a/",
            "--dst-prefix=b/",
            from_treeish,
            to_treeish,
            "--",
        ]),
        MAX_DIFF_BYTES,
        "build checkpoint diff",
    )?;
    let patch = String::from_utf8_lossy(&patch_output.stdout).into_owned();

    Ok(CodeCheckpointDiff {
        from_checkpoint_id,
        to_checkpoint_id,
        files,
        patch,
        truncated: file_output.stdout_truncated
            || file_count_truncated
            || patch_output.stdout_truncated,
    })
}

fn tree_paths(repository: &CheckpointRepository, treeish: &str) -> Result<Vec<String>, String> {
    let output = run_git_checked(
        repository,
        os_args(&["ls-tree", "-r", "-z", treeish, "--"]),
        MAX_COMMAND_STDOUT_BYTES,
        "inspect checkpoint files",
    )?;
    parse_regular_tree_paths(&output.stdout)
}

fn parse_regular_tree_paths(bytes: &[u8]) -> Result<Vec<String>, String> {
    split_nul(bytes)
        .map(|entry| {
            let separator = entry
                .iter()
                .position(|byte| *byte == b'\t')
                .ok_or_else(|| "Checkpoint contains malformed Git tree metadata.".to_owned())?;
            let header = std::str::from_utf8(&entry[..separator])
                .map_err(|_| "Checkpoint contains invalid Git tree metadata.".to_owned())?;
            let mut fields = header.split_whitespace();
            let mode = fields
                .next()
                .ok_or_else(|| "Checkpoint contains malformed Git tree metadata.".to_owned())?;
            let object_type = fields
                .next()
                .ok_or_else(|| "Checkpoint contains malformed Git tree metadata.".to_owned())?;
            let object_id = fields
                .next()
                .ok_or_else(|| "Checkpoint contains malformed Git tree metadata.".to_owned())?;
            if fields.next().is_some() {
                return Err("Checkpoint contains malformed Git tree metadata.".to_owned());
            }
            if object_type != "blob" || !matches!(mode, "100644" | "100755") {
                return Err(
                    "Checkpoint contains a symbolic link, nested repository, or unsupported file."
                        .to_owned(),
                );
            }
            validate_object_id(object_id)?;
            std::str::from_utf8(&entry[separator + 1..])
                .map(str::to_owned)
                .map_err(|_| "A checkpoint contains a non-UTF-8 file path.".to_owned())
        })
        .collect()
}

fn changed_paths(
    repository: &CheckpointRepository,
    from_treeish: &str,
    to_treeish: &str,
    diff_filter: Option<&str>,
) -> Result<Vec<String>, String> {
    let mut arguments = os_args(&[
        "diff",
        "--name-only",
        "-z",
        "--no-ext-diff",
        "--no-textconv",
    ]);
    if let Some(filter) = diff_filter {
        arguments.push(OsString::from(format!("--diff-filter={filter}")));
    }
    arguments.extend([
        OsString::from(from_treeish),
        OsString::from(to_treeish),
        OsString::from("--"),
    ]);
    let output = run_git_checked(
        repository,
        arguments,
        MAX_COMMAND_STDOUT_BYTES,
        "inspect checkpoint changes",
    )?;
    parse_all_paths(&output.stdout)
}

fn parse_all_paths(bytes: &[u8]) -> Result<Vec<String>, String> {
    split_nul(bytes)
        .map(|path| {
            std::str::from_utf8(path)
                .map(str::to_owned)
                .map_err(|_| "A checkpoint contains a non-UTF-8 file path.".to_owned())
        })
        .collect()
}

fn parse_bounded_paths(bytes: &[u8]) -> Result<(Vec<String>, bool), String> {
    let mut files = Vec::new();
    let mut truncated = false;
    for path in split_nul(bytes) {
        if files.len() >= MAX_DIFF_FILES {
            truncated = true;
            break;
        }
        files.push(
            std::str::from_utf8(path)
                .map_err(|_| "A checkpoint contains a non-UTF-8 file path.".to_owned())?
                .to_owned(),
        );
    }
    Ok((files, truncated))
}

fn split_nul(bytes: &[u8]) -> impl Iterator<Item = &[u8]> {
    bytes
        .split(|byte| *byte == 0)
        .filter(|entry| !entry.is_empty())
}

fn preflight_restore_path(workspace: &Path, relative: &str) -> Result<(), String> {
    let path = Path::new(relative);
    if relative.is_empty() || path.is_absolute() {
        return Err("Checkpoint contains an unsafe absolute or empty path.".to_owned());
    }

    let mut current = workspace.to_path_buf();
    let components: Vec<_> = path.components().collect();
    for (index, component) in components.iter().enumerate() {
        let Component::Normal(segment) = component else {
            return Err(format!("Checkpoint contains unsafe path `{relative}`."));
        };
        if let Some(value) = segment.to_str() {
            if value.eq_ignore_ascii_case(".git") {
                return Err("Checkpoint is not allowed to modify Git metadata.".to_owned());
            }
            if GENERATED_DIRECTORIES
                .iter()
                .any(|generated| value.eq_ignore_ascii_case(generated))
            {
                return Err(format!(
                    "Checkpoint is not allowed to modify generated directory `{value}`."
                ));
            }
            if index + 1 == components.len() && is_generated_file_name(value) {
                return Err(format!(
                    "Checkpoint is not allowed to modify generated file `{value}`."
                ));
            }
        }

        current.push(segment);
        match fs::symlink_metadata(&current) {
            Ok(metadata) if is_redirected_metadata(&metadata) => {
                return Err(format!(
                    "Refusing to restore through redirected path `{relative}`."
                ));
            }
            Ok(metadata) if index + 1 < components.len() && !metadata.is_dir() => {
                // A normal file-to-directory transition can be made safe only
                // if that file is one of the precomputed deletions. The
                // restore removes deletions before checkout.
            }
            Ok(_) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => {
                return Err(format!(
                    "Could not inspect restore path `{relative}`: {error}"
                ));
            }
        }
    }
    Ok(())
}

fn is_generated_file_name(file_name: &str) -> bool {
    let lower = file_name.to_ascii_lowercase();
    lower == ".ds_store"
        || lower.ends_with(".pyc")
        || lower.ends_with(".pyo")
        || lower.ends_with(".class")
}

fn remove_empty_source_parents(workspace: &Path, removed: &Path) {
    let mut parent = removed.parent();
    while let Some(directory) = parent {
        if directory == workspace || !directory.starts_with(workspace) {
            break;
        }
        let Some(name) = directory.file_name().and_then(OsStr::to_str) else {
            break;
        };
        if name.eq_ignore_ascii_case(".git")
            || GENERATED_DIRECTORIES
                .iter()
                .any(|generated| name.eq_ignore_ascii_case(generated))
        {
            break;
        }
        if fs::remove_dir(directory).is_err() {
            break;
        }
        parent = directory.parent();
    }
}

fn restore_error(safety_checkpoint_id: &str, detail: String) -> String {
    format!(
        "{detail} The pre-restore safety checkpoint is `{safety_checkpoint_id}` and can be restored."
    )
}

fn checkpoint_ref(checkpoint_id: &str) -> Result<String, String> {
    validate_checkpoint_id(checkpoint_id)?;
    Ok(format!("{CHECKPOINT_REF_PREFIX}{checkpoint_id}"))
}

fn validate_checkpoint_id(checkpoint_id: &str) -> Result<(), String> {
    let expected_length = CHECKPOINT_ID_PREFIX.len() + CHECKPOINT_ID_HEX_LENGTH;
    let valid = checkpoint_id.len() == expected_length
        && checkpoint_id.starts_with(CHECKPOINT_ID_PREFIX)
        && checkpoint_id[CHECKPOINT_ID_PREFIX.len()..]
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte));
    if valid {
        Ok(())
    } else {
        Err("Invalid checkpoint ID.".to_owned())
    }
}

fn validate_object_id(object_id: &str) -> Result<(), String> {
    let valid_length = object_id.len() == 40 || object_id.len() == 64;
    if valid_length
        && object_id
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    {
        Ok(())
    } else {
        Err("Git returned an invalid checkpoint object ID.".to_owned())
    }
}

fn next_checkpoint_id() -> String {
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let process_bits = (u128::from(std::process::id())) << 64;
    let sequence = u128::from(CHECKPOINT_SEQUENCE.fetch_add(1, Ordering::Relaxed));
    format!(
        "{CHECKPOINT_ID_PREFIX}{:032x}",
        timestamp ^ process_bits ^ sequence
    )
}

fn normalize_label(label: Option<&str>) -> String {
    let input = label.unwrap_or("Coding checkpoint").trim();
    let mut normalized = String::new();
    let mut previous_was_space = false;
    for character in input.chars().take(MAX_LABEL_CHARS) {
        let character = if character.is_control() || character.is_whitespace() {
            ' '
        } else {
            character
        };
        if character == ' ' {
            if !previous_was_space && !normalized.is_empty() {
                normalized.push(' ');
            }
            previous_was_space = true;
        } else {
            normalized.push(character);
            previous_was_space = false;
        }
    }
    let normalized = normalized.trim().to_owned();
    if normalized.is_empty() {
        "Coding checkpoint".to_owned()
    } else {
        normalized
    }
}

fn single_line(bytes: &[u8], description: &str) -> Result<String, String> {
    let text = std::str::from_utf8(bytes)
        .map_err(|_| format!("Git returned invalid text for {description}."))?;
    let value = text.trim();
    if value.is_empty() || value.contains('\n') || value.contains('\r') {
        return Err(format!("Git returned malformed {description}."));
    }
    Ok(value.to_owned())
}

fn os_args(arguments: &[&str]) -> Vec<OsString> {
    arguments.iter().map(OsString::from).collect()
}

fn run_git_checked(
    repository: &CheckpointRepository,
    arguments: Vec<OsString>,
    stdout_limit: usize,
    operation: &'static str,
) -> Result<GitOutput, String> {
    let output = run_git_checked_allow_truncated(repository, arguments, stdout_limit, operation)?;
    if output.stdout_truncated {
        return Err(format!("{operation} produced too much output."));
    }
    Ok(output)
}

fn run_git_checked_allow_truncated(
    repository: &CheckpointRepository,
    arguments: Vec<OsString>,
    stdout_limit: usize,
    operation: &'static str,
) -> Result<GitOutput, String> {
    let git_executable = resolve_git_executable()?;
    let mut command = Command::new(git_executable);
    command.no_console_window();
    apply_safe_git_environment(&mut command, &repository.empty_global_config);
    command
        .arg("--git-dir")
        .arg(&repository.git_dir)
        .arg("--work-tree")
        .arg(&repository.workspace)
        .arg("-c")
        .arg(format!(
            "core.hooksPath={}",
            repository.no_hooks_dir.to_string_lossy()
        ))
        .arg("-c")
        .arg("core.fsmonitor=false")
        .arg("-c")
        .arg("core.untrackedCache=false")
        .arg("-c")
        .arg("commit.gpgSign=false")
        .args(arguments)
        .current_dir(&repository.workspace)
        .env("GIT_INDEX_FILE", &repository.index_file)
        .env("GIT_AUTHOR_NAME", "GreenCube Coding Agent")
        .env("GIT_AUTHOR_EMAIL", "coding-agent@localhost")
        .env("GIT_COMMITTER_NAME", "GreenCube Coding Agent")
        .env("GIT_COMMITTER_EMAIL", "coding-agent@localhost");

    run_command(command, stdout_limit, operation)
}

fn apply_safe_git_environment(command: &mut Command, empty_global_config: &Path) {
    // Git has many environment variables that can redirect repositories,
    // objects, refs, configuration, executable helpers, and namespaces. Start
    // by removing every inherited Git variable, including numbered
    // GIT_CONFIG_KEY_n/GIT_CONFIG_VALUE_n entries.
    for (key, _) in env::vars_os() {
        if key
            .to_string_lossy()
            .to_ascii_uppercase()
            .starts_with("GIT_")
        {
            command.env_remove(key);
        }
    }

    command
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GCM_INTERACTIVE", "Never")
        .env_remove("SSH_ASKPASS")
        .env("SSH_ASKPASS_REQUIRE", "never")
        .env("GIT_PAGER", "")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_SYSTEM", empty_global_config)
        .env("GIT_CONFIG_GLOBAL", empty_global_config)
        .env("GIT_ATTR_NOSYSTEM", "1")
        .env("GIT_NO_REPLACE_OBJECTS", "1")
        .env("GIT_OPTIONAL_LOCKS", "1")
        .env("GIT_PROTOCOL_FROM_USER", "0")
        .env("LC_ALL", "C");
}

fn run_command(
    mut command: Command,
    stdout_limit: usize,
    operation: &'static str,
) -> Result<GitOutput, String> {
    command.stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = command
        .spawn()
        .map_err(|error| format!("Could not run Git to {operation}: {error}"))?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| format!("Could not read Git output while attempting to {operation}."))?;
    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| format!("Could not read Git errors while attempting to {operation}."))?;

    let stdout_reader = thread::spawn(move || read_bounded(stdout, stdout_limit));
    let stderr_reader = thread::spawn(move || read_bounded(stderr, MAX_COMMAND_STDERR_BYTES));

    let deadline = Instant::now() + GIT_TIMEOUT;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if Instant::now() < deadline => {
                thread::sleep(Duration::from_millis(20));
            }
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                let _ = stdout_reader.join();
                let _ = stderr_reader.join();
                return Err(format!("Git timed out while attempting to {operation}."));
            }
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                let _ = stdout_reader.join();
                let _ = stderr_reader.join();
                return Err(format!(
                    "Could not wait for Git while attempting to {operation}: {error}"
                ));
            }
        }
    };

    let stdout = stdout_reader
        .join()
        .map_err(|_| format!("Git output reader failed while attempting to {operation}."))?
        .map_err(|error| {
            format!("Could not read Git output while attempting to {operation}: {error}")
        })?;
    let stderr = stderr_reader
        .join()
        .map_err(|_| format!("Git error reader failed while attempting to {operation}."))?
        .map_err(|error| {
            format!("Could not read Git errors while attempting to {operation}: {error}")
        })?;

    if !status.success() {
        let mut detail = String::from_utf8_lossy(&stderr.bytes).trim().to_owned();
        if detail.is_empty() {
            detail = format!("Git exited with {status}");
        } else if stderr.truncated {
            detail.push_str(" …");
        }
        return Err(format!("Could not {operation}: {detail}"));
    }

    Ok(GitOutput {
        stdout: stdout.bytes,
        stdout_truncated: stdout.truncated,
    })
}

fn read_bounded(mut reader: impl Read, limit: usize) -> io::Result<BoundedRead> {
    let mut bytes = Vec::with_capacity(limit.min(16 * 1024));
    let mut buffer = [0_u8; 8 * 1024];
    let mut truncated = false;
    loop {
        let read = reader.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        let remaining = limit.saturating_sub(bytes.len());
        let keep = read.min(remaining);
        bytes.extend_from_slice(&buffer[..keep]);
        if keep < read {
            truncated = true;
        }
    }
    Ok(BoundedRead { bytes, truncated })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static TEST_SEQUENCE: AtomicU64 = AtomicU64::new(0);

    struct TestWorkspace {
        path: PathBuf,
    }

    impl TestWorkspace {
        fn new(name: &str) -> Self {
            let unique = TEST_SEQUENCE.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "greencube-checkpoint-test-{name}-{}-{unique}",
                std::process::id()
            ));
            fs::create_dir_all(&path).expect("create test workspace");
            Self { path }
        }

        fn string(&self) -> String {
            self.path.to_string_lossy().into_owned()
        }

        fn write(&self, relative: &str, content: &str) {
            let path = self.path.join(relative);
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent).expect("create source parent");
            }
            fs::write(path, content).expect("write source");
        }

        fn read(&self, relative: &str) -> String {
            fs::read_to_string(self.path.join(relative)).expect("read source")
        }
    }

    impl Drop for TestWorkspace {
        fn drop(&mut self) {
            if self
                .path
                .file_name()
                .and_then(OsStr::to_str)
                .is_some_and(|name| name.starts_with("greencube-checkpoint-test-"))
            {
                let _ = fs::remove_dir_all(&self.path);
            }
        }
    }

    fn direct_git(workspace: &Path, arguments: &[&str]) -> String {
        let git_executable = resolve_git_executable().expect("resolve test Git executable");
        let empty_global_config = empty_global_git_config().expect("create test Git configuration");
        let mut command = Command::new(git_executable);
        command.no_console_window();
        apply_safe_git_environment(&mut command, &empty_global_config);
        let output = command
            .args(arguments)
            .current_dir(workspace)
            .output()
            .expect("run test Git");
        assert!(
            output.status.success(),
            "git {:?}: {}",
            arguments,
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8_lossy(&output.stdout).trim().to_owned()
    }

    #[test]
    fn resolved_git_executable_is_canonical_and_absolute() {
        let executable = resolve_git_executable().unwrap();
        assert!(executable.is_absolute());
        assert!(executable.is_file());
        assert_eq!(
            git_compatible_path(fs::canonicalize(&executable).unwrap()),
            executable
        );
    }

    #[test]
    fn inherited_malicious_git_environment_is_removed() {
        const CHILD_MARKER: &str = "GREENCUBE_CHECKPOINT_MALICIOUS_ENV_CHILD";
        if env::var_os(CHILD_MARKER).is_some() {
            let workspace = TestWorkspace::new("malicious-env-child");
            workspace.write(".gitattributes", "*.txt filter=from-env\n");
            workspace.write("source.txt", "safe source\n");
            let checkpoint = create_code_checkpoint(&workspace.string(), Some("Isolated")).unwrap();
            assert_eq!(checkpoint.file_count, 2);
            assert!(workspace.path.join(".git").is_dir());
            return;
        }

        let output = Command::new(env::current_exe().expect("current test executable"))
            .args([
                "--exact",
                "code_checkpoints::tests::inherited_malicious_git_environment_is_removed",
                "--nocapture",
            ])
            .env(CHILD_MARKER, "1")
            .env("GIT_DIR", "redirected-git-dir")
            .env("GIT_WORK_TREE", "redirected-work-tree")
            .env("GIT_COMMON_DIR", "redirected-common-dir")
            .env("GIT_OBJECT_DIRECTORY", "redirected-object-dir")
            .env(
                "GIT_ALTERNATE_OBJECT_DIRECTORIES",
                "redirected-alternate-objects",
            )
            .env("GIT_INDEX_FILE", "redirected-index")
            .env("GIT_NAMESPACE", "redirected-namespace")
            .env("GIT_EXEC_PATH", "redirected-exec-path")
            .env("GIT_EXTERNAL_DIFF", "definitely-not-a-real-command")
            .env("GIT_CONFIG_GLOBAL", "redirected-global-config")
            .env("GIT_CONFIG_SYSTEM", "redirected-system-config")
            .env("GIT_CONFIG_COUNT", "2")
            .env("GIT_CONFIG_KEY_0", "filter.from-env.clean")
            .env("GIT_CONFIG_VALUE_0", "definitely-not-a-real-filter-command")
            .env("GIT_CONFIG_KEY_1", "filter.from-env.required")
            .env("GIT_CONFIG_VALUE_1", "true")
            .env("GIT_REPLACE_REF_BASE", "refs/redirected/")
            .output()
            .expect("run isolated malicious-environment test");

        assert!(
            output.status.success(),
            "child test failed:\nstdout: {}\nstderr: {}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }

    #[test]
    fn unsafe_local_filter_configuration_is_rejected_before_staging() {
        let workspace = TestWorkspace::new("local-filter");
        direct_git(&workspace.path, &["init", "--quiet"]);
        workspace.write(".gitattributes", "*.txt filter=host-command\n");
        workspace.write("source.txt", "must not reach a filter\n");

        let mut config = OpenOptions::new()
            .append(true)
            .open(workspace.path.join(".git/config"))
            .unwrap();
        config
            .write_all(
                b"\n[filter \"host-command\"]\n\tclean = definitely-not-a-real-command\n\trequired = true\n",
            )
            .unwrap();
        drop(config);

        let error = create_code_checkpoint(&workspace.string(), Some("Blocked")).unwrap_err();
        assert!(error.contains("unsafe local Git configuration"));
        assert!(error.contains("filter.host-command.clean"));
        assert!(list_private_checkpoint_refs(&workspace.path).is_empty());
    }

    #[test]
    fn local_includes_and_diff_commands_are_rejected_fail_closed() {
        let cases = [
            (
                "local-include",
                "\n[include]\n\tpath = ../outside.gitconfig\n",
                "include.path",
            ),
            (
                "external-diff",
                "\n[diff]\n\texternal = definitely-not-a-real-command\n",
                "diff.external",
            ),
            (
                "textconv",
                "\n[diff \"host-command\"]\n\ttextconv = definitely-not-a-real-command\n",
                "diff.host-command.textconv",
            ),
        ];

        for (name, unsafe_config, expected_key) in cases {
            let workspace = TestWorkspace::new(name);
            direct_git(&workspace.path, &["init", "--quiet"]);
            workspace.write("source.txt", "safe\n");
            let mut config = OpenOptions::new()
                .append(true)
                .open(workspace.path.join(".git/config"))
                .unwrap();
            config.write_all(unsafe_config.as_bytes()).unwrap();
            drop(config);

            let error = create_code_checkpoint(&workspace.string(), Some("Blocked")).unwrap_err();
            assert!(
                error.contains(expected_key),
                "expected `{expected_key}` in `{error}`"
            );
            assert!(list_private_checkpoint_refs(&workspace.path).is_empty());
        }
    }

    fn list_private_checkpoint_refs(workspace: &Path) -> String {
        direct_git(workspace, &["for-each-ref", CHECKPOINT_REF_PREFIX])
    }

    #[test]
    fn creates_private_ref_without_creating_or_moving_a_branch() {
        let workspace = TestWorkspace::new("private-ref");
        workspace.write("src/main.rs", "fn main() {}\n");

        let checkpoint =
            create_code_checkpoint(&workspace.string(), Some("Initial source")).unwrap();

        assert!(workspace.path.join(".git").is_dir());
        assert_eq!(checkpoint.label, "Initial source");
        assert_eq!(checkpoint.file_count, 1);
        assert!(validate_checkpoint_id(&checkpoint.id).is_ok());
        assert_eq!(
            direct_git(&workspace.path, &["symbolic-ref", "--short", "HEAD"]),
            "greencube-workspace"
        );
        assert!(direct_git(&workspace.path, &["for-each-ref", "refs/heads/"]).is_empty());
        assert_eq!(
            direct_git(
                &workspace.path,
                &[
                    "rev-parse",
                    &format!("{CHECKPOINT_REF_PREFIX}{}", checkpoint.id)
                ]
            ),
            checkpoint.commit_id
        );
    }

    #[test]
    fn nested_workspace_never_uses_parent_repository() {
        let parent = TestWorkspace::new("parent-repository");
        direct_git(&parent.path, &["init", "--quiet"]);
        let child_path = parent.path.join("dedicated-agent");
        fs::create_dir_all(&child_path).unwrap();
        fs::write(child_path.join("app.js"), "export const value = 1;\n").unwrap();

        let checkpoint =
            create_code_checkpoint(&child_path.to_string_lossy(), Some("Child")).unwrap();

        assert!(child_path.join(".git").is_dir());
        assert!(direct_git(&parent.path, &["for-each-ref", CHECKPOINT_REF_PREFIX]).is_empty());
        assert_eq!(checkpoint.file_count, 1);
    }

    #[test]
    fn generated_directories_and_files_are_never_snapshotted() {
        let workspace = TestWorkspace::new("exclusions");
        workspace.write("src/lib.rs", "pub fn value() -> u8 { 1 }\n");
        workspace.write("node_modules/package/index.js", "generated\n");
        workspace.write("crates/core/target/debug/app", "generated\n");
        workspace.write("dist/app.js", "generated\n");
        workspace.write("pkg/__pycache__/module.pyc", "generated\n");
        workspace.write("pkg/module.pyc", "generated\n");

        let checkpoint = create_code_checkpoint(&workspace.string(), None).unwrap();
        let tree = direct_git(
            &workspace.path,
            &["ls-tree", "-r", "--name-only", &checkpoint.commit_id],
        );

        assert_eq!(checkpoint.file_count, 1);
        assert_eq!(tree, "src/lib.rs");
    }

    #[test]
    fn hooks_are_not_invoked_and_normal_index_is_untouched() {
        let workspace = TestWorkspace::new("hooks");
        direct_git(&workspace.path, &["init", "--quiet"]);
        workspace.write("normal-index.txt", "kept in normal index\n");
        direct_git(&workspace.path, &["add", "normal-index.txt"]);
        workspace.write(
            ".git/hooks/pre-commit",
            "#!/bin/sh\ntouch hook-ran\nexit 1\n",
        );
        workspace.write("checkpoint-only.txt", "checkpoint\n");
        let before = direct_git(&workspace.path, &["ls-files", "--stage"]);

        create_code_checkpoint(&workspace.string(), Some("No hooks")).unwrap();

        let after = direct_git(&workspace.path, &["ls-files", "--stage"]);
        assert_eq!(before, after);
        assert!(!workspace.path.join("hook-ran").exists());
    }

    #[test]
    fn lists_newest_checkpoints_with_sanitized_labels() {
        let workspace = TestWorkspace::new("list");
        workspace.write("file.txt", "one\n");
        let first =
            create_code_checkpoint(&workspace.string(), Some(" First\n\tcheckpoint ")).unwrap();
        workspace.write("file.txt", "two\n");
        let second = create_code_checkpoint(&workspace.string(), Some("Second")).unwrap();

        let checkpoints = list_code_checkpoints(&workspace.string()).unwrap();
        assert_eq!(checkpoints.len(), 2);
        assert!(checkpoints.iter().any(|item| item.id == first.id));
        assert!(checkpoints.iter().any(|item| item.id == second.id));
        assert_eq!(first.label, "First checkpoint");
        assert!(checkpoints.iter().all(|item| item.file_count == 1));
    }

    #[test]
    fn diffs_checkpoints_and_current_workspace() {
        let workspace = TestWorkspace::new("diff");
        workspace.write("file.txt", "one\n");
        let first = create_code_checkpoint(&workspace.string(), Some("One")).unwrap();
        workspace.write("file.txt", "two\n");
        workspace.write("added.txt", "new\n");
        let second = create_code_checkpoint(&workspace.string(), Some("Two")).unwrap();

        let between = diff_code_checkpoints(&workspace.string(), &first.id, &second.id).unwrap();
        assert_eq!(
            between.from_checkpoint_id.as_deref(),
            Some(first.id.as_str())
        );
        assert_eq!(
            between.to_checkpoint_id.as_deref(),
            Some(second.id.as_str())
        );
        assert!(between.files.contains(&"file.txt".to_owned()));
        assert!(between.files.contains(&"added.txt".to_owned()));
        assert!(between.patch.contains("+two"));

        workspace.write("file.txt", "three\n");
        let live = diff_code_checkpoint(&workspace.string(), &second.id).unwrap();
        assert_eq!(live.to_checkpoint_id, None);
        assert_eq!(live.files, vec!["file.txt"]);
        assert!(live.patch.contains("+three"));
    }

    #[test]
    fn diff_output_is_bounded_and_reports_truncation() {
        let workspace = TestWorkspace::new("bounded-diff");
        workspace.write("large.txt", "before\n");
        let checkpoint = create_code_checkpoint(&workspace.string(), Some("Small")).unwrap();

        let mut large = String::with_capacity(MAX_DIFF_BYTES * 2);
        for index in 0..40_000 {
            large.push_str(&format!("new line {index:05} with additional content\n"));
        }
        workspace.write("large.txt", &large);

        let diff = diff_code_checkpoint(&workspace.string(), &checkpoint.id).unwrap();
        assert!(diff.truncated);
        assert!(diff.patch.len() <= MAX_DIFF_BYTES);
    }

    #[test]
    fn restore_creates_safety_checkpoint_and_preserves_generated_files() {
        let workspace = TestWorkspace::new("restore");
        workspace.write("src/main.rs", "fn main() { println!(\"old\"); }\n");
        workspace.write("keep.txt", "old\n");
        workspace.write("target/debug/generated.bin", "keep generated\n");
        let old = create_code_checkpoint(&workspace.string(), Some("Old")).unwrap();

        workspace.write("src/main.rs", "fn main() { println!(\"new\"); }\n");
        workspace.write("added.txt", "remove on restore\n");
        fs::remove_file(workspace.path.join("keep.txt")).unwrap();
        let new = create_code_checkpoint(&workspace.string(), Some("New")).unwrap();

        let restored = restore_code_checkpoint(&workspace.string(), &old.id).unwrap();

        assert_eq!(restored.restored_checkpoint_id, old.id);
        assert_eq!(
            workspace.read("src/main.rs"),
            "fn main() { println!(\"old\"); }\n"
        );
        assert_eq!(workspace.read("keep.txt"), "old\n");
        assert!(!workspace.path.join("added.txt").exists());
        assert_eq!(
            workspace.read("target/debug/generated.bin"),
            "keep generated\n"
        );
        assert!(restored.files_removed >= 1);

        // The automatic snapshot is a real rollback point for the pre-restore
        // state, and restoring it does not need the normal branch.
        restore_code_checkpoint(&workspace.string(), &restored.safety_checkpoint.id).unwrap();
        assert_eq!(
            workspace.read("src/main.rs"),
            "fn main() { println!(\"new\"); }\n"
        );
        assert!(workspace.path.join("added.txt").exists());
        assert!(!workspace.path.join("keep.txt").exists());

        let new_to_safety =
            diff_code_checkpoints(&workspace.string(), &new.id, &restored.safety_checkpoint.id)
                .unwrap();
        assert!(new_to_safety.files.is_empty());
    }

    #[test]
    fn ignored_source_is_captured_in_the_pre_restore_safety_checkpoint() {
        let workspace = TestWorkspace::new("ignored-rollback");
        workspace.write(".gitignore", "local-state.txt\n");
        workspace.write("local-state.txt", "version one\n");
        let old = create_code_checkpoint(&workspace.string(), Some("Old ignored state")).unwrap();
        assert_eq!(old.file_count, 2);

        workspace.write("local-state.txt", "version two\n");
        let restored = restore_code_checkpoint(&workspace.string(), &old.id).unwrap();
        assert_eq!(workspace.read("local-state.txt"), "version one\n");

        restore_code_checkpoint(&workspace.string(), &restored.safety_checkpoint.id).unwrap();
        assert_eq!(workspace.read("local-state.txt"), "version two\n");
    }

    #[test]
    fn symbolic_link_tree_entries_are_never_restorable() {
        let object_id = "0123456789abcdef0123456789abcdef01234567";
        let serialized = format!("120000 blob {object_id}\tredirected\0");
        let error = parse_regular_tree_paths(serialized.as_bytes()).unwrap_err();
        assert!(error.contains("symbolic link"));

        let regular = format!("100644 blob {object_id}\tsrc/main.rs\0");
        assert_eq!(
            parse_regular_tree_paths(regular.as_bytes()).unwrap(),
            vec!["src/main.rs"]
        );
    }

    #[test]
    fn live_source_redirects_are_rejected_before_snapshot_or_restore() {
        let workspace = TestWorkspace::new("source-redirect");
        let outside = TestWorkspace::new("source-redirect-outside");
        outside.write("outside.txt", "outside\n");
        let redirect = workspace.path.join("redirected");
        if !try_create_directory_redirect(&outside.path, &redirect) {
            return;
        }

        let metadata = fs::symlink_metadata(&redirect).unwrap();
        assert!(is_redirected_metadata(&metadata));
        assert!(preflight_restore_path(&workspace.path, "redirected/outside.txt").is_err());
        let error = create_code_checkpoint(&workspace.string(), Some("Blocked")).unwrap_err();
        assert!(error.contains("redirected path"));
        remove_directory_redirect(&redirect);
    }

    #[test]
    fn redirected_git_storage_is_rejected() {
        let workspace = TestWorkspace::new("git-storage-redirect");
        let outside = TestWorkspace::new("git-storage-redirect-outside");
        direct_git(&workspace.path, &["init", "--quiet"]);
        let refs = workspace.path.join(".git/refs");
        fs::remove_dir_all(&refs).unwrap();
        if !try_create_directory_redirect(&outside.path, &refs) {
            fs::create_dir_all(&refs).unwrap();
            return;
        }
        workspace.write("source.txt", "safe\n");

        let error = create_code_checkpoint(&workspace.string(), Some("Blocked")).unwrap_err();
        assert!(error.contains("redirected Git path") || error.contains("redirected Git metadata"));
        remove_directory_redirect(&refs);
    }

    #[cfg(unix)]
    fn try_create_directory_redirect(target: &Path, link: &Path) -> bool {
        std::os::unix::fs::symlink(target, link).is_ok()
    }

    #[cfg(windows)]
    fn try_create_directory_redirect(target: &Path, link: &Path) -> bool {
        std::os::windows::fs::symlink_dir(target, link).is_ok()
    }

    #[cfg(unix)]
    fn remove_directory_redirect(link: &Path) {
        fs::remove_file(link).unwrap();
    }

    #[cfg(windows)]
    fn remove_directory_redirect(link: &Path) {
        fs::remove_dir(link).unwrap();
    }

    #[test]
    fn invalid_checkpoint_ids_cannot_be_revisions_or_options() {
        let workspace = TestWorkspace::new("invalid-id");
        workspace.write("file.txt", "safe\n");
        create_code_checkpoint(&workspace.string(), None).unwrap();

        for invalid in [
            "HEAD",
            "--help",
            "../main",
            "cp-0123456789abcdef0123456789abcdeg",
            "cp-0123",
            "cp-0123456789ABCDEF0123456789ABCDEF",
            "cp-0123456789abcdef0123456789abcdef/extra",
        ] {
            let error = diff_code_checkpoint(&workspace.string(), invalid).unwrap_err();
            assert!(error.contains("Invalid checkpoint ID"));
        }
    }

    #[test]
    fn restore_path_validation_blocks_metadata_and_traversal() {
        let workspace = TestWorkspace::new("unsafe-path");
        assert!(preflight_restore_path(&workspace.path, "../outside").is_err());
        assert!(preflight_restore_path(&workspace.path, ".git/config").is_err());
        assert!(preflight_restore_path(&workspace.path, "src/../../outside").is_err());
        assert!(preflight_restore_path(&workspace.path, "target/debug/app.exe").is_err());
        assert!(preflight_restore_path(&workspace.path, "src/cache.pyc").is_err());
        assert!(preflight_restore_path(&workspace.path, "src/main.rs").is_ok());
    }

    #[test]
    fn empty_workspace_has_a_valid_checkpoint() {
        let workspace = TestWorkspace::new("empty");
        let checkpoint = create_code_checkpoint(&workspace.string(), Some("Empty")).unwrap();
        assert_eq!(checkpoint.file_count, 0);
        assert_eq!(list_code_checkpoints(&workspace.string()).unwrap().len(), 1);
    }
}
