//! Does the project the AI just wrote actually hold together?
//!
//! A small model writes one file at a time, and the parts stop matching: a
//! 2026-09-20 Pong build came back as five tidy files that could not run — the
//! page showed a black rectangle, the start button did nothing, and the console
//! (which nobody opens) said `canvas is not defined`. Every file looked right
//! on its own. `ball.js` used `canvas` and `PADDLE_SPEED`, which no file
//! defines anywhere, and `index.html` loaded files full of `export class` as
//! ordinary scripts, so the browser refused them before a line ran.
//!
//! Docker-backed verification would not have caught it either: there is nothing
//! to build or test in a static page, and almost nobody has Docker.
//!
//! So this is a reader, not a compiler. It looks for the few mistakes that make
//! a generated web project dead on arrival, and says them in one plain sentence
//! each so the repair pass can fix them:
//!   * the page points at a file that was never written;
//!   * files use `import`/`export` but the page loads them as plain scripts;
//!   * a name is used that nothing in the project ever defines.
//!
//! It is deliberately shy. Everything it cannot be sure about it stays quiet
//! about, because a false alarm costs a repair round on a slow machine — and
//! a wrong warning in front of a working project is worse than no warning.

use std::collections::{HashMap, HashSet};

/// Names the browser and the language provide. Anything here is never a
/// missing definition. Kept broad on purpose: a name we forget costs a false
/// alarm, and a name we include only costs a missed one.
const PROVIDED: &[&str] = &[
    "window", "document", "console", "Math", "JSON", "Object", "Array", "String", "Number",
    "Boolean", "Date", "RegExp", "Map", "Set", "WeakMap", "WeakSet", "Promise", "Symbol",
    "BigInt", "Error", "TypeError", "RangeError", "Infinity", "NaN", "undefined", "globalThis",
    "localStorage", "sessionStorage", "navigator", "location", "history", "screen", "performance",
    "requestAnimationFrame", "cancelAnimationFrame", "setTimeout", "clearTimeout", "setInterval",
    "clearInterval", "fetch", "alert", "confirm", "prompt", "Image", "Audio", "FileReader",
    "URL", "URLSearchParams", "Blob", "FormData", "Headers", "Request", "Response", "WebSocket",
    "AudioContext", "webkitAudioContext", "CustomEvent", "Event", "KeyboardEvent", "MouseEvent",
    "TouchEvent", "Element", "HTMLElement", "HTMLCanvasElement", "CanvasRenderingContext2D",
    "IntersectionObserver", "ResizeObserver", "MutationObserver", "structuredClone", "queueMicrotask",
    "parseInt", "parseFloat", "isNaN", "isFinite", "encodeURIComponent", "decodeURIComponent",
    "module", "exports", "require", "process", "globalThis", "self", "top", "parent", "frames",
    // Keywords that read like names in `this.x` / `super.method()`.
    "this", "super", "arguments",
    // More that a real parser now reports as "used, not declared here".
    "getComputedStyle", "innerWidth", "innerHeight", "devicePixelRatio", "matchMedia",
    "scrollTo", "scrollX", "scrollY", "addEventListener", "removeEventListener",
    "dispatchEvent", "crypto", "Intl", "Reflect", "Proxy", "ArrayBuffer", "Uint8Array",
    "Uint8ClampedArray", "Uint16Array", "Uint32Array", "Int8Array", "Int16Array", "Int32Array",
    "Float32Array", "Float64Array", "DataView", "TextEncoder", "TextDecoder", "AbortController",
    "OffscreenCanvas", "Worker", "Notification", "speechSynthesis", "SpeechSynthesisUtterance",
    "DOMParser", "XMLHttpRequest", "event", "name", "status", "close", "open", "print", "atob",
    "btoa", "getSelection", "indexedDB", "caches", "customElements", "Node", "NodeList",
    "DocumentFragment", "Path2D", "HTMLInputElement", "HTMLImageElement", "HTMLAudioElement",
    "HTMLVideoElement", "HTMLButtonElement", "DOMRect", "PointerEvent", "WheelEvent",
    "DragEvent", "ClipboardEvent", "InputEvent", "FocusEvent", "Audio", "Option", "Error",
    "SyntaxError", "ReferenceError", "EvalError", "URIError", "AggregateError", "WeakRef",
    "FinalizationRegistry", "Atomics", "SharedArrayBuffer", "escape", "unescape", "eval",
    "clearImmediate", "setImmediate", "__dirname", "__filename", "Buffer",
];

/// What a real JavaScript parser (oxc) makes of one file.
///
/// The line-by-line reader below is a guesser, and on 2026-09-26 it guessed
/// wrong twice: `const e = 'keydown'` declared a second time (a syntax error —
/// the whole game was dead) came out as "game.js uses e, which nothing
/// defines", so the repair rounds fixed the wrong thing; and `item => …`, an
/// arrow parameter without brackets, was reported as undefined in a bakery
/// site that was fine. A parser knows both for certain.
struct JsReading {
    /// "line 224: Identifier `e` has already been declared", at most two.
    errors: Vec<String>,
    /// Names used at the top of the file's scopes that it never declares.
    unresolved: Vec<String>,
    /// What the file declares at its top level (shared with other plain scripts).
    globals: Vec<String>,
}

fn read_javascript(source: &str, module: bool) -> JsReading {
    use oxc_allocator::Allocator;
    use oxc_parser::Parser;
    use oxc_semantic::SemanticBuilder;
    use oxc_span::SourceType;

    let allocator = Allocator::default();
    let source_type = if module { SourceType::mjs() } else { SourceType::script() };
    let parsed = Parser::new(&allocator, source, source_type).parse();
    let line_of = |offset: u32| source[..(offset as usize).min(source.len())].matches('\n').count() + 1;
    let describe = |diagnostic: &oxc_diagnostics::OxcDiagnostic| {
        // The primary label is where to fix it; for "already declared" the
        // first label is the ORIGINAL declaration, which is not the mistake.
        let label = diagnostic
            .labels
            .iter()
            .find(|label| label.primary())
            .or_else(|| diagnostic.labels.last());
        let line = label.map(|label| line_of(label.offset() as u32));
        match line {
            Some(line) => format!("line {line}: {}", diagnostic.message),
            None => diagnostic.message.to_string(),
        }
    };
    let mut errors: Vec<String> = parsed.diagnostics.errors().map(describe).take(2).collect();
    if !errors.is_empty() {
        return JsReading { errors, unresolved: Vec::new(), globals: Vec::new() };
    }
    let built = SemanticBuilder::new().with_check_syntax_error(true).build(&parsed.program);
    errors.extend(built.diagnostics.errors().map(describe).take(2));
    let scoping = built.semantic.scoping();
    let unresolved = scoping
        .root_unresolved_references()
        .keys()
        .map(|name| name.to_string())
        .collect();
    let globals = scoping
        .get_bindings(scoping.root_scope_id())
        .keys()
        .map(|name| name.to_string())
        .collect();
    JsReading { errors, unresolved, globals }
}

/// One thing that is wrong, written for the person (and for the repair pass).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectProblem {
    /// The file to fix.
    pub file_name: String,
    /// One sentence, plain words.
    pub message: String,
}

/// Look over a finished web project. Returns nothing when it has no web page,
/// which is how every non-web project opts out.
pub fn check_web_project(files: &[(String, String)]) -> Vec<ProjectProblem> {
    let html: Vec<&(String, String)> = files
        .iter()
        .filter(|(name, _)| name.to_lowercase().ends_with(".html"))
        .collect();
    if html.is_empty() {
        return Vec::new();
    }

    let mut problems = Vec::new();
    let names: HashSet<String> = files
        .iter()
        .map(|(name, _)| normalise_path(name))
        .collect();

    // 1. Does the page point at files that exist?
    let mut module_scripts: HashSet<String> = HashSet::new();
    let mut plain_scripts: HashSet<String> = HashSet::new();
    for (html_name, source) in &html {
        for reference in local_references(source) {
            let target = normalise_path(&reference.path);
            let beside = html_name.replace('\\', "/").rsplit_once('/').map(|(dir, _)| format!("{}/{target}", dir.to_lowercase()));
            let target = beside.filter(|path| names.contains(path)).unwrap_or(target);
            if !names.contains(&target) {
                problems.push(ProjectProblem {
                    file_name: (*html_name).clone(),
                    message: format!(
                        "{html_name} loads \"{}\", which is not one of the project's files.",
                        reference.path
                    ),
                });
                continue;
            }
            if reference.is_script {
                if reference.is_module {
                    module_scripts.insert(target);
                } else {
                    plain_scripts.insert(target);
                }
            }
        }
    }

    // 2. Module files loaded as plain scripts. The browser stops at the first
    //    `export`, so nothing on the page runs at all.
    for (name, source) in files {
        let key = normalise_path(name);
        if !is_javascript(name) || !plain_scripts.contains(&key) {
            continue;
        }
        if uses_module_syntax(source) {
            problems.push(ProjectProblem {
                file_name: name.clone(),
                message: format!(
                    "{name} uses import/export, but the page loads it with a plain <script> tag, so the browser refuses it. Either load it with <script type=\"module\"> or write it without import/export."
                ),
            });
        }
    }

    // 3. Read every script with a real parser: syntax errors first — the
    //    browser stops at the first one, so nothing else matters until it is
    //    fixed — then names used that nothing defines.
    let module_project = files
        .iter()
        .any(|(name, source)| is_javascript(name) && uses_module_syntax(source));
    let readings: Vec<(&String, JsReading)> = files
        .iter()
        .filter(|(name, _)| is_javascript(name))
        .map(|(name, source)| {
            let module = module_scripts.contains(&normalise_path(name)) || uses_module_syntax(source);
            (name, read_javascript(source, module))
        })
        .collect();
    // Plain scripts share one namespace, so a top-level name in any file is
    // visible in all of them — but ONLY a top-level one. The Pong build
    // declared `const canvas` inside a function and used it from two other
    // files. Modules share nothing: what they need, they import.
    let shared: HashSet<String> = if module_project {
        HashSet::new()
    } else {
        readings.iter().flat_map(|(_, reading)| reading.globals.iter().cloned()).collect()
    };
    for (name, reading) in &readings {
        if !reading.errors.is_empty() {
            problems.push(ProjectProblem {
                file_name: (*name).clone(),
                message: format!(
                    "{name} has a mistake the browser stops at, so none of it runs: {}.",
                    reading.errors.join("; ")
                ),
            });
            continue;
        }
        let mut missing: Vec<String> = reading
            .unresolved
            .iter()
            .filter(|used| !shared.contains(*used) && !PROVIDED.contains(&used.as_str()))
            .cloned()
            .collect();
        missing.sort();
        missing.dedup();
        if !missing.is_empty() {
            let list = missing.join(", ");
            problems.push(ProjectProblem {
                file_name: (*name).clone(),
                message: format!(
                    "{name} uses {list}, which nothing in the project defines. Define it in this file, or pass it in."
                ),
            });
        }
    }

    // 4. Scripts written inside the page. Until 2026-09-28 only separate .js
    //    files were read, so a one-file game — what most people build — could
    //    ship 0.1.41's exact bug (`const e` declared twice) unseen. Only the
    //    mistakes the browser stops at: a page may also load libraries from
    //    the web, so "nothing defines X" would be a false alarm here.
    // Names the pages' own plain scripts define count as defined too: one
    // inline script may use what another declared.
    let inline_globals: HashSet<String> = html
        .iter()
        .flat_map(|(_, source)| inline_scripts(source))
        .filter(|(_, module)| !module)
        .flat_map(|(script, _)| read_javascript(&script, false).globals)
        .collect();
    for (html_name, source) in &html {
        // A page that loads nothing from the web can only use what the
        // project defines: then a name nothing defines is a real crash. The
        // billiards page ran `new BilliardGame()` where game.js defined no
        // such thing, and Shoot, Reset and Start never worked (2026-10-02).
        let lower = source.to_ascii_lowercase();
        let loads_from_the_web = ["src=\"http", "src='http", "src=\"//", "src='//"]
            .iter()
            .any(|external| lower.contains(external));
        for (index, (script, module)) in inline_scripts(source).into_iter().enumerate() {
            let reading = read_javascript(&script, module);
            if !reading.errors.is_empty() {
                problems.push(ProjectProblem {
                    file_name: (*html_name).clone(),
                    message: format!(
                        "The script inside {html_name} (number {}) has a mistake the browser stops at, so none of it runs: {}.",
                        index + 1,
                        reading.errors.join("; ")
                    ),
                });
                continue;
            }
            if loads_from_the_web || module || module_project {
                continue;
            }
            let mut missing: Vec<String> = reading
                .unresolved
                .iter()
                .filter(|used| {
                    !shared.contains(*used) && !inline_globals.contains(*used) && !PROVIDED.contains(&used.as_str())
                })
                .cloned()
                .collect();
            missing.sort();
            missing.dedup();
            if !missing.is_empty() {
                problems.push(ProjectProblem {
                    file_name: (*html_name).clone(),
                    message: format!(
                        "The script inside {html_name} (number {}) uses {}, which nothing in the project defines, so it stops there. Use what the project's scripts actually define.",
                        index + 1,
                        missing.join(", ")
                    ),
                });
            }
        }
    }

    // 5. Controls nothing connects to. A billiards game (2026-10-02) showed
    //    Shoot and Reset buttons that no script ever looked up: every file was
    //    valid, and clicking them did nothing. Shy, like the rest: quiet when
    //    a control has its own handler, when its id appears in any script, or
    //    when the scripts wire controls in bulk or listen on the whole page.
    let mut all_scripts: String = files
        .iter()
        .filter(|(name, _)| is_javascript(name))
        .map(|(_, source)| source.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    for (_, source) in &html {
        for (script, _) in inline_scripts(source) {
            all_scripts.push('\n');
            all_scripts.push_str(&script);
        }
    }
    let wires_in_bulk = [
        "querySelectorAll(",
        "getElementsByTagName(",
        "getElementsByClassName(",
        "document.addEventListener('click'",
        "document.addEventListener(\"click\"",
        "document.body.addEventListener(",
    ]
    .iter()
    .any(|bulk| all_scripts.contains(bulk));
    if !all_scripts.trim().is_empty() && !wires_in_bulk {
        let main_script = files
            .iter()
            .find(|(name, _)| {
                let key = normalise_path(name);
                is_javascript(name) && (plain_scripts.contains(&key) || module_scripts.contains(&key))
            })
            .map(|(name, _)| name.clone());
        for (html_name, source) in &html {
            let unwired: Vec<String> = page_controls(source)
                .into_iter()
                .filter(|(_, id)| !script_mentions_id(&all_scripts, id))
                .map(|(kind, id)| format!("the {kind} #{id}"))
                .collect();
            if !unwired.is_empty() {
                let target = main_script.clone().unwrap_or_else(|| (*html_name).clone());
                problems.push(ProjectProblem {
                    file_name: target.clone(),
                    message: format!(
                        "{html_name} shows {} that no script connects to, so they do nothing. Connect them in {target}.",
                        unwired.join(", ")
                    ),
                });
            }
        }
    }

    // 5b. Buttons a script builds by class that nothing listens to: E2B's
    //    calendar wrote an "Add Habit" button into every day, class
    //    add-habit-btn, and no script ever named that class (robot,
    //    2026-10-30). Quiet when the page listens to clicks everywhere.
    // Or picks buttons out by tag or data attribute ("closest('button')").
    let listens_everywhere = [
        "document.addEventListener(", "document.body.addEventListener(", "window.addEventListener('click'", "window.addEventListener(\"click\"",
        "closest('button", "closest(\"button", "closest('[data-", "closest(\"[data-", "'BUTTON'", "\"BUTTON\"", "matches('button", "matches(\"button",
    ]
        .iter()
        .any(|all| all_scripts.contains(all));
    if !listens_everywhere {
        for (name, source) in files.iter().filter(|(name, _)| is_javascript(name)) {
            let unheard: Vec<String> = built_buttons(source)
                .into_iter()
                .filter(|(class, _)| !class_listened_to(&all_scripts, class))
                .map(|(class, label)| if label.is_empty() { format!("buttons of class {class}") } else { format!("\"{label}\" buttons (class {class})") })
                .collect::<Vec<_>>();
            if !unheard.is_empty() {
                problems.push(ProjectProblem {
                    file_name: name.clone(),
                    message: format!("{name} makes {} that no script listens to, so clicking them does nothing. Connect them in {name}.", unheard.join(", ")),
                });
            }
        }
    }

    // 6. Ids a script looks up that no page has. A bakery site (E2B,
    //    2026-10-21) showed "Opening hours" and "Contact" buttons that did
    //    nothing: the page named its boxes hoursContent and contactContent,
    //    the script looked up openingHours and contact, found nothing, and its
    //    `if (box)` kept it quiet. Shy: ids a script makes itself (in HTML it
    //    writes, `.id =`, setAttribute) count as on the page.
    let mut page_ids: HashSet<String> = HashSet::new();
    for (_, source) in &html {
        page_ids.extend(element_ids(source));
    }
    page_ids.extend(element_ids(&all_scripts));
    page_ids.extend(ids_set_by_script(&all_scripts));
    if !page_ids.is_empty() {
        for (name, source) in files.iter().filter(|(name, _)| is_javascript(name)) {
            let mut missing: Vec<String> = looked_up_ids(source).into_iter().filter(|id| !page_ids.contains(id)).collect();
            missing.sort();
            missing.dedup();
            if !missing.is_empty() {
                let mut known: Vec<String> = html.iter().flat_map(|(_, source)| element_ids(source)).collect();
                known.sort();
                known.dedup();
                let wanted = missing.iter().map(|id| format!("#{id}")).collect::<Vec<_>>().join(", ");
                let have = known.iter().map(|id| format!("#{id}")).collect::<Vec<_>>().join(", ");
                problems.push(ProjectProblem {
                    file_name: name.clone(),
                    message: format!(
                        "{name} looks up {wanted}, but no page has an element with that id, so what uses it does nothing. The page's ids are: {have}. Use those."
                    ),
                });
            }
        }
    }

    // 6b. Elements a script picks by class (and attribute) that no page has: Cube 4B's to-do
    //    board looked up `.task-count[data-status="todo"]`, the page had
    //    `<span class="task-count">` with no data-status, the count line threw on null, and
    //    every button after it died, "Añadir Tarea" first (robot, B04, 18 Nov). Shy: only plain
    //    `.class` or `.class[attr="value"]` lookups; a class or attribute a script adds itself
    //    counts as on the page.
    {
        let mut tags: Vec<String> = Vec::new();
        for (_, source) in &html {
            tags.extend(tags_in(source));
        }
        tags.extend(tags_in(&all_scripts));
        for (name, source) in files.iter().filter(|(name, _)| is_javascript(name)) {
            let mut missing: Vec<String> = Vec::new();
            for selector in selector_lookups(source) {
                let Some((class, attr)) = plain_class_selector(&selector) else { continue };
                if class_added_by_script(&all_scripts, &class) {
                    continue;
                }
                let found = match &attr {
                    None => tags.iter().any(|tag| tag_has_class(tag, &class)),
                    Some((key, value)) => {
                        attribute_set_by_script(&all_scripts, key)
                            || tags.iter().any(|tag| tag_has_class(tag, &class) && tag_has_attribute(tag, key, value))
                    }
                };
                if !found && !missing.contains(&selector) {
                    missing.push(selector);
                }
            }
            if !missing.is_empty() {
                problems.push(ProjectProblem {
                    file_name: name.clone(),
                    message: format!(
                        "{name} looks up {}, but no element on the page matches, so what uses it finds nothing and can stop the script. Give the page's elements that class and attribute, or look them up by what the page has.",
                        missing.join(", ")
                    ),
                });
            }
        }
    }

    // 6. A function that takes nothing, called with values: the values are
    //    dropped. Mellum's calendar called renderCalendar(year, month) from its
    //    "<" and ">" buttons, renderCalendar() always drew this month, and the
    //    buttons looked dead with no error to catch (robot, 2026-10-26).
    // 7. Scripts the page never loads, neither by a <script> tag nor by an
    //    import from one that is loaded: what they do never runs. Mellum,
    //    asked to add a habit tracker to a page that loads script.js, wrote
    //    src/App.tsx and three components, and nothing on screen changed
    //    (robot, 2026-10-26).
    let loaded: HashSet<String> = module_scripts.union(&plain_scripts).cloned().collect();
    if !loaded.is_empty() {
        let reached = scripts_reached(files, &html, &loaded);
        let never: Vec<&String> = files
            .iter()
            .map(|(name, _)| name)
            .filter(|name| {
                let lower = crate::text_safe::lower(&name);
                [".js", ".mjs", ".jsx", ".ts", ".tsx"].iter().any(|kind| lower.ends_with(kind)) && !reached.contains(&normalise_path(name))
            })
            .collect();
        if let (false, Some((page, _))) = (never.is_empty(), html.first()) {
            let mut loaded_list: Vec<&String> = loaded.iter().collect();
            loaded_list.sort();
            problems.push(ProjectProblem {
                file_name: page.clone(),
                message: format!(
                    "{} {} never loaded by the page, so nothing in {} runs. The page loads {}: the change belongs there.",
                    never.iter().map(|n| n.as_str()).collect::<Vec<_>>().join(", "),
                    if never.len() == 1 { "is" } else { "are" },
                    if never.len() == 1 { "it" } else { "them" },
                    loaded_list.iter().map(|n| n.as_str()).collect::<Vec<_>>().join(", ")
                ),
            });
        }
    }

    let scripts: Vec<&(String, String)> = files.iter().filter(|(name, _)| is_javascript(name)).collect();
    for (name, function, call) in calls_dropping_values(&scripts) {
        problems.push(ProjectProblem {
            file_name: name,
            message: format!(
                "{function}() takes no values, but the project calls {call}, so what is passed is ignored and nothing changes. Give {function} those parameters and use them."
            ),
        });
    }

    // 8. A click handler that only writes to the console, or is left empty
    //    with a note: its
    //    button does nothing. E2B's "Add New Habit" ran
    //    console.log('Add habit clicked') under a "placeholder" comment, with
    //    no error for the page check to hear (robot, 2026-10-26).
    for (name, line, body) in handlers_doing_nothing(&scripts) {
        let what = if body.is_empty() { "is empty".to_string() } else { format!("only runs {body}") };
        problems.push(ProjectProblem {
            file_name: name.clone(),
            message: format!("The click handler on line {line} of {name} {what}, so its button does nothing. Write the code that does what the button says."),
        });
    }

    // 9. A package imported by name in a project with nothing to install it:
    //    the page cannot load it, and every script that imports it, or
    //    imports one that does, stops before its first line. E2B's
    //    calendar imported 'uuid' and all three buttons were dead (robot,
    //    2026-10-28).
    if !files.iter().any(|(name, _)| normalise_path(name).ends_with("package.json")) {
        // A page's import map gives a name its address: `import * as THREE
        // from 'three'` loads on a page that maps "three" (code review).
        let mapped = import_map_names(files);
        let is_mapped = |spec: &str| mapped.iter().any(|key| key == spec || (key.ends_with('/') && spec.starts_with(key.as_str())));
        for (name, source) in files.iter().filter(|(name, _)| is_javascript(name)) {
            let packages: Vec<String> = package_imports(source).into_iter().filter(|p| !is_mapped(p)).collect();
            if !packages.is_empty() {
                problems.push(ProjectProblem {
                    file_name: name.clone(),
                    message: format!(
                        "{name} imports {}, a package the page cannot load (nothing installs it), so the scripts stop before they start. Write that part with plain JavaScript the browser has.",
                        packages.iter().map(|p| format!("'{p}'")).collect::<Vec<_>>().join(", ")
                    ),
                });
            }
        }
    }

    // 10. A script importing a file the project does not have, or itself: the
    //     page stops on it and no script runs. E2B's calendar imported
    //     './dateUtils.js', which it never wrote, and taskManager.js imported
    //     its own functions from './taskManager.js'; every button was dead
    //     (robot, 2026-10-29).
    let names: HashSet<String> = files.iter().map(|(name, _)| normalise_path(name)).collect();
    for (name, source) in files.iter().filter(|(name, _)| is_javascript(name)) {
        let here = normalise_path(name);
        let folder = here.rsplit_once('/').map_or("", |(dir, _)| dir);
        let mut missing: Vec<String> = Vec::new();
        let mut itself = false;
        for spec in relative_imports(source) {
            let target = path_joined(folder, &spec);
            let found = [target.clone(), format!("{target}.js")].into_iter().find(|candidate| names.contains(candidate));
            match found {
                Some(found) if found == here => itself = true,
                Some(_) => {}
                None if !missing.contains(&spec) => missing.push(spec),
                None => {}
            }
        }
        if !missing.is_empty() {
            problems.push(ProjectProblem {
                file_name: name.clone(),
                message: format!(
                    "{name} imports {}, which {} not among the project's files, so the page stops there and no script runs. Write {}, or put what {name} needs into {name}.",
                    missing.iter().map(|m| format!("'./{m}'")).collect::<Vec<_>>().join(", "),
                    if missing.len() == 1 { "is" } else { "are" },
                    if missing.len() == 1 { "that file" } else { "those files" },
                ),
            });
        }
        if itself {
            problems.push(ProjectProblem {
                file_name: name.clone(),
                message: format!("{name} imports from itself, so the page stops there and no script runs. Remove that import: {name} already has what it defines."),
            });
        }
    }

    problems
}

/// `spec` from a script in `folder`, as a project path: "../x" goes up.
/// A file a script imports that the project does not have, with what it must
/// export and how it is used: enough to write it. E2B's calendar imported
/// getDaysInMonth and getFirstDayOfMonth from './dateUtils.js' and never wrote
/// it; asked to fix calendar.js instead, it kept the import, and all three
/// buttons stayed dead (robot, 2026-10-29). A small file with two named
/// functions is the easier thing to ask for.
pub struct MissingModule {
    /// The path to write, as the project names its files.
    pub path: String,
    pub importer: String,
    pub names: Vec<String>,
    /// Lines of the importer that use the names.
    pub uses: Vec<String>,
}

/// Missing relative imports that name what they take (`import { a, b } from
/// './x.js'`), at most `limit`. A default or `* as` import says too little
/// about the file to write it, so it is left to the repair.
pub fn missing_modules(files: &[(String, String)], limit: usize) -> Vec<MissingModule> {
    let names: HashSet<String> = files.iter().map(|(name, _)| normalise_path(name)).collect();
    let mut out: Vec<MissingModule> = Vec::new();
    for (name, source) in files.iter().filter(|(name, _)| is_javascript(name)) {
        let here = normalise_path(name);
        let folder = here.rsplit_once('/').map_or("", |(dir, _)| dir);
        for line in source.lines() {
            let trimmed = line.trim();
            let Some(rest) = trimmed.strip_prefix("import {") else { continue };
            let Some((list, from)) = rest.split_once('}') else { continue };
            let Some(spec) = from.trim().strip_prefix("from").map(str::trim) else { continue };
            // Up to the closing quote: "'./x.js'; // helpers" is './x.js', not
            // "./x.js'; // helpers" (code review, 2026-10-29).
            let Some(quote) = spec.chars().next().filter(|c| *c == '\'' || *c == '"') else { continue };
            let spec: String = spec[1..].chars().take_while(|c| *c != quote).collect();
            let spec = spec.as_str();
            // "./x.js?v=2", "./x.js#a", "http:…": not a plain file of the project.
            if !(spec.starts_with("./") || spec.starts_with("../")) || spec.contains(['?', '#', ':']) {
                continue;
            }
            let mut target = path_joined(folder, spec.trim_start_matches("./"));
            if !target.ends_with(".js") && !target.ends_with(".mjs") {
                target.push_str(".js");
            }
            if names.contains(&target) || target == here || out.iter().any(|m| m.path == target) {
                continue;
            }
            let wanted: Vec<String> = list
                .split(',')
                .map(|n| n.split(" as ").next().unwrap_or("").trim().to_string())
                .filter(|n| !n.is_empty() && n.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '$'))
                .collect();
            if wanted.is_empty() {
                continue;
            }
            let uses: Vec<String> = source
                .lines()
                .filter(|l| !l.trim_start().starts_with("import ") && wanted.iter().any(|w| l.contains(w.as_str())))
                .map(|l| l.trim().to_string())
                .take(6)
                .collect();
            // The path spelt as the import spells it ("dateUtils.js"): the
            // project's names are compared lower-cased, but files keep case.
            let importer_dir = name.replace('\\', "/").rsplit_once('/').map(|(dir, _)| dir.to_string()).unwrap_or_default();
            let mut parts: Vec<String> = importer_dir.split('/').filter(|p| !p.is_empty()).map(str::to_string).collect();
            for part in spec.split('/') {
                match part {
                    "" | "." => {}
                    ".." => {
                        parts.pop();
                    }
                    other => parts.push(other.to_string()),
                }
            }
            let mut path = parts.join("/");
            if !path.ends_with(".js") && !path.ends_with(".mjs") {
                path.push_str(".js");
            }
            out.push(MissingModule { path, importer: name.clone(), names: wanted, uses });
            if out.len() >= limit {
                return out;
            }
        }
    }
    out
}

