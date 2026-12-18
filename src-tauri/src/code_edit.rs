//! Changing part of a file instead of writing the whole thing again.
//!
//! Every edit used to be a full rewrite: to change one line in a 400-line game
//! the model had to reproduce all 400. That is the most error-prone thing a
//! small model can be asked to do — one dropped brace in the copying and the
//! file is broken — and above a certain size it cannot be done at all, because
//! the file has to fit through the window twice, once going in and once coming
//! out. That produced a wall a real user could not get past: "game.js is too
//! large for a safe whole-file project rewrite", every time, forever, with the
//! file they needed fixed on the wrong side of it (2026-09-20).
//!
//! So the model writes only what changes: the lines as they are now, and what
//! they should become. A 50,000-character file is edited by replacing twenty
//! lines. There is no size at which that stops working, which is the same
//! promise chat makes — a long conversation is never refused, it is fitted.
//!
//! The format is the one small models copy most reliably, because it is just
//! the two versions of the text with markers between them:
//!
//! ```text
//! <<<<<<< SEARCH
//! const canvas = document.getElementById('c');
//! =======
//! const canvas = document.getElementById('gameCanvas');
//! >>>>>>> REPLACE
//! ```
//!
//! Matching is forgiving about indentation, because a model that has been
//! shown a nested block often gets the leading spaces slightly wrong, and
//! refusing over whitespace would send us straight back to rewriting whole
//! files. It is NOT forgiving about ambiguity: if the lines appear twice, that
//! one change is refused rather than applied to the wrong place.

/// One change: the lines to find, and what to put in their place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileEdit {
    pub search: String,
    pub replace: String,
}

/// Why one change could not be applied. The file is never half-edited: all of
/// them apply or the caller gets these back and keeps the file as it was.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EditProblem {
    /// The lines are not in the file (even ignoring indentation). `nearest` is
    /// the real stretch of the file that looks most like them, when one does.
    NotFound { search: String, nearest: Option<String> },
    /// The lines appear more than once, so the right place is a guess.
    Ambiguous { search: String, times: usize },
}

impl EditProblem {
    /// What to tell the model when asking it to try again.
    pub fn message(&self) -> String {
        match self {
            EditProblem::NotFound { search, nearest: None } => format!(
                "these lines are not in the file, so nothing was changed:\n{}",
                first_lines(search, 4)
            ),
            // Showing what IS there gives the retry something true to copy;
            // told only "not found", engines quoted the same wrong lines again.
            // The first line that differs, named: E4B's block began with four
            // lines exactly as in the file and missed further down, so the
            // first lines alone gave its retry nothing to correct (2026-10-29).
            EditProblem::NotFound { search, nearest: Some(nearest) } => {
                let code = |text: &str| -> Vec<(String, String)> {
                    text.lines().zip(loose_all(text.lines())).filter(|(_, reduced)| !reduced.is_empty()).map(|(line, reduced)| (line.to_string(), reduced)).collect()
                };
                let (wanted, there) = (code(search), code(nearest));
                let differs = wanted.iter().zip(&there).find(|(w, h)| w.1 != h.1).map(|(w, h)| (w.0.as_str(), h.0.as_str()));
                let named = match differs {
                    Some((w, h)) => format!("\nThis line differs: you wrote\n{}\nbut the file has\n{}", w.trim(), h.trim()),
                    None => String::new(),
                };
                format!(
                    "these lines are not in the file, so nothing was changed:\n{}{named}\nThe file has these lines there:\n{}",
                    first_lines(search, 4),
                    first_lines(nearest, 12)
                )
            }
            EditProblem::Ambiguous { search, times } => format!(
                "these lines appear {times} times, so it is not clear which one to change — include a few more lines around them:\n{}",
                first_lines(search, 4)
            ),
        }
    }
}

fn first_lines(text: &str, count: usize) -> String {
    text.lines().take(count).collect::<Vec<_>>().join("\n")
}

