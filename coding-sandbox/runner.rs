use std::env;
use std::ffi::{OsStr, OsString};
use std::fs;
use std::io;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Command, ExitCode, Stdio};
use std::thread;
use std::time::{Duration, Instant};

extern "C" {
    fn kill(pid: i32, signal: i32) -> i32;
    fn setpgid(pid: i32, process_group: i32) -> i32;
}

const INPUT_ROOT: &str = "/input";
const WORK_ROOT: &str = "/work/project";
const MAX_ENTRIES: usize = 60_000;
const MAX_FILES: usize = 50_000;
const MAX_BYTES: u64 = 2 * 1024 * 1024 * 1024;
const MAX_DEPTH: usize = 64;
const COMMAND_TIMEOUT: Duration = Duration::from_secs(175);

#[derive(Default)]
struct CopyBudget {
    entries: usize,
    files: usize,
    bytes: u64,
}

#[derive(Clone, Copy)]
enum Runner {
    Npm,
    Pnpm,
    Yarn,
    Bun,
    Cargo,
    Python,
}

#[derive(Clone, Copy)]
enum Task {
    Test,
    Build,
    Check,
    Typecheck,
    TypeCheck,
}

fn main() -> ExitCode {
    match run() {
        Ok(code) if (0..=255).contains(&code) => ExitCode::from(code as u8),
        Ok(_) => ExitCode::FAILURE,
        Err(message) => {
            eprintln!("GreenCube isolated runner: {message}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<i32, String> {
    let arguments = env::args_os().collect::<Vec<_>>();
    if arguments.len() != 4 || arguments[1] != "validate" {
        return Err("expected `validate <runner> <task>`".to_string());
    }
    let runner = parse_runner(&arguments[2])?;
    let task = parse_task(&arguments[3])?;
    validate_pair(runner, task)?;

    let input = Path::new(INPUT_ROOT);
    let work = Path::new(WORK_ROOT);
    if !input.is_dir() {
        return Err("the read-only project input is unavailable".to_string());
    }
    fs::create_dir_all(work)
        .map_err(|error| format!("could not prepare the temporary workspace: {error}"))?;
    fs::set_permissions(work, fs::Permissions::from_mode(0o700))
        .map_err(|error| format!("could not secure the temporary workspace: {error}"))?;

    let mut budget = CopyBudget::default();
    copy_directory(input, work, 0, &mut budget)?;
    run_fixed_command(work, runner, task)
}

fn parse_runner(value: &OsStr) -> Result<Runner, String> {
    match value.to_str() {
        Some("npm") => Ok(Runner::Npm),
        Some("pnpm") => Ok(Runner::Pnpm),
        Some("yarn") => Ok(Runner::Yarn),
        Some("bun") => Ok(Runner::Bun),
        Some("cargo") => Ok(Runner::Cargo),
        Some("python") => Ok(Runner::Python),
        _ => Err("unsupported validation runner".to_string()),
    }
}

fn parse_task(value: &OsStr) -> Result<Task, String> {
    match value.to_str() {
        Some("test") => Ok(Task::Test),
        Some("build") => Ok(Task::Build),
        Some("check") => Ok(Task::Check),
        Some("typecheck") => Ok(Task::Typecheck),
        Some("type-check") => Ok(Task::TypeCheck),
        _ => Err("unsupported validation task".to_string()),
    }
}

fn validate_pair(runner: Runner, task: Task) -> Result<(), String> {
    if matches!(runner, Runner::Cargo | Runner::Python) && !matches!(task, Task::Test | Task::Build)
    {
        return Err("that task is not available for this runner".to_string());
    }
    Ok(())
}

fn task_name(task: Task) -> &'static str {
    match task {
        Task::Test => "test",
        Task::Build => "build",
        Task::Check => "check",
        Task::Typecheck => "typecheck",
        Task::TypeCheck => "type-check",
    }
}

fn copy_directory(
    source: &Path,
    destination: &Path,
    depth: usize,
    budget: &mut CopyBudget,
) -> Result<(), String> {
    if depth > MAX_DEPTH {
        return Err(format!(
            "project tree exceeds the {MAX_DEPTH}-level depth limit"
        ));
    }
    let entries = fs::read_dir(source)
        .map_err(|error| format!("could not read `{}`: {error}", source.display()))?;
    for entry in entries {
        let entry = entry.map_err(|error| format!("could not inspect project input: {error}"))?;
        let name = entry.file_name();
        let source_path = entry.path();
        let metadata = fs::symlink_metadata(&source_path)
            .map_err(|error| format!("could not inspect `{}`: {error}", source_path.display()))?;

        budget.entries = budget.entries.saturating_add(1);
        if budget.entries > MAX_ENTRIES {
            return Err(format!(
                "project tree exceeds the {MAX_ENTRIES}-entry limit"
            ));
        }
        if metadata.file_type().is_symlink() {
            return Err(format!(
                "symbolic links are not allowed in isolated validation (`{}`)",
                source_path.display()
            ));
        }
        if sensitive_project_file(&source_path) {
            let relative = source_path.strip_prefix(INPUT_ROOT).unwrap_or(&source_path);
            return Err(format!(
                "sensitive configuration is not allowed in isolated validation (`{}`)",
                relative.display()
            ));
        }
        if should_skip_entry(&name, metadata.is_dir()) {
            continue;
        }

        let destination_path = destination.join(&name);
        if metadata.is_dir() {
            fs::create_dir(&destination_path).map_err(|error| {
                format!(
                    "could not create temporary directory `{}`: {error}",
                    destination_path.display()
                )
            })?;
            fs::set_permissions(&destination_path, fs::Permissions::from_mode(0o700)).map_err(
                |error| {
                    format!(
                        "could not secure temporary directory `{}`: {error}",
                        destination_path.display()
                    )
                },
            )?;
            copy_directory(&source_path, &destination_path, depth + 1, budget)?;
        } else if metadata.is_file() {
            budget.files = budget.files.saturating_add(1);
            budget.bytes = budget.bytes.saturating_add(metadata.len());
            if budget.files > MAX_FILES || budget.bytes > MAX_BYTES {
                return Err("project source exceeds the isolated-copy budget".to_string());
            }
            fs::copy(&source_path, &destination_path).map_err(|error| {
                format!(
                    "could not copy `{}` into the temporary workspace: {error}",
                    source_path.display()
                )
            })?;
            let safe_mode = (metadata.permissions().mode() & 0o777) | 0o600;
            fs::set_permissions(&destination_path, fs::Permissions::from_mode(safe_mode)).map_err(
                |error| {
                    format!(
                        "could not secure temporary file `{}`: {error}",
                        destination_path.display()
                    )
                },
            )?;
        } else {
            return Err(format!(
                "non-regular project entry is not allowed (`{}`)",
                source_path.display()
            ));
        }
    }
    Ok(())
}

fn should_skip_entry(name: &OsStr, is_directory: bool) -> bool {
    let normalized = name.to_string_lossy().to_ascii_lowercase();
    normalized == ".git"
        || (is_directory
            && matches!(
                normalized.as_str(),
                "node_modules"
                    | "target"
                    | "dist"
                    | "build"
                    | "out"
                    | ".next"
                    | ".nuxt"
                    | ".svelte-kit"
                    | "coverage"
                    | ".cache"
                    | "__pycache__"
                    | "__pypackages__"
                    | ".pytest_cache"
                    | ".mypy_cache"
                    | ".ruff_cache"
                    | ".venv"
                    | "venv"
                    | ".tox"
            ))
}

fn sensitive_project_file(path: &Path) -> bool {
    let components = path
        .strip_prefix(INPUT_ROOT)
        .unwrap_or(path)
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
    ) || name == ".env"
    {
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

fn fixed_command(runner: Runner, task: Task) -> (&'static str, Vec<OsString>) {
    let task = task_name(task);
    match runner {
        Runner::Npm => (
            "npm",
            vec!["--ignore-scripts".into(), "run".into(), task.into()],
        ),
        Runner::Pnpm => ("pnpm", vec!["run".into(), task.into()]),
        Runner::Yarn => ("yarn", vec!["run".into(), task.into()]),
        Runner::Bun => ("bun", vec!["run".into(), task.into()]),
        Runner::Cargo if task == "test" => ("cargo", vec!["test".into()]),
        Runner::Cargo => ("cargo", vec!["build".into()]),
        Runner::Python if task == "test" => ("python3", vec!["-m".into(), "pytest".into()]),
        Runner::Python => (
            "python3",
            vec!["-m".into(), "compileall".into(), ".".into()],
        ),
    }
}

fn run_fixed_command(work: &Path, runner: Runner, task: Task) -> Result<i32, String> {
    let (executable, arguments) = fixed_command(runner, task);
    let mut command = Command::new(executable);
    command
        .args(arguments)
        .current_dir(work)
        .stdin(Stdio::null())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .env_clear()
        .env(
            "PATH",
            "/usr/local/cargo/bin:/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin",
        )
        .env("HOME", "/tmp")
        .env("CI", "1")
        .env("NO_COLOR", "1")
        .env("RUSTUP_HOME", "/usr/local/rustup")
        .env("CARGO_HOME", "/tmp/cargo")
        .env("npm_config_cache", "/tmp/npm");
    // Put the fixed validation command and every descendant it creates into
    // a dedicated process group so the watchdog can terminate the whole tree.
    unsafe {
        command.pre_exec(|| {
            if setpgid(0, 0) == 0 {
                Ok(())
            } else {
                Err(io::Error::last_os_error())
            }
        });
    }

    let mut child = command
        .spawn()
        .map_err(|error| format!("could not start `{executable}`: {error}"))?;
    let process_group = child.id() as i32;
    let deadline = Instant::now() + COMMAND_TIMEOUT;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Ok(status.code().unwrap_or(1)),
            Ok(None) if Instant::now() < deadline => thread::sleep(Duration::from_millis(50)),
            Ok(None) => {
                kill_process_group(process_group);
                let _ = child.wait();
                eprintln!(
                    "GreenCube isolated runner: validation timed out after {} seconds",
                    COMMAND_TIMEOUT.as_secs()
                );
                return Ok(124);
            }
            Err(error) => {
                kill_process_group(process_group);
                let _ = child.wait();
                return Err(format!("could not monitor `{executable}`: {error}"));
            }
        }
    }
}

fn kill_process_group(process_group: i32) {
    const SIGKILL: i32 = 9;
    // A negative PID addresses the entire child process group. The return
    // value is intentionally ignored: the process may already have exited.
    unsafe {
        let _ = kill(-process_group, SIGKILL);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn npm_validation_uses_ignore_scripts_before_run() {
        let (executable, arguments) = fixed_command(Runner::Npm, Task::Test);
        assert_eq!(executable, "npm");
        assert_eq!(
            arguments,
            vec![
                OsString::from("--ignore-scripts"),
                OsString::from("run"),
                OsString::from("test")
            ]
        );
    }

    #[test]
    fn python_build_validation_compiles_without_build_dependencies() {
        let (executable, arguments) = fixed_command(Runner::Python, Task::Build);
        assert_eq!(executable, "python3");
        assert_eq!(
            arguments,
            vec![
                OsString::from("-m"),
                OsString::from("compileall"),
                OsString::from(".")
            ]
        );
    }
}