fn path_joined(folder: &str, spec: &str) -> String {
    let mut parts: Vec<&str> = folder.split('/').filter(|p| !p.is_empty()).collect();
    for part in spec.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            other => parts.push(other),
        }
    }
    normalise_path(&parts.join("/"))
}

/// What a script imports by package name ("uuid", "lodash/debounce"):
/// not a file path, not a web address.
/// The names the pages' `<script type="importmap">` blocks map ("three",
/// "three/addons/").
fn import_map_names(files: &[(String, String)]) -> Vec<String> {
    let mut names = Vec::new();
    for (_, source) in files.iter().filter(|(name, _)| name.to_lowercase().ends_with(".html")) {
        for block in source.split("<script").skip(1) {
            let Some((tag, rest)) = block.split_once('>') else { continue };
            if !tag.to_lowercase().contains("importmap") {
                continue;
            }
            let body = rest.split("</script>").next().unwrap_or("");
            if let Ok(map) = serde_json::from_str::<serde_json::Value>(body.trim()) {
                if let Some(imports) = map.get("imports").and_then(|v| v.as_object()) {
                    names.extend(imports.keys().cloned());
                }
            }
        }
    }
    names
}

fn package_imports(source: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in source.lines() {
        let line = line.trim_start();
        if !line.starts_with("import ") {
            continue;
        }
        let Some(spec) = ["from '", "from \"", "import '", "import \""]
            .iter()
            .find_map(|marker| line.find(marker).map(|at| &line[at + marker.len()..]))
            .and_then(|rest| rest.split(['\'', '"']).next())
        else {
            continue;
        };
        let local = spec.starts_with('.') || spec.starts_with('/') || spec.contains("://");
        if !spec.is_empty() && !local && !out.iter().any(|p: &String| p == spec) {
            out.push(spec.to_string());
        }
    }
    out
}

/// Packages that only make ids, written as the browser's own
/// crypto.randomUUID(), so the page loads with nothing to install: E2B's
/// calendar imported { v4 as uuidv4 } from 'uuid' and every button was dead
/// (robot, 2026-10-28). Only these exact import shapes; anything else is left
/// for the project check (see 9 in `check_web_project`). Returns what changed.
/// Two classes that each keep a list of the same name, one adding to it and the
/// other drawing it: what is added never shows. E2B's calendar kept tasks in
/// TaskManager (where "Add Task" put them) and again in Calendar (which drew its
/// own, always empty), and repairs told so rewrote the button and changed nothing
/// (robot, 2026-11-05). Where both are made side by side, the drawer's list is
/// made the adder's own list, so one list is filled and drawn.
pub fn shared_lists_linked(files: &mut [(String, String)]) -> Vec<String> {
    struct Class {
        name: String,
        lists: Vec<String>,
        body: String,
    }
    // Every class with its body and the lists its constructor starts empty.
    let mut classes: Vec<Class> = Vec::new();
    for (_, source) in files.iter().filter(|(name, _)| is_javascript(name)) {
        let starts: Vec<usize> = source.match_indices("class ").map(|(at, _)| at).collect();
        for (i, &at) in starts.iter().enumerate() {
            let name: String = source[at + 6..].chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
            if name.is_empty() {
                continue;
            }
            let end = starts.get(i + 1).copied().unwrap_or(source.len());
            let body = source[at..end].to_string();
            let lists: Vec<String> = body
                .match_indices("this.")
                .filter_map(|(p, _)| {
                    let rest = &body[p + 5..];
                    let field: String = rest.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
                    let after = rest[field.len()..].trim_start();
                    (!field.is_empty() && after.starts_with('=') && after[1..].trim_start().starts_with("[]")).then_some(field)
                })
                .collect();
            if !lists.is_empty() {
                classes.push(Class { name, lists, body });
            }
        }
    }
    let adds = |c: &Class, field: &str| c.body.contains(&format!("this.{field}.push("));
    let draws = |c: &Class, field: &str| {
        [".filter(", ".map(", ".forEach("].iter().any(|m| c.body.contains(&format!("this.{field}{m}")))
            && (c.body.contains("createElement") || c.body.contains("innerHTML"))
    };
    let mut pairs: Vec<(String, String, String)> = Vec::new(); // (adder, drawer, field)
    for adder in &classes {
        for drawer in classes.iter().filter(|c| c.name != adder.name) {
            for field in &adder.lists {
                if drawer.lists.contains(field) && adds(adder, field) && !draws(adder, field) && draws(drawer, field) {
                    pairs.push((adder.name.clone(), drawer.name.clone(), field.clone()));
                }
            }
        }
    }
    let mut changed = Vec::new();
    for (adder, drawer, field) in pairs {
        // Where both are made: "this.taskManager = new TaskManager(" and
        // "this.calendar = new Calendar(" (or const ...) in the same file.
        for (name, source) in files.iter_mut().filter(|(name, _)| is_javascript(name)) {
            let made = |class: &str| -> Option<(String, usize)> {
                let at = source.find(&format!("new {class}("))?;
                let line_start = source[..at].rfind('\n').map_or(0, |p| p + 1);
                let left = source[line_start..at].trim_end().strip_suffix('=')?.trim();
                let target = left.trim_start_matches("const ").trim_start_matches("let ").trim_start_matches("var ").trim().to_string();
                let line_end = source[at..].find('\n').map_or(source.len(), |p| at + p);
                (!target.is_empty() && target.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '.')).then_some((target, line_end))
            };
            let (Some((store, a_end)), Some((shown, d_end))) = (made(&adder), made(&drawer)) else { continue };
            if source.contains(&format!("Object.defineProperty({shown}, \"{field}\"")) {
                continue;
            }
            let after = a_end.max(d_end);
            let line_start = source[..after].rfind('\n').map_or(0, |p| p + 1);
            let indent: String = source[line_start..].chars().take_while(|c| *c == ' ' || *c == '\t').collect();
            let link = format!(
                "\n{indent}Object.defineProperty({shown}, \"{field}\", {{ get: () => {store}.{field}, set: (value) => {{ {store}.{field} = value; }}, configurable: true }});"
            );
            source.insert_str(after, &link);
            changed.push(format!("{name}: {drawer} draws the {field} that {adder} adds, so its {field} are now that same list"));
            break;
        }
    }
    changed
}

/// A browser name written one letter wrong is put right: the budget tracker called
/// `parseInte(...)` where it meant `parseInt`, the button stopped at it, and the repair
/// rounds never found the typo (robot, Cube 4B, 15 Nov). Only a name nothing defines,
/// at least five letters long, one edit from exactly one name the browser provides.
pub fn misspelt_browser_names_fixed(files: &mut [(String, String)]) -> Vec<String> {
    fn one_edit(a: &str, b: &str) -> bool {
        let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
        if a == b || a.len().abs_diff(b.len()) > 1 {
            return false;
        }
        let (mut i, mut j, mut edits) = (0, 0, 0);
        while i < a.len() && j < b.len() {
            if a[i] == b[j] {
                i += 1;
                j += 1;
                continue;
            }
            edits += 1;
            if edits > 1 {
                return false;
            }
            match a.len().cmp(&b.len()) {
                std::cmp::Ordering::Greater => i += 1,
                std::cmp::Ordering::Less => j += 1,
                std::cmp::Ordering::Equal => {
                    i += 1;
                    j += 1;
                }
            }
        }
        edits + (a.len() - i) + (b.len() - j) == 1
    }
    let shared: HashSet<String> = files
        .iter()
        .filter(|(name, _)| is_javascript(name))
        .flat_map(|(_, source)| read_javascript(source, uses_module_syntax(source)).globals)
        .collect();
    let mut notes = Vec::new();
    for (name, source) in files.iter_mut().filter(|(name, _)| is_javascript(name)) {
        let reading = read_javascript(source, uses_module_syntax(source));
        let mut fixes: Vec<(String, &str)> = Vec::new();
        for used in reading.unresolved.iter().filter(|u| u.chars().count() >= 5 && !shared.contains(*u) && !PROVIDED.contains(&u.as_str())) {
            let near: Vec<&str> = PROVIDED.iter().copied().filter(|p| one_edit(used, p)).collect();
            if near.len() == 1 && !fixes.iter().any(|(f, _)| f == used) {
                fixes.push((used.clone(), near[0]));
            }
        }
        for (wrong, right) in fixes {
            let mut out = String::with_capacity(source.len());
            let mut word = String::new();
            for c in source.chars().chain(std::iter::once('\u{0}')) {
                if c.is_alphanumeric() || c == '_' || c == '$' {
                    word.push(c);
                    continue;
                }
                out.push_str(if word == wrong { right } else { word.as_str() });
                word.clear();
                if c != '\u{0}' {
                    out.push(c);
                }
            }
            *source = out;
            notes.push(format!("{name}: `{wrong}` written for the browser's `{right}`; put right"));
        }
    }
    notes
}

/// An import of names the same script defines itself: the browser stops at it
/// ("Identifier 'TaskManager' has already been declared") and nothing on the page
/// runs. E2B wrote a calendar's classes into one main.js and still imported them
/// from the files they would have been in (robot, 2026-11-05). The import line
/// goes; the script already holds what it named. Browser names written one letter
/// wrong are put right first (`misspelt_browser_names_fixed`).
pub fn imports_of_names_defined_here_removed(files: &mut [(String, String)]) -> Vec<String> {
    let mut changed = Vec::new();
    changed.extend(misspelt_browser_names_fixed(files));
    for (name, source) in files.iter_mut().filter(|(name, _)| is_javascript(name)) {
        let defines = |what: &str| {
            source.lines().any(|line| {
                let words: Vec<&str> = line.split(|c: char| !(c.is_alphanumeric() || c == '_' || c == '$')).filter(|w| !w.is_empty()).collect();
                words.windows(2).any(|pair| matches!(pair[0], "class" | "function" | "const" | "let" | "var") && pair[1] == what)
                    && !line.trim_start().starts_with("import")
            })
        };
        let mut dropped = Vec::new();
        let kept: Vec<&str> = source
            .lines()
            .filter(|line| {
                let Some(names) = local_import_names(line) else { return true };
                if !names.is_empty() && names.iter().all(|n| defines(n)) {
                    dropped.push(line.trim().to_string());
                    return false;
                }
                true
            })
            .collect();
        if !dropped.is_empty() {
            let ending = if source.ends_with('\n') { "\n" } else { "" };
            *source = kept.join("\n") + ending;
            changed.push(format!("{name}: {} left out, the script defines those itself", dropped.join(" / ")));
        }
    }
    changed
}

/// The names a one-line import of a local file brings in: `import { A, B as C }
/// from './a.js'` gives C and B's local name, `import D from "./d.js"` gives D.
/// None for any other line, packages included.
fn local_import_names(line: &str) -> Option<Vec<String>> {
    let rest = line.trim().strip_prefix("import ")?.trim_start();
    let (names, after) = rest.split_once(" from ")?;
    let after = after.trim();
    let quote = after.chars().next().filter(|c| *c == '\'' || *c == '"')?;
    let (path, tail) = after[1..].split_once(quote)?;
    if !path.starts_with('.') || !tail.trim().trim_end_matches(';').is_empty() {
        return None;
    }
    let names = names.trim();
    let list: Vec<String> = if let Some(inner) = names.strip_prefix('{').and_then(|n| n.strip_suffix('}')) {
        inner
            .split(',')
            .map(str::trim)
            .filter(|n| !n.is_empty())
            .map(|n| n.rsplit(" as ").next().unwrap_or(n).trim().to_string())
            .collect()
    } else if names.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '$') {
        vec![names.to_string()]
    } else {
        return None;
    };
    Some(list)
}

pub fn id_packages_swapped_for_the_browser(files: &mut [(String, String)]) -> Vec<String> {
    if files.iter().any(|(name, _)| normalise_path(name).ends_with("package.json")) {
        return Vec::new();
    }
    let mut changed = Vec::new();
    for (name, source) in files.iter_mut().filter(|(name, _)| is_javascript(name)) {
        let mut lines: Vec<String> = Vec::new();
        let mut swapped = Vec::new();
        for line in source.lines() {
            match id_import_as_browser_call(line) {
                Some(replacement) => {
                    swapped.push(line.trim().to_string());
                    lines.push(replacement);
                }
                None => lines.push(line.to_string()),
            }
        }
        if !swapped.is_empty() {
            let ending = if source.ends_with('\n') { "\n" } else { "" };
            *source = lines.join("\n") + ending;
            changed.push(format!("{name}: {} written as crypto.randomUUID(), which the browser has", swapped.join(" / ")));
        }
    }
    changed
}

/// `import { v4 as uuidv4 } from 'uuid';` → `const uuidv4 = () => crypto.randomUUID();`
/// (also `{ v4 }` and `{ nanoid }` from 'nanoid'). None for any other line.
fn id_import_as_browser_call(line: &str) -> Option<String> {
    let indent = &line[..line.len() - line.trim_start().len()];
    let rest = line.trim().strip_prefix("import")?.trim_start().strip_prefix('{')?;
    let (names, after) = rest.split_once('}')?;
    let after = after.trim_start().strip_prefix("from")?.trim_start();
    let quote = after.chars().next().filter(|c| *c == '\'' || *c == '"')?;
    let (package, tail) = after[1..].split_once(quote)?;
    if !tail.trim().trim_end_matches(';').is_empty() {
        return None;
    }
    let names: Vec<&str> = names.split(',').map(str::trim).filter(|n| !n.is_empty()).collect();
    let [one] = names.as_slice() else { return None };
    let (imported, local) = match one.split_once(" as ") {
        Some((imported, local)) => (imported.trim(), local.trim()),
        None => (*one, *one),
    };
    let fits = (package == "uuid" && imported == "v4") || (package == "nanoid" && imported == "nanoid");
    let valid = !local.is_empty() && local.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$');
    (fits && valid).then(|| format!("{indent}const {local} = () => crypto.randomUUID();"))
}