/// Pull the changes out of whatever the model wrote.
///
/// Tolerant by design: the marker lines vary (different numbers of angle
/// brackets, a stray "SEARCH:" or code fence around them), and a model that
/// writes one good change and some chatter should still get that change.
pub fn parse_edits(raw: &str) -> Vec<FileEdit> {
    let mut edits = Vec::new();
    let mut lines = raw.lines().peekable();
    while let Some(line) = lines.next() {
        if !is_marker(line, "<<<", "SEARCH") {
            continue;
        }
        let mut search = Vec::new();
        let mut found_divider = false;
        for line in lines.by_ref() {
            if is_divider(line) {
                found_divider = true;
                break;
            }
            if is_marker(line, ">>>", "REPLACE") {
                break;
            }
            search.push(line);
        }
        if !found_divider {
            continue;
        }
        let mut replace = Vec::new();
        let mut closed = false;
        for line in lines.by_ref() {
            if is_marker(line, ">>>", "REPLACE") {
                closed = true;
                break;
            }
            if is_marker(line, "<<<", "SEARCH") {
                break;
            }
            // A second divider inside the replacement is the engine's format leaking into
            // the code: a "=======" line landed in habit-tracker.js and stopped the whole
            // script, every button dead (Cube 2B, robot, 13 Nov).
            if is_divider(line) {
                continue;
            }
            replace.push(line);
        }
        // An unterminated last block still carries a complete change when the
        // reply simply ran out of room after the replacement text.
        if closed || !replace.is_empty() {
            edits.push(FileEdit {
                search: search.join("\n"),
                replace: replace.join("\n"),
            });
        }
    }
    edits
}

fn is_marker(line: &str, bracket: &str, word: &str) -> bool {
    let trimmed = line.trim();
    trimmed.starts_with(bracket) && trimmed.to_uppercase().contains(word)
}

fn is_divider(line: &str) -> bool {
    let trimmed = line.trim();
    trimmed.len() >= 3 && trimmed.chars().all(|ch| ch == '=')
}

/// Apply every change to `original`. All or nothing: any change that cannot be
/// placed leaves the file untouched and comes back as a problem to report.
pub fn apply_edits(original: &str, edits: &[FileEdit]) -> Result<String, Vec<EditProblem>> {
    let mut current = original.to_string();
    let mut problems = Vec::new();
    for edit in edits {
        match place_edit(&current, edit) {
            Ok(next) => current = next,
            Err(problem) => problems.push(problem),
        }
    }
    if problems.is_empty() {
        Ok(current)
    } else {
        Err(problems)
    }
}

/// The blocks that belong to this file. A block quoting lines that are not here but are in
/// another file of the project was written for that file: Cube 4B, changing script.js, sent a
/// block quoting index.html, and the one bad block threw away the round's good ones and cost
/// a retry of minutes (robot, B04, 17 Nov; Mellum did the same on 2 Oct). Those are left out,
/// with how many; when every block would go, all stay, so the retry says what was wrong.
pub fn blocks_for_this_file(current: &str, edits: Vec<FileEdit>, other_files: &[&str]) -> (Vec<FileEdit>, usize) {
    let elsewhere = |edit: &FileEdit| place_edit(current, edit).is_err() && other_files.iter().any(|other| place_edit(other, edit).is_ok());
    let kept: Vec<FileEdit> = edits.iter().filter(|edit| !elsewhere(edit)).cloned().collect();
    if kept.is_empty() || kept.len() == edits.len() {
        return (edits, 0);
    }
    let dropped = edits.len() - kept.len();
    (kept, dropped)
}

fn place_edit(content: &str, edit: &FileEdit) -> Result<String, EditProblem> {
    if edit.search.trim().is_empty() {
        // An empty search means "put this at the end" — the shape a model uses
        // when adding something new rather than changing something.
        let mut next = content.to_string();
        if !next.ends_with('\n') {
            next.push('\n');
        }
        next.push_str(&edit.replace);
        if !next.ends_with('\n') {
            next.push('\n');
        }
        return Ok(next);
    }

    // Exact first: if the model copied the lines faithfully, nothing else can
    // be more correct than this.
    let exact = content.matches(edit.search.as_str()).count();
    if exact == 1 {
        return Ok(content.replacen(edit.search.as_str(), &edit.replace, 1));
    }
    if exact > 1 {
        return Err(EditProblem::Ambiguous {
            search: edit.search.clone(),
            times: exact,
        });
    }

    // Then ignoring indentation. A model shown a nested block often puts the
    // leading spaces back slightly differently, and that is not a reason to
    // refuse a change it otherwise got right.
    let content_lines: Vec<&str> = content.lines().collect();
    let search_lines: Vec<&str> = edit.search.lines().collect();
    if search_lines.is_empty() || search_lines.len() > content_lines.len() {
        return place_loosely(content, edit);
    }
    let matches: Vec<usize> = (0..=content_lines.len() - search_lines.len())
        .filter(|start| {
            content_lines[*start..*start + search_lines.len()]
                .iter()
                .zip(search_lines.iter())
                .all(|(have, want)| have.trim() == want.trim())
        })
        .collect();
    match matches.len() {
        0 => place_loosely(content, edit),
        1 => {
            let start = matches[0];
            // Keep the file's own indentation: re-indent the replacement by the
            // difference between what the model wrote and what is really there.
            let indent = leading_whitespace(content_lines[start]);
            let model_indent = leading_whitespace(search_lines[0]);
            let mut rebuilt: Vec<String> = Vec::new();
            rebuilt.extend(content_lines[..start].iter().map(|line| line.to_string()));
            for line in edit.replace.lines() {
                rebuilt.push(reindent(line, &model_indent, &indent));
            }
            rebuilt.extend(
                content_lines[start + search_lines.len()..]
                    .iter()
                    .map(|line| line.to_string()),
            );
            let mut next = rebuilt.join("\n");
            if content.ends_with('\n') && !next.ends_with('\n') {
                next.push('\n');
            }
            Ok(next)
        }
        times => Err(EditProblem::Ambiguous {
            search: edit.search.clone(),
            times,
        }),
    }
}

