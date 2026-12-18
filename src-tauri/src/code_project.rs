//! Sandboxed filesystem access for the Code workspace.
//!
//! A project is a real folder chosen by the person. Unlike the original
//! single-page implementation, project paths may contain nested directories
//! (`src/components/Button.tsx`) and the file list is recursive. Every path is
//! still normalized and checked against the selected root, and symlink
//! traversal is rejected so generated paths cannot escape the project.

use std::io::Write;
use std::path::{Component, Path, PathBuf};

use serde::Serialize;

const MAX_VISIBLE_FILES: usize = 1_500;
const MAX_TREE_DEPTH: usize = 16;
const MAX_EDITABLE_FILE_BYTES: u64 = 2 * 1024 * 1024;

const IGNORED_DIRECTORIES: &[&str] = &[
    ".git",
    ".idea",
    ".next",
    ".nuxt",
    ".svelte-kit",
    ".turbo",
    ".vscode",
    "build",
    "coverage",
    "dist",
    "node_modules",
    "out",
    "target",
    "vendor",
];

const TEXT_EXTENSIONS: &[&str] = &[
    "astro", "bat", "c", "cjs", "conf", "cpp", "cs", "css", "csv", "go", "graphql", "gql", "h",
    "hpp", "htm", "html", "ini", "java", "js", "json", "jsx", "kt", "kts", "lock", "md", "mjs",
    "php", "ps1", "py", "rb", "rs", "scss", "sh", "sql", "svelte", "svg", "swift", "toml", "ts",
    "tsx", "txt", "vue", "xml", "yaml", "yml",
];

const TEXT_FILE_NAMES: &[&str] = &[
    ".dockerignore",
    ".editorconfig",
    ".env.example",
    ".eslintrc",
    ".gitignore",
    ".prettierignore",
    ".prettierrc",
    "dockerfile",
    "license",
    "makefile",
    "readme",
];

#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub struct CodeProjectFileEntry {
    /// Forward-slash-separated path relative to the selected project folder.
    pub name: String,
    pub language: String,
    pub size: u64,
}

pub fn language_for(name: &str) -> String {
    let file_name = name.rsplit(['/', '\\']).next().unwrap_or(name);
    let extension = file_name.rsplit('.').next().unwrap_or("").to_lowercase();
    match extension.as_str() {
        "html" | "htm" => "html",
        "css" | "scss" => "css",
        "js" | "mjs" | "cjs" => "javascript",
        "jsx" => "javascriptreact",
        "ts" => "typescript",
        "tsx" => "typescriptreact",
        "json" | "lock" => "json",
        "md" => "markdown",
        "rs" => "rust",
        "py" => "python",
        "go" => "go",
        "java" => "java",
        "c" | "h" => "c",
        "cpp" | "hpp" => "cpp",
        "cs" => "csharp",
        "php" => "php",
        "rb" => "ruby",
        "swift" => "swift",
        "vue" => "vue",
        "svelte" => "svelte",
        "astro" => "html",
        "sql" => "sql",
        "graphql" | "gql" => "graphql",
        "sh" => "shell",
        "ps1" => "powershell",
        "bat" | "cmd" => "bat",
        "toml" => "toml",
        "xml" | "svg" => "xml",
        "yaml" | "yml" => "yaml",
        _ => "plaintext",
    }
    .to_string()
}

fn is_visible_text_file(path: &Path) -> bool {
    let Some(file_name) = path.file_name().and_then(|name| name.to_str()) else {
        return false;
    };
    let lower_name = crate::text_safe::lower(&file_name);
    if TEXT_FILE_NAMES.contains(&lower_name.as_str()) {
        return true;
    }
    path.extension()
        .and_then(|extension| extension.to_str())
        .map(|extension| TEXT_EXTENSIONS.contains(&extension.to_lowercase().as_str()))
        .unwrap_or(false)
}