/// (file, line, what it runs) for each click handler whose body, comments
/// aside, is only console calls, or empty with a note left in it.
fn handlers_doing_nothing(scripts: &[&(String, String)]) -> Vec<(String, usize, String)> {
    let mut found = Vec::new();
    for (name, source) in scripts {
        let mut starts: Vec<usize> = Vec::new();
        for marker in ["'click'", "\"click\"", "`click`", ".onclick"] {
            starts.extend(source.match_indices(marker).map(|(at, _)| at));
        }
        starts.sort_unstable();
        for at in starts {
            // The handler is the first "{" after "=>" or "function", on the same statement.
            let rest = &source[at..];
            let Some(open) = rest.find('{') else { continue };
            let head = &rest[..open];
            if head.contains(';') || !(head.contains("=>") || head.contains("function")) {
                continue;
            }
            let mut depth = 0i32;
            let mut close = None;
            for (i, c) in rest[open..].char_indices() {
                match c {
                    '{' => depth += 1,
                    '}' => {
                        depth -= 1;
                        if depth == 0 {
                            close = Some(open + i);
                            break;
                        }
                    }
                    _ => {}
                }
            }
            let Some(close) = close else { continue };
            let mut code = String::new();
            let mut in_block_comment = false;
            for raw in rest[open + 1..close].lines() {
                let mut line = raw;
                if in_block_comment {
                    let Some(end) = line.find("*/") else { continue };
                    line = &line[end + 2..];
                    in_block_comment = false;
                }
                if let Some(start) = line.find("/*") {
                    in_block_comment = !line[start..].contains("*/");
                    line = &line[..start];
                }
                code.push_str(line.split("//").next().unwrap_or_default().trim());
                code.push(' ');
            }
            let statements: Vec<&str> = code.split(';').map(str::trim).filter(|s| !s.is_empty()).collect();
            // An empty one only with a note inside: "() => {}" can be on purpose.
            let noted = rest[open + 1..close].contains("//") || rest[open + 1..close].contains("/*");
            if (noted || !statements.is_empty()) && statements.iter().all(|s| s.starts_with("console.")) {
                let line = source[..at].matches('\n').count() + 1;
                found.push((name.clone(), line, statements.join("; ")));
            }
        }
    }
    found
}

/// The relative paths a script imports: `from "./x.js"`, `import "./y"`.
fn relative_imports(source: &str) -> Vec<String> {
    let mut out = Vec::new();
    for marker in ["from ", "import "] {
        let mut rest = source;
        while let Some(at) = rest.find(marker) {
            let after = rest[at + marker.len()..].trim_start();
            if let Some(quote) = after.chars().next().filter(|c| *c == '"' || *c == '\'') {
                let spec: String = after[1..].chars().take_while(|c| *c != quote).collect();
                if spec.starts_with("./") || spec.starts_with("../") {
                    out.push(spec.trim_start_matches("./").to_string());
                }
            }
            rest = &rest[at + marker.len()..];
        }
    }
    out
}

/// (file, function, example call) for each function declared with no
/// parameters, once, that some script calls with arguments. Functions that
/// read `arguments` are left out: they take values without naming them.
fn calls_dropping_values(scripts: &[&(String, String)]) -> Vec<(String, String, String)> {
    let declared = |source: &str| -> Vec<(String, bool)> {
        let mut out = Vec::new();
        let mut rest = source;
        while let Some(at) = rest.find("function ") {
            let after = &rest[at + "function ".len()..];
            let name: String = after.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '$').collect();
            let tail = after[name.len()..].trim_start();
            if !name.is_empty() {
                out.push((name, tail.starts_with("()")));
            }
            rest = after;
        }
        out
    };
    let mut takes_nothing: Vec<(String, String)> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    let mut twice: HashSet<String> = HashSet::new();
    for (file, source) in scripts {
        for (function, empty) in declared(source) {
            if !seen.insert(function.clone()) {
                twice.insert(function.clone());
            }
            if empty {
                takes_nothing.push((function, file.clone()));
            }
        }
    }
    let mut found = Vec::new();
    for (function, file) in takes_nothing {
        if twice.contains(&function) {
            continue;
        }
        let body_reads_arguments = scripts.iter().any(|(_, source)| {
            source
                .find(&format!("function {function}()"))
                .is_some_and(|at| source[at..].chars().take(3_000).collect::<String>().contains("arguments"))
        });
        if body_reads_arguments {
            continue;
        }
        let call = scripts.iter().find_map(|(_, source)| {
            let mut rest = source.as_str();
            while let Some(at) = rest.find(&format!("{function}(")) {
                let before = rest[..at].chars().last();
                let after = &rest[at + function.len() + 1..];
                let is_call = !before.is_some_and(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$' || c == '.')
                    && !rest[..at].trim_end().ends_with("function");
                if is_call && !after.trim_start().starts_with(')') {
                    let args: String = after.chars().take_while(|c| *c != ')' && *c != '\n').collect();
                    return Some(format!("{function}({})", args.trim()));
                }
                rest = after;
            }
            None
        });
        if let Some(call) = call {
            found.push((file, function, call));
        }
    }
    found
}

/// The scripts that run: the ones the pages load, and everything they import,
/// as normalised paths.
fn scripts_reached(files: &[(String, String)], html: &[&(String, String)], loaded: &HashSet<String>) -> HashSet<String> {
    let names: HashSet<String> = files.iter().map(|(name, _)| normalise_path(name)).collect();
    let mut reached = loaded.clone();
    // A module written inside the page imports too.
    for (_, source) in html {
        for spec in relative_imports(source) {
            reached.insert(normalise_path(&spec));
        }
    }
    let mut queue: Vec<String> = reached.iter().cloned().collect();
    while let Some(current) = queue.pop() {
        let Some((_, source)) = files.iter().find(|(name, _)| normalise_path(name) == current) else { continue };
        let folder = current.rsplit_once('/').map_or("", |(dir, _)| dir).to_string();
        for spec in relative_imports(source) {
            let joined = normalise_path(&if folder.is_empty() { spec.clone() } else { format!("{folder}/{spec}") });
            for candidate in [joined.clone(), format!("{joined}.js"), format!("{joined}.ts"), format!("{joined}.tsx"), format!("{joined}.jsx")] {
                if names.contains(&candidate) && reached.insert(candidate.clone()) {
                    queue.push(candidate);
                }
            }
        }
    }
    reached
}

/// The scripts the pages load themselves, and every script that runs (those
/// and what they import), as normalised paths. None without a page that
/// loads a script of its own.
pub fn scripts_the_pages_run(files: &[(String, String)]) -> Option<(Vec<String>, HashSet<String>)> {
    let html: Vec<&(String, String)> = files.iter().filter(|(name, _)| name.to_lowercase().ends_with(".html")).collect();
    let mut loaded: Vec<String> = Vec::new();
    for (_, source) in &html {
        for reference in local_references(source) {
            let path = normalise_path(&reference.path);
            if reference.is_script && !loaded.contains(&path) {
                loaded.push(path);
            }
        }
    }
    if loaded.is_empty() {
        return None;
    }
    let reached = scripts_reached(files, &html, &loaded.iter().cloned().collect());
    Some((loaded, reached))
}

/// Module scripts written as a second way in: the page never loads them,
/// nothing imports them, and all they import already runs. E2B's calendar
/// came as app.js, which the page loads, and main.js, which built the same app
/// from the same modules; told main.js never ran, the repair loaded it too,
/// and two apps answered every button (robot, 2026-10-27). A plain script
/// missing its tag is left alone: that one usually is a real part.
pub fn second_entry_points(files: &[(String, String)]) -> Vec<String> {
    let Some((_, reached)) = scripts_the_pages_run(files) else { return Vec::new() };
    let names: HashSet<String> = files.iter().map(|(name, _)| normalise_path(name)).collect();
    let resolve = |from: &str, spec: &str| -> Option<String> {
        let folder = from.rsplit_once('/').map_or("", |(dir, _)| dir);
        let joined = normalise_path(&if folder.is_empty() { spec.to_string() } else { format!("{folder}/{spec}") });
        [joined.clone(), format!("{joined}.js")].into_iter().find(|candidate| names.contains(candidate))
    };
    let imported: HashSet<String> = files
        .iter()
        .filter(|(name, _)| is_javascript(name))
        .flat_map(|(name, source)| {
            let from = normalise_path(name);
            relative_imports(source).into_iter().filter_map(move |spec| resolve(&from, &spec))
        })
        .collect();
    files
        .iter()
        .filter(|(name, source)| {
            let key = normalise_path(name);
            if !is_javascript(name) || reached.contains(&key) || imported.contains(&key) || !uses_module_syntax(source) {
                return false;
            }
            let imports: Vec<Option<String>> = relative_imports(source).iter().map(|spec| resolve(&key, spec)).collect();
            !imports.is_empty() && imports.iter().all(|target| target.as_ref().is_some_and(|t| reached.contains(t)))
        })
        .map(|(name, _)| name.clone())
        .collect()
}

/// A box a script looks up by an id the page never gave it, when the page has
/// exactly one box named that way: `getElementById('calendarGrid')` and
/// `<div class="calendar-grid">`. E2B's calendar died on it before one button
/// was wired (2026-10-27); a bakery site's buttons did nothing the same way
/// (2026-10-21). The box gets the id, nothing else changes. Only scripts that
/// run count, only boxes with no id yet, and only one box for one id.
/// Returns what changed.
pub fn ids_given_to_their_boxes(files: &mut [(String, String)]) -> Vec<String> {
    let key = |name: &str| name.chars().filter(|c| *c != '-' && *c != '_').collect::<String>().to_lowercase();
    let missing = ids_looked_up_and_missing(files);
    if missing.is_empty() {
        return Vec::new();
    }
    // Every box with a class and no id: (file, where its tag name ends, classes).
    let mut boxes: Vec<(usize, usize, Vec<String>)> = Vec::new();
    // Page landmarks with no id: (file, where the tag name ends, the tag).
    let mut landmarks: Vec<(usize, usize, String)> = Vec::new();
    for (index, (name, source)) in files.iter().enumerate() {
        let lower = crate::text_safe::lower(&source);
        if !name.to_lowercase().ends_with(".html") || lower.len() != source.len() {
            continue;
        }
        let mut from = 0;
        while let Some(at) = lower[from..].find('<').map(|i| from + i) {
            let end = lower[at..].find('>').map(|i| at + i).unwrap_or(lower.len());
            from = end.max(at + 1);
            if !lower.as_bytes().get(at + 1).is_some_and(u8::is_ascii_alphabetic) {
                continue;
            }
            let name_end = lower[at + 1..end].find(|c: char| !c.is_ascii_alphanumeric()).map_or(end, |i| at + 1 + i);
            // A custom element ("<nav-bar>", "<app-header class=…>") is not the
            // tag its name starts with: an id put at "nav" became
            // `<nav id="navBar"-bar>` (code review, 2026-10-29).
            if !lower.as_bytes().get(name_end).is_none_or(|b| b.is_ascii_whitespace() || *b == b'>' || *b == b'/') {
                continue;
            }
            let spaced = lower[at..end].replace(['\n', '\t', '\r'], " ");
            if spaced.contains(" id=") {
                continue;
            }
            let tag = &lower[at + 1..name_end];
            if matches!(tag, "main" | "header" | "footer" | "nav" | "aside") {
                landmarks.push((index, name_end, tag.to_string()));
            }
            if let Some(classes) = attribute_value(&source[at..end], &spaced, " class=") {
                boxes.push((index, name_end, classes.split_whitespace().map(str::to_string).collect()));
            }
        }
    }
    let matching = |id: &str| -> Vec<usize> {
        boxes
            .iter()
            .enumerate()
            .filter(|(_, (_, _, classes))| classes.iter().any(|class| key(class) == key(id)))
            .map(|(i, _)| i)
            .collect()
    };
    let mut given: Vec<(usize, String)> = Vec::new();
    for id in &missing {
        let found = matching(id);
        // Two ids wanting one box, or one id fitting two boxes: a guess either way.
        let rivals = missing.iter().filter(|other| *other != id && matching(other) == found).count();
        if found.len() == 1 && rivals == 0 {
            given.push((found[0], id.clone()));
        }
    }
    // An id named after a page landmark, "mainContent" for the page's one
    // <main>: E2B's calendar looked up #mainContent beside a <main> with no id
    // (robot, 2026-10-29). Only when the page has one such landmark with no id
    // and only one missing id names it.
    let landmark_for = |id: &str| -> Option<usize> {
        let words = id_words(id);
        // "mainContent", "siteHeader"; never "calendarHeader", which is some
        // other box's header, nor "footerYear" or "navToggle", a part inside
        // the landmark: their textContent would wipe the whole footer
        // (code review, 2026-10-29).
        let names = |tag: &str| {
            (words.len() == 1 && words[0] == tag)
                || (words.len() == 2
                    && words[0] == tag
                    && matches!(words[1].as_str(), "content" | "area" | "container" | "wrapper" | "section" | "main"))
                || (words.len() == 2 && matches!(words[0].as_str(), "site" | "page" | "app") && words[1] == tag)
        };
        let fits: Vec<usize> = landmarks.iter().enumerate().filter(|(_, (_, _, tag))| names(tag)).map(|(i, _)| i).collect();
        (fits.len() == 1).then(|| fits[0])
    };
    let mut named: Vec<(usize, String)> = Vec::new();
    for id in missing.iter().filter(|id| !given.iter().any(|(_, given_id)| given_id == *id)) {
        if let Some(l) = landmark_for(id) {
            if missing.iter().filter(|other| landmark_for(other) == Some(l)).count() == 1 {
                named.push((l, id.clone()));
            }
        }
    }
    // Last in the file first, so earlier offsets hold.
    let mut inserts: Vec<(usize, usize, String, String)> = given
        .into_iter()
        .map(|(b, id)| {
            let (index, at, classes) = &boxes[b];
            (*index, *at, id, format!("the box with class \"{}\"", classes.join(" ")))
        })
        .chain(named.into_iter().map(|(l, id)| {
            let (index, at, tag) = &landmarks[l];
            (*index, *at, id, format!("the page's <{tag}>"))
        }))
        .collect();
    inserts.sort_by_key(|(index, at, _, _)| std::cmp::Reverse((*index, *at)));
    let mut changed = Vec::new();
    for (index, at, id, what) in inserts {
        let (name, source) = &mut files[index];
        source.insert_str(at, &format!(" id=\"{id}\""));
        changed.push(format!("{name}: {what} is given the id {id}, which a script looks up"));
    }
    changed
}

/// A script's table of the page's elements (`const elements = { addTaskBtn:
/// document.getElementById('addTaskBtn'), … }`) used with a name the table
/// never got: `elements.addHabitBtn.addEventListener` with no addHabitBtn in
/// it stopped E4B's whole calendar at load ("Cannot read properties of
/// undefined"), though the page had the button: one change round added the
/// listener, the round that added the entry missed (robot, 2026-10-29). The
/// entry is added when the page has that id, or exactly one id that clearly
/// is it ("habitInput" for #newHabitInput). Only plain tables, every entry a
/// lookup; a name the script sets itself is left alone. Returns what changed.
pub fn element_tables_completed(files: &mut [(String, String)]) -> Vec<String> {
    let page_ids: Vec<String> = files
        .iter()
        .filter(|(name, _)| name.to_lowercase().ends_with(".html"))
        .flat_map(|(_, source)| element_ids(source))
        .collect();
    if page_ids.is_empty() {
        return Vec::new();
    }
    let key = |name: &str| name.to_lowercase().replace(['-', '_'], "").replace("button", "btn");
    let mut changed = Vec::new();
    for (name, source) in files.iter_mut().filter(|(name, _)| is_javascript(name)) {
        // Last table first, so earlier offsets hold.
        for table in element_tables(source).into_iter().rev() {
            let have: Vec<String> = table.entries.iter().map(|(k, _)| k.clone()).collect();
            let used_ids: Vec<String> = table.entries.iter().map(|(_, id)| key(id)).collect();
            let mut added: Vec<(String, String)> = Vec::new();
            for wanted in names_used_on(source, &table.name) {
                if have.contains(&wanted) || added.iter().any(|(k, _)| *k == wanted) || assigned_on(source, &table.name, &wanted) {
                    continue;
                }
                let want = key(&wanted);
                let exact: Vec<&String> = page_ids.iter().filter(|id| key(id) == want).collect();
                let id = if exact.len() == 1 {
                    Some(exact[0].clone())
                } else if exact.is_empty() && want.len() >= 5 {
                    let close: Vec<&String> = page_ids
                        .iter()
                        .filter(|id| !used_ids.contains(&key(id)) && key(id).len() >= 5 && (key(id).contains(&want) || want.contains(&key(id))))
                        .collect();
                    (close.len() == 1).then(|| close[0].clone())
                } else {
                    None
                };
                if let Some(id) = id {
                    added.push((wanted, id));
                }
            }
            if added.is_empty() {
                continue;
            }
            let lines: String = added
                .iter()
                .map(|(k, id)| format!("\n{}{k}: document.getElementById('{id}'),", table.indent))
                .collect();
            source.insert_str(table.last_entry_end, &lines);
            if !table.last_has_comma {
                source.insert(table.comma_at, ',');
            }
            for (k, id) in &added {
                changed.push(format!("{name}: {}.{k} is used but was not in the table; it now looks up #{id}", table.name));
            }
        }
    }
    changed
}

struct ElementTable {
    name: String,
    entries: Vec<(String, String)>,
    indent: String,
    /// Where the last entry's line ends (before its newline).
    last_entry_end: usize,
    /// Where a comma goes after the last entry's value (before any comment).
    comma_at: usize,
    last_has_comma: bool,
}

/// `const NAME = { key: document.getElementById('id'), … }` tables with at
/// least two entries and nothing else in them.
fn element_tables(source: &str) -> Vec<ElementTable> {
    let mut tables = Vec::new();
    for keyword in ["const ", "let ", "var "] {
        let mut from = 0;
        while let Some(at) = source[from..].find(keyword).map(|i| from + i) {
            from = at + keyword.len();
            if at > 0 && source[..at].chars().next_back().is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '$' || c == '.') {
                continue;
            }
            let rest = &source[from..];
            let name_len = rest.find(|c: char| !(c.is_alphanumeric() || c == '_' || c == '$')).unwrap_or(rest.len());
            if name_len == 0 {
                continue;
            }
            let name = &rest[..name_len];
            let after = rest[name_len..].trim_start();
            let Some(after) = after.strip_prefix('=').map(str::trim_start) else { continue };
            if !after.starts_with('{') {
                continue;
            }
            let open = source.len() - after.len();
            let Some(close) = source[open + 1..].find('}').map(|i| open + 1 + i) else { continue };
            let body = &source[open + 1..close];
            let mut entries = Vec::new();
            let mut plain = true;
            let mut last: Option<(usize, usize, bool, String)> = None; // (line end, comma at, has comma, indent)
            let mut offset = open + 1;
            for line in body.split_inclusive('\n') {
                let line_start = offset;
                offset += line.len();
                let text = line.trim_end_matches(['\n', '\r']);
                let trimmed = text.trim();
                if trimmed.is_empty() || trimmed.starts_with("//") {
                    continue;
                }
                match lookup_entry(trimmed) {
                    Some((key, id, value_end)) => {
                        entries.push((key, id));
                        let lead = text.len() - text.trim_start().len();
                        let value_at = line_start + lead + value_end;
                        let has_comma = trimmed[value_end..].trim_start().starts_with(',');
                        last = Some((line_start + text.len(), value_at, has_comma, text[..lead].to_string()));
                    }
                    None => {
                        plain = false;
                        break;
                    }
                }
            }
            if let (true, Some((last_entry_end, comma_at, last_has_comma, indent))) = (plain && entries.len() >= 2, last) {
                tables.push(ElementTable { name: name.to_string(), entries, indent, last_entry_end, comma_at, last_has_comma });
            }
        }
    }
    tables.sort_by_key(|t| t.last_entry_end);
    tables
}

/// `key: document.getElementById('id')` (or querySelector('#id')), and where
/// the value ends in the trimmed line.
fn lookup_entry(trimmed: &str) -> Option<(String, String, usize)> {
    let colon = trimmed.find(':')?;
    let key = trimmed[..colon].trim().trim_matches(['\'', '"']);
    if key.is_empty() || !key.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '$') {
        return None;
    }
    let after = &trimmed[colon + 1..];
    let value_start = colon + 1 + (after.len() - after.trim_start().len());
    let value = &trimmed[value_start..];
    let call = ["document.getElementById(", "document.querySelector("].into_iter().find(|c| value.starts_with(c))?;
    let inner = &value[call.len()..];
    let quote = inner.chars().next().filter(|c| ['\'', '"', '`'].contains(c))?;
    let len = inner[1..].find(quote)?;
    let raw = &inner[1..1 + len];
    let id = if call.contains("querySelector") { raw.strip_prefix('#')? } else { raw };
    // Quote, id, quote, closing bracket.
    if id.is_empty() || !id.chars().all(|c| c.is_alphanumeric() || c == '-' || c == '_') || !inner[len + 2..].starts_with(')') {
        return None;
    }
    Some((key.to_string(), id.to_string(), value_start + call.len() + len + 3))
}

/// The names a script uses on `table.`: `elements.addHabitBtn`.
fn names_used_on(source: &str, table: &str) -> Vec<String> {
    let marker = format!("{table}.");
    let mut names = Vec::new();
    let mut from = 0;
    while let Some(at) = source[from..].find(&marker).map(|i| from + i) {
        from = at + marker.len();
        if at > 0 && source[..at].chars().next_back().is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '$' || c == '.') {
            continue;
        }
        let rest = &source[from..];
        let len = rest.find(|c: char| !(c.is_alphanumeric() || c == '_' || c == '$')).unwrap_or(rest.len());
        if len > 0 && !names.iter().any(|n: &String| n == &rest[..len]) {
            names.push(rest[..len].to_string());
        }
    }
    names
}

/// Whether the script gives `table.name` a value itself.
fn assigned_on(source: &str, table: &str, name: &str) -> bool {
    let marker = format!("{table}.{name}");
    source.match_indices(&marker).any(|(at, _)| {
        let rest = source[at + marker.len()..].trim_start();
        rest.starts_with('=') && !rest.starts_with("==")
    })
}