fn leading_whitespace(line: &str) -> String {
    line.chars().take_while(|ch| ch.is_whitespace()).collect()
}

/// Swap the indentation the model used for the one the file actually has.
fn reindent(line: &str, model_indent: &str, file_indent: &str) -> String {
    if line.trim().is_empty() {
        return String::new();
    }
    match line.strip_prefix(model_indent) {
        Some(without) => format!("{file_indent}{without}"),
        // Further out than the first line (the "};" closing a block): kept
        // where the engine put it, not pushed in to the first line's depth.
        None => line.to_string(),
    }
}

/// The last try before a change is refused: the engine re-typed the lines
/// instead of copying them. Blank and comment lines it added or dropped are
/// skipped, and a trailing comment, a trailing comma or semicolon and spacing
/// are not compared (Alonso's E4B added doc comments above every function it
/// quoted, 2026-10-18). A property the engine wrote with an extra name in front
/// ("elements.taskInput:" for the file's "taskInput:") still matches, and that
/// name comes off the new properties it wrote the same way: E4B adding a habit
/// tracker to a calendar lost its whole change over that one prefix, and the
/// new button never worked (robot, 2026-10-29). Still never a guess: the
/// stretch must be the only one in the file that fits.
fn place_loosely(content: &str, edit: &FileEdit) -> Result<String, EditProblem> {
    let not_found = || EditProblem::NotFound {
        search: edit.search.clone(),
        nearest: nearest_lines(content, &edit.search),
    };
    let search_loose = loose_all(edit.search.lines());
    let want: Vec<String> = search_loose.iter().filter(|line| !line.is_empty()).cloned().collect();
    // A closing brace or two alone fits anywhere.
    if want.iter().map(String::len).sum::<usize>() < 16 {
        return Err(not_found());
    }
    let content_lines: Vec<&str> = content.lines().collect();
    let content_loose = loose_all(content_lines.iter().copied());
    let have: Vec<(usize, String)> = content_loose
        .iter()
        .enumerate()
        .filter(|(_, line)| !line.is_empty())
        .map(|(index, line)| (index, line.clone()))
        .collect();
    if want.len() > have.len() {
        return Err(not_found());
    }
    let mut found: Vec<(usize, Option<String>)> = Vec::new();
    'starts: for start in 0..=have.len() - want.len() {
        let mut extra_name: Option<String> = None;
        for (offset, wanted) in want.iter().enumerate() {
            match extra_name_in_front(wanted, &have[start + offset].1) {
                Some("") => {}
                Some(extra) => match &extra_name {
                    Some(seen) if seen != extra => continue 'starts,
                    _ => extra_name = Some(extra.to_string()),
                },
                None => continue 'starts,
            }
        }
        found.push((start, extra_name));
        if found.len() > 1 {
            break;
        }
    }
    match found.as_slice() {
        [] => Err(not_found()),
        [(start, extra_name)] => {
            let mut first = have[*start].0;
            let mut last = have[*start + want.len() - 1].0;
            // Comment lines the engine quoted around the code are replaced too:
            // left outside the stretch, "// Draw the board" quoted above a
            // function came back twice (code review, 2026-10-29).
            // Only the comments quoted BEFORE the first code line widen it
            // upwards, and only those AFTER the last widen it downwards, with
            // no blank line in between: "/**" of the NEXT function's comment
            // is the same text as this one's, and taking it broke the file
            // (second review, 2026-10-29).
            let search_lines: Vec<&str> = edit.search.lines().collect();
            let first_code = search_loose.iter().position(|r| !r.is_empty()).unwrap_or(0);
            let last_code = search_loose.iter().rposition(|r| !r.is_empty()).unwrap_or(0);
            let comments = |range: std::ops::Range<usize>| -> std::collections::HashSet<&str> {
                range
                    .filter(|&i| i < search_lines.len() && search_loose[i].is_empty() && !search_lines[i].trim().is_empty())
                    .map(|i| search_lines[i].trim())
                    .collect()
            };
            let quoted_above = comments(0..first_code);
            let quoted_below = comments(last_code + 1..search_loose.len());
            while first > 0 && content_loose[first - 1].is_empty() && quoted_above.contains(content_lines[first - 1].trim()) {
                first -= 1;
            }
            while last + 1 < content_lines.len() && content_loose[last + 1].is_empty() && quoted_below.contains(content_lines[last + 1].trim()) {
                last += 1;
            }
            let indent = leading_whitespace(content_lines[have[*start].0]);
            let model_indent = edit
                .search
                .lines()
                .zip(&search_loose)
                .find(|(_, reduced)| !reduced.is_empty())
                .map(|(line, _)| leading_whitespace(line))
                .unwrap_or_default();
            let mut rebuilt: Vec<String> = content_lines[..first].iter().map(|line| line.to_string()).collect();
            for line in edit.replace.lines() {
                let line = match extra_name {
                    Some(extra) => without_extra_name(line, extra),
                    None => line.to_string(),
                };
                rebuilt.push(reindent(&line, &model_indent, &indent));
            }
            rebuilt.extend(content_lines[last + 1..].iter().map(|line| line.to_string()));
            let mut next = rebuilt.join("\n");
            if content.ends_with('\n') && !next.ends_with('\n') {
                next.push('\n');
            }
            Ok(next)
        }
        _ => Err(EditProblem::Ambiguous {
            search: edit.search.clone(),
            times: found.len(),
        }),
    }
}