pub(crate) fn normalize_relative_path(file_name: &str) -> Result<PathBuf, String> {
    let value = file_name.trim();
    if value.is_empty() {
        return Err("File path cannot be empty.".to_string());
    }

    let mut relative = PathBuf::new();
    for component in Path::new(value).components() {
        match component {
            Component::Normal(part) => {
                let lower = crate::text_safe::lower(&part.to_string_lossy());
                if IGNORED_DIRECTORIES.contains(&lower.as_str()) || lower.starts_with(".greencube-")
                {
                    return Err(format!(
                        "'{value}' targets a generated or protected project directory."
                    ));
                }
                relative.push(part);
            }
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(format!("'{value}' is not a valid project-relative path."));
            }
        }
    }
    if relative.as_os_str().is_empty() {
        return Err("File path cannot be empty.".to_string());
    }
    let leaf = relative
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("")
        .to_lowercase();
    if matches!(leaf.as_str(), ".env" | ".npmrc") {
        return Err(format!(
            "'{value}' is a secret-bearing configuration file and is not editable here. Use an .env.example instead."
        ));
    }
    Ok(relative)
}

fn canonical_project_root(folder_path: &str) -> Result<PathBuf, String> {
    let root = Path::new(folder_path);
    if !root.is_dir() {
        return Err(format!("'{folder_path}' is not a folder."));
    }
    root.canonicalize()
        .map_err(|error| format!("Failed to resolve project folder '{folder_path}': {error}"))
}

/// Resolve a nested project-relative path and reject symlink components.
fn resolve_within_folder(folder_path: &str, file_name: &str) -> Result<PathBuf, String> {
    let root = canonical_project_root(folder_path)?;
    let relative = normalize_relative_path(file_name)?;
    let mut current = root.clone();
    for component in relative.components() {
        current.push(component.as_os_str());
        if let Ok(metadata) = std::fs::symlink_metadata(&current) {
            if metadata.file_type().is_symlink() {
                return Err(format!(
                    "'{file_name}' crosses a symbolic link, which is not allowed in the Code workspace."
                ));
            }
        }
    }
    if !current.starts_with(&root) {
        return Err(format!(
            "'{file_name}' escapes the selected project folder."
        ));
    }
    Ok(current)
}

fn relative_display(root: &Path, path: &Path) -> Option<String> {
    path.strip_prefix(root)
        .ok()
        .map(|relative| relative.to_string_lossy().replace('\\', "/"))
}

fn collect_files(
    root: &Path,
    directory: &Path,
    depth: usize,
    output: &mut Vec<CodeProjectFileEntry>,
) -> Result<(), String> {
    if depth > MAX_TREE_DEPTH || output.len() >= MAX_VISIBLE_FILES {
        return Ok(());
    }
    let mut entries = std::fs::read_dir(directory)
        .map_err(|error| format!("Failed to read '{}': {error}", directory.display()))?
        .filter_map(Result::ok)
        .collect::<Vec<_>>();
    entries.sort_by_key(|entry| entry.file_name().to_string_lossy().to_lowercase());

    for entry in entries {
        if output.len() >= MAX_VISIBLE_FILES {
            break;
        }
        let path = entry.path();
        let file_type = match entry.file_type() {
            Ok(file_type) => file_type,
            Err(_) => continue,
        };
        if file_type.is_symlink() {
            continue;
        }
        if file_type.is_dir() {
            let lower = crate::text_safe::lower(&entry.file_name().to_string_lossy());
            if !IGNORED_DIRECTORIES.contains(&lower.as_str()) {
                collect_files(root, &path, depth + 1, output)?;
            }
            continue;
        }
        if !file_type.is_file() || !is_visible_text_file(&path) {
            continue;
        }
        let metadata = match entry.metadata() {
            Ok(metadata) => metadata,
            Err(_) => continue,
        };
        if metadata.len() > MAX_EDITABLE_FILE_BYTES {
            continue;
        }
        let Some(name) = relative_display(root, &path) else {
            continue;
        };
        output.push(CodeProjectFileEntry {
            language: language_for(&name),
            name,
            size: metadata.len(),
        });
    }
    Ok(())
}

#[tauri::command]
pub fn list_code_project_files(folder_path: String) -> Result<Vec<CodeProjectFileEntry>, String> {
    let root = canonical_project_root(&folder_path)?;
    let mut files = Vec::new();
    collect_files(&root, &root, 0, &mut files)?;
    files.sort_by(|left, right| left.name.to_lowercase().cmp(&right.name.to_lowercase()));
    Ok(files)
}

#[tauri::command]
pub fn read_code_project_file(folder_path: String, file_name: String) -> Result<String, String> {
    read_existing_code_project_file(&folder_path, &file_name)?
        .ok_or_else(|| format!("'{file_name}' does not exist in this project."))
}

