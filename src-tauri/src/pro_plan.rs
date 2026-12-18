//! Project planning for the Code workspace.
//!
//! The planner describes every text file a complete runnable project needs.
//! It supports nested source trees and arbitrary programming languages rather
//! than the original five-page HTML-only format. The plan remains deliberately
//! simple (`path | brief`) so small local models can produce and recover it.

use std::path::Path;

/// One project file the coding model will create or update.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlannedFile {
    pub file_name: String,
    pub language: String,
    pub brief: String,
}

/// Enough for a complete small application while still preventing a planner
/// from expanding a modest request into hundreds of generated files.
pub const MAX_PLANNED_FILES: usize = 48;
pub const PROJECT_PLAN_END_MARKER: &str = "PROJECT_PLAN_COMPLETE";

const MAX_PLAN_REQUEST_CHARS: usize = 2_000;
const MAX_EXISTING_NAMES_CHARS: usize = 3_000;
const MAX_EXISTING_CONTEXT_CHARS: usize = 3_000;

const ALLOWED_EXTENSIONS: &[&str] = &[
    "astro", "c", "cjs", "conf", "cpp", "cs", "css", "env", "go", "graphql", "gql", "h", "hpp",
    "htm", "html", "ini", "java", "js", "json", "jsx", "kt", "kts", "md", "mjs", "php", "ps1",
    "py", "rb", "rs", "scss", "sh", "sql", "svelte", "svg", "swift", "toml", "ts", "tsx", "txt",
    "vue", "xml", "yaml", "yml",
];

const ALLOWED_EXTENSIONLESS: &[&str] = &[
    ".dockerignore",
    ".editorconfig",
    ".env.example",
    ".gitignore",
    ".prettierignore",
    ".prettierrc",
    "dockerfile",
    "makefile",
];

/// `max_files` is this machine's cap (see `commands::current_planned_file_cap`),
/// not a constant: the same list costs a minute a file on a CPU-only PC and
/// seconds on a machine with a graphics card.
pub fn build_plan_prompt(
    user_prompt: &str,
    existing_files: &[String],
    existing_context: &str,
    max_files: usize,
) -> String {
    let request = user_prompt
        .chars()
        .take(MAX_PLAN_REQUEST_CHARS)
        .collect::<String>();
    let existing = if existing_files.is_empty() {
        "The folder is empty.".to_string()
    } else {
        let mut used = 0usize;
        let mut names = Vec::new();
        for file in existing_files.iter().take(120) {
            let line = format!("- {file}");
            let line_chars = line.chars().count() + 1;
            if used + line_chars > MAX_EXISTING_NAMES_CHARS {
                names
                    .push("- [... additional files omitted from planning context ...]".to_string());
                break;
            }
            used += line_chars;
            names.push(line);
        }
        format!("Existing project files:\n{}", names.join("\n"))
    };
    let context = if existing_context.trim().is_empty() {
        String::new()
    } else {
        let bounded_context = existing_context
            .chars()
            .take(MAX_EXISTING_CONTEXT_CHARS)
            .collect::<String>();
        format!(
            "\nSELECTED EXISTING FILE EXCERPTS:\n{bounded_context}\n\
             Use these excerpts to preserve the project's real APIs, conventions, and stack.\n"
        )
    };
    // A change to a project that already exists is a different question:
    // which files does THIS request touch? Asked "decide every file", a small
    // engine listed all three files of a Pong game with long briefs to change
    // one line — 5.5 minutes of planning and two untouched files written out
    // again (Hector, 2026-09-26: "10 minutes to add one line").
    if !existing_files.is_empty() {
        return format!(
            "You are changing an existing project. Decide which files THIS request needs to \
             change. Do not write code yet.\n\n\
             REQUEST:\n{request}\n\n\
             {existing}\n\
             {context}\n\
             Output ONE LINE PER FILE, then the completion marker, exactly:\n\
             relative/path.ext | what changes, in under 15 words\n\n\
             Rules:\n\
             - List ONLY files that must change for this request. Usually that is one file.\n\
             - Never list a file that stays the same.\n\
             - Add a new file only if the request really needs one.\n\
             - Paths are relative, with forward slashes. No numbering, markdown or commentary.\n\
             - After the last file, output {PROJECT_PLAN_END_MARKER} on its own line.\n\n\
             FILES TO CHANGE:\n"
        );
    }
    format!(
        "You are the lead engineer planning a complete, runnable local software project. \
         Decide every TEXT file the coding agent must create or update; do not write code yet.\n\n\
         REQUEST:\n{request}\n\n\
         {existing}\n\
         {context}\n\
         Output ONE LINE PER FILE, then the required completion marker, exactly:\n\
         relative/path.ext | a precise one-sentence implementation brief\n\n\
         Rules:\n\
         - Plan a coherent full project, not an isolated snippet. Include entry points, shared styles, \
           configuration, manifests, and source modules actually needed to run it.\n\
         - Preserve the existing stack when files already exist. Include only existing files that need \
           changes, plus any new files needed for the request.\n\
         - Nested paths such as src/components/Button.tsx are allowed and encouraged.\n\
         - For a static multi-page site, include shared CSS/JS and every requested page. For a framework \
           app, include its package manifest, HTML entry, source entry, root component, and key modules.\n\
         - A plain website or browser game needs NO package.json and no build tool: it opens straight \
           from index.html. Plan a package.json only for a project that really runs on Node or a framework.\n\
         - Never plan generated folders or binaries: no node_modules, dist, target, images, archives, \
           lock files you cannot author correctly, or secrets. Use CSS/SVG placeholders for visuals.\n\
         - At most {max_files} files. Prefer fewer well-structured files over needless splitting.\n\
         - For a web page, a small game or a single-screen app, put ALL the JavaScript in ONE file \
           and all the CSS in ONE file. Splitting a small app into modules is how it breaks: each \
           file is written on its own and they stop agreeing about names. Split only when the user \
           asks for it or the project genuinely needs it.\n\
         - If JavaScript IS split across files, every file must export what it defines, every file \
           that uses something must import it by name, and the HTML must load the entry point with \
           <script type=\"module\">. A plain <script> tag cannot load a file that uses import or \
           export, and then nothing on the page runs at all.\n\
         - Order the list so the most important files come first: the entry point and shared styles \
           before extras, so that a project cut short is still the usable core of what was asked for.\n\
         - Paths must be relative, use forward slashes, and may not contain '..'.\n\
         - No numbering, markdown, headings, JSON, commentary, or blank template lines.\n\n\
         - After the final file, output {PROJECT_PLAN_END_MARKER} on its own final line. The plan is \
           incomplete without that marker.\n\n\
         PROJECT FILES:\n"
    )
}