/// A line as an engine might re-type it, reduced to what matters: no
/// indentation, trailing comment, trailing comma or semicolon, and single
/// spaces. Blank and comment-only lines come out empty.
fn loose(line: &str) -> String {
    let text = line.trim();
    if is_comment_only(text) {
        return String::new();
    }
    let text = match trailing_comment_at(text) {
        Some(cut) => text[..cut].trim_end(),
        None => text,
    };
    let text = text.trim_end_matches(&[',', ';'][..]).trim_end();
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A line that is a comment on its own. "* text" lines count only inside a
/// /* … */ block, which `loose_all` follows: outside one, "  * qty;" is a
/// multiplication carried over from the line above (code review, 2026-10-29).
fn is_comment_only(text: &str) -> bool {
    text.starts_with("//")
        || text.starts_with("/**")
        || text.starts_with("*/")
        || (text.starts_with("/*") && text.ends_with("*/"))
        || (text.starts_with("<!--") && text.ends_with("-->"))
}

/// `loose` over a run of lines, knowing where a /* … */ block is: every line
/// inside one comes out empty. A text that opens inside a block (an engine
/// quoting from " * Draws the board." on) starts in it when a "*/" closes it
/// before any "/*" opens another.
fn loose_all<'a>(lines: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    let lines: Vec<&str> = lines.into_iter().collect();
    let first = lines.iter().map(|line| line.trim()).find(|text| !text.is_empty());
    let mut in_block = first.is_some_and(|text| text.starts_with('*') && !text.starts_with("*/"))
        && lines.iter().map(|line| line.trim()).take_while(|text| !text.starts_with("/*")).any(|text| text.contains("*/"));
    lines
        .iter()
        .map(|line| {
            let text = line.trim();
            if in_block {
                if text.contains("*/") {
                    in_block = false;
                }
                return String::new();
            }
            if text.starts_with("/*") && !text.contains("*/") {
                in_block = true;
                return String::new();
            }
            loose(line)
        })
        .collect()
}

/// Where a `//` comment starts at the end of a line, outside any string.
fn trailing_comment_at(line: &str) -> Option<usize> {
    let bytes = line.as_bytes();
    let mut quote: Option<u8> = None;
    let mut index = 0;
    while index + 1 < bytes.len() {
        let byte = bytes[index];
        match quote {
            Some(_) if byte == b'\\' => index += 1,
            Some(open) if byte == open => quote = None,
            Some(_) => {}
            None if matches!(byte, b'\'' | b'"' | b'`') => quote = Some(byte),
            None if byte == b'/' && bytes[index + 1] == b'/' && index > 0 && bytes[index - 1].is_ascii_whitespace() => {
                return Some(index);
            }
            None => {}
        }
        index += 1;
    }
    None
}