/// Read a project file while preserving the crucial distinction between a
/// missing path and an existing path that is unsafe or unreadable. Generation
/// may create the former, but must never treat the latter as a blank new file.
pub fn read_existing_code_project_file(
    folder_path: &str,
    file_name: &str,
) -> Result<Option<String>, String> {
    let path = resolve_within_folder(folder_path, file_name)?;
    let metadata = match std::fs::metadata(&path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(format!("Failed to inspect '{}': {error}", path.display())),
    };
    if !metadata.is_file() {
        return Err(format!("'{file_name}' exists but is not a regular file."));
    }
    if metadata.len() > MAX_EDITABLE_FILE_BYTES {
        return Err(format!(
            "'{file_name}' is too large to open in the Code workspace (maximum 2 MB)."
        ));
    }
    std::fs::read_to_string(&path)
        .map(Some)
        .map_err(|error| format!("Failed to read '{}': {error}", path.display()))
}

/// Largest file a person can add to a project from the Code tab.
const MAX_ADDED_FILE_BYTES: usize = 25 * 1024 * 1024;

/// A file the person attached in the Code tab, saved into the project folder
/// so what gets built can use it (a logo on the page, a CSV as data). Never
/// overwrites: a name already taken gets " (2)", " (3)"… Returns the name it
/// was saved under.
#[tauri::command]
pub fn add_file_to_code_project(folder_path: String, file_name: String, bytes: Vec<u8>) -> Result<String, String> {
    if bytes.len() > MAX_ADDED_FILE_BYTES {
        return Err(format!("'{file_name}' is too large to add to a project (maximum 25 MB)."));
    }
    let name = added_file_name(&file_name);
    let (stem, extension) = match name.rsplit_once('.') {
        Some((stem, extension)) if !stem.is_empty() => (stem.to_string(), format!(".{extension}")),
        _ => (name.clone(), String::new()),
    };
    for attempt in 1..100 {
        let candidate = if attempt == 1 { name.clone() } else { format!("{stem} ({attempt}){extension}") };
        let path = resolve_within_folder(&folder_path, &candidate)?;
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(mut file) => {
                use std::io::Write;
                file.write_all(&bytes)
                    .map_err(|error| format!("Could not save '{candidate}': {error}"))?;
                return Ok(candidate);
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(format!("Could not save '{candidate}': {error}")),
        }
    }
    Err(format!("Could not find a free name for '{file_name}' in this project."))
}

/// The last part of whatever path the browser handed over, without characters
/// Windows refuses in a file name.
fn added_file_name(raw: &str) -> String {
    let leaf = raw.rsplit(['/', '\\']).next().unwrap_or("").trim();
    let cleaned: String = leaf
        .chars()
        .map(|c| if matches!(c, '<' | '>' | ':' | '"' | '|' | '?' | '*') || c.is_control() { '_' } else { c })
        .collect();
    let cleaned = cleaned.trim_matches(|c: char| c == '.' || c.is_whitespace()).to_string();
    if cleaned.is_empty() { "file".to_string() } else { cleaned }
}

#[tauri::command]
pub fn create_code_project_file(folder_path: String, file_name: String) -> Result<(), String> {
    let path = resolve_within_folder(&folder_path, &file_name)?;
    let parent = path
        .parent()
        .ok_or_else(|| format!("'{file_name}' does not have a valid parent folder."))?;
    std::fs::create_dir_all(parent)
        .map_err(|error| format!("Failed to create '{}': {error}", parent.display()))?;
    // The explorer is filtered and bounded: absence from its list does not
    // imply absence on disk. Exclusive creation also closes the check/write race.
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .map(|_| ())
        .map_err(|error| format!("Could not create '{file_name}': {error}"))
}

#[tauri::command]
pub fn write_code_project_file(
    folder_path: String,
    file_name: String,
    content: String,
) -> Result<(), String> {
    if content.len() as u64 > MAX_EDITABLE_FILE_BYTES {
        return Err(
            "This file is too large to save in the Code workspace (maximum 2 MB).".to_string(),
        );
    }
    let path = resolve_within_folder(&folder_path, &file_name)?;
    if path.exists() {
        let metadata = std::fs::metadata(&path)
            .map_err(|error| format!("Failed to inspect '{}': {error}", path.display()))?;
        if !metadata.is_file() {
            return Err(format!(
                "'{file_name}' already exists and is not a regular file."
            ));
        }
    }
    let parent = path
        .parent()
        .ok_or_else(|| format!("'{file_name}' does not have a valid parent folder."))?;
    std::fs::create_dir_all(parent)
        .map_err(|error| format!("Failed to create '{}': {error}", parent.display()))?;
    atomic_write(&path, content.as_bytes())
}