pub fn plan_has_end_marker(raw: &str) -> bool {
    raw.lines()
        .rev()
        .find(|line| !line.trim().is_empty())
        .is_some_and(|line| line.trim() == PROJECT_PLAN_END_MARKER)
}

fn normalize_planned_path(raw: &str) -> Option<String> {
    let value = raw.trim().trim_matches(['`', '"', '\'']).replace('\\', "/");
    if value.is_empty() {
        return None;
    }
    let relative = crate::code_project::normalize_relative_path(&value).ok()?;
    let normalized = relative.to_string_lossy().replace('\\', "/");
    if normalized.chars().count() > 180 {
        return None;
    }
    let file_name = relative.file_name()?.to_string_lossy().to_lowercase();
    let allowed = Path::new(&file_name)
        .extension()
        .and_then(|extension| extension.to_str())
        .map(|extension| ALLOWED_EXTENSIONS.contains(&extension.to_lowercase().as_str()))
        .unwrap_or_else(|| ALLOWED_EXTENSIONLESS.contains(&file_name.as_str()));
    allowed.then_some(normalized)
}

/// Lenient parser: malformed commentary is ignored while valid plan lines are
/// retained. Duplicate paths are dropped case-insensitively.
/// A small plain web app planned as several scripts (or style sheets) becomes one of each,
/// as the planning prompt already asks: Cube 2B planned calendar.js, taskManager.js and
/// app.js, wrote taskManager.js as the calendar again twice, and nothing exported
/// TaskManager (robot, 13-14 Nov). Not for a framework or Node project, nor when the
/// person asked for modules or separate files. Returns the files merged away.
pub fn small_app_files_merged(plan: &mut Vec<PlannedFile>, request: &str) -> Vec<String> {
    let plain = crate::routing::normalize(request);
    let asked_to_split = ["module", "modules", "modular", "separate file", "separate files", "multiple files", "several files", "split", "componentes", "components", "modulos", "archivos separados"]
        .iter()
        .any(|w| format!(" {plain} ").contains(&format!(" {w}")));
    let framework = plan.iter().any(|p| {
        let n = p.file_name.to_lowercase();
        n.ends_with("package.json") || n.ends_with(".jsx") || n.ends_with(".tsx") || n.ends_with(".ts") || n.ends_with(".vue") || n.ends_with(".svelte") || n.ends_with(".py")
    });
    if asked_to_split || framework || !plan.iter().any(|p| p.file_name.to_lowercase().ends_with(".html")) {
        return Vec::new();
    }
    let mut merged_away = Vec::new();
    for ext in [".js", ".css"] {
        let at: Vec<usize> = (0..plan.len()).filter(|&i| plan[i].file_name.to_lowercase().ends_with(ext)).collect();
        if at.len() < 2 {
            continue;
        }
        // The entry script keeps its name: app.js, main.js, script.js, else the first.
        let keep = at.iter().copied().find(|&i| ["app", "main", "script", "index", "styles", "style"].iter().any(|n| plan[i].file_name.to_lowercase().rsplit('/').next() == Some(&format!("{n}{ext}")))).unwrap_or(at[0]);
        let briefs: Vec<String> = at.iter().map(|&i| format!("{} ({})", plan[i].brief.trim().trim_end_matches('.'), plan[i].file_name)).collect();
        plan[keep].brief = format!("All of the app's {} in this one file: {}.", if ext == ".js" { "JavaScript" } else { "CSS" }, briefs.join("; "));
        for &i in at.iter().rev() {
            if i != keep {
                merged_away.push(plan[i].file_name.clone());
                plan.remove(i);
            }
        }
    }
    merged_away
}