/// "" when the lines are the same, the extra name when the engine's line is the
/// file's property with a name in front of it, None otherwise.
fn extra_name_in_front<'a>(want: &'a str, have: &str) -> Option<&'a str> {
    if want == have {
        return Some("");
    }
    let extra = want.strip_suffix(have)?;
    (have.len() >= 8 && is_property(have) && is_name_path(extra)).then_some(extra)
}

/// "elements." or "this.state.": names joined by dots, ending in one.
fn is_name_path(text: &str) -> bool {
    let Some(names) = text.strip_suffix('.') else {
        return false;
    };
    names.split('.').all(|name| {
        let mut chars = name.chars();
        chars.next().is_some_and(|ch| ch.is_alphabetic() || ch == '_' || ch == '$')
            && chars.all(|ch| ch.is_alphanumeric() || ch == '_' || ch == '$')
    })
}

/// An object property line: a name, then a colon.
fn is_property(text: &str) -> bool {
    let name_end = text
        .find(|ch: char| !(ch.is_alphanumeric() || ch == '_' || ch == '$'))
        .unwrap_or(text.len());
    name_end > 0 && text[name_end..].trim_start().starts_with(':')
}

/// The new property lines lose the extra name the engine put in front of the
/// old ones; any other line (a statement using it) is kept as written.
fn without_extra_name(line: &str, extra: &str) -> String {
    let indent = leading_whitespace(line);
    match line[indent.len()..].strip_prefix(extra) {
        Some(after) if is_property(after) => format!("{indent}{after}"),
        _ => line.to_string(),
    }
}

/// The stretch of the file most like the lines an engine quoted, to show its
/// retry what is really there. None when nothing is close: at least half the
/// quoted lines must be found in it.
fn nearest_lines(content: &str, search: &str) -> Option<String> {
    let want: Vec<String> = loose_all(search.lines()).into_iter().filter(|line| !line.is_empty()).collect();
    let lines: Vec<&str> = content.lines().collect();
    if want.is_empty() || lines.is_empty() {
        return None;
    }
    let span = want.len().min(lines.len());
    // Each line judged once, then a sliding count: re-reducing every line of
    // every window stalled on a long file with a long quote (code review).
    let close: Vec<usize> = loose_all(lines.iter().copied())
        .iter()
        .map(|have| {
            usize::from(
                !have.is_empty()
                    && want
                        .iter()
                        .any(|wanted| wanted == have || (have.len() >= 8 && (wanted.contains(have.as_str()) || have.contains(wanted.as_str())))),
            )
        })
        .collect();
    let mut score: usize = close[..span].iter().sum();
    let (mut best, mut start) = (score, 0);
    for next in 1..=lines.len() - span {
        score = score + close[next + span - 1] - close[next - 1];
        if score > best {
            best = score;
            start = next;
        }
    }
    (best > 0 && best * 2 >= want.len()).then(|| lines[start..start + span].join("\n"))
}