/// Commit a generated multi-file change as one recoverable batch. Every target
/// is validated and every original is journaled in memory before the first
/// write. If a later replacement fails, earlier replacements are rolled back.
pub fn write_code_project_files_transactional(
    folder_path: &str,
    files: &[(String, String)],
) -> Result<(), String> {
    write_code_project_files_transactional_inner(folder_path, files, None)
}

/// Transactional project write that also refuses to overwrite a file whose
/// content changed after generation read it.
pub fn write_code_project_files_transactional_checked(
    folder_path: &str,
    files: &[(String, String)],
    expected_originals: &[(String, Option<String>)],
) -> Result<(), String> {
    write_code_project_files_transactional_inner(folder_path, files, Some(expected_originals))
}

fn write_code_project_files_transactional_inner(
    folder_path: &str,
    files: &[(String, String)],
    expected_originals: Option<&[(String, Option<String>)]>,
) -> Result<(), String> {
    let mut seen = std::collections::HashSet::new();
    let mut originals = Vec::with_capacity(files.len());
    for (name, content) in files {
        if content.len() as u64 > MAX_EDITABLE_FILE_BYTES {
            return Err(format!(
                "'{name}' is too large to save in the Code workspace (maximum 2 MB)."
            ));
        }
        let relative = normalize_relative_path(name)?;
        let normalized = relative.to_string_lossy().replace('\\', "/").to_lowercase();
        if !seen.insert(normalized) {
            return Err(format!(
                "The generated project contains duplicate path '{name}'."
            ));
        }
        let path = resolve_within_folder(folder_path, name)?;
        let original = match std::fs::metadata(&path) {
            Ok(metadata) => {
                if !metadata.is_file() {
                    return Err(format!("'{name}' exists and is not a regular file."));
                }
                if metadata.len() > MAX_EDITABLE_FILE_BYTES {
                    return Err(format!(
                        "'{name}' is too large for a safe whole-file replacement (maximum 2 MB)."
                    ));
                }
                Some(
                    std::fs::read(&path).map_err(|error| {
                        format!("Failed to journal '{}': {error}", path.display())
                    })?,
                )
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
            Err(error) => return Err(format!("Failed to inspect '{}': {error}", path.display())),
        };
        if let Some(expected_originals) = expected_originals {
            let expected = expected_originals
                .iter()
                .find(|(expected_name, _)| expected_name.eq_ignore_ascii_case(name))
                .ok_or_else(|| {
                    format!("Missing original-content snapshot for generated file '{name}'.")
                })?;
            let original_text = original
                .as_deref()
                .map(std::str::from_utf8)
                .transpose()
                .map_err(|_| {
                    format!(
                        "'{name}' is not valid UTF-8 and cannot be safely replaced by generation."
                    )
                })?;
            if original_text != expected.1.as_deref() {
                return Err(format!(
                    "'{name}' changed while the project was being generated. No generated files were written."
                ));
            }
        }
        originals.push((name.clone(), path, original));
    }

    let mut committed = 0usize;
    for (name, content) in files {
        let (_, current_path, journaled_original) = &originals[committed];
        let current_original = match std::fs::metadata(current_path) {
            Ok(metadata) if metadata.is_file() => {
                std::fs::read(current_path).map(Some).map_err(|error| {
                    format!(
                        "Failed to re-check '{}' before commit: {error}",
                        current_path.display()
                    )
                })
            }
            Ok(_) => Err(format!(
                "'{name}' changed into a non-file while the project was being generated."
            )),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(format!(
                "Failed to re-check '{}' before commit: {error}",
                current_path.display()
            )),
        };
        let write_result = match current_original {
            Ok(current) if current.as_ref() == journaled_original.as_ref() => {
                write_code_project_file(folder_path.to_string(), name.clone(), content.clone())
            }
            Ok(_) => Err(format!(
                "'{name}' changed while the project was being generated."
            )),
            Err(error) => Err(error),
        };
        if let Err(write_error) = write_result {
            let mut rollback_errors = Vec::new();
            for (_, path, original) in originals[..committed].iter().rev() {
                let rollback = match original {
                    Some(bytes) => atomic_write(path, bytes),
                    None => {
                        if path.exists() {
                            std::fs::remove_file(path).map_err(|error| {
                                format!("Failed to remove '{}': {error}", path.display())
                            })
                        } else {
                            Ok(())
                        }
                    }
                };
                if let Err(error) = rollback {
                    rollback_errors.push(error);
                }
            }
            return if rollback_errors.is_empty() {
                Err(format!(
                    "Project commit failed while writing '{name}' and was rolled back: {write_error}"
                ))
            } else {
                Err(format!(
                    "Project commit failed while writing '{name}': {write_error}. Rollback also reported: {}",
                    rollback_errors.join("; ")
                ))
            };
        }
        committed += 1;
    }
    // The moment a build actually lands on disk. File NAMES are recorded but
    // never their contents: a project's filenames are how you tell "it wrote
    // one page" from "it wrote twelve and a stylesheet", which is exactly the
    // thing a report about a broken build has to answer.
    crate::commands::log_activity(
        "code",
        format!(
            "wrote {} file(s): {}",
            committed,
            files
                .iter()
                .map(|(name, content)| format!("{name} ({} chars)", content.chars().count()))
                .collect::<Vec<_>>()
                .join(", ")
        ),
    );
    Ok(())
}

/// Stage content beside the destination, flush it, preserve permissions, then
/// use the platform's atomic replace primitive (ReplaceFileW on Windows,
/// same-filesystem rename elsewhere). A failed write therefore leaves the
/// original destination intact instead of truncating it.
fn atomic_write(path: &Path, content: &[u8]) -> Result<(), String> {
    let parent = path
        .parent()
        .ok_or_else(|| format!("'{}' does not have a parent folder.", path.display()))?;
    let id = uuid::Uuid::new_v4();
    let staged = parent.join(format!(".greencube-{id}.tmp"));
    let existing_permissions = match std::fs::metadata(path) {
        Ok(metadata) if metadata.is_file() => Some(metadata.permissions()),
        Ok(_) => {
            return Err(format!(
                "'{}' exists and is not a regular file.",
                path.display()
            ))
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(error) => return Err(format!("Failed to inspect '{}': {error}", path.display())),
    };

    let result = (|| -> Result<(), String> {
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&staged)
            .map_err(|error| format!("Failed to stage '{}': {error}", path.display()))?;
        file.write_all(content)
            .map_err(|error| format!("Failed to stage '{}': {error}", path.display()))?;
        file.sync_all()
            .map_err(|error| format!("Failed to flush '{}': {error}", path.display()))?;
        drop(file);
        if let Some(permissions) = existing_permissions.clone() {
            std::fs::set_permissions(&staged, permissions)
                .map_err(|error| format!("Failed to preserve '{}': {error}", path.display()))?;
        }
        replace_staged_file(&staged, path)?;

        #[cfg(not(windows))]
        if let Ok(directory) = std::fs::File::open(parent) {
            let _ = directory.sync_all();
        }
        Ok(())
    })();

    if staged.exists() {
        let _ = std::fs::remove_file(&staged);
    }
    result
}

#[cfg(not(windows))]
fn replace_staged_file(staged: &Path, destination: &Path) -> Result<(), String> {
    std::fs::rename(staged, destination)
        .map_err(|error| format!("Failed to replace '{}': {error}", destination.display()))
}

#[cfg(windows)]
fn replace_staged_file(staged: &Path, destination: &Path) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    use windows::core::PCWSTR;
    use windows::Win32::Storage::FileSystem::{
        MoveFileExW, ReplaceFileW, MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH,
        REPLACEFILE_WRITE_THROUGH,
    };

    let staged_wide = staged
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect::<Vec<_>>();
    let destination_wide = destination
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect::<Vec<_>>();
    let staged_ptr = PCWSTR(staged_wide.as_ptr());
    let destination_ptr = PCWSTR(destination_wide.as_ptr());
    let result = if destination.exists() {
        unsafe {
            ReplaceFileW(
                destination_ptr,
                staged_ptr,
                PCWSTR::null(),
                REPLACEFILE_WRITE_THROUGH,
                None,
                None,
            )
        }
    } else {
        unsafe {
            MoveFileExW(
                staged_ptr,
                destination_ptr,
                MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
            )
        }
    };
    result.map_err(|error| {
        format!(
            "Failed to atomically replace '{}': {error}",
            destination.display()
        )
    })
}