pub fn parse_plan(raw: &str) -> Vec<PlannedFile> {
    let mut files = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for line in raw.lines() {
        let line = line.trim().trim_start_matches(['-', '*', '•']).trim();
        let Some((path_part, brief_part)) = line.split_once('|') else {
            continue;
        };
        let Some(file_name) = normalize_planned_path(path_part) else {
            continue;
        };
        let brief = brief_part
            .trim()
            .trim_matches(['`', '"', '\''])
            .chars()
            .take(320)
            .collect::<String>();
        if brief.len() < 3 || !seen.insert(file_name.to_lowercase()) {
            continue;
        }
        files.push(PlannedFile {
            language: crate::code_project::language_for(&file_name),
            file_name,
            brief,
        });
        if files.len() >= MAX_PLANNED_FILES {
            break;
        }
    }
    files
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_nested_mixed_language_project() {
        let raw = "package.json | Vite scripts and dependencies\n\
                   index.html | Browser entry\n\
                   src/main.tsx | React bootstrap\n\
                   src/App.tsx | Main application\n\
                   src/styles.css | Shared visual system";
        let plan = parse_plan(raw);
        assert_eq!(plan.len(), 5);
        assert_eq!(plan[2].file_name, "src/main.tsx");
        assert_eq!(plan[3].language, "typescriptreact");
    }

    #[test]
    fn preserves_valid_lines_and_skips_chatter() {
        let raw =
            "Here is the plan:\nindex.html | Homepage\nno separator\nassets/app.js | Interactions";
        let plan = parse_plan(raw);
        assert_eq!(plan.len(), 2);
    }

    #[test]
    fn rejects_traversal_binary_and_generated_paths() {
        let raw = "../evil.ts | Escape\nphoto.png | Binary\nnode_modules/x.js | Generated\nsrc/App.tsx | App";
        let plan = parse_plan(raw);
        assert_eq!(plan.len(), 1);
        assert_eq!(plan[0].file_name, "src/App.tsx");
    }

    #[test]
    fn accepts_common_extensionless_project_files() {
        let plan = parse_plan("Dockerfile | Container image\n.gitignore | Ignore generated output");
        assert_eq!(plan.len(), 2);
    }

    #[test]
    fn deduplicates_and_caps() {
        let mut lines = vec![
            "src/App.tsx | First".to_string(),
            "src/app.tsx | Duplicate".to_string(),
        ];
        lines.extend((0..80).map(|index| format!("src/file{index}.ts | Module {index}")));
        let plan = parse_plan(&lines.join("\n"));
        assert_eq!(plan.len(), MAX_PLANNED_FILES);
        assert_eq!(
            plan.iter()
                .filter(|file| file.file_name.to_lowercase() == "src/app.tsx")
                .count(),
            1
        );
    }

    #[test]
    fn prompt_includes_existing_project_context() {
        let prompt = build_plan_prompt(
            "add authentication",
            &["package.json".to_string(), "src/App.tsx".to_string()],
            "FILE: package.json\n{\"scripts\":{\"dev\":\"vite\"}}",
            MAX_PLANNED_FILES,
        );
        assert!(prompt.contains("Existing project files:"));
        assert!(prompt.contains("src/App.tsx"));
        assert!(prompt.contains("add authentication"));
        assert!(prompt.contains("SELECTED EXISTING FILE EXCERPTS"));
        assert!(prompt.contains(PROJECT_PLAN_END_MARKER));
    }

    /// The cap the planner is told is this machine's, not the constant: a file
    /// is about a minute of writing on a CPU-only PC, so the list length is the
    /// wait. It is also told to put the important files first, because a plan
    /// that overruns is cut from the end.
    #[test]
    fn the_planner_is_told_this_machine_s_limit() {
        let prompt = build_plan_prompt("a bakery site", &[], "", 12);
        assert!(prompt.contains("At most 12 files"), "{prompt}");
        assert!(!prompt.contains(&format!("At most {MAX_PLANNED_FILES} files")));
        assert!(prompt.contains("most important files come first"));
    }

    #[test]
    fn completion_marker_must_be_the_last_nonempty_line() {
        assert!(plan_has_end_marker(
            "index.html | Complete page\nPROJECT_PLAN_COMPLETE\n"
        ));
        assert!(!plan_has_end_marker("index.html | Complete page"));
        assert!(!plan_has_end_marker(
            "PROJECT_PLAN_COMPLETE\nindex.html | Complete page"
        ));
    }

    #[test]
    fn planner_prompt_bounds_large_requests_and_existing_projects() {
        let existing = (0..120)
            .map(|index| format!("src/{}/file-{index}.ts", "nested/".repeat(20)))
            .collect::<Vec<_>>();
        let prompt = build_plan_prompt(
            &"Build every requested feature in detail. ".repeat(1_000),
            &existing,
            &"existing source excerpt\n".repeat(2_000),
            MAX_PLANNED_FILES,
        );
        assert!(
            prompt.chars().count() < 11_000,
            "bounded planner prompt was {} chars",
            prompt.chars().count()
        );
        // An existing project gets the change plan: only the files it touches.
        assert!(prompt.ends_with("FILES TO CHANGE:\n"));
        assert!(prompt.contains("List ONLY files that must change"));

        // A new project still gets the full plan.
        let fresh = build_plan_prompt("Build a pong game", &[], "", MAX_PLANNED_FILES);
        assert!(fresh.ends_with("PROJECT FILES:\n"));
    }
}