/// A method the scripts call on one of their own objects (`this.calendar.
/// initializeHabitTracker();`, a statement on its own) that no file in the
/// project defines: the call becomes `initializeHabitTracker?.()`. Where the
/// method exists nothing changes; where it does not, the page no longer stops
/// there. E2B's habit tracker added the call and never the method, and the
/// calendar threw at every render; the repair round could not fix it (robot,
/// v65 and v66, 2026-10-29). Returns what changed.
pub fn calls_to_missing_methods_made_optional(files: &mut [(String, String)]) -> Vec<String> {
    let scripts: String = files.iter().filter(|(name, _)| is_javascript(name)).map(|(_, source)| source.as_str()).collect::<Vec<_>>().join("\n");
    let defined = |name: &str| {
        scripts.lines().any(|line| {
            let t = line.trim_start();
            let t = t.strip_prefix("async ").or_else(|| t.strip_prefix("static ")).unwrap_or(t);
            // A method or function by that name: "name(…) {", "function name(",
            // "name = …", "name: …", "name(" in a class body.
            (t.starts_with(&format!("{name}(")) && t.trim_end().ends_with('{'))
                || t.contains(&format!("function {name}("))
                || t.contains(&format!(".{name} ="))
                || t.contains(&format!("{name}: "))
                || t.contains(&format!("{name} = "))
                || t.contains(&format!("{name}=("))
        })
    };
    let mut changed = Vec::new();
    for (name, source) in files.iter_mut().filter(|(name, _)| is_javascript(name)) {
        let mut out = String::with_capacity(source.len() + 16);
        let mut made = Vec::new();
        for line in source.split_inclusive('\n') {
            let trimmed = line.trim();
            let mut replaced = None;
            if let Some(rest) = trimmed.strip_prefix("this.") {
                if trimmed.ends_with(");") && !trimmed.contains('=') && !trimmed.contains("?.") {
                    if let Some(open) = rest.find('(') {
                        let path = &rest[..open];
                        let method = path.rsplit('.').next().unwrap_or(path);
                        let plain = !path.is_empty() && path.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '.' || c == '$');
                        // The browser's own methods are defined: "this.tasks.push(…)"
                        // and "this.date.setMonth(…)" were listed as missing (robot,
                        // 2026-10-30).
                        let built_in = BUILT_IN_METHODS.contains(&method);
                        if plain && path.contains('.') && !method.is_empty() && !built_in && !defined(method) {
                            let target = format!(".{method}(");
                            if let Some(at) = line.find(&format!("{path}(")).map(|i| i + path.len() - method.len() - 1) {
                                if line[at..].starts_with(&target) {
                                    replaced = Some(format!("{}.{method}?.({}", &line[..at], &line[at + target.len()..]));
                                    made.push(method.to_string());
                                }
                            }
                        }
                    }
                }
            }
            out.push_str(replaced.as_deref().unwrap_or(line));
        }
        if !made.is_empty() {
            *source = out;
            changed.push(format!("{name}: {} called where nothing defines it; the page goes on without it", made.join(", ")));
        }
    }
    changed
}

/// Methods only arrays, dates, elements, events and canvases have. Names an
/// app also gives its own ("add", "reset", "save") are not here: one of those
/// missing still stops the page, so it is made optional.
const BUILT_IN_METHODS: &[&str] = &[
    "push", "pop", "shift", "unshift", "splice", "slice", "forEach", "reduce", "sort", "reverse", "concat", "indexOf", "findIndex",
    "appendChild", "removeChild", "replaceChildren", "addEventListener", "removeEventListener", "setAttribute", "removeAttribute",
    "querySelector", "querySelectorAll", "scrollIntoView", "preventDefault", "stopPropagation", "fillRect", "clearRect", "beginPath",
    "moveTo", "lineTo", "fillText", "setMonth", "setDate", "setFullYear", "setHours", "setMinutes", "setTime", "getMonth", "getDate",
    "getFullYear", "getDay", "getHours", "getMinutes", "getTime",
];

/// "mainContent", "main-content" and "main_content" as ["main", "content"].
fn id_words(id: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word = String::new();
    for ch in id.chars() {
        if (ch == '-' || ch == '_' || ch.is_uppercase()) && !word.is_empty() {
            words.push(std::mem::take(&mut word));
        }
        if ch != '-' && ch != '_' {
            word.extend(ch.to_lowercase());
        }
    }
    if !word.is_empty() {
        words.push(word);
    }
    words
}

/// The plain ids that scripts the page runs look up and that neither the page
/// nor a script gives any element.
fn ids_looked_up_and_missing(files: &[(String, String)]) -> Vec<String> {
    let html: Vec<&(String, String)> = files.iter().filter(|(name, _)| name.to_lowercase().ends_with(".html")).collect();
    let mut loaded: HashSet<String> = HashSet::new();
    for (_, source) in &html {
        for reference in local_references(source) {
            if reference.is_script {
                loaded.insert(normalise_path(&reference.path));
            }
        }
    }
    let reached = scripts_reached(files, &html, &loaded);
    let all_scripts: String = files.iter().filter(|(name, _)| is_javascript(name)).map(|(_, source)| source.as_str()).collect::<Vec<_>>().join("\n");
    let mut page_ids: HashSet<String> = HashSet::new();
    for (_, source) in &html {
        page_ids.extend(element_ids(source));
    }
    page_ids.extend(element_ids(&all_scripts));
    page_ids.extend(ids_set_by_script(&all_scripts));
    let mut missing: Vec<String> = files
        .iter()
        .filter(|(name, _)| is_javascript(name) && reached.contains(&normalise_path(name)))
        .flat_map(|(_, source)| looked_up_ids(source))
        .filter(|id| !page_ids.contains(id))
        .collect();
    missing.sort();
    missing.dedup();
    missing
}

/// A script that looks an element up by another spelling of the page's id:
/// `getElementById('addTaskButton')` on a page with `id="addTaskBtn"`. E4B's
/// calendar looked its three buttons up right at the top and again, spelled
/// that way, further down; the second lookup found nothing, the script died
/// on it, and its own repairs never applied (robot, 2026-10-28). The lookup
/// takes the page's id, so the page and its styles stay as they are. Only when
/// the two are the same name once case, dashes, underscores, "button"/"btn"
/// and "previous"/"prev" are put aside, and one id fits one name.
/// Returns what changed.
pub fn lookups_given_the_page_ids(files: &mut [(String, String)]) -> Vec<String> {
    let missing = ids_looked_up_and_missing(files);
    if missing.is_empty() {
        return Vec::new();
    }
    let key = |id: &str| {
        id.chars()
            .filter(|c| *c != '-' && *c != '_')
            .collect::<String>()
            .to_lowercase()
            .replace("button", "btn")
            .replace("previous", "prev")
    };
    let mut page_ids: Vec<String> = files
        .iter()
        .filter(|(name, _)| name.to_lowercase().ends_with(".html"))
        .flat_map(|(_, source)| element_ids(source))
        .collect();
    page_ids.sort();
    page_ids.dedup();
    let mut changed = Vec::new();
    for id in &missing {
        let fits: Vec<&String> = page_ids.iter().filter(|page_id| key(page_id) == key(id)).collect();
        let rivals = missing.iter().filter(|other| *other != id && key(other) == key(id)).count();
        let [page_id] = fits.as_slice() else { continue };
        if rivals > 0 {
            continue;
        }
        for (name, source) in files.iter_mut().filter(|(name, _)| is_javascript(name)) {
            if let Some(renamed) = lookups_renamed(source, id, page_id) {
                *source = renamed;
                changed.push(format!("{name}: looks up #{page_id}, the page's name for the #{id} it asked for"));
            }
        }
    }
    // Another name altogether, for a box no script uses: E2B's calendar looked
    // up #selectedDateInput and #taskDescriptionInput on a page whose inputs
    // were #taskDateInput and #newTaskInput, nothing read them, and "Add Task"
    // did nothing in 4 builds of 4 on E2B and E4B (robot, 2026-10-30). A lookup
    // takes the unused id that shares the most words with it, when that one is
    // the only best and of the same kind (an input for an input); the one
    // settled first leaves the next fewer to choose from.
    // Used: by a script file, a script in a page, or a link to it.
    let pages: Vec<&str> = files.iter().filter(|(name, _)| name.to_lowercase().ends_with(".html")).map(|(_, source)| source.as_str()).collect();
    let scripts: String = files
        .iter()
        .filter(|(name, _)| is_javascript(name))
        .map(|(_, source)| source.clone())
        .chain(pages.iter().flat_map(|page| inline_scripts(page)).map(|(code, _)| code))
        .collect::<Vec<_>>()
        .join("\n");
    let linked = |id: &str| pages.iter().any(|page| page.contains(&format!("href=\"#{id}\"")) || page.contains(&format!("href='#{id}'")));
    let mut unused: Vec<String> = page_ids.into_iter().filter(|id| !script_mentions_id(&scripts, id) && !linked(id)).collect();
    let kinds = element_kinds(&pages);
    let mut left = ids_looked_up_and_missing(files);
    loop {
        let bests: Vec<(String, String)> =
            left.iter().filter_map(|id| only_best_match_with(id, &unused, &|candidate| kinds.get(candidate).copied()).map(|page_id| (id.clone(), page_id))).collect();
        let Some((id, page_id)) = bests.iter().find(|(_, best)| bests.iter().filter(|(_, other)| other == best).count() == 1).cloned() else {
            break;
        };
        for (name, source) in files.iter_mut().filter(|(name, _)| is_javascript(name)) {
            if let Some(renamed) = lookups_renamed(source, &id, &page_id) {
                *source = renamed;
                changed.push(format!("{name}: looks up #{page_id}, the unused box most like the #{id} it asked for"));
            }
        }
        left.retain(|other| *other != id);
        unused.retain(|other| *other != page_id);
    }
    changed
}

/// An element variable a plain script uses and never declares: the quiz app's app.js used
/// editorContainer, formTitle and gameContainer with no `const` for them, and the first use
/// stopped the whole script, every button dead (robot B02, 16 Nov). Each such name, when it
/// reads as an element (its last word a kind: container, btn, input, view, title...) and one page
/// id fits it best among those no script uses yet, is declared at the top of the script from
/// that id. Names of other things are left for the repair. Returns what changed.
pub fn undeclared_element_names_declared(files: &mut [(String, String)]) -> Vec<String> {
    undeclared_element_names_declared_beside(files, &[])
}

/// The same for a change that writes only some files: `rest` is the project's other files, read
/// only. A new script got `const searchInput` that app.js, left unchanged, already declared, and
/// "already been declared" stopped the new script and every button it made (robot B03, 17 Nov).
pub fn undeclared_element_names_declared_beside(files: &mut [(String, String)], rest: &[(String, String)]) -> Vec<String> {
    const KINDS: &[&str] = &[
        "container", "btn", "button", "input", "field", "view", "screen", "title", "display", "list", "form", "area", "panel", "box", "el", "element", "wrapper", "section",
        "selector", "label", "text", "heading", "modal", "menu", "grid", "table", "select", "output", "result", "results", "counter", "score", "timer",
    ];
    let pages: Vec<String> = files.iter().chain(rest.iter()).filter(|(name, _)| name.to_lowercase().ends_with(".html")).map(|(_, source)| source.clone()).collect();
    if pages.is_empty() {
        return Vec::new();
    }
    let page_refs: Vec<&str> = pages.iter().map(String::as_str).collect();
    let kinds = element_kinds(&page_refs);
    let mut page_ids: Vec<String> = pages.iter().flat_map(|page| element_ids(page)).collect();
    page_ids.sort();
    page_ids.dedup();
    let all_scripts: String = files.iter().chain(rest.iter()).filter(|(name, _)| is_javascript(name)).map(|(_, source)| source.clone()).collect::<Vec<_>>().join("\n");
    let mut unused: Vec<String> = page_ids.iter().filter(|id| !script_mentions_id(&all_scripts, id)).cloned().collect();
    let shared: HashSet<String> = files
        .iter()
        .chain(rest.iter())
        .filter(|(name, source)| is_javascript(name) && !uses_module_syntax(source))
        .flat_map(|(_, source)| read_javascript(source, false).globals)
        .collect();
    let mut changed = Vec::new();
    for (name, source) in files.iter_mut().filter(|(name, source)| is_javascript(name) && !uses_module_syntax(source)) {
        let reading = read_javascript(source, false);
        if !reading.errors.is_empty() {
            continue;
        }
        let mut missing: Vec<String> = reading.unresolved.iter().filter(|used| !shared.contains(*used) && !PROVIDED.contains(&used.as_str())).cloned().collect();
        missing.sort();
        missing.dedup();
        let mut lines = Vec::new();
        for variable in missing {
            let words = id_words(&variable);
            if words.len() < 2 || !words.last().is_some_and(|last| KINDS.contains(&last.as_str())) {
                continue;
            }
            let exact = page_ids.iter().find(|id| id_words(id) == words).cloned();
            let Some(id) = exact.or_else(|| only_best_match_with(&variable, &unused, &|candidate| kinds.get(candidate).copied())) else { continue };
            unused.retain(|other| *other != id);
            lines.push(format!("const {variable} = document.getElementById('{id}');"));
            changed.push(format!("{name}: {variable} is declared from #{id}, which it used and never got"));
        }
        if !lines.is_empty() {
            *source = format!("{}\n{source}", lines.join("\n"));
        }
    }
    changed
}

/// A box a script fills that the page never got: Mellum's habit tracker built
/// its input and button inside #habit-tracker, the page had none, and asked to
/// use one of the page's ids the repair put them in #calendar-grid, which the
/// calendar empties every time it draws: no habit tracker (robot, 2026-10-30).
/// The page gets the empty box, where its scripts start, for a lookup that
/// still finds nothing after `lookups_given_the_page_ids` and that a script
/// fills (appendChild, innerHTML...). Only with one page. Returns what changed.
pub fn boxes_a_script_fills_given_to_the_page(files: &mut [(String, String)]) -> Vec<String> {
    let missing = ids_looked_up_and_missing(files);
    let pages: Vec<usize> = files.iter().enumerate().filter(|(_, (name, _))| name.to_lowercase().ends_with(".html")).map(|(i, _)| i).collect();
    let [page] = pages.as_slice() else { return Vec::new() };
    let mut changed = Vec::new();
    for id in missing {
        if !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
            continue;
        }
        let tag = match id_kind(&id_words(&id)) {
            Some("list") => "ul",
            Some("box") | None => "div",
            _ => continue,
        };
        if !files.iter().any(|(name, source)| is_javascript(name) && script_fills(source, &id)) {
            continue;
        }
        let (name, source) = &mut files[*page];
        // ASCII only: "İ" lowercased is a byte longer, and the place found
        // would cut the script tag in two (review, 2026-10-30).
        let lower = source.to_ascii_lowercase();
        let Some(body) = lower.find("<body") else { continue };
        let Some(at) = lower[body..].find("<script").map(|i| body + i).or_else(|| lower.rfind("</body>")) else { continue };
        let indent: String = source[..at].chars().rev().take_while(|c| *c == ' ' || *c == '\t').collect();
        source.insert_str(at, &format!("<{tag} id=\"{id}\"></{tag}>\n{indent}"));
        changed.push(format!("{name}: gets an empty #{id}, the box a script fills"));
    }
    changed
}

/// Whether `source` puts things inside the element with this id: looked up
/// straight into appendChild / innerHTML / append..., or into a name that is.
fn script_fills(source: &str, id: &str) -> bool {
    const FILLS: &[&str] = &[".appendChild(", ".innerHTML", ".append(", ".prepend(", ".insertAdjacentHTML(", ".replaceChildren("];
    let mut found = false;
    for lookup in [format!("getElementById('{id}')"), format!("getElementById(\"{id}\")"), format!("querySelector('#{id}')"), format!("querySelector(\"#{id}\")")] {
        for (at, _) in source.match_indices(&lookup) {
            let after = &source[at + lookup.len()..];
            if FILLS.iter().any(|fill| after.starts_with(fill)) {
                return true;
            }
            // `const box = document.getElementById('x')`: the name before it.
            let line_start = source[..at].rfind('\n').map_or(0, |i| i + 1);
            let line = &source[line_start..at];
            let Some(eq) = line.rfind('=') else { continue };
            let name = line[..eq].trim().rsplit(|c: char| c.is_whitespace()).next().unwrap_or("");
            if !name.is_empty() && name.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '$') {
                found |= FILLS.iter().any(|fill| source.contains(&format!("{name}{fill}")));
            }
        }
    }
    found
}

/// Buttons a script writes as HTML text with a class and no onclick of their
/// own, as (first class, label), each class once.
fn built_buttons(source: &str) -> Vec<(String, String)> {
    let mut found: Vec<(String, String)> = Vec::new();
    for (at, _) in source.match_indices("<button") {
        let rest = &source[at..];
        let Some(end) = rest.find('>') else { continue };
        let tag = &rest[..end];
        if tag.contains("onclick") {
            continue;
        }
        let Some(class_at) = tag.find("class=") else { continue };
        let value = &tag[class_at + 6..];
        let Some(quote) = value.chars().next().filter(|c| matches!(c, '"' | '\'')) else { continue };
        let Some(class) = value[1..].split(quote).next().and_then(|classes| classes.split_whitespace().find(|c| !c.contains("${"))) else { continue };
        let label: String = rest[end + 1..].split('<').next().unwrap_or("").trim().chars().take(30).collect();
        if !found.iter().any(|(seen, _)| seen == class) {
            found.push((class.to_string(), if label.contains("${") { String::new() } else { label }));
        }
    }
    found
}

/// Whether any script names this class other than to give it: a selector
/// (".add-habit-btn"), classList.contains, getElementsByClassName...
/// Mentions inside class="…", className = … and classList.add(…) only give it.
fn class_listened_to(scripts: &str, class: &str) -> bool {
    let whole = |text: &str| {
        text.match_indices(class)
            .filter(|(at, _)| {
                let before = text[..*at].chars().next_back();
                let after = text[at + class.len()..].chars().next();
                let part = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '-' || c == '_');
                !part(before) && !part(after)
            })
            .count()
    };
    let mut giving = 0;
    for opener in ["class=\"", "class='", "className = '", "className = \"", "className='", "className=\"", "classList.add('", "classList.add(\""] {
        for (at, _) in scripts.match_indices(opener) {
            let value = &scripts[at + opener.len()..];
            let close = opener.chars().last().unwrap_or('"');
            giving += whole(value.split(close).next().unwrap_or(""));
        }
    }
    whole(scripts) > giving
}

/// What kind of element an id names by its last word: "taskDateInput" an
/// input, "addBtn" a button. None for a name that does not say.
fn id_kind(words: &[String]) -> Option<&'static str> {
    // "btn-next-question", "input-email": the kind said first. The quiz app's page named its
    // buttons that way, the script "next-btn", and no lookup was put right (robot B02, 16 Nov).
    if let Some(first) = words.first().filter(|_| words.len() > 1) {
        match first.as_str() {
            "btn" | "button" => return Some("button"),
            "input" | "txt" => return Some("input"),
            _ => {}
        }
    }
    match words.last()?.as_str() {
        "input" | "field" | "textbox" | "textarea" => Some("input"),
        "btn" | "button" => Some("button"),
        "list" | "ul" | "items" => Some("list"),
        "select" | "dropdown" | "picker" => Some("select"),
        "display" | "label" | "text" | "title" | "heading" => Some("text"),
        "grid" | "container" | "wrapper" | "section" | "area" | "panel" | "box" | "view" | "screen" | "page" | "modal" => Some("box"),
        _ => None,
    }
}

/// The one id in `candidates` sharing the most meaning words with `id`: one
/// is enough when both names say the same kind (two inputs), else two;
/// #gameOverScreen must not take #gameCanvas for sharing "game" (review,
/// 2026-10-30). None on a tie.
/// The kind of element each id of a page is, read from its tag: <input>, <textarea> -> input,
/// <button> -> button, <select> -> select. The page's own tag says more than its id: the quiz
/// app's question box was <input id="question-text">, whose name said "text" (robot B02, 16 Nov).
fn element_kinds(pages: &[&str]) -> HashMap<String, &'static str> {
    let mut kinds = HashMap::new();
    for page in pages {
        for (at, _) in page.match_indices('<') {
            let tag_end = page[at..].find('>').map(|i| at + i).unwrap_or(page.len());
            let tag = &page[at + 1..tag_end];
            let name: String = tag.chars().take_while(|c| c.is_ascii_alphanumeric()).collect::<String>().to_lowercase();
            let kind = match name.as_str() {
                "input" | "textarea" => "input",
                "button" => "button",
                "select" => "select",
                "ul" | "ol" => "list",
                "p" | "span" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "label" | "strong" => "text",
                _ => continue,
            };
            if let Some(id) = element_ids(&format!(" {tag}")).into_iter().next() {
                kinds.insert(id, kind);
            }
        }
    }
    kinds
}

fn only_best_match_with(id: &str, candidates: &[String], page_kind: &dyn Fn(&str) -> Option<&'static str>) -> Option<String> {
    const EMPTY: &[&str] = &[
        "input", "field", "textbox", "textarea", "btn", "button", "list", "ul", "items", "select", "dropdown", "picker", "display", "label",
        "text", "title", "heading", "grid", "container", "wrapper", "section", "area", "panel", "box", "view", "screen", "page", "modal", "el", "element", "new", "selected",
        "current", "main", "my", "id", "value",
    ];
    let meaning = |words: &[String]| -> HashSet<String> {
        // Numbers count: "option-input-1" is "option-1", not "option-2".
        words.iter().filter(|w| !EMPTY.contains(&w.as_str())).map(|w| w.trim_end_matches('s').to_string()).filter(|w| w.len() >= 2 || w.chars().all(|c| c.is_ascii_digit())).collect()
    };
    let words = id_words(id);
    let (kind, wanted) = (id_kind(&words), meaning(&words));
    let mut scored: Vec<(usize, &String)> = candidates
        .iter()
        .filter_map(|candidate| {
            let theirs = id_words(candidate);
            let their_kind = page_kind(candidate).or_else(|| id_kind(&theirs));
            if kind.zip(their_kind).is_some_and(|(a, b)| a != b) {
                return None;
            }
            let same_kind = kind.is_some() && kind == their_kind;
            let shared = meaning(&theirs).intersection(&wanted).count();
            (shared >= if same_kind { 1 } else { 2 }).then_some((shared, candidate))
        })
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0));
    match scored.as_slice() {
        [(best, page_id), rest @ ..] if rest.first().is_none_or(|(next, _)| next < best) => Some((*page_id).clone()),
        _ => None,
    }
}