#[tauri::command]
pub fn rename_code_project_file(
    folder_path: String,
    old_name: String,
    new_name: String,
) -> Result<(), String> {
    let from = resolve_within_folder(&folder_path, &old_name)?;
    let to = resolve_within_folder(&folder_path, &new_name)?;
    let source_metadata = std::fs::metadata(&from)
        .map_err(|error| format!("Failed to inspect '{}': {error}", from.display()))?;
    if !source_metadata.is_file() {
        return Err(format!("'{old_name}' is not a regular file."));
    }
    if to.exists() {
        return Err(format!("'{new_name}' already exists in this project."));
    }
    if let Some(parent) = to.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|error| format!("Failed to create '{}': {error}", parent.display()))?;
    }
    std::fs::rename(&from, &to).map_err(|error| {
        format!(
            "Failed to rename '{}' to '{}': {error}",
            from.display(),
            to.display()
        )
    })
}

#[tauri::command]
pub fn delete_code_project_file(folder_path: String, file_name: String) -> Result<(), String> {
    let path = resolve_within_folder(&folder_path, &file_name)?;
    if !path.is_file() {
        return Err(format!("'{file_name}' is not a file."));
    }
    std::fs::remove_file(&path)
        .map_err(|error| format!("Failed to delete '{}': {error}", path.display()))
}