#[cfg(test)]
mod small_app_tests {
    use super::{small_app_files_merged, PlannedFile};

    fn file(name: &str, brief: &str) -> PlannedFile {
        PlannedFile { file_name: name.to_string(), language: if name.ends_with(".js") { "javascript".into() } else { "html".into() }, brief: brief.to_string() }
    }

    #[test]
    fn a_small_web_app_gets_one_script() {
        let mut plan = vec![file("index.html", "page"), file("src/styles.css", "look"), file("src/planner.js", "the month grid"), file("src/notes.js", "notes store"), file("src/app.js", "wires it")];
        let merged = small_app_files_merged(&mut plan, "a study planner with a month view and notes");
        assert_eq!(merged.len(), 2, "{merged:?}");
        assert_eq!(plan.iter().filter(|p| p.file_name.ends_with(".js")).count(), 1);
        let script = plan.iter().find(|p| p.file_name.ends_with(".js")).unwrap();
        assert_eq!(script.file_name, "src/app.js");
        assert!(script.brief.contains("the month grid") && script.brief.contains("notes store"), "{}", script.brief);
        // Asked to split, or a framework: left alone.
        let mut split = vec![file("index.html", "p"), file("a.js", "a"), file("b.js", "b")];
        assert!(small_app_files_merged(&mut split, "build it with separate modules for each part").is_empty());
        let mut react = vec![file("index.html", "p"), file("src/App.jsx", "a"), file("src/main.js", "b"), file("src/x.js", "c")];
        assert!(small_app_files_merged(&mut react, "a todo app").is_empty());
    }
}