/// `source` with every getElementById / querySelector of `from` asking for
/// `to` instead, the way `looked_up_ids` reads them. None when there is none.
fn lookups_renamed(source: &str, from: &str, to: &str) -> Option<String> {
    let mut spans: Vec<(usize, usize)> = Vec::new();
    for (marker, hash) in [("getElementById(", false), ("querySelector(", true)] {
        let mut at_from = 0;
        while let Some(at) = source[at_from..].find(marker).map(|i| at_from + i) {
            at_from = at + marker.len();
            let rest = &source[at_from..];
            let open = at_from + (rest.len() - rest.trim_start().len());
            let Some(quote) = source[open..].chars().next().filter(|c| ['\'', '"', '`'].contains(c)) else { continue };
            let Some(len) = source[open + 1..].find(quote) else { continue };
            let inner = &source[open + 1..open + 1 + len];
            let name_at = open + 1 + usize::from(hash);
            if (if hash { inner.strip_prefix('#') } else { Some(inner) }) == Some(from) {
                spans.push((name_at, name_at + from.len()));
            }
        }
    }
    if spans.is_empty() {
        return None;
    }
    spans.sort();
    let mut out = String::with_capacity(source.len());
    let mut last = 0;
    for (start, end) in spans {
        out.push_str(&source[last..start]);
        out.push_str(to);
        last = end;
    }
    out.push_str(&source[last..]);
    Some(out)
}

/// Every `id="..."` written in a page or in HTML a script builds.
fn element_ids(source: &str) -> Vec<String> {
    let mut ids = Vec::new();
    for marker in [" id=\"", " id='", " id=\\\""] {
        let mut from = 0;
        while let Some(at) = source[from..].find(marker).map(|i| from + i) {
            let start = at + marker.len();
            let end_quote = if marker.ends_with("\\\"") { "\\\"" } else { &marker[marker.len() - 1..] };
            match source[start..].find(end_quote) {
                Some(len) => {
                    let id = source[start..start + len].trim();
                    if !id.is_empty() && !id.contains(['{', '$', '+']) {
                        ids.push(id.to_string());
                    }
                    from = start + len;
                }
                None => break,
            }
        }
    }
    ids
}

/// Ids a script gives elements itself: `el.id = "x"`, `setAttribute("id", "x")`.
fn ids_set_by_script(source: &str) -> Vec<String> {
    let mut ids = Vec::new();
    for marker in [".id = ", ".id=", "setAttribute('id', ", "setAttribute(\"id\", ", "setAttribute('id',", "setAttribute(\"id\","] {
        let mut from = 0;
        while let Some(at) = source[from..].find(marker).map(|i| from + i) {
            let rest = source[at + marker.len()..].trim_start();
            from = at + marker.len();
            if let Some(quote) = rest.chars().next().filter(|c| ['\'', '"', '`'].contains(c)) {
                if let Some(len) = rest[1..].find(quote) {
                    ids.push(rest[1..1 + len].to_string());
                }
            }
        }
    }
    ids
}

/// The plain ids a script looks up: getElementById("x"), querySelector("#x").
/// Anything built at run time (a variable, `#item-${n}`) is left alone.
fn looked_up_ids(source: &str) -> Vec<String> {
    let mut ids = Vec::new();
    for (marker, hash) in [("getElementById(", false), ("querySelector(", true)] {
        let mut from = 0;
        while let Some(at) = source[from..].find(marker).map(|i| from + i) {
            from = at + marker.len();
            let rest = source[from..].trim_start();
            let Some(quote) = rest.chars().next().filter(|c| ['\'', '"', '`'].contains(c)) else { continue };
            let Some(len) = rest[1..].find(quote) else { continue };
            let inner = &rest[1..1 + len];
            let id = if hash { inner.strip_prefix('#') } else { Some(inner) };
            if let Some(id) = id.filter(|id| !id.is_empty() && id.chars().all(|c| c.is_alphanumeric() || c == '-' || c == '_')) {
                ids.push(id.to_string());
            }
        }
    }
    ids
}

/// Buttons, inputs, menus and text boxes with an id and no handler of their
/// own, as (kind, id).
fn page_controls(html: &str) -> Vec<(&'static str, String)> {
    let lower = html.to_ascii_lowercase();
    if lower.len() != html.len() {
        return Vec::new(); // offsets would not line up; stay quiet
    }
    let mut controls = Vec::new();
    for (kind, open) in [("button", "<button"), ("input", "<input"), ("menu", "<select"), ("text box", "<textarea")] {
        let mut from = 0;
        while let Some(at) = lower[from..].find(open).map(|i| from + i) {
            let end = lower[at..].find('>').map(|i| at + i).unwrap_or(lower.len());
            let (tag, tag_lower) = (&html[at..end], &lower[at..end]);
            from = end.max(at + open.len());
            let has_own_handler = [" onclick", " onchange", " oninput", " onsubmit", " onkeydown"]
                .iter()
                .any(|handler| tag_lower.contains(handler));
            let hidden = tag_lower.contains("type=\"hidden\"") || tag_lower.contains("type='hidden'");
            if has_own_handler || hidden {
                continue;
            }
            // " id=" with the space: plain "id" is inside "hidden" and "width".
            // Newlines and tabs become spaces, same length, so offsets hold.
            let spaced = tag_lower.replace(['\n', '\t', '\r'], " ");
            if let Some(id) = attribute_value(tag, &spaced, " id=").filter(|id| !id.trim().is_empty()) {
                controls.push((kind, id));
            }
        }
    }
    controls
}

/// Whether any script could reach the element with this id: by name in a
/// string ("shoot-button", '#shoot-button') or, for an id that is a valid
/// name, as the global the browser makes of it.
fn script_mentions_id(scripts: &str, id: &str) -> bool {
    if ["'", "\"", "`", "#"].iter().any(|before| scripts.contains(&format!("{before}{id}"))) {
        return true;
    }
    let is_name = id.chars().all(|c| c.is_alphanumeric() || c == '_')
        && !id.starts_with(|c: char| c.is_ascii_digit());
    is_name
        && scripts.match_indices(id).any(|(at, _)| {
            let before = scripts[..at].chars().next_back();
            let after = scripts[at + id.len()..].chars().next();
            !before.is_some_and(|c| c.is_alphanumeric() || c == '_')
                && !after.is_some_and(|c| c.is_alphanumeric() || c == '_')
        })
}

/// The JavaScript written inside a page's <script> tags, with whether each is
/// a module. Scripts loaded with src= are files of their own (read above);
/// data blocks (JSON, templates, import maps) are not JavaScript.
fn inline_scripts(html: &str) -> Vec<(String, bool)> {
    let lower = html.to_ascii_lowercase();
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(start) = lower[from..].find("<script").map(|i| i + from) {
        let Some(tag_end) = lower[start..].find('>').map(|i| i + start) else { break };
        let Some(close) = lower[tag_end..].find("</script").map(|i| i + tag_end) else { break };
        let tag = &lower[start..tag_end];
        let kind = tag
            .split("type=")
            .nth(1)
            .map(|rest| rest.trim_start_matches(['"', '\'']).split(['"', '\'', ' ', '>']).next().unwrap_or(""))
            .unwrap_or("");
        let is_js = kind.is_empty() || kind == "module" || kind.contains("javascript") || kind.contains("ecmascript");
        if !tag.contains("src=") && is_js {
            let body = &html[tag_end + 1..close];
            if !body.trim().is_empty() {
                out.push((body.to_string(), kind == "module"));
            }
        }
        from = close + "</script".len();
    }
    out
}

fn normalise_path(path: &str) -> String {
    path.trim()
        .trim_start_matches("./")
        .replace('\\', "/")
        .to_lowercase()
}

fn is_javascript(name: &str) -> bool {
    let lower = crate::text_safe::lower(&name);
    lower.ends_with(".js") || lower.ends_with(".mjs")
}

struct Reference {
    path: String,
    is_script: bool,
    is_module: bool,
}

/// A page that loads a script nobody wrote, beside the one script no page loads: the kanban
/// board's page loaded "priority.js" while the file was written as "prioridad.js", the repair
/// never matched them, and the new buttons were dead (robot B04, 17 Nov). The page is pointed at
/// that script, only when both are the single one of their kind. `rest`: the project's other
/// files, read only. Returns what changed.
pub fn missing_script_pointed_at_the_unloaded_one(files: &mut [(String, String)], rest: &[(String, String)]) -> Vec<String> {
    let all: Vec<(String, String)> = files.iter().chain(rest.iter()).cloned().collect();
    let names: HashSet<String> = all.iter().map(|(name, _)| normalise_path(name)).collect();
    let loaded: HashSet<String> = all
        .iter()
        .filter(|(name, _)| name.to_lowercase().ends_with(".html"))
        .flat_map(|(_, source)| local_references(source))
        .filter(|reference| reference.is_script)
        .map(|reference| normalise_path(&reference.path))
        .collect();
    let unloaded: Vec<&String> = all
        .iter()
        .map(|(name, _)| name)
        .filter(|name| is_javascript(name) && !loaded.contains(&normalise_path(name)))
        // Not one another script imports: that one is loaded, through it.
        .filter(|name| {
            let file = name.rsplit('/').next().unwrap_or(name);
            !all.iter().any(|(other, source)| other != *name && is_javascript(other) && source.contains(file))
        })
        .collect();
    let [only] = unloaded.as_slice() else { return Vec::new() };
    let only = (*only).clone();
    let mut changed = Vec::new();
    for (page_name, page) in files.iter_mut().filter(|(name, _)| name.to_lowercase().ends_with(".html")) {
        let missing: Vec<String> = local_references(page)
            .into_iter()
            .filter(|reference| reference.is_script && !names.contains(&normalise_path(&reference.path)))
            .map(|reference| reference.path)
            .collect();
        let [path] = missing.as_slice() else { continue };
        let before = page.clone();
        for quote in ['"', '\'']  {
            *page = page.replace(&format!("src={quote}{path}{quote}"), &format!("src={quote}{only}{quote}"));
        }
        if *page != before {
            changed.push(format!("{page_name}: loads {only}, the script it meant, instead of the missing {path}"));
        }
    }
    changed
}

/// Every local file the page asks for: <script src>, <link href>. Absolute
/// URLs are somebody else's problem and are skipped.
fn local_references(html: &str) -> Vec<Reference> {
    let lower = html.to_ascii_lowercase();
    let mut references = Vec::new();
    for (tag, attribute, is_script) in [("<script", "src=", true), ("<link", "href=", false)] {
        let mut from = 0usize;
        while let Some(start) = lower[from..].find(tag).map(|at| from + at) {
            let end = lower[start..]
                .find('>')
                .map(|at| start + at)
                .unwrap_or(lower.len());
            let open_tag = &html[start..end];
            let open_lower = &lower[start..end];
            if let Some(value) = attribute_value(open_tag, open_lower, attribute) {
                if !value.starts_with("http://")
                    && !value.starts_with("https://")
                    && !value.starts_with("//")
                    && !value.starts_with("data:")
                    && !value.is_empty()
                {
                    let is_module = attribute_value(open_tag, open_lower, "type=")
                        .is_some_and(|kind| kind.eq_ignore_ascii_case("module"));
                    references.push(Reference {
                        path: value,
                        is_script,
                        is_module,
                    });
                }
            }
            from = end.max(start + 1);
        }
    }
    references
}

fn attribute_value(tag: &str, tag_lower: &str, attribute: &str) -> Option<String> {
    let at = tag_lower.find(attribute)? + attribute.len();
    let rest = tag.get(at..)?.trim_start();
    let quote = rest.chars().next()?;
    if quote == '"' || quote == '\'' {
        let end = rest[1..].find(quote)? + 1;
        Some(rest[1..end].trim().to_string())
    } else {
        Some(
            rest.split(|ch: char| ch.is_whitespace() || ch == '>')
                .next()?
                .trim()
                .to_string(),
        )
    }
}

/// A page opened from disk cannot load a script of its own as a module: the
/// browser refuses module scripts from `file://`, so nothing on the page runs.
/// The Code tab's Open does exactly that, and Mellum wrote a calendar this way
/// (`<script type="module" src="script.js">`, no import or export anywhere):
/// a blank page, 0 buttons (2026-10-23). A script that imports or exports
/// nothing does not need to be a module, so it is loaded as a plain script,
/// deferred like a module would be so it still runs after the page is built.
/// Returns the pages that changed.
pub fn plain_scripts_where_modules_are_not_needed(files: &mut [(String, String)]) -> Vec<String> {
    let plain_js: HashSet<String> = files
        .iter()
        .filter(|(name, source)| is_javascript(name) && !uses_module_syntax(source))
        .map(|(name, _)| normalise_path(name))
        .collect();
    let mut changed = Vec::new();
    for (name, source) in files.iter_mut() {
        if !name.to_lowercase().ends_with(".html") {
            continue;
        }
        let rewritten = without_needless_module_type(source, &plain_js);
        if rewritten != *source {
            *source = rewritten;
            changed.push(name.clone());
        }
    }
    changed
}

/// Puts right what stops a page's scripts before any of them run, which was 28 of
/// 59 dead buttons (robot, 2026-10-31). A path written from the project's top
/// inside a page in a folder ("src/index.html" asking for "src/app.js", or
/// "pages/shop.html" for "style.css") points to the file from where the page is. A
/// script with import or export under a plain tag is loaded as a module, which
/// repair rounds failed to do three times over. Returns the pages that changed.
pub fn page_loads_put_right(files: &mut [(String, String)], on_disk: impl Fn(&str) -> bool) -> Vec<String> {
    fn collapsed(path: &str) -> String {
        let mut parts: Vec<&str> = Vec::new();
        for part in path.split('/') {
            match part {
                "" | "." => {}
                ".." => {
                    parts.pop();
                }
                _ => parts.push(part),
            }
        }
        parts.join("/")
    }
    let names: Vec<String> = files.iter().map(|(name, _)| name.replace('\\', "/")).collect();
    let modules: HashSet<String> = files
        .iter()
        .filter(|(name, source)| is_javascript(name) && uses_module_syntax(source))
        .map(|(name, _)| normalise_path(name))
        .collect();
    let mut changed = Vec::new();
    for (name, source) in files.iter_mut() {
        if !name.to_lowercase().ends_with(".html") {
            continue;
        }
        let plain_name = name.replace('\\', "/");
        let folder = plain_name.rsplit_once('/').map_or("", |(dir, _)| dir).to_string();
        let exists = |path: &str| names.iter().any(|known| known.eq_ignore_ascii_case(path)) || on_disk(path);
        let original = source.clone();
        for reference in local_references(&original) {
            let bare = reference.path.split(['?', '#']).next().unwrap_or("").to_string();
            let from_page = if bare.starts_with('/') { collapsed(&bare) } else { collapsed(&format!("{folder}/{bare}")) };
            let mut target = from_page.clone();
            if !exists(&from_page) {
                let from_top = collapsed(bare.trim_start_matches("../").trim_start_matches("./"));
                let base = from_top.rsplit('/').next().unwrap_or(&from_top).to_lowercase();
                let same_name: Vec<&String> = names.iter().filter(|known| known.rsplit('/').next().is_some_and(|b| b.eq_ignore_ascii_case(&base))).collect();
                let found = if exists(&from_top) {
                    Some(from_top)
                } else if same_name.len() == 1 {
                    Some(same_name[0].clone())
                } else {
                    None
                };
                let Some(found) = found else { continue };
                let depth = if folder.is_empty() { 0 } else { folder.split('/').count() };
                let inside = if folder.is_empty() { String::new() } else { format!("{folder}/") };
                let relative = match found.strip_prefix(&inside) {
                    Some(below) if !inside.is_empty() => below.to_string(),
                    _ => format!("{}{found}", "../".repeat(depth)),
                };
                for quote in ['"', '\''] {
                    *source = source.replace(&format!("{quote}{}{quote}", reference.path), &format!("{quote}{relative}{quote}"));
                }
                target = found;
            }
            if reference.is_script && !reference.is_module && modules.contains(&normalise_path(&target)) {
                let script_name = target.rsplit('/').next().unwrap_or(&target).to_string();
                let lower = source.to_ascii_lowercase();
                let mut from = 0;
                while let Some(start) = lower[from..].find("<script").map(|at| from + at) {
                    let end = lower[start..].find('>').map_or(lower.len(), |at| start + at);
                    if source[start..end].contains(&script_name) {
                        source.insert_str(start + "<script".len(), " type=\"module\"");
                        break;
                    }
                    from = end.max(start + 1);
                }
            }
        }
        if *source != original {
            changed.push(name.clone());
        }
    }
    changed
}

/// One month on from the 31st: `setMonth` lands on "31 September", which is 1
/// October, and the "previous month" button seems dead (E4B calendar, robot,
/// 2026-10-31). The day goes to the 1st first. Returns the scripts that changed.
pub fn month_steps_kept_safe(files: &mut [(String, String)]) -> Vec<String> {
    let mut changed = Vec::new();
    for (name, source) in files.iter_mut() {
        if !is_javascript(name) || !source.contains(".setMonth(") {
            continue;
        }
        let mut out = String::with_capacity(source.len() + 40);
        let mut last_was_day = false;
        for line in source.split_inclusive('\n') {
            let trimmed = line.trim_start();
            let date: String = trimmed.chars().take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '$' | '.')).collect();
            if !last_was_day && date.ends_with(".setMonth") {
                let owner = date.trim_end_matches(".setMonth");
                if trimmed[date.len()..].starts_with(&format!("({owner}.getMonth()")) {
                    let indent = &line[..line.len() - trimmed.len()];
                    out.push_str(&format!("{indent}{owner}.setDate(1);{}", if line.ends_with("\r\n") { "\r\n" } else { "\n" }));
                }
            }
            last_was_day = trimmed.contains(".setDate(1)");
            out.push_str(line);
        }
        if out != *source {
            *source = out;
            changed.push(name.clone());
        }
    }
    changed
}

/// Where the parser first stops on a script, as a byte offset; None when it reads.
fn first_parse_error_at(source: &str, module: bool) -> Option<usize> {
    use oxc_allocator::Allocator;
    use oxc_parser::Parser;
    use oxc_span::SourceType;
    let allocator = Allocator::default();
    let source_type = if module { SourceType::mjs() } else { SourceType::script() };
    let parsed = Parser::new(&allocator, source, source_type).parse();
    let first = parsed.diagnostics.errors().next()?;
    let at = first.labels.iter().find(|label| label.primary()).or_else(|| first.labels.first()).map_or(source.len(), |label| label.offset() as usize);
    Some(at.min(source.len()))
}

/// One bracket too many in a script, taken out: Cube 2B wrote
/// `entries.forEach((([date, text]) => {` and the browser refused the whole file, so
/// every button was dead and two repair rounds did not find it (robot, 13 Nov). The
/// brackets before the place the parser stops are tried one at a time, the nearest
/// first, and the first removal that makes the whole file read is kept; when none
/// does, nothing changes. Returns what was taken out, for the log.
pub fn stray_brackets_removed(files: &mut [(String, String)]) -> Vec<String> {
    let mut removed = Vec::new();
    for (name, source) in files.iter_mut() {
        if !(name.ends_with(".js") || name.ends_with(".mjs")) {
            continue;
        }
        let module = name.ends_with(".mjs") || source.lines().any(|l| l.trim_start().starts_with("import ") || l.trim_start().starts_with("export "));
        let Some(stop) = first_parse_error_at(source, module) else { continue };
        // The stop can be a few lines after the stray bracket: the parser reads on
        // until the brackets no longer pair.
        let candidates: Vec<usize> = source[..stop.min(source.len())].char_indices().filter(|(_, c)| "()[]{}".contains(*c)).map(|(i, _)| i).rev().take(400).collect();
        for at in candidates {
            let mut tried = source.clone();
            let bracket = tried.remove(at);
            if first_parse_error_at(&tried, module).is_none() {
                let line = source[..at].matches('\n').count() + 1;
                removed.push(format!("{name}: took out a stray '{bracket}' on line {line}"));
                *source = tried;
                break;
            }
        }
    }
    removed
}

/// Drops a line holding only a `<script>` or `</script>` tag from a script
/// file: E2B, adding a habit tracker, closed a method with `</script>` inside
/// calendar.js, the browser refused the whole file, and two repairs could not
/// place their edits (2026-10-27). Only when the parser stops on the file and
/// reads it with fewer mistakes without those lines: a tag inside a string
/// that builds HTML stays. Returns the files that changed.
pub fn without_stray_script_tags(files: &mut [(String, String)]) -> Vec<String> {
    let stray = |line: &str| {
        let t = line.trim().to_lowercase();
        t == "</script>" || (t.starts_with("<script") && t.ends_with('>') && !t.contains("</script>"))
    };
    let mut changed = Vec::new();
    for (name, source) in files.iter_mut() {
        if !is_javascript(name) || !source.lines().any(|line| stray(line)) {
            continue;
        }
        let module = uses_module_syntax(source);
        let before = read_javascript(source, module).errors.len();
        if before == 0 {
            continue;
        }
        let ending = if source.contains("\r\n") { "\r\n" } else { "\n" };
        let mut rebuilt = source.lines().filter(|line| !stray(line)).collect::<Vec<_>>().join(ending);
        if source.ends_with('\n') {
            rebuilt.push_str(ending);
        }
        if read_javascript(&rebuilt, module).errors.len() < before {
            *source = rebuilt;
            changed.push(name.clone());
        }
    }
    changed
}