/// Picks a unique nested path without overwriting an existing file.
pub fn unique_file_name(folder_path: &str, preferred: &str) -> String {
    let Ok(relative) = normalize_relative_path(preferred) else {
        return format!("untitled-{}.txt", uuid::Uuid::new_v4());
    };
    let root = Path::new(folder_path);
    if !root.join(&relative).exists() {
        return relative.to_string_lossy().replace('\\', "/");
    }
    let parent = relative.parent().unwrap_or_else(|| Path::new(""));
    let file_name = relative
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("untitled.txt");
    let (stem, extension) = match file_name.rsplit_once('.') {
        Some((stem, extension)) => (stem.to_string(), format!(".{extension}")),
        None => (file_name.to_string(), String::new()),
    };
    for index in 2..1_000 {
        let candidate = parent.join(format!("{stem}-{index}{extension}"));
        if !root.join(&candidate).exists() {
            return candidate.to_string_lossy().replace('\\', "/");
        }
    }
    parent
        .join(format!("{stem}-{}{extension}", uuid::Uuid::new_v4()))
        .to_string_lossy()
        .replace('\\', "/")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blank_file_creation_never_overwrites_existing_or_hidden_files() {
        let root = std::env::temp_dir().join(format!("greencube-create-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).unwrap();
        let folder = root.to_string_lossy().into_owned();
        create_code_project_file(folder.clone(), "nested/new.txt".to_string()).unwrap();
        assert_eq!(std::fs::read(root.join("nested/new.txt")).unwrap(), b"");
        std::fs::write(root.join("hidden.bin"), b"keep this content").unwrap();
        assert!(create_code_project_file(folder.clone(), "hidden.bin".to_string()).is_err());
        assert_eq!(std::fs::read(root.join("hidden.bin")).unwrap(), b"keep this content");
        assert!(create_code_project_file(folder.clone(), "nested".to_string()).is_err());
        assert!(create_code_project_file(folder, "../escape.txt".to_string()).is_err());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn nested_paths_are_allowed_but_traversal_is_rejected() {
        assert!(normalize_relative_path("../secret.txt").is_err());
        assert!(normalize_relative_path("/absolute/file.txt").is_err());
        assert!(normalize_relative_path("src/components/Button.tsx").is_ok());
        assert!(normalize_relative_path("").is_err());
    }

    #[test]
    fn language_for_matches_project_extensions() {
        assert_eq!(language_for("index.html"), "html");
        assert_eq!(language_for("src/styles.css"), "css");
        assert_eq!(language_for("src/App.tsx"), "typescriptreact");
        assert_eq!(language_for("src/main.rs"), "rust");
        assert_eq!(language_for("notes"), "plaintext");
    }

    #[test]
    fn visible_file_filter_keeps_source_and_skips_binaries() {
        assert!(is_visible_text_file(Path::new("src/App.tsx")));
        assert!(is_visible_text_file(Path::new(".gitignore")));
        assert!(is_visible_text_file(Path::new(".env.example")));
        assert!(is_visible_text_file(Path::new("Cargo.toml")));
        assert!(!is_visible_text_file(Path::new(".env")));
        assert!(!is_visible_text_file(Path::new(".npmrc")));
        assert!(!is_visible_text_file(Path::new("photo.png")));
        assert!(!is_visible_text_file(Path::new("archive.zip")));
    }

    #[test]
    fn write_never_replaces_an_existing_directory() {
        let root =
            std::env::temp_dir().join(format!("greencube-code-project-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(root.join("src")).expect("create test directory");
        let result = write_code_project_file(
            root.to_string_lossy().into_owned(),
            "src".to_string(),
            "not a directory".to_string(),
        );
        assert!(result.is_err());
        assert!(root.join("src").is_dir());
        std::fs::remove_dir_all(root).expect("remove test directory");
    }

    #[test]
    fn optional_read_distinguishes_missing_from_existing_directory() {
        let root =
            std::env::temp_dir().join(format!("greencube-code-project-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(root.join("folder")).expect("create test directory");
        let root_text = root.to_string_lossy();
        assert_eq!(
            read_existing_code_project_file(&root_text, "missing.ts").unwrap(),
            None
        );
        assert!(read_existing_code_project_file(&root_text, "folder").is_err());
        std::fs::remove_dir_all(root).expect("remove test directory");
    }

    #[test]
    fn transactional_write_commits_nested_files_together() {
        let root =
            std::env::temp_dir().join(format!("greencube-code-project-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).expect("create test directory");
        let files = vec![
            (
                "package.json".to_string(),
                "{\"name\":\"demo\"}".to_string(),
            ),
            (
                "src/main.ts".to_string(),
                "console.log('ready');".to_string(),
            ),
        ];
        write_code_project_files_transactional(&root.to_string_lossy(), &files)
            .expect("commit generated project");
        assert_eq!(
            std::fs::read_to_string(root.join("src/main.ts")).unwrap(),
            "console.log('ready');"
        );
        std::fs::remove_dir_all(root).expect("remove test directory");
    }

    #[test]
    fn checked_transaction_rejects_a_file_changed_after_generation_read_it() {
        let root =
            std::env::temp_dir().join(format!("greencube-code-project-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).expect("create test directory");
        std::fs::write(root.join("index.html"), "edited elsewhere").expect("write newer content");
        let files = vec![("index.html".to_string(), "generated".to_string())];
        let expected = vec![("index.html".to_string(), Some("original".to_string()))];

        let error = write_code_project_files_transactional_checked(
            &root.to_string_lossy(),
            &files,
            &expected,
        )
        .expect_err("stale generation must not overwrite a newer edit");
        assert!(error.contains("changed while"));
        assert_eq!(
            std::fs::read_to_string(root.join("index.html")).unwrap(),
            "edited elsewhere"
        );
        std::fs::remove_dir_all(root).expect("remove test directory");
    }
}

#[cfg(test)]
mod added_file_tests {
    use super::*;

    #[test]
    fn added_files_keep_a_safe_name_and_never_overwrite() {
        assert_eq!(added_file_name("C:\\Users\\x\\logo.png"), "logo.png");
        assert_eq!(added_file_name("../../evil.js"), "evil.js");
        assert_eq!(added_file_name("a:b?.txt"), "a_b_.txt");
        assert_eq!(added_file_name(".."), "file");
        let dir = std::env::temp_dir().join(format!("gc-added-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let folder = dir.to_string_lossy().to_string();
        assert_eq!(add_file_to_code_project(folder.clone(), "logo.png".into(), vec![1, 2]).unwrap(), "logo.png");
        assert_eq!(add_file_to_code_project(folder.clone(), "logo.png".into(), vec![3]).unwrap(), "logo (2).png");
        assert_eq!(std::fs::read(dir.join("logo.png")).unwrap(), vec![1, 2]);
        std::fs::remove_dir_all(&dir).ok();
    }
}