/// The parts of a long file worth showing, chosen by what the request is about.
///
/// A file too long for the window cannot be shown whole, and showing only its
/// first page is how the model ends up editing something it cannot see. The
/// opening is always included (it says what the file is), then the sections
/// that share the most words with the request, each marked with the lines left
/// out around it so the model knows it is looking at extracts.
pub fn relevant_sections(content: &str, request: &str, budget_chars: usize) -> String {
    if content.len() <= budget_chars {
        return content.to_string();
    }
    const SECTION_LINES: usize = 40;
    let lines: Vec<&str> = content.lines().collect();
    let wanted: Vec<String> = request
        .to_lowercase()
        .split(|ch: char| !ch.is_alphanumeric())
        .filter(|word| word.len() > 3)
        .map(|word| word.to_string())
        .collect();

    let mut sections: Vec<(usize, usize, usize)> = Vec::new(); // (score, start, end)
    let mut start = 0usize;
    while start < lines.len() {
        let end = (start + SECTION_LINES).min(lines.len());
        let text = lines[start..end].join("\n").to_lowercase();
        let score = wanted
            .iter()
            .filter(|word| text.contains(word.as_str()))
            .count();
        // The opening always comes along.
        let score = if start == 0 { score + 1_000 } else { score };
        sections.push((score, start, end));
        start = end;
    }
    sections.sort_by(|left, right| right.0.cmp(&left.0));

    let mut chosen: Vec<(usize, usize)> = Vec::new();
    let mut used = 0usize;
    for (_, start, end) in sections {
        let size = lines[start..end].join("\n").len() + 1;
        if used + size > budget_chars && !chosen.is_empty() {
            continue;
        }
        used += size;
        chosen.push((start, end));
    }
    chosen.sort();

    let mut out = String::new();
    let mut previous_end = 0usize;
    for (start, end) in chosen {
        if start > previous_end {
            out.push_str(&format!(
                "\n… {} line(s) not shown …\n",
                start - previous_end
            ));
        }
        out.push_str(&lines[start..end].join("\n"));
        out.push('\n');
        previous_end = end;
    }
    if previous_end < lines.len() {
        out.push_str(&format!(
            "\n… {} line(s) not shown …\n",
            lines.len() - previous_end
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_block_quoting_another_file_is_left_to_that_file() {
        let script = "function add() {\n  render();\n}\n";
        let page = "<section id=\"done\">\n</section>\n";
        let mine = FileEdit { search: "  render();\n".into(), replace: "  save();\n  render();\n".into() };
        let theirs = FileEdit { search: "<section id=\"done\">\n".into(), replace: "<section id=\"done\">\n<button>Clear</button>\n".into() };
        let (kept, dropped) = blocks_for_this_file(script, vec![mine.clone(), theirs.clone()], &[page]);
        assert_eq!((kept.clone(), dropped), (vec![mine.clone()], 1));
        assert!(apply_edits(script, &kept).unwrap().contains("save();"));
        let wrong = FileEdit { search: "  draw();\n".into(), replace: "x".into() };
        assert_eq!(blocks_for_this_file(script, vec![mine.clone(), wrong.clone()], &[page]).1, 0, "a miss found nowhere stays, so the retry names it");
        assert_eq!(blocks_for_this_file(script, vec![theirs.clone()], &[page]).1, 0, "never every block");
    }

    use super::*;

    const PONG: &str = r#"const GAME_WIDTH = 800;

function startGame() {
    console.log('starting');
    loop();
}

function loop() {
    draw();
}
"#;

    #[test]
    fn a_plain_change_is_applied() {
        let edits = parse_edits(
            "Here is the fix:\n\
             <<<<<<< SEARCH\n\
             const GAME_WIDTH = 800;\n\
             =======\n\
             const GAME_WIDTH = 640;\n\
             >>>>>>> REPLACE\n",
        );
        assert_eq!(edits.len(), 1);
        let updated = apply_edits(PONG, &edits).expect("applies");
        assert!(updated.starts_with("const GAME_WIDTH = 640;"));
        assert!(updated.contains("function startGame()"));
    }

    /// The failure that would otherwise send us back to whole-file rewrites:
    /// the model gets the indentation of a nested line slightly wrong.
    #[test]
    fn indentation_the_model_got_wrong_still_matches() {
        let edits = parse_edits(
            "<<<<<<< SEARCH\n\
             console.log('starting');\n\
             =======\n\
             console.log('game started');\n\
             >>>>>>> REPLACE\n",
        );
        let updated = apply_edits(PONG, &edits).expect("applies despite indentation");
        assert!(updated.contains("    console.log('game started');"), "{updated}");
        // The file keeps its own indentation, not the model's.
        assert!(!updated.contains("\nconsole.log('game started');"));
    }

    #[test]
    fn lines_that_appear_twice_are_refused_not_guessed() {
        let file = "draw();\nsomething();\ndraw();\n";
        let edits = parse_edits(
            "<<<<<<< SEARCH\ndraw();\n=======\nrender();\n>>>>>>> REPLACE\n",
        );
        let problems = apply_edits(file, &edits).expect_err("must refuse");
        assert!(matches!(problems[0], EditProblem::Ambiguous { times: 2, .. }));
        assert!(problems[0].message().contains("appear 2 times"));
    }

    #[test]
    fn a_change_to_lines_that_are_not_there_is_reported() {
        let edits = parse_edits(
            "<<<<<<< SEARCH\nconst NOPE = 1;\n=======\nconst NOPE = 2;\n>>>>>>> REPLACE\n",
        );
        let problems = apply_edits(PONG, &edits).expect_err("must report");
        assert!(matches!(problems[0], EditProblem::NotFound { .. }));
    }

    #[test]
    fn several_changes_in_one_reply_all_apply() {
        let edits = parse_edits(
            "<<<<<<< SEARCH\nconst GAME_WIDTH = 800;\n=======\nconst GAME_WIDTH = 900;\n>>>>>>> REPLACE\n\
             some chatter in between\n\
             <<<<<<< SEARCH\n    draw();\n=======\n    draw();\n    drawScore();\n>>>>>>> REPLACE\n",
        );
        assert_eq!(edits.len(), 2);
        let updated = apply_edits(PONG, &edits).expect("both apply");
        assert!(updated.contains("900"));
        assert!(updated.contains("drawScore();"));
    }

    #[test]
    fn an_empty_search_adds_to_the_end() {
        let edits = parse_edits("<<<<<<< SEARCH\n=======\nfunction extra() {}\n>>>>>>> REPLACE\n");
        let updated = apply_edits(PONG, &edits).expect("appends");
        assert!(updated.trim_end().ends_with("function extra() {}"));
    }

    /// Marker lines vary between models; the change still has to come out.
    #[test]
    fn untidy_markers_are_still_understood() {
        let edits = parse_edits(
            "<<<<<<<<< SEARCH:\nconst GAME_WIDTH = 800;\n==========\nconst GAME_WIDTH = 1024;\n>>>>>>>>> replace\n",
        );
        assert_eq!(edits.len(), 1);
        assert!(apply_edits(PONG, &edits).expect("applies").contains("1024"));
    }

    /// E4B adding a habit tracker to its calendar (robot, 2026-10-29): it put
    /// "elements." in front of the properties it quoted and of the ones it
    /// added. The whole change used to be dropped, leaving a dead button.
    #[test]
    fn properties_quoted_with_a_name_in_front_still_change() {
        let file = "const elements = {\n    calendarGrid: document.getElementById('calendarGrid'),\n    taskInput: document.getElementById('taskInput'),\n    addTaskBtn: document.getElementById('addTaskBtn') // Assuming this button exists\n};\n\nfunction init() {}\n";
        let edits = parse_edits(
            "<<<<<<< SEARCH\n    elements.taskInput: document.getElementById('taskInput'),\n    elements.addTaskBtn: document.getElementById('addTaskBtn') // Assuming this button exists\n};\n=======\n    elements.taskInput: document.getElementById('taskInput'),\n    elements.addTaskBtn: document.getElementById('addTaskBtn'),\n    elements.addHabitBtn: document.getElementById('addHabitBtn')\n};\nelements.addHabitBtn.addEventListener('click', addHabit);\n>>>>>>> REPLACE\n",
        );
        let updated = apply_edits(file, &edits).expect("applies loosely");
        assert!(updated.contains("    addHabitBtn: document.getElementById('addHabitBtn')\n};"), "{updated}");
        assert!(updated.contains("    calendarGrid:"), "lines before the change stay: {updated}");
        assert!(!updated.contains("elements.taskInput"), "{updated}");
        assert!(updated.contains("elements.addHabitBtn.addEventListener"), "a statement keeps its name: {updated}");
        assert!(updated.contains("function init() {}"));
    }

    /// Alonso's E4B quoted functions with doc comments the file never had.
    #[test]
    fn comments_and_commas_the_engine_added_do_not_block_a_change() {
        let file = "function render() {\n    drawBoard();\n    drawScore()\n}\n";
        let edits = parse_edits(
            "<<<<<<< SEARCH\n/** Draws everything. */\nfunction render() {\n    drawBoard();   // the board\n    drawScore();\n}\n=======\nfunction render() {\n    drawBoard();\n    drawScore();\n    drawTimer();\n}\n>>>>>>> REPLACE\n",
        );
        let updated = apply_edits(file, &edits).expect("applies loosely");
        assert!(updated.contains("drawTimer();"), "{updated}");
        assert_eq!(updated.matches("function render()").count(), 1, "{updated}");
    }

    #[test]
    fn a_loose_match_in_two_places_is_still_refused() {
        let file = "const a = {\n    label: 'first one here',\n};\nconst b = {\n    label: 'first one here',\n};\n";
        let edits = parse_edits("<<<<<<< SEARCH\n  label: 'first one here'\n=======\n  label: 'second'\n>>>>>>> REPLACE\n");
        let problems = apply_edits(file, &edits).expect_err("must refuse");
        assert!(matches!(problems[0], EditProblem::Ambiguous { .. }));
    }

    /// A miss tells the retry what the file really has there.
    #[test]
    fn a_miss_shows_the_lines_the_file_really_has() {
        let edits = parse_edits(
            "<<<<<<< SEARCH\nfunction startGame() {\n    console.log('begin');\n    loop();\n}\n=======\nfunction startGame() {}\n>>>>>>> REPLACE\n",
        );
        let problems = apply_edits(PONG, &edits).expect_err("console line differs");
        let message = problems[0].message();
        assert!(message.contains("The file has these lines there:"), "{message}");
        assert!(message.contains("This line differs: you wrote\nconsole.log('begin');\nbut the file has\nconsole.log('starting');"), "{message}");
    }

    /// Code review, 2026-10-29: a quoted comment above the code came back
    /// twice, and "* qty" outside a comment block was taken for one.
    #[test]
    fn quoted_comments_are_replaced_and_a_carried_multiplication_is_code() {
        let file = "// Draw the board\nfunction draw() {\n    board();\n}\n";
        let edits = parse_edits(
            "<<<<<<< SEARCH\n// Draw the board\nfunction draw() {\n    board()\n}\n=======\n// Draw the board\nfunction draw() {\n    board();\n    pieces();\n}\n>>>>>>> REPLACE\n",
        );
        let updated = apply_edits(file, &edits).expect("applies loosely");
        assert_eq!(updated.matches("// Draw the board").count(), 1, "{updated}");
        assert!(updated.contains("pieces();"), "{updated}");

        let sum = "const total = price\n    * qty;\nshow(total);\n";
        let edits = parse_edits("<<<<<<< SEARCH\nconst total =  price\n* qty\n=======\nconst total = price * qty * 2;\n>>>>>>> REPLACE\n");
        let updated = apply_edits(sum, &edits).expect("applies loosely");
        assert_eq!(updated, "const total = price * qty * 2;\nshow(total);\n");

        // The NEXT function's "/**" is never taken (second review).
        let two = "/**\n * Draws the board.\n */\nfunction draw() {\n    board();\n}\n\n/**\n * Moves a piece.\n */\nfunction move() {}\n";
        let edits = parse_edits(
            "<<<<<<< SEARCH\n/**\n * Draws the board.\n */\nfunction draw() {\n    board()\n}\n=======\n/**\n * Draws the board.\n */\nfunction draw() {\n    board();\n    pieces();\n}\n>>>>>>> REPLACE\n",
        );
        let updated = apply_edits(two, &edits).expect("applies loosely");
        assert!(updated.contains("pieces();\n}\n\n/**\n * Moves a piece.\n */\nfunction move() {}"), "{updated}");
        assert_eq!(updated.matches("Draws the board").count(), 1, "{updated}");

        let doc = "/**\n * Draws the board.\n */\nfunction draw() {}\n";
        assert_eq!(loose_all(doc.lines()), ["", "", "", "function draw() {}"]);
        assert_eq!(loose_all(" * Draws the board.\n */\nfunction draw() {}".lines()), ["", "", "function draw() {}"]);
    }

    #[test]
    fn a_comment_marker_inside_a_string_is_not_a_comment() {
        assert_eq!(loose("    url: 'http://example.com', // home"), "url: 'http://example.com'");
        assert_eq!(loose("// just a note"), "");
        assert_eq!(loose("const x = 1;   "), "const x = 1");
    }

    #[test]
    fn a_long_file_is_shown_where_the_request_points() {
        let mut file = String::new();
        for index in 0..300 {
            file.push_str(&format!("line {index} filler\n"));
        }
        file.push_str("function startGame() { begin(); }\n");
        for index in 0..300 {
            file.push_str(&format!("more {index} filler\n"));
        }
        let shown = relevant_sections(&file, "the start game button does nothing", 2_000);
        assert!(shown.len() <= 2_600, "kept within budget: {}", shown.len());
        assert!(shown.contains("function startGame"), "shows the part asked about");
        assert!(shown.contains("line 0 filler"), "always shows the opening");
        assert!(shown.contains("not shown"), "says what was left out");
    }

    #[test]
    fn a_short_file_is_shown_whole() {
        assert_eq!(relevant_sections(PONG, "anything", 10_000), PONG);
    }
}


#[cfg(test)]
mod divider_tests {
    #[test]
    fn a_second_divider_never_reaches_the_code() {
        let raw = "<<<<<<< SEARCH
old();
=======
new_one();
=======
new_two();
>>>>>>> REPLACE
";
        let edits = super::parse_edits(raw);
        assert_eq!(edits.len(), 1);
        assert_eq!(edits[0].replace, "new_one();
new_two();");
    }
}