/// Drops a line where a script imports from itself
/// (`import { TaskManager } from './taskManager.js'` inside taskManager.js).
/// The name is then declared twice and the browser stops the whole module
/// graph: E2B did it in 3 of 3 calendar apps (2026-10-23), and the repair pass
/// left it. Nobody means it, so it goes. Returns the files that changed.
pub fn without_self_imports(files: &mut [(String, String)]) -> Vec<String> {
    let mut changed = Vec::new();
    for (name, source) in files.iter_mut() {
        if !is_javascript(name) {
            continue;
        }
        let own = normalise_path(name);
        let own_base = own.rsplit('/').next().unwrap_or(&own).to_string();
        let own_stem = own_base.trim_end_matches(".mjs").trim_end_matches(".js").to_string();
        let imports_itself = |line: &str| {
            let trimmed = line.trim();
            if !trimmed.starts_with("import ") && !trimmed.starts_with("import{") {
                return false;
            }
            let Some(after_from) = trimmed.rsplit_once(" from ").map(|(_, spec)| spec.trim()) else {
                return false;
            };
            let spec = after_from.trim_end_matches(';').trim().trim_matches(|c| c == '\'' || c == '"' || c == '`');
            let Some(local) = spec.strip_prefix("./") else { return false };
            let local = local.to_lowercase();
            !local.contains('/') && (local == own_base || local == own_stem)
        };
        // An import can span lines: "import {\n  a,\n  b\n} from './this.js';".
        let lines: Vec<&str> = source.lines().collect();
        let mut kept: Vec<&str> = Vec::with_capacity(lines.len());
        let mut at = 0;
        while at < lines.len() {
            let first = lines[at].trim_start();
            let opens = (first.starts_with("import {") || first.starts_with("import{")) && !first.contains(" from ");
            let last = if opens { (at + 1..lines.len().min(at + 40)).find(|i| lines[*i].contains(" from ")) } else { Some(at) };
            let whole = last.map(|last| lines[at..=last].join(" ")).unwrap_or_default();
            match last {
                Some(last) if imports_itself(&whole) => at = last + 1,
                _ => {
                    kept.push(lines[at]);
                    at += 1;
                }
            }
        }
        if kept.len() == lines.len() {
            continue;
        }
        let ending = if source.contains("\r\n") { "\r\n" } else { "\n" };
        let mut rebuilt = kept.join(ending);
        if source.ends_with('\n') {
            rebuilt.push_str(ending);
        }
        *source = rebuilt;
        changed.push(name.clone());
    }
    changed
}

fn without_needless_module_type(html: &str, plain_js: &HashSet<String>) -> String {
    let lower = html.to_ascii_lowercase();
    let mut out = String::with_capacity(html.len());
    let mut copied = 0usize;
    let mut from = 0usize;
    while let Some(start) = lower[from..].find("<script").map(|at| from + at) {
        let end = lower[start..].find('>').map(|at| start + at).unwrap_or(lower.len());
        let tag = &html[start..end];
        let tag_lower = &lower[start..end];
        from = end.max(start + 1);
        let module = attribute_value(tag, tag_lower, "type=").is_some_and(|kind| kind.eq_ignore_ascii_case("module"));
        let own_plain_script = attribute_value(tag, tag_lower, "src=")
            .is_some_and(|src| plain_js.contains(&normalise_path(&src)));
        if !module || !own_plain_script {
            continue;
        }
        // The attribute from the space before `type` to the end of its value.
        let Some(type_at) = tag_lower.find("type=") else { continue };
        let value_start = type_at + "type=".len();
        let rest = &tag[value_start..];
        let value_len = match rest.chars().next() {
            Some(quote @ ('"' | '\'')) => rest[1..].find(quote).map(|at| at + 2).unwrap_or(rest.len()),
            _ => rest.find(|ch: char| ch.is_whitespace()).unwrap_or(rest.len()),
        };
        let cut_from = tag[..type_at].trim_end().len();
        let mut new_tag = format!("{}{}", &tag[..cut_from], &tag[value_start + value_len..]);
        if !tag_lower.contains("defer") {
            new_tag.push_str(" defer");
        }
        out.push_str(&html[copied..start]);
        out.push_str(&new_tag);
        copied = end;
    }
    out.push_str(&html[copied..]);
    out
}

fn uses_module_syntax(source: &str) -> bool {
    source.lines().any(|line| {
        let trimmed = line.trim_start();
        trimmed.starts_with("import ")
            || trimmed.starts_with("import{")
            || trimmed.starts_with("export ")
            || trimmed.starts_with("export{")
            || trimmed.starts_with("export default")
    })
}


/// The opening tags in a page or in the HTML a script writes: `<span class="x" data-a="b">`.
fn tags_in(source: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = source;
    while let Some(start) = rest.find('<') {
        let after = &rest[start + 1..];
        if !after.starts_with(|c: char| c.is_ascii_alphabetic()) {
            rest = after;
            continue;
        }
        let end = after.find('>').unwrap_or(after.len());
        out.push(after[..end].to_string());
        rest = &after[end..];
    }
    out
}

/// The string a script passes to querySelector / querySelectorAll, when it is a plain literal.
fn selector_lookups(source: &str) -> Vec<String> {
    let mut out = Vec::new();
    for call in ["querySelectorAll(", "querySelector("] {
        let mut rest = source;
        while let Some(at) = rest.find(call) {
            let after = &rest[at + call.len()..];
            rest = after;
            let Some(quote) = after.chars().next().filter(|c| matches!(c, '\'' | '"' | '`')) else { continue };
            let body = &after[1..];
            if let Some(end) = body.find(quote) {
                let selector = &body[..end];
                if !selector.contains("${") {
                    out.push(selector.trim().to_string());
                }
            }
        }
    }
    out
}

/// `.task-count` or `.task-count[data-status="todo"]`, nothing more complex: (class, attribute).
fn plain_class_selector(selector: &str) -> Option<(String, Option<(String, String)>)> {
    let rest = selector.strip_prefix('.')?;
    let class_end = rest.find(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '_')).unwrap_or(rest.len());
    let class = &rest[..class_end];
    let tail = &rest[class_end..];
    if class.is_empty() {
        return None;
    }
    if tail.is_empty() {
        return Some((class.to_string(), None));
    }
    let inner = tail.strip_prefix('[')?.strip_suffix(']')?;
    let (key, value) = inner.split_once('=')?;
    let value = value.trim().trim_matches(|c| c == '"' || c == '\'');
    let key = key.trim();
    if key.is_empty() || !key.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') || value.contains(['[', ']', ' ']) {
        return None;
    }
    Some((class.to_string(), Some((key.to_string(), value.to_string()))))
}

fn tag_has_class(tag: &str, class: &str) -> bool {
    ["class=\"", "class='", "className=\"", "class=`"].iter().any(|open| {
        tag.match_indices(open).any(|(at, _)| {
            let after = &tag[at + open.len()..];
            let close = open.chars().last().unwrap_or('"');
            let list = &after[..after.find(close).unwrap_or(after.len())];
            list.split_whitespace().any(|token| token == class || token.contains("${"))
        })
    })
}

fn tag_has_attribute(tag: &str, key: &str, value: &str) -> bool {
    [format!("{key}=\""), format!("{key}='"), format!("{key}=`")].iter().any(|open| {
        tag.match_indices(open.as_str()).any(|(at, _)| {
            let after = &tag[at + open.len()..];
            let close = open.chars().last().unwrap_or('"');
            let have = &after[..after.find(close).unwrap_or(after.len())];
            have == value || have.contains("${")
        })
    })
}

/// A class the script gives elements itself: classList.add('x'), className = 'x', toggle.
fn class_added_by_script(scripts: &str, class: &str) -> bool {
    [format!("add('{class}'"), format!("add(\"{class}\""), format!("toggle('{class}'"), format!("toggle(\"{class}\""), format!("className = '{class}"), format!("className = \"{class}"), format!("className='{class}"), format!("className=\"{class}")]
        .iter()
        .any(|form| scripts.contains(form.as_str()))
        // Several classes at once: `btn.className = 'btn btn-option'` (a quiz, 310-project sweep, 18 Nov).
        || ["className", "setAttribute('class',", "setAttribute(\"class\","].iter().any(|key| {
            scripts.match_indices(key).any(|(at, _)| {
                let after = scripts[at + key.len()..].trim_start();
                let after = after.strip_prefix('=').unwrap_or(after).trim_start();
                let Some(quote) = after.chars().next().filter(|c| matches!(c, '\'' | '"' | '`')) else { return false };
                let body = &after[1..];
                body[..body.find(quote).unwrap_or(body.len())].split_whitespace().any(|token| token == class)
            })
        })
}

/// An attribute the script sets itself: setAttribute('data-x', …) or dataset.x = ….
fn attribute_set_by_script(scripts: &str, key: &str) -> bool {
    let camel = key.strip_prefix("data-").map(|rest| {
        let mut out = String::new();
        let mut upper = false;
        for c in rest.chars() {
            if c == '-' {
                upper = true;
            } else if upper {
                out.extend(c.to_uppercase());
                upper = false;
            } else {
                out.push(c);
            }
        }
        out
    });
    scripts.contains(&format!("setAttribute('{key}'")) || scripts.contains(&format!("setAttribute(\"{key}\""))
        || camel.is_some_and(|name| scripts.contains(&format!("dataset.{name}")) || scripts.contains(&format!("dataset['{name}']")))
}

#[cfg(test)]
mod never_loaded_tests {
    use super::check_web_project;

    #[test]
    fn scripts_the_page_never_loads_are_named() {
        // Mellum, 2026-10-26: the page loads script.js, the change wrote React files.
        let files = vec![
            ("index.html".to_string(), "<html><body><div id=\"app\"></div><script src=\"script.js\" defer></script></body></html>".to_string()),
            ("script.js".to_string(), "const app = document.getElementById('app');\n".to_string()),
            ("src/App.tsx".to_string(), "export default function App() { return null; }\n".to_string()),
        ];
        let problems = check_web_project(&files);
        let never = problems.iter().find(|p| p.message.contains("never loaded")).expect("named");
        assert_eq!(never.file_name, "index.html");
        assert!(never.message.contains("src/App.tsx") && never.message.contains("script.js"), "{}", never.message);
        // Imported from a loaded module: loaded.
        let files = vec![
            ("index.html".to_string(), "<html><body><script type=\"module\" src=\"src/main.js\"></script></body></html>".to_string()),
            ("src/main.js".to_string(), "import { Calendar } from './calendar.js';\nnew Calendar();\n".to_string()),
            ("src/calendar.js".to_string(), "export class Calendar {}\n".to_string()),
        ];
        assert!(!check_web_project(&files).iter().any(|p| p.message.contains("never loaded")));
    }
}

#[cfg(test)]
mod misspelt_names_tests {
    #[test]
    fn a_browser_name_one_letter_off_is_put_right() {
        let mut files = vec![("app.js".to_string(), "const total = parseInte(input.value);\nconst cost = parseFloat(x);\n".to_string())];
        let notes = super::misspelt_browser_names_fixed(&mut files);
        assert_eq!(files[0].1, "const total = parseInt(input.value);\nconst cost = parseFloat(x);\n");
        assert_eq!(notes.len(), 1);
        // A name the project defines itself is not a typo, and short names are left alone.
        let mut own = vec![("app.js".to_string(), "function parseInts(s) { return s; }\nparseInts('1');\nlet aler = 1; aler;\n".to_string())];
        assert!(super::misspelt_browser_names_fixed(&mut own).is_empty());
    }
}

#[cfg(test)]
mod handlers_doing_nothing_tests {
    use super::handlers_doing_nothing;

    #[test]
    fn a_button_that_only_logs_is_found() {
        // E2B's habit tracker, 2026-10-26.
        let script = (
            "src/calendar.js".to_string(),
            "init() {\n  addButton.addEventListener('click', () => {\n    // Placeholder for habit addition logic\n    console.log('Add habit clicked');\n  });\n  other.onclick = function () { /* later */ };\n}\n".to_string(),
        );
        let found = handlers_doing_nothing(&[&script]);
        assert_eq!(found.len(), 2, "{found:?}");
        assert_eq!(found[0].1, 2);
        assert_eq!(found[0].2, "console.log('Add habit clicked')");
        assert_eq!(found[1].2, "");
        // A handler that does something, even with a log beside it: fine.
        let fine = (
            "a.js".to_string(),
            "btn.addEventListener('click', () => {\n  console.log('adding');\n  addHabit(input.value);\n});\nbtn.addEventListener('click', handleClick);\n".to_string(),
        );
        assert!(handlers_doing_nothing(&[&fine]).is_empty());
    }
}

#[cfg(test)]
mod dropped_values_tests {
    use super::calls_dropping_values;

    #[test]
    fn a_function_that_takes_nothing_but_is_given_values_is_found() {
        // Mellum's calendar, 2026-10-26.
        let script = (
            "script.js".to_string(),
            "function renderCalendar() {\n  const now = new Date();\n}\nnext.addEventListener('click', () => {\n  renderCalendar(nextYear, nextMonthYear);\n});\nrenderCalendar();\n".to_string(),
        );
        let found = calls_dropping_values(&[&script]);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].1, "renderCalendar");
        assert_eq!(found[0].2, "renderCalendar(nextYear, nextMonthYear)");
        // Called without values, or a method of the same name, or a function
        // that reads `arguments`: nothing to report.
        let fine = (
            "a.js".to_string(),
            "function draw() {}\ndraw();\ngame.draw(1);\nfunction sum() { return [...arguments].length; }\nsum(1, 2);\nfunction add(a, b) {}\nadd(1, 2);\n".to_string(),
        );
        assert!(calls_dropping_values(&[&fine]).is_empty());
    }
}

/// A style sheet that holds a script: the engine wrote app.js's code into style.css while the
/// window said "Writing style.css" (Hector's screen, quiz app, 16 Nov). Two or more marks that
/// only a script has.
pub fn css_holding_script(file_name: &str, text: &str) -> bool {
    if !file_name.to_lowercase().ends_with(".css") {
        return false;
    }
    const SCRIPT: &[&str] = &["addEventListener(", "document.", "function ", "const ", "let ", "=> {", "localStorage", "querySelector(", "console.log("];
    SCRIPT.iter().filter(|mark| text.contains(*mark)).count() >= 2
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_quiz_script_finds_the_page_names_for_its_lookups() {
        // The names of the robot's quiz app (B02, 16 Nov): 4 of 5 buttons dead.
        let page = r#"<input id="question-text"><input id="option-1"><input id="option-2"><button id="btn-add-question">Save</button>
<button id="btn-next-question">Next</button><p id="final-score"></p><button id="btn-restart-game">Again</button><div id="question-list"></div><script src="app.js"></script>"#;
        let script = "const q = document.getElementById('question-input');\nconst o1 = document.getElementById('option-input-1');\nconst o2 = document.getElementById('option-input-2');\n\
            const save = document.getElementById('save-question-btn');\nconst next = document.getElementById('next-btn');\nconst score = document.getElementById('score-display');\n\
            const again = document.getElementById('restart-btn');\n";
        let mut files = vec![("index.html".to_string(), page.to_string()), ("app.js".to_string(), script.to_string())];
        super::lookups_given_the_page_ids(&mut files);
        let js = &files[1].1;
        for (from, to) in [("question-input", "question-text"), ("option-input-1", "option-1"), ("option-input-2", "option-2"), ("next-btn", "btn-next-question"), ("restart-btn", "btn-restart-game"), ("save-question-btn", "btn-add-question")] {
            assert!(js.contains(&format!("'{to}'")) && !js.contains(&format!("'{from}'")), "{from} -> {to}: {js}");
        }
    }

    #[test]
    fn element_variables_a_script_never_declared_are_declared_from_the_page() {
        let page = r#"<div id="editor-view"></div><div id="play-view"></div><h2 id="form-heading"></h2><script src="app.js"></script>"#;
        let script = "editorContainer.style.display = 'none';\nplayView.hidden = false;\nfunction show() { gameContainer.classList.add('on'); }\nlet total = score + 1;\n";
        let mut files = vec![("index.html".to_string(), page.to_string()), ("app.js".to_string(), script.to_string())];
        let changed = super::undeclared_element_names_declared(&mut files);
        let js = &files[1].1;
        assert!(js.contains("const playView = document.getElementById('play-view');"), "{js}");
        assert!(js.contains("const editorContainer = document.getElementById('editor-view');"), "{js}");
        assert!(!js.contains("const score"), "not an element name: {js}");
        assert!(!changed.is_empty());
    }

    #[test]
    fn a_name_another_script_declares_is_never_declared_again() {
        let page = r#"<input id="search-input"><div id="tag-bar"></div><script src="app.js"></script><script src="tags.js"></script>"#;
        let app = "const searchInput = document.getElementById('search-input');\nsearchInput.addEventListener('input', render);\n";
        let new_script = "searchInput.value = '';\nconst bar = document.getElementById('tag-bar');\n";
        let mut files = vec![("index.html".to_string(), page.to_string()), ("tags.js".to_string(), new_script.to_string())];
        let rest = vec![("app.js".to_string(), app.to_string())];
        super::undeclared_element_names_declared_beside(&mut files, &rest);
        assert!(!files[1].1.contains("const searchInput"), "app.js already declares it: {}", files[1].1);
    }

    #[test]
    fn a_page_loading_a_missing_script_loads_the_one_nobody_loads() {
        let page = r#"<script src="script.js"></script><script src="priority.js"></script>"#;
        let mut files = vec![("index.html".to_string(), page.to_string()), ("prioridad.js".to_string(), "const x = 1;".to_string())];
        let rest = vec![("script.js".to_string(), "const y = 2;".to_string())];
        let changed = super::missing_script_pointed_at_the_unloaded_one(&mut files, &rest);
        assert!(files[0].1.contains(r#"src="prioridad.js""#), "{}", files[0].1);
        assert_eq!(changed.len(), 1);
        // Two scripts nobody loads: not sure which, left alone.
        let mut files = vec![("index.html".to_string(), page.to_string()), ("a.js".to_string(), String::new()), ("b.js".to_string(), String::new())];
        assert!(super::missing_script_pointed_at_the_unloaded_one(&mut files, &rest).is_empty());
    }

    #[test]
    fn a_style_sheet_never_holds_a_script() {
        assert!(super::css_holding_script("style.css", "let state = { mode: 'editor' };\nconst btn = document.getElementById('x');"));
        assert!(!super::css_holding_script("style.css", ".btn { color: red; }\n@media (max-width: 600px) { .btn { width: 100%; } }"));
        assert!(!super::css_holding_script("app.js", "const a = 1; document.title = 'x';"));
    }

    use super::*;

    #[test]
    fn two_lists_of_the_same_items_become_one() {
        let mut files = vec![
            ("src/taskManager.js".to_string(), "export class TaskManager {\n    constructor() {\n        this.tasks = [];\n    }\n    addTask(d, t) {\n        this.tasks.push({ date: d, text: t });\n    }\n}\n".to_string()),
            ("src/calendar.js".to_string(), "export class Calendar {\n    constructor() {\n        this.tasks = [];\n    }\n    render() {\n        const li = document.createElement('li');\n        this.tasks.filter(x => x).forEach(t => li.append(t.text));\n    }\n}\n".to_string()),
            ("src/app.js".to_string(), "class App {\n    constructor() {\n        this.calendar = new Calendar();\n        this.taskManager = new TaskManager();\n        this.init();\n    }\n}\n".to_string()),
        ];
        let changed = shared_lists_linked(&mut files);
        assert_eq!(changed.len(), 1, "{changed:?}");
        assert!(files[2].1.contains("        this.taskManager = new TaskManager();\n        Object.defineProperty(this.calendar, \"tasks\", { get: () => this.taskManager.tasks, set: (value) => { this.taskManager.tasks = value; }, configurable: true });\n        this.init();"), "{}", files[2].1);
        // Once is enough.
        assert!(shared_lists_linked(&mut files).is_empty());
        // One class that both adds and draws: nothing to link.
        let mut one = vec![("app.js".to_string(), "class A {\n  constructor() { this.items = []; }\n  add(x) { this.items.push(x); this.items.forEach(i => document.createElement('li')); }\n}\nconst a = new A();\n".to_string())];
        assert!(shared_lists_linked(&mut one).is_empty());
    }

    #[test]
    fn an_import_of_what_the_script_defines_itself_goes() {
        let mut files = vec![(
            "src/main.js".to_string(),
            "import { CalendarApp } from './CalendarApp.js';\nimport { TaskManager } from './TaskManager.js';\nimport { helper } from './util.js';\nimport confetti from 'canvas-confetti';\nclass TaskManager {}\nexport class CalendarApp {}\nhelper();\n".to_string(),
        )];
        let changed = imports_of_names_defined_here_removed(&mut files);
        assert_eq!(changed.len(), 1, "{changed:?}");
        assert_eq!(files[0].1, "import { helper } from './util.js';\nimport confetti from 'canvas-confetti';\nclass TaskManager {}\nexport class CalendarApp {}\nhelper();\n");
        // Nothing defined here: left alone.
        let mut other = vec![("app.js".to_string(), "import { A } from './a.js';\nA();".to_string())];
        assert!(imports_of_names_defined_here_removed(&mut other).is_empty());
    }

    #[test]
    fn a_page_loads_its_own_import_free_script_as_a_plain_deferred_script() {
        let mut files = vec![
            (
                "index.html".to_string(),
                "<head><script type=\"module\" src=\"script.js\"></script></head><body><div id=\"root\"></div></body>".to_string(),
            ),
            ("script.js".to_string(), "const root = document.getElementById('root');".to_string()),
        ];
        assert_eq!(plain_scripts_where_modules_are_not_needed(&mut files), vec!["index.html".to_string()]);
        assert_eq!(files[0].1, "<head><script src=\"script.js\" defer></script></head><body><div id=\"root\"></div></body>");
    }

    #[test]
    fn real_modules_web_scripts_and_inline_modules_are_left_alone() {
        let page = "<script type='module' src='main.js'></script>\
                    <script type=\"module\" src=\"https://cdn.example.com/lib.js\"></script>\
                    <script type=\"module\">const a = 1;</script>\
                    <script src=\"game.js\"></script>";
        let mut files = vec![
            ("index.html".to_string(), page.to_string()),
            ("main.js".to_string(), "import { start } from './game.js';\nstart();".to_string()),
            ("game.js".to_string(), "function start() {}".to_string()),
        ];
        assert!(plain_scripts_where_modules_are_not_needed(&mut files).is_empty());
        assert_eq!(files[0].1, page);
    }

    #[test]
    fn a_script_that_imports_itself_loses_only_that_line() {
        let mut files = vec![
            (
                "src/taskManager.js".to_string(),
                "import { TaskManager } from './taskManager.js';\nimport { formatDate } from './dates.js';\n\nexport class TaskManager {}\n".to_string(),
            ),
            ("src/app.js".to_string(), "import { TaskManager } from './taskManager.js';\nnew TaskManager();\n".to_string()),
            ("src/dates.js".to_string(), "import x from './dates';\nexport function formatDate() {}\n".to_string()),
        ];
        let changed = without_self_imports(&mut files);
        assert_eq!(changed, vec!["src/taskManager.js".to_string(), "src/dates.js".to_string()]);
        assert_eq!(files[0].1, "import { formatDate } from './dates.js';\n\nexport class TaskManager {}\n");
        assert_eq!(files[1].1, "import { TaskManager } from './taskManager.js';\nnew TaskManager();\n");
        assert_eq!(files[2].1, "export function formatDate() {}\n");
    }

    #[test]
    fn a_deferred_module_keeps_one_defer_and_other_attributes() {
        let mut files = vec![
            ("index.html".to_string(), "<script defer type=module src=\"app.js\" id=\"main\"></script>".to_string()),
            ("app.js".to_string(), "init();".to_string()),
        ];
        plain_scripts_where_modules_are_not_needed(&mut files);
        assert_eq!(files[0].1, "<script defer src=\"app.js\" id=\"main\"></script>");
    }

    /// Run the check over real project folders: GC_CHECK_DIRS=dir1;dir2
    /// cargo test --lib code_check::tests::real_projects -- --ignored --nocapture
    #[test]
    #[ignore = "manual: reads project folders named in GC_CHECK_DIRS"]
    fn real_projects() {
        let dirs = std::env::var("GC_CHECK_DIRS").unwrap_or_default();
        for dir in dirs.split(';').filter(|d| !d.is_empty()) {
            let files: Vec<(String, String)> = std::fs::read_dir(dir)
                .unwrap()
                .filter_map(|e| e.ok())
                .filter(|e| e.path().is_file())
                .filter_map(|e| {
                    let name = e.file_name().to_string_lossy().into_owned();
                    std::fs::read_to_string(e.path()).ok().map(|text| (name, text))
                })
                .collect();
            println!("== {dir}");
            for problem in check_web_project(&files) {
                println!("   {}", problem.message);
            }
        }
    }

    /// Hector's game, 2026-09-26: `const e` declared twice is a syntax error
    /// and the page is dead. The guesser called it "uses e, which nothing
    /// defines"; the parser names the real mistake and its line.
    #[test]
    fn a_name_declared_twice_is_named_with_its_line() {
        let files = vec![
            ("index.html".to_string(), "<canvas></canvas><script src=\"game.js\"></script>".to_string()),
            (
                "game.js".to_string(),
                "let up = false;\nconst e = 'keydown';\ndocument.addEventListener(e, (event) => { up = event.key === 'w'; });\nconst e = 'keyup';\ndocument.addEventListener(e, (event) => { up = false; });\n".to_string(),
            ),
        ];
        let problems = check_web_project(&files);
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(problems[0].message.contains("line 4"), "{}", problems[0].message);
        assert!(problems[0].message.contains("none of it runs"), "{}", problems[0].message);
    }

    /// The same bug inside a one-file page, which was never read at all before
    /// 2026-09-28. Data blocks and src= scripts are not JavaScript to read, and
    /// a correct inline script raises nothing.
    #[test]
    fn a_script_inside_the_page_is_read_too() {
        let broken = "<canvas></canvas>\n<script>\nconst e = 'keydown';\nconst e = 'keyup';\n</script>";
        let problems = check_web_project(&[("index.html".to_string(), broken.to_string())]);
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(problems[0].message.contains("none of it runs"), "{}", problems[0].message);

        let fine = "<script type=\"application/json\">{\"a\": 1}</script>\n\
                    <script src=\"https://cdn.example/lib.js\"></script>\n\
                    <script>\nconst canvas = document.querySelector('canvas');\nLib.start(canvas);\n</script>\n\
                    <script type=\"module\">\nimport { x } from './x.js';\nconsole.log(x);\n</script>";
        let problems = check_web_project(&[("index.html".to_string(), fine.to_string())]);
        assert!(
            problems.iter().all(|p| !p.message.contains("script inside")),
            "{problems:?}"
        );
    }

    /// The bakery site, 2026-09-26: `item => …` is a parameter, not a missing
    /// name. The guesser raised a false alarm and spent a repair round on it.
    #[test]
    fn an_arrow_parameter_without_brackets_is_not_missing() {
        let files = vec![
            ("index.html".to_string(), "<ul></ul><script src=\"main.js\"></script>".to_string()),
            (
                "main.js".to_string(),
                "const menuItems = document.querySelectorAll('li');\nmenuItems.forEach(item => {\n  item.addEventListener('click', () => console.log(item.textContent));\n});\n".to_string(),
            ),
        ];
        assert!(check_web_project(&files).is_empty());
    }

    /// Plain scripts share their top-level names; a name nobody declares is
    /// still caught, now for certain.
    #[test]
    fn a_really_missing_name_is_still_caught_across_files() {
        let files = vec![
            ("index.html".to_string(), "<script src=\"a.js\"></script><script src=\"b.js\"></script>".to_string()),
            ("a.js".to_string(), "const SPEED = 4;\n".to_string()),
            ("b.js".to_string(), "function move(x) { return x + SPEED + paddleHeight; }\n".to_string()),
        ];
        let problems = check_web_project(&files);
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(problems[0].message.contains("paddleHeight"));
        assert!(!problems[0].message.contains("SPEED"));
    }

    /// The real Pong build from 2026-09-20, as it was written: five files that
    /// each looked fine and could not run together.
    fn broken_pong() -> Vec<(String, String)> {
        vec![
            (
                "index.html".to_string(),
                r#"<!DOCTYPE html><html><head><link href="style.css" rel="stylesheet"></head>
<body><canvas id="gameCanvas"></canvas><button id="startButton">Start</button>
<script src="game.js"></script></body></html>"#
                    .to_string(),
            ),
            ("style.css".to_string(), "body { margin: 0; }".to_string()),
            (
                "game.js".to_string(),
                r#"window.onload = function () {
    const canvas = document.getElementById('gameCanvas');
    const ctx = canvas.getContext('2d');
    canvas.width = GAME_WIDTH;
    const startButton = document.getElementById('startButton');
};"#
                .to_string(),
            ),
            (
                "ball.js".to_string(),
                r#"export class Ball {
    update() {
        const GAME_HEIGHT = canvas.height;
        if (this.y > GAME_HEIGHT) { this.speedY *= -1; }
    }
}"#
                .to_string(),
            ),
            (
                "paddle.js".to_string(),
                r#"export class Paddle {
    move(direction) {
        this.dy = direction * PADDLE_SPEED;
    }
}"#
                .to_string(),
            ),
        ]
    }

    #[test]
    fn the_real_broken_pong_is_caught() {
        let problems = check_web_project(&broken_pong());
        let all = problems
            .iter()
            .map(|problem| problem.message.as_str())
            .collect::<Vec<_>>()
            .join("\n");

        // game.js reaches for a width nobody sets.
        assert!(all.contains("GAME_WIDTH"), "{all}");
        // ball.js uses the canvas from another file's function.
        assert!(
            problems
                .iter()
                .any(|problem| problem.file_name == "ball.js" && problem.message.contains("canvas")),
            "{all}"
        );
        // paddle.js uses a speed that does not exist.
        assert!(all.contains("PADDLE_SPEED"), "{all}");
        // And the page never loads the two module files at all.
        assert!(
            problems.iter().any(|problem| problem.message.contains("ball.js")
                || problem.message.contains("paddle.js")),
            "{all}"
        );
    }

    #[test]
    fn a_module_file_loaded_as_a_plain_script_is_caught() {
        let files = vec![
            (
                "index.html".to_string(),
                r#"<script src="main.js"></script>"#.to_string(),
            ),
            (
                "main.js".to_string(),
                "import { Ball } from './ball.js';\nnew Ball();".to_string(),
            ),
            ("ball.js".to_string(), "export class Ball {}".to_string()),
        ];
        let problems = check_web_project(&files);
        assert!(
            problems
                .iter()
                .any(|problem| problem.message.contains("plain <script>")),
            "{problems:?}"
        );
    }

    #[test]
    fn a_page_pointing_at_a_file_that_was_never_written_is_caught() {
        let files = vec![(
            "index.html".to_string(),
            r#"<link href="style.css" rel="stylesheet"><script src="game.js"></script>"#.to_string(),
        )];
        let problems = check_web_project(&files);
        assert_eq!(problems.len(), 2, "{problems:?}");
        assert!(problems.iter().all(|problem| problem.file_name == "index.html"));
    }

    /// The point of being shy: a project that works must produce nothing.
    #[test]
    fn a_working_project_is_left_alone() {
        let files = vec![
            (
                "index.html".to_string(),
                r#"<!DOCTYPE html><html><head><link href="style.css" rel="stylesheet"></head>
<body><canvas id="c"></canvas><script type="module" src="game.js"></script></body></html>"#
                    .to_string(),
            ),
            ("style.css".to_string(), "body { margin: 0; }".to_string()),
            (
                "game.js".to_string(),
                r#"import { Ball } from './ball.js';

const WIDTH = 800;
const canvas = document.getElementById('c');
const ctx = canvas.getContext('2d');
const ball = new Ball(WIDTH / 2);

function draw(context) {
  context.clearRect(0, 0, WIDTH, WIDTH);
  ball.draw(context);
  requestAnimationFrame(() => draw(ctx));
}
draw(ctx);"#
                    .to_string(),
            ),
            (
                "ball.js".to_string(),
                r#"export class Ball {
  constructor(x) { this.x = x; }
  draw(context) { context.fillRect(this.x, 0, 10, 10); }
}"#
                .to_string(),
            ),
        ];
        assert_eq!(check_web_project(&files), Vec::new());
    }

    fn page(controls: &str) -> String {
        format!("<html><body><canvas id=\"table\"></canvas>{controls}<script src=\"game.js\"></script></body></html>")
    }

    #[test]
    fn buttons_no_script_connects_to_are_caught() {
        // The billiards game: the canvas is used, the buttons never are.
        let files = vec![
            ("index.html".to_string(), page("<button id=\"shoot-button\">Shoot</button><button id=\"reset-button\">Reset</button>")),
            ("game.js".to_string(), "const canvas = document.getElementById('table');\ncanvas.addEventListener('mousedown', () => {});\n".to_string()),
        ];
        let problems = check_web_project(&files);
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert_eq!(problems[0].file_name, "game.js");
        assert!(problems[0].message.contains("#shoot-button") && problems[0].message.contains("#reset-button"));
    }

    #[test]
    fn connected_controls_are_left_alone() {
        let script = |js: &str| vec![
            ("index.html".to_string(), page("<button id=\"start\">Start</button><input id=\"speed\" type=\"range\">")),
            ("game.js".to_string(), js.to_string()),
        ];
        // By id, by selector, in bulk, or from the whole page: all quiet.
        for js in [
            "document.getElementById('start').onclick = go; document.getElementById(\"speed\").oninput = go; function go() {}",
            "document.querySelector('#start'); document.querySelector('#speed');",
            "document.querySelectorAll('button, input').forEach(b => b.addEventListener('click', () => {}));",
            "document.addEventListener('click', e => {});",
        ] {
            assert!(check_web_project(&script(js)).is_empty(), "{js}");
        }
        // A handler of its own, or a hidden input, needs no script.
        let own = vec![
            ("index.html".to_string(), page("<button id=\"go\" onclick=\"start()\">Go</button><input id=\"secret\" type=\"hidden\">")),
            ("game.js".to_string(), "function start() {}\n".to_string()),
        ];
        assert!(check_web_project(&own).is_empty());
    }

    #[test]
    fn a_page_script_using_what_nothing_defines_is_caught_when_nothing_comes_from_the_web() {
        // The billiards crash: the page built `new BilliardGame()`, game.js had no such thing.
        let local = vec![
            ("index.html".to_string(), "<html><body><script src=\"game.js\"></script><script>const game = new BilliardGame(); game.init();</script></body></html>".to_string()),
            ("game.js".to_string(), "function init() {}
class Ball {}
".to_string()),
        ];
        let problems = check_web_project(&local);
        assert!(problems.iter().any(|p| p.message.contains("BilliardGame")), "{problems:?}");
        // The same page with a library from the web: it may define it, stay quiet.
        let web = vec![
            ("index.html".to_string(), "<html><body><script src=\"https://cdn.example/lib.js\"></script><script src=\"game.js\"></script><script>const g = new BilliardGame();</script></body></html>".to_string()),
            ("game.js".to_string(), "function init() {}
".to_string()),
        ];
        assert!(check_web_project(&web).iter().all(|p| !p.message.contains("BilliardGame")));
        // Defined by the project: quiet.
        let fine = vec![
            ("index.html".to_string(), "<html><body><script src=\"game.js\"></script><script>const game = new BilliardGame();</script></body></html>".to_string()),
            ("game.js".to_string(), "class BilliardGame {}
".to_string()),
        ];
        assert!(check_web_project(&fine).is_empty(), "{:?}", check_web_project(&fine));
    }

    #[test]
    fn projects_without_a_page_are_not_our_business() {
        let files = vec![(
            "main.py".to_string(),
            "print(UNDEFINED_THING)".to_string(),
        )];
        assert_eq!(check_web_project(&files), Vec::new());
    }
    /// Cube 4B's to-do board (robot, B04, 18 Nov): counts looked up by class and data-status
    /// the page's spans never had; the script stopped on null and every button died.
    #[test]
    fn a_class_and_attribute_the_page_does_not_have_is_named() {
        let page = r#"<h2>Por Hacer (<span class="task-count">0</span>)</h2>
<ul class="task-list"></ul>
<button id="addTaskButton">Añadir Tarea</button>
<script src="script.js"></script>"#;
        let script = r#"const lists = { todo: document.querySelector('.task-list') };
const counts = { todo: document.querySelector('.task-count[data-status="todo"]') };
document.getElementById('addTaskButton').addEventListener('click', () => { counts.todo.textContent = 1; });"#;
        let files = vec![("index.html".to_string(), page.to_string()), ("script.js".to_string(), script.to_string())];
        let problems = check_web_project(&files);
        let found: Vec<&str> = problems.iter().map(|p| p.message.as_str()).filter(|m| m.contains("no element on the page matches")).collect();
        assert_eq!(found.len(), 1, "{problems:?}");
        assert!(found[0].contains(".task-count[data-status=\"todo\"]") && !found[0].contains(".task-list"), "{}", found[0]);

        // Quiet when the page has it, when the script adds the class or sets the attribute
        // itself, and for lookups too complex to judge.
        let fixed = page.replace(r#"<span class="task-count">"#, r#"<span class="task-count" data-status="todo">"#);
        let files = vec![("index.html".to_string(), fixed), ("script.js".to_string(), script.to_string())];
        assert!(!check_web_project(&files).iter().any(|p| p.message.contains("no element on the page matches")));
        let built = format!("{script}\nconst s = document.createElement('span'); s.dataset.status = 'todo';");
        let files = vec![("index.html".to_string(), page.to_string()), ("script.js".to_string(), built)];
        assert!(!check_web_project(&files).iter().any(|p| p.message.contains("no element on the page matches")));
        let complex = script.replace(".task-count[data-status=\"todo\"]", ".board > .task-count:first-child");
        let files = vec![("index.html".to_string(), page.to_string()), ("script.js".to_string(), complex)];
        assert!(!check_web_project(&files).iter().any(|p| p.message.contains("no element on the page matches")));
        let several = format!("{script}
const b = document.createElement('button'); b.className = 'btn task-count';");
        let files = vec![("index.html".to_string(), page.replace("task-count", "count")), ("script.js".to_string(), several)];
        assert!(!check_web_project(&files).iter().any(|p| p.message.contains("no element on the page matches")), "a class among several");
        let written = r#"list.innerHTML = `<li class="task-card" data-status="${t.status}">x</li>`; document.querySelector('.task-card[data-status="done"]');"#;
        let files = vec![("index.html".to_string(), page.to_string()), ("script.js".to_string(), written.to_string())];
        assert!(!check_web_project(&files).iter().any(|p| p.message.contains("no element on the page matches")), "written by the script");
    }
    /// The bakery site E2B built (2026-10-21): the script looked up ids the
    /// page never had, and both buttons did nothing.
    #[test]
    fn an_id_the_page_does_not_have_is_named_with_the_ones_it_does() {
        let page = r#"<button id="openHoursBtn">Opening Hours</button>
<div id="hoursContent" class="info-content hidden"><p>Mon-Fri 7-3</p></div>
<button id="contactBtn">Contact</button>
<div id="contactContent" class="info-content hidden"><p>info@miga.com</p></div>
<script src="script.js"></script>"#;
        let script = r#"const openingHoursButton = document.getElementById('openHoursBtn');
const contactButton = document.getElementById('contactBtn');
function showOpeningHours() { const s = document.getElementById('openingHours'); if (s) { s.style.display = 'block'; } }
function showContact() { const s = document.querySelector('#contact'); if (s) { s.style.display = 'block'; } }
openingHoursButton.addEventListener('click', showOpeningHours);
contactButton.addEventListener('click', showContact);"#;
        let files = vec![("index.html".to_string(), page.to_string()), ("script.js".to_string(), script.to_string())];
        let problems = check_web_project(&files);
        let found: Vec<&str> = problems.iter().map(|p| p.message.as_str()).filter(|m| m.contains("no page has an element")).collect();
        assert_eq!(found.len(), 1, "{problems:?}");
        assert!(found[0].contains("#contact, #openingHours"), "{}", found[0]);
        assert!(found[0].contains("#hoursContent") && found[0].contains("#contactContent"), "{}", found[0]);

        // Quiet when the ids match, when the script makes the element itself,
        // and when the id is built at run time.
        let fixed = script.replace("'openingHours'", "'hoursContent'").replace("'#contact'", "'#contactContent'");
        let files = vec![("index.html".to_string(), page.to_string()), ("script.js".to_string(), fixed)];
        assert!(!check_web_project(&files).iter().any(|p| p.message.contains("no page has an element")));
        let made = r#"const box = document.createElement('div'); box.id = 'toast'; document.body.append(box);
document.getElementById('toast').textContent = 'hi';
list.innerHTML = '<li id="first">a</li>'; document.getElementById('first');
document.getElementById(`row-${n}`); document.querySelector('#hoursContent p');
document.getElementById('openHoursBtn').onclick = () => {}; document.getElementById('contactBtn').onclick = () => {};"#;
        let files = vec![("index.html".to_string(), page.to_string()), ("script.js".to_string(), made.to_string())];
        assert!(!check_web_project(&files).iter().any(|p| p.message.contains("no page has an element")), "{:?}", check_web_project(&files));
    }

    #[test]
    fn an_import_of_a_missing_file_or_itself_is_named() {
        // E2B's calendar (robot, 2026-10-29).
        let page = r#"<html><body><script type="module" src="src/app.js"></script></body></html>"#;
        let files = vec![
            ("index.html".to_string(), page.to_string()),
            ("src/app.js".to_string(), "import { Calendar } from './calendar.js';\nimport { TaskManager } from './taskManager.js';\n".to_string()),
            ("src/calendar.js".to_string(), "import { getDaysInMonth } from './dateUtils.js';\nimport { x } from '../lib/helpers.js';\nexport class Calendar {}\n".to_string()),
            ("src/taskManager.js".to_string(), "import {\n    addTask,\n    getTasks\n} from './taskManager.js';\nexport class TaskManager {}\n".to_string()),
            ("lib/helpers.js".to_string(), "export const x = 1;\n".to_string()),
        ];
        let problems = check_web_project(&files);
        let about = |name: &str| problems.iter().filter(|p| p.file_name == name).map(|p| p.message.clone()).collect::<Vec<_>>().join(" / ");
        assert!(about("src/calendar.js").contains("'./dateUtils.js'"), "{problems:?}");
        assert!(!about("src/calendar.js").contains("helpers"), "{problems:?}");
        assert!(about("src/taskManager.js").contains("imports from itself"), "{problems:?}");
        assert!(!about("src/app.js").contains("among the project's files"), "{problems:?}");
    }

    #[test]
    fn an_id_package_is_written_as_the_browsers_own() {
        // E2B's calendar (robot, 2026-10-28): every button dead on 'uuid'.
        let page = r#"<html><body><button id="addTaskBtn">Add</button><script type="module" src="src/app.js"></script></body></html>"#;
        let manager = "import { v4 as uuidv4 } from 'uuid';\nexport class TaskManager {\n  add(text) { return { id: uuidv4(), text }; }\n}\n";
        let app = "import { TaskManager } from './taskManager.js';\nimport { debounce } from \"lodash\";\nnew TaskManager();\n";
        let mut files = vec![
            ("index.html".to_string(), page.to_string()),
            ("src/taskManager.js".to_string(), manager.to_string()),
            ("src/app.js".to_string(), app.to_string()),
        ];
        let problems = check_web_project(&files);
        assert!(problems.iter().any(|p| p.message.contains("'uuid'")), "{problems:?}");
        let changed = id_packages_swapped_for_the_browser(&mut files);
        assert_eq!(changed.len(), 1, "{changed:?}");
        assert_eq!(files[1].1, "const uuidv4 = () => crypto.randomUUID();\nexport class TaskManager {\n  add(text) { return { id: uuidv4(), text }; }\n}\n");
        // Anything else is not guessed at: the check names it instead.
        assert!(files[2].1.contains("from \"lodash\""));
        let problems = check_web_project(&files);
        assert!(!problems.iter().any(|p| p.message.contains("'uuid'")), "{problems:?}");
        assert!(problems.iter().any(|p| p.message.contains("'lodash'")), "{problems:?}");
        assert_eq!(super::id_import_as_browser_call("import { nanoid } from 'nanoid'").as_deref(), Some("const nanoid = () => crypto.randomUUID();"));
        assert!(super::id_import_as_browser_call("import { v1 } from 'uuid';").is_none());
        // With a package.json something installs packages: left alone.
        let mut built = vec![("package.json".to_string(), "{}".to_string()), ("src/a.js".to_string(), "import { v4 } from 'uuid';\n".to_string())];
        assert!(id_packages_swapped_for_the_browser(&mut built).is_empty());
    }

    #[test]
    fn a_lookup_by_another_spelling_takes_the_page_id() {
        // E4B's calendar (robot, 2026-10-28): three buttons, three spellings.
        let page = r#"<html><body><button id="prevMonthBtn">&lt;</button><button id="nextMonthBtn">&gt;</button>
<button id="addTaskBtn">Add</button><div id="save-button"></div><div id="saveBtn"></div><p id="note"></p>
<script src="app.js"></script></body></html>"#;
        let app = r##"const prevTop = document.getElementById('prevMonthBtn');
const prev = document.getElementById('prevMonthButton');
const next = document.querySelector("#next-month-button");
document.getElementById( 'addTaskButton' ).onclick = add;
document.getElementById('saveButton'); document.getElementById('noteText'); document.getElementById('note');
const label = 'prevMonthButton';"##;
        let mut files = vec![("index.html".to_string(), page.to_string()), ("app.js".to_string(), app.to_string())];
        let changed = lookups_given_the_page_ids(&mut files);
        assert_eq!(changed.len(), 3, "{changed:?}");
        let fixed = &files[1].1;
        assert!(fixed.contains("getElementById('prevMonthBtn')"), "{fixed}");
        assert!(fixed.contains("querySelector(\"#nextMonthBtn\")"), "{fixed}");
        assert!(fixed.contains("getElementById( 'addTaskBtn' )"), "{fixed}");
        // Two page ids fit "saveButton": a guess, left alone. "noteText" is
        // another name, and a string that is not a lookup stays as written.
        assert!(fixed.contains("getElementById('saveButton')") && fixed.contains("getElementById('noteText')"), "{fixed}");
        assert!(fixed.contains("const label = 'prevMonthButton';"), "{fixed}");
        assert_eq!(files[0].1, page);
        assert!(lookups_given_the_page_ids(&mut files).is_empty());
    }

    #[test]
    fn a_lookup_by_another_name_takes_the_unused_box_most_like_it() {
        // E2B's calendar (robot, 2026-10-30).
        let page = r#"<html><body><input id="taskDateInput" type="date"><input id="newTaskInput"><button id="addTaskBtn">Add</button>
<ul id="taskList"></ul><span id="saveLabel"></span><canvas id="gameCanvas"></canvas><script src="app.js"></script></body></html>"#;
        let app = r##"const over = document.getElementById('gameOverScreen');
const date = document.getElementById('selectedDateInput');
const text = document.getElementById('taskDescriptionInput');
document.getElementById('addTaskBtn').onclick = add;
const list = document.getElementById('taskList');
const save = document.getElementById('saveButton');"##;
        let mut files = vec![("index.html".to_string(), page.to_string()), ("app.js".to_string(), app.to_string())];
        let changed = lookups_given_the_page_ids(&mut files);
        assert_eq!(changed.len(), 2, "{changed:?}");
        let fixed = &files[1].1;
        assert!(fixed.contains("getElementById('taskDateInput')"), "{fixed}");
        assert!(fixed.contains("getElementById('newTaskInput')"), "{fixed}");
        // A button is never given a label's id, nor a screen the canvas for
        // one shared word.
        assert!(fixed.contains("getElementById('saveButton')"), "{fixed}");
        assert!(fixed.contains("getElementById('gameOverScreen')"), "{fixed}");
        assert!(lookups_given_the_page_ids(&mut files).is_empty());
    }

    #[test]
    fn buttons_a_script_builds_that_nothing_hears_are_named() {
        // E2B's calendar (robot, 2026-10-30).
        let page = r#"<html><body><div id="grid"></div><script src="calendar.js"></script></body></html>"#;
        let calendar = r#"const grid = document.getElementById('grid');
for (let day = 1; day < 29; day++) {
  grid.innerHTML += `<div class="day">${day}<button class="add-habit-btn" data-date="${day}">Add Habit</button><button class="delete-btn">x</button></div>`;
}
grid.addEventListener('click', e => { if (e.target.classList.contains('delete-btn')) e.target.parentElement.remove(); });"#;
        let files = vec![("index.html".to_string(), page.to_string()), ("calendar.js".to_string(), calendar.to_string())];
        let named: Vec<String> = check_web_project(&files).into_iter().map(|p| p.message).filter(|m| m.contains("listens to")).collect();
        assert_eq!(named.len(), 1, "{named:?}");
        assert!(named[0].contains("\"Add Habit\" buttons (class add-habit-btn)") && !named[0].contains("delete-btn"), "{named:?}");
        // Picked out by tag, it is heard.
        let by_tag = format!("{calendar}\ngrid.addEventListener('click', e => {{ if (e.target.closest('button')) save(); }});");
        let files = vec![("index.html".to_string(), page.to_string()), ("calendar.js".to_string(), by_tag)];
        assert!(!check_web_project(&files).iter().any(|p| p.message.contains("listens to")));
    }

    #[test]
    fn a_box_a_script_fills_is_given_to_the_page() {
        // Mellum's habit tracker (robot, 2026-10-30).
        let page = "<html><head><title>Alışkanlık İzleyici</title></head><body>\n    <div id=\"calendar-grid\"></div>\n    <script src=\"script.js\" defer></script>\n    <script src=\"habit-tracker.js\" defer></script>\n</body></html>";
        let habits = "const habitTrackerContainer = document.getElementById('habit-tracker');\nconst input = document.createElement('input');\nhabitTrackerContainer.appendChild(input);\nconst count = document.getElementById('habitCountInput');\ncount.value = 3;";
        let script = "document.getElementById('calendar-grid').innerHTML = '';";
        let mut files = vec![
            ("index.html".to_string(), page.to_string()),
            ("script.js".to_string(), script.to_string()),
            ("habit-tracker.js".to_string(), habits.to_string()),
        ];
        let changed = boxes_a_script_fills_given_to_the_page(&mut files);
        assert_eq!(changed.len(), 1, "{changed:?}");
        assert!(files[0].1.contains("    <div id=\"habit-tracker\"></div>\n    <script src=\"script.js\""), "{}", files[0].1);
        // An input it only reads is not a box to add, and nothing twice.
        assert!(!files[0].1.contains("habitCountInput"));
        assert!(boxes_a_script_fills_given_to_the_page(&mut files).is_empty());
    }

    #[test]
    fn a_box_named_like_the_id_a_script_looks_up_gets_that_id() {
        let page = "<html><body><div class=\"calendar-grid\"></div><ul class=\"tasks\"></ul><div class=\"list\"></div><div class=\"list\"></div>
<script type=\"module\" src=\"src/app.js\"></script></body></html>";
        let app = "import { Calendar } from './calendar.js';
new Calendar();";
        let calendar = "export class Calendar { constructor() { this.grid = document.getElementById('calendarGrid'); this.list = document.getElementById('list'); } }";
        let unused = "document.getElementById('tasks');";
        let mut files = vec![
            ("index.html".to_string(), page.to_string()),
            ("src/app.js".to_string(), app.to_string()),
            ("src/calendar.js".to_string(), calendar.to_string()),
            ("src/old.js".to_string(), unused.to_string()),
        ];
        let changed = ids_given_to_their_boxes(&mut files);
        assert_eq!(changed.len(), 1, "{changed:?}");
        // The one box named that way gets the id; two boxes called "list" are a
        // guess, and a script the page never runs asks for nothing.
        assert!(files[0].1.contains("<div id=\"calendarGrid\" class=\"calendar-grid\">"), "{}", files[0].1);
        assert!(files[0].1.contains("<ul class=\"tasks\">"));
        assert!(!files[0].1.contains("id=\"list\""));
        assert!(ids_given_to_their_boxes(&mut files).is_empty());
    }

    /// E4B's calendar after "add a habit tracker" (robot, 2026-10-29): the
    /// listener came in one round, the table entry was missed in another, and
    /// the whole page stopped at load.
    #[test]
    fn a_table_of_elements_gets_the_entries_the_script_uses() {
        let page = "<button id=\"addTaskBtn\">Add Task</button><input id=\"newHabitInput\"><button id=\"addHabitBtn\">Add Habit</button><ul id=\"taskList\"></ul><ul id=\"habitList\"></ul>";
        let app = "const elements = {\n    taskInput: document.getElementById('taskInput'),\n    addTaskBtn: document.getElementById('addTaskBtn') // Assuming this button exists\n};\n\nfunction setup() {\n    elements.addTaskBtn.addEventListener('click', add);\n    elements.addHabitBtn.addEventListener('click', addHabit);\n    const text = elements.habitInput.value;\n    elements.list.innerHTML = '';\n    elements.custom = 3;\n    elements.custom.toFixed();\n}\n";
        let mut files = vec![("index.html".to_string(), page.to_string()), ("app.js".to_string(), app.to_string())];
        let changed = element_tables_completed(&mut files);
        assert_eq!(changed.len(), 2, "{changed:?}");
        let fixed = &files[1].1;
        assert!(fixed.contains("addTaskBtn: document.getElementById('addTaskBtn'), // Assuming"), "{fixed}");
        assert!(fixed.contains("\n    addHabitBtn: document.getElementById('addHabitBtn'),"), "{fixed}");
        assert!(fixed.contains("\n    habitInput: document.getElementById('newHabitInput'),\n};"), "{fixed}");
        // "list" fits two ids; "custom" the script sets itself.
        assert!(!fixed.contains("list: document"), "{fixed}");
        assert!(!fixed.contains("custom: document"), "{fixed}");
        assert!(element_tables_completed(&mut files).is_empty());
    }

    #[test]
    fn a_call_to_a_method_nothing_defines_no_longer_stops_the_page() {
        let app = "class App {\n    render() {\n        this.calendar.render();\n        this.calendar.initializeHabitTracker();\n        this.tasks.push(1);\n        this.date.setMonth(2);\n        this.save();\n        const n = this.calendar.count();\n    }\n    save() {}\n}\n";
        let calendar = "export class Calendar {\n    render() {\n        draw();\n    }\n}\n";
        let mut files = vec![("src/app.js".to_string(), app.to_string()), ("src/calendar.js".to_string(), calendar.to_string())];
        let changed = calls_to_missing_methods_made_optional(&mut files);
        assert_eq!(changed.len(), 1, "{changed:?}");
        let fixed = &files[0].1;
        assert!(fixed.contains("        this.calendar.initializeHabitTracker?.();\n"), "{fixed}");
        assert!(fixed.contains("        this.calendar.render();\n"), "defined: unchanged");
        assert!(fixed.contains("        this.save();\n"), "not on another object: unchanged");
        assert!(fixed.contains("const n = this.calendar.count();"), "a value is used: unchanged");
        assert!(fixed.contains("this.tasks.push(1);") && fixed.contains("this.date.setMonth(2);"), "the browser's own: unchanged");
        assert!(calls_to_missing_methods_made_optional(&mut files).is_empty());
    }

    #[test]
    fn a_module_imported_and_never_written_is_described_for_writing() {
        let files = vec![
            ("index.html".to_string(), "<script type=\"module\" src=\"src/app.js\"></script>".to_string()),
            ("src/app.js".to_string(), "import { Calendar } from './calendar.js';\nimport Thing from './thing.js';\nnew Calendar();".to_string()),
            (
                "src/calendar.js".to_string(),
                "import { getDaysInMonth, getFirstDayOfMonth as firstDay } from './dateUtils.js';\nexport class Calendar { render() { const n = getDaysInMonth(this.date); const f = firstDay(this.date); } }".to_string(),
            ),
        ];
        let missing = missing_modules(&files, 2);
        assert_eq!(missing.len(), 1, "a default import says too little to write");
        assert_eq!(missing[0].path, "src/dateUtils.js");
        assert_eq!(missing[0].names, ["getDaysInMonth", "getFirstDayOfMonth"]);
        assert!(missing[0].uses[0].contains("getDaysInMonth(this.date)"));
    }

    /// E2B's calendar looked up #mainContent beside a <main> with no id
    /// (robot, 2026-10-29).
    #[test]
    fn an_id_named_after_the_pages_main_is_given_to_it() {
        let page = "<html><body><header><h1>Calendar</h1></header><main>\n<div class=\"grid\"></div></main>
<script type=\"module\" src=\"src/app.js\"></script></body></html>";
        let app = "document.getElementById('mainContent').prepend(box); document.getElementById('calendarHeader').textContent = 'x';";
        let mut files = vec![("index.html".to_string(), page.to_string()), ("src/app.js".to_string(), app.to_string())];
        let changed = ids_given_to_their_boxes(&mut files);
        assert_eq!(changed.len(), 1, "{changed:?}");
        assert!(files[0].1.contains("<main id=\"mainContent\">"), "{}", files[0].1);
        // Some other box's header, not the page's.
        assert!(files[0].1.contains("<header>"), "{}", files[0].1);
        assert_eq!(id_words("main-content_areaBox"), ["main", "content", "area", "box"]);
    }

    /// A part inside a landmark is not the landmark, and a custom element is
    /// not the tag its name starts with (code review, 2026-10-29).
    #[test]
    fn a_part_of_a_landmark_or_a_custom_element_gets_no_id() {
        let page = "<html><body><nav-bar class=\"menu\"></nav-bar><footer><p>2026</p></footer><nav><a>Home</a></nav>
<script src=\"app.js\"></script></body></html>";
        let app = "document.getElementById('footerYear').textContent = 2026; document.getElementById('navToggle').onclick = f; document.getElementById('menu').hidden = true;";
        let mut files = vec![("index.html".to_string(), page.to_string()), ("app.js".to_string(), app.to_string())];
        assert!(ids_given_to_their_boxes(&mut files).is_empty());
        assert_eq!(files[0].1, page);
    }

    #[test]
    fn a_package_the_page_maps_is_not_a_problem() {
        let page = "<html><body><script type=\"importmap\">{\"imports\":{\"three\":\"https://cdn.jsdelivr.net/npm/three@0.160.0/build/three.module.js\",\"three/addons/\":\"https://cdn.jsdelivr.net/npm/three@0.160.0/examples/jsm/\"}}</script>
<script type=\"module\" src=\"app.js\"></script></body></html>";
        let app = "import * as THREE from 'three';\nimport { OrbitControls } from 'three/addons/controls/OrbitControls.js';\nimport { v4 } from 'uuid';\nnew THREE.Scene();";
        let problems = check_web_project(&[("index.html".to_string(), page.to_string()), ("app.js".to_string(), app.to_string())]);
        let packages: Vec<&ProjectProblem> = problems.iter().filter(|p| p.message.contains("a package the page cannot load")).collect();
        assert_eq!(packages.len(), 1, "{problems:?}");
        assert!(packages[0].message.contains("'uuid'") && !packages[0].message.contains("'three'"), "{}", packages[0].message);
    }

    #[test]
    fn an_import_line_with_a_comment_or_a_query_is_read_right() {
        let files = vec![
            ("index.html".to_string(), "<script type=\"module\" src=\"app.js\"></script>".to_string()),
            ("app.js".to_string(), "import { a } from './helpers.js'; // helpers\nimport { b } from './x.js?v=2';\nimport { c } from \"./dates.js\";\na(); b(); c();".to_string()),
            ("helpers.js".to_string(), "export function a() {}".to_string()),
        ];
        let missing = missing_modules(&files, 4);
        let paths: Vec<&str> = missing.iter().map(|m| m.path.as_str()).collect();
        assert_eq!(paths, ["dates.js"], "helpers.js exists; a query string is not a project file");
    }

    #[test]
    fn a_stray_script_tag_in_a_script_file_goes() {
        let broken = "export class Calendar {\n    a() { return 1; }\n</script>\n\n    b() { return `<script src=\"x.js\"></script>`; }\n}\n";
        let built = "const html = `\n<script>\n`;\n";
        let mut files = vec![("src/calendar.js".to_string(), broken.to_string()), ("src/page.js".to_string(), built.to_string())];
        assert_eq!(without_stray_script_tags(&mut files), vec!["src/calendar.js".to_string()]);
        assert!(!files[0].1.contains("\n</script>\n"));
        assert!(files[0].1.contains("<script src=\"x.js\"></script>"));
        assert_eq!(files[1].1, built, "a tag inside a string the file builds stays");
    }

    #[test]
    fn a_second_way_into_the_same_app_is_found() {
        let page = "<body><script type=\"module\" src=\"src/app.js\"></script></body>";
        let files = vec![
            ("index.html".to_string(), page.to_string()),
            ("src/app.js".to_string(), "import { Calendar } from './calendar.js';\nnew Calendar();".to_string()),
            ("src/calendar.js".to_string(), "export class Calendar {}".to_string()),
            ("src/main.js".to_string(), "import { Calendar } from './calendar.js';\nnew Calendar();".to_string()),
            // Imports something the page does not run: a part of its own, kept.
            ("src/extra.js".to_string(), "import { x } from './helpers.js';\nx();".to_string()),
            ("src/helpers.js".to_string(), "export function x() {}".to_string()),
            // A plain script without its tag: kept.
            ("src/old.js".to_string(), "document.title = 'x';".to_string()),
        ];
        assert_eq!(second_entry_points(&files), vec!["src/main.js".to_string()]);
    }
}

#[cfg(test)]
mod page_load_tests {
    use super::*;

    #[test]
    fn a_page_in_a_folder_finds_its_files_and_modules_load_as_modules() {
        let mut files = vec![
            ("src/index.html".to_string(), r#"<link href="src/style.css" rel="stylesheet"><script src="src/app.js"></script>"#.to_string()),
            ("src/app.js".to_string(), "import { a } from './a.js';".to_string()),
            ("src/a.js".to_string(), "export const a = 1;".to_string()),
            ("src/style.css".to_string(), "".to_string()),
            ("pages/shop.html".to_string(), r#"<link href="style.css" rel="stylesheet"><script src="script.js"></script>"#.to_string()),
            ("style.css".to_string(), "".to_string()),
            ("script.js".to_string(), "go();".to_string()),
        ];
        page_loads_put_right(&mut files, |_| false);
        assert_eq!(files[0].1, r#"<link href="style.css" rel="stylesheet"><script type="module" src="app.js"></script>"#);
        assert_eq!(files[4].1, r#"<link href="../style.css" rel="stylesheet"><script src="../script.js"></script>"#);
    }

    #[test]
    fn a_right_page_is_left_alone() {
        let page = r#"<script src="app.js"></script><script src="https://x.io/y.js"></script><link href="nothing.css">"#.to_string();
        let mut files = vec![("index.html".to_string(), page.clone()), ("app.js".to_string(), "go();".to_string())];
        assert!(page_loads_put_right(&mut files, |_| false).is_empty());
        assert_eq!(files[0].1, page);
    }

    #[test]
    fn an_import_over_several_lines_of_itself_goes() {
        let mut files = vec![("a.js".to_string(), "import {\n  x,\n  y\n} from './a.js';\nimport {\n  z\n} from './b.js';\nexport const x = 1;\n".to_string())];
        without_self_imports(&mut files);
        assert_eq!(files[0].1, "import {\n  z\n} from './b.js';\nexport const x = 1;\n");
    }

    #[test]
    fn a_month_step_starts_from_the_first() {
        let mut files = vec![("a.js".to_string(), "  shown.setMonth(shown.getMonth() - 1);\n  shown.setDate(1);\n  other.setMonth(5);\n".to_string())];
        month_steps_kept_safe(&mut files);
        assert_eq!(files[0].1, "  shown.setDate(1);\n  shown.setMonth(shown.getMonth() - 1);\n  shown.setDate(1);\n  other.setMonth(5);\n");
    }
}

#[cfg(test)]
mod stray_bracket_tests {
    use super::{first_parse_error_at, stray_brackets_removed};

    #[test]
    fn one_bracket_too_many_is_taken_out_and_good_files_are_left() {
        // Cube 2B's calendar (robot, 13 Nov): `forEach((([dateString, taskText]) => {`.
        let real = include_str!("../tests/fixtures/code_stray_paren_app.js").to_string();
        assert!(first_parse_error_at(&real, false).is_some(), "it does not read as written");
        let mut files = vec![("src/app.js".to_string(), real.clone()), ("src/ok.js".to_string(), "const a = (1 + 2) * 3;\nconsole.log(a);\n".to_string())];
        let taken = stray_brackets_removed(&mut files);
        assert_eq!(taken.len(), 1, "{taken:?}");
        assert!(files[0].1.contains("forEach(([dateString, taskText]) => {"), "the extra one went");
        assert_eq!(files[0].1.len(), real.len() - 1, "only one character changed");
        assert_eq!(files[1].1, "const a = (1 + 2) * 3;\nconsole.log(a);\n");
        // A mistake no single bracket explains is left as it is.
        let mut broken = vec![("x.js".to_string(), "function f( {\n  return 1 +;\n}\n".to_string())];
        assert!(stray_brackets_removed(&mut broken).is_empty());
        assert_eq!(broken[0].1, "function f( {\n  return 1 +;\n}\n");
    }
}

