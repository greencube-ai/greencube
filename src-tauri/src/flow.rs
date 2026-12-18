//! Flowcharts and cycles drawn by code: the engine names the steps in order
//! and says whether the last leads back to the first; the screen lays out the
//! boxes and arrows. Every engine answered "draw me a diagram of the water
//! cycle" and "make a flowchart of …" with a web page with no drawing, code to
//! run, or nothing (robot, 2026-10-28). Like graphs (see `graph`): the model
//! names what, code draws.

use serde_json::{json, Value};

/// The grammar for the form: a title, three to eight short steps, and
/// whether it is a cycle. Flat, as small engines fill flat forms best.
pub const FORM_GRAMMAR: &str = r#"root ::= "{\"type\":\"flow\",\"title\":" text ",\"cycle\":" ("true" | "false") ",\"steps\":[" step "," step "," step ("," step){0,5} "]}" "</greencube_artifact>"
text ::= "\"" [^"\\\n{}\[\]<]{2,60} "\""
step ::= "\"" letter letter [^"\\\n{}\[\]<→>_]{1,70} "\""
letter ::= [a-zA-Z\u00C0-\u024F\u0370-\u1FFF\u3040-\uFFDC]
"#;

/// The same with up to ten steps, for a process that ends: "desde la oferta hasta el
/// primer día" stopped at the offer, its eighth step (robot, 2026-11-04). A cycle keeps
/// eight, as many as its ring holds.
pub const LONG_FORM_GRAMMAR: &str = r#"root ::= "{\"type\":\"flow\",\"title\":" text ",\"cycle\":" ("true" | "false") ",\"steps\":[" step "," step "," step ("," step){0,7} "]}" "</greencube_artifact>"
text ::= "\"" [^"\\\n{}\[\]<]{2,60} "\""
step ::= "\"" letter letter [^"\\\n{}\[\]<→>_]{1,70} "\""
letter ::= [a-zA-Z\u00C0-\u024F\u0370-\u1FFF\u3040-\uFFDC]
"#;

/// A flowchart or steps the person said, and no cycle: it ends.
fn ends(message: &str) -> bool {
    let plain = crate::routing::normalize(message);
    let words: Vec<&str> = plain.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    let has = |list: &[&str]| words.iter().any(|w| list.contains(w));
    // "dibuja el proceso de la fotosíntesis paso a paso" drew a ring (robot, 2026-11-04).
    // Causes lead to what they cause: the causes of World War I were drawn as a ring,
    // the last pointing back to the first (robot, 2026-11-06).
    has(&[
        "flowchart", "flowcharts", "steps", "step", "pasos", "paso", "flujo", "flow", "process", "proceso", "causes", "cause", "causas", "causa", "consequences", "consecuencias", "reasons",
        "razones", "factors", "factores", "effects", "efectos",
    ]) && !has(&["cycle", "cycles", "ciclo", "ciclos", "loop", "bucle"])
}

/// The form for this message: ten steps for a process that ends, eight otherwise.
pub fn grammar_for(message: &str) -> &'static str {
    if ends(message) {
        LONG_FORM_GRAMMAR
    } else {
        FORM_GRAMMAR
    }
}

/// Arrows the engine wrote as formulas, as the screen shows them: E2B's flow in text
/// was "$\downarrow$" and "$\rightarrow$ Sí", so no line of it read as an arrow
/// (robot, 2026-11-04).
fn plain_arrows(text: &str) -> String {
    const ARROWS: &[(&str, &str)] = &[
        ("longrightarrow", "→"), ("Longrightarrow", "→"), ("rightarrow", "→"), ("Rightarrow", "→"), ("to", "→"), ("downarrow", "↓"), ("Downarrow", "↓"), ("uparrow", "↑"), ("leftarrow", "←"),
    ];
    let mut out = text.to_string();
    if !out.contains('\\') {
        return out;
    }
    for (name, arrow) in ARROWS {
        for written in [format!("$\\{name}$"), format!("$ \\{name} $"), format!("\\(\\{name}\\)")] {
            out = out.replace(&written, arrow);
        }
    }
    for (name, arrow) in ARROWS.iter().filter(|(name, _)| *name != "to") {
        out = out.replace(&format!("\\{name}"), arrow);
    }
    for arrow in ["→", "↓", "↑", "←"] {
        for written in [format!("${arrow}$"), format!("$ {arrow}$"), format!("${arrow} $"), format!("$ {arrow} $")] {
            out = out.replace(&written, arrow);
        }
    }
    out
}

/// A branch's answer at the start of a line or step: "Yes → Assign…", "- **No**: Add to
/// queue", "If No, print 'Odd'". The word, as written, and what follows it.
fn answer_at_start(text: &str) -> Option<(String, String)> {
    let t = text.trim().trim_start_matches(['-', '*', '•', ' ']).replace("**", "");
    let t = t.trim();
    let t = ["If ", "if ", "IF "].iter().find_map(|lead| t.strip_prefix(lead)).unwrap_or(t);
    let lower = crate::text_safe::lower(&t);
    let word = ["yes", "sí", "si", "no"].into_iter().find(|w| lower.starts_with(w))?;
    let after = t[word.len()..].trim_start();
    // "No hay…", "Si llueve…" are sentences: the answer is followed by a mark.
    if !(after.starts_with([':', '→', ',', ')', '–', '-'])) {
        return None;
    }
    let rest = after.trim_start_matches([':', '→', ',', ')', '–', '-', '>', ' ']).trim().trim_end_matches('.').to_string();
    let shown = match word {
        "yes" => "Yes",
        "no" => "No",
        _ => "Sí",
    };
    (!rest.is_empty()).then(|| (shown.to_string(), rest))
}

fn same_step(a: &str, b: &str) -> bool {
    let norm = |s: &str| crate::routing::normalize(s).split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ");
    let (a, b) = (norm(a), norm(b));
    !a.is_empty() && (a == b || (a.len().min(b.len()) >= 8 && (a.contains(&b) || b.contains(&a))))
}

/// The two branches of a question the form wrote as one line of steps. E2B's ticket
/// flowchart said "Yes → Assign to On-Call Person → Handle Ticket" and "No → Add to
/// Queue → Wait for Assignment → Handle Ticket" in its reply, and its form listed all of
/// it in a row, so the drawing went on straight past the question (robot, 2026-11-04).
/// The reply's own lines put each step on its branch; the steps both reach follow.
fn with_branches_from(steps: Vec<String>, reply: &str) -> Vec<String> {
    let Some(q) = steps.iter().position(|s| s.trim_end_matches(')').trim_end().ends_with('?')) else {
        return steps;
    };
    if steps.get(q + 1).is_some_and(|s| answer_at_start(s).is_some()) {
        return steps;
    }
    let reply = plain_arrows(reply);
    let mut yes: Option<(String, Vec<usize>)> = None;
    let mut no: Option<(String, Vec<usize>)> = None;
    for line in reply.lines() {
        let Some((word, rest)) = answer_at_start(line) else { continue };
        let found: Vec<usize> = rest
            .split('→')
            .flat_map(|part| part.split("->"))
            .filter_map(|segment| (q + 1..steps.len()).find(|&j| same_step(&steps[j], segment.trim())))
            .collect();
        let slot = if word == "No" { &mut no } else { &mut yes };
        if slot.is_none() && !found.is_empty() {
            *slot = Some((word, found));
        }
    }
    let (Some((yes_word, yes)), Some((no_word, no))) = (yes, no) else {
        return steps;
    };
    let only = |own: &[usize], other: &[usize]| own.iter().copied().take_while(|j| !other.contains(j)).collect::<Vec<_>>();
    let (yes_only, no_only) = (only(&yes[..], &no[..]), only(&no[..], &yes[..]));
    if yes_only.is_empty() || no_only.is_empty() {
        return steps;
    }
    let joined = |own: &[usize]| own.iter().map(|&j| steps[j].as_str()).collect::<Vec<_>>().join(" → ");
    let mut out: Vec<String> = steps[..=q].to_vec();
    out.push(format!("{yes_word}: {}", joined(&yes_only[..])));
    out.push(format!("{no_word}: {}", joined(&no_only[..])));
    out.extend((q + 1..steps.len()).filter(|j| !yes_only.contains(j) && !no_only.contains(j)).map(|j| steps[j].clone()));
    out
}

/// A part of a step from its "if yes" / "if no" on: "Output: If Yes, print 'Even'".
fn from_the_answer(part: &str) -> &str {
    let lower = crate::text_safe::lower(&part);
    // Lower-casing keeps these byte offsets for the letters before the answer here.
    ["if yes", "if no", "si sí", "si si", "si no"].iter().filter_map(|w| lower.find(w)).min().filter(|&at| part.is_char_boundary(at) && lower.len() == part.len()).map_or(part, |at| &part[at..])
}

/// Both answers in one step after a question: "Output: If Yes, print 'Even'; If No,
/// print 'Odd'" (E2B, robot, 2026-11-04) is the question's two branches.
fn split_answers(step: &str) -> Option<(String, String)> {
    let (first, second) = step.split_once(';')?;
    let (yes_word, yes) = answer_at_start(from_the_answer(first))?;
    let (no_word, no) = answer_at_start(from_the_answer(second))?;
    (yes_word != "No" && no_word == "No").then(|| (format!("{yes_word}: {yes}"), format!("{no_word}: {no}")))
}

/// A step the form's length cut off ends where a thought or at least a word ends:
/// "shrinking back to a", "Citrate (" on the screen (robot, 2026-11-01).
pub(crate) fn whole_at_the_limit(step: &str) -> String {
    if step.chars().count() < 70 {
        return step.to_string();
    }
    let end = [", ", "; ", " -- ", ". "].iter().filter_map(|mark| step.rfind(mark)).max().filter(|at| *at >= 12).or_else(|| {
        // A verb whose object was cut goes with the "y" before it: "para romper H₂O y
        // generar", "para fijar CO₂ y crear" (robot, 2026-11-04).
        let last_space = step.rfind(' ')?;
        let cut = &step[..last_space];
        [" y ", " e ", " o ", " and ", " or ", " para ", " to "]
            .iter()
            .filter_map(|joint| cut.rfind(joint))
            .max()
            .filter(|&at| at >= 20 && cut[at..].split_whitespace().count() <= 3)
            .or(Some(last_space))
    });
    let cut = end.map_or(step, |at| &step[..at]).trim_end_matches([',', ';', ':', '-', '(', ' ']);
    // Nor on a word that only leads into the one cut off: "Rechazar la", "nitratos por",
    // "atmosférico a" (robot, 2026-11-03).
    const LEADS: &[&str] = &[
        "a", "an", "the", "of", "to", "and", "or", "by", "for", "with", "in", "on", "at", "into", "from", "its", "their", "de", "del", "la", "el", "los", "las", "un", "una", "y",
        "o", "e", "u", "en", "con", "por", "para", "al", "su", "sus", "que", "como", "lo",
    ];
    let mut words: Vec<&str> = cut.split(' ').collect();
    while words.len() > 2 && words.last().is_some_and(|w| LEADS.contains(&w.to_lowercase().as_str())) {
        words.pop();
    }
    words.join(" ").trim_end_matches([',', ';', ':', '-', '(', ' ']).to_string()
}

const ELEMENTS: &[&str] = &["H", "He", "Li", "Be", "B", "C", "N", "O", "F", "Ne", "Na", "Mg", "Al", "Si", "P", "S", "Cl", "Ar", "K", "Ca", "Sc", "Ti", "V", "Cr", "Mn", "Fe", "Co", "Ni", "Cu", "Zn", "Ga", "Ge", "As", "Se", "Br", "Kr", "Rb", "Sr", "Y", "Zr", "Nb", "Mo", "Tc", "Ru", "Rh", "Pd", "Ag", "Cd", "In", "Sn", "Sb", "Te", "I", "Xe", "Cs", "Ba", "La", "Ce", "Pr", "Nd", "Pm", "Sm", "Eu", "Gd", "Tb", "Dy", "Ho", "Er", "Tm", "Yb", "Lu", "Hf", "Ta", "W", "Re", "Os", "Ir", "Pt", "Au", "Hg", "Tl", "Pb", "Bi", "Po", "At", "Rn", "Fr", "Ra", "Ac", "Th", "Pa", "U", "Np", "Pu", "Am", "Cm", "Bk", "Cf", "Es", "Fm", "Md", "No", "Lr", "Rf", "Db", "Sg", "Bh", "Hs", "Mt", "Ds", "Rg", "Cn", "Nh", "Fl", "Mc", "Lv", "Ts", "Og"];

/// Formulas in a step with their subscripts, as a textbook writes them: "N2" and
/// "NO3" stood in the nitrogen cycle's boxes as plain letters and numbers (robot,
/// 2026-11-03). Only a run of real element symbols with a number: "B12" or "A4" stay.
pub(crate) fn with_formula_subscripts(step: &str) -> String {
    const LOW: [char; 10] = ['₀', '₁', '₂', '₃', '₄', '₅', '₆', '₇', '₈', '₉'];
    let formula = |token: &str| {
        if ["FADH2", "QH2"].contains(&token) {
            return true;
        }
        if !token.chars().next().is_some_and(|c| c.is_ascii_uppercase()) || !token.chars().any(|c| c.is_ascii_digit()) || !token.chars().all(|c| c.is_ascii_alphanumeric()) {
            return false;
        }
        let mut symbols = Vec::new();
        let chars: Vec<char> = token.chars().collect();
        let mut i = 0;
        while i < chars.len() {
            if !chars[i].is_ascii_uppercase() {
                return false;
            }
            let mut symbol = chars[i].to_string();
            if chars.get(i + 1).is_some_and(|c| c.is_ascii_lowercase()) {
                symbol.push(chars[i + 1]);
                i += 1;
            }
            i += 1;
            while chars.get(i).is_some_and(|c| c.is_ascii_digit()) {
                i += 1;
            }
            if !ELEMENTS.contains(&symbol.as_str()) {
                return false;
            }
            symbols.push(symbol);
        }
        symbols.len() >= 2 || ["H2", "N2", "O2", "O3", "Cl2", "F2", "Br2", "I2"].contains(&token)
    };
    let mut out = String::with_capacity(step.len());
    let mut token = String::new();
    let flush = |token: &mut String, out: &mut String| {
        // A number before it counts molecules: "6CO2" is 6CO₂ (robot, 2026-11-04).
        let digits = token.len() - token.trim_start_matches(|c: char| c.is_ascii_digit()).len();
        if formula(token) {
            out.extend(token.chars().map(|c| c.to_digit(10).map_or(c, |d| LOW[d as usize])));
        } else if digits > 0 && formula(&token[digits..]) {
            out.push_str(&token[..digits]);
            out.extend(token[digits..].chars().map(|c| c.to_digit(10).map_or(c, |d| LOW[d as usize])));
        } else {
            out.push_str(token);
        }
        token.clear();
    };
    for c in step.chars() {
        if c.is_ascii_alphanumeric() {
            token.push(c);
        } else {
            flush(&mut token, &mut out);
            out.push(c);
        }
    }
    flush(&mut token, &mut out);
    out
}

/// A flowchart or a list of steps ends; only one the person calls a cycle goes
/// back to its start. E4B drew "Fin" leading back to "Inicio" (robot, 2026-11-01).
/// The reply the engine wrote before the form places each step of a question's
/// branches (`with_branches_from`).
pub fn card_for(form: &Value, message: &str, reply: &str) -> Option<Value> {
    let mut card = card_from_form(form)?;
    if ends(message) {
        card["cycle"] = json!(false);
    }
    if card["cycle"] != json!(true) {
        let steps: Vec<String> = card["steps"].as_array()?.iter().filter_map(Value::as_str).map(str::to_string).collect();
        card["steps"] = json!(with_branches_from(steps, reply));
    }
    Some(card)
}

/// The card the screen draws, from the form: steps cleaned, repeats and
/// empty ones dropped. None under three steps: a list that short is better
/// as text than as a drawing.
pub fn card_from_form(form: &Value) -> Option<Value> {
    let title = form.get("title").and_then(Value::as_str).unwrap_or("").trim().to_string();
    let mut steps: Vec<String> = Vec::new();
    // The whole chain in one step, "A -> B -> C", is its steps.
    // Two steps in one, written as a list in quotes: "Oferta de Empleo','Aceptación de
    // la Oferta" (E2B, robot, 2026-11-04).
    for step in form.get("steps")?.as_array()?.iter().filter_map(Value::as_str).flat_map(|step| step.split("','").flat_map(|s| s.split("', '"))).flat_map(|step| step.split(['→', '>'])) {
        // Numbers, bullets and arrows the engine put before a step: the
        // drawing numbers them and draws the arrows ("-> Larva", E4B).
        let step = step.trim().trim_start_matches(|c: char| c.is_ascii_digit() || ".)-–>→•*·:".contains(c) || c.is_whitespace()).trim_end_matches(['-', '–', ' ']).trim().to_string();
        // "Step 1: Introduction" under the drawing's own "2.": its number twice (robot, 2026-11-04).
        let numbered = match step.split_once(':') {
            Some((label, rest)) if !rest.trim().is_empty() && label.split_once(' ').is_some_and(|(word, n)| ["step", "paso"].contains(&word.to_lowercase().as_str()) && n.trim().chars().all(|c| c.is_ascii_digit())) => Some(rest.trim().to_string()),
            _ => None,
        };
        let step = numbered.unwrap_or(step);
        // A quote left over from splitting "A','B" is alone; "print 'Odd'" keeps both.
        let step = if step.matches('\'').count() % 2 == 1 { step.trim_start_matches('\'').trim_end_matches('\'').to_string() } else { step };
        // "Citrato ➡️ Isocitrato": the emoji showed as a blue box (robot, 2026-11-04).
        let step = ["➡️", "➡", "⇒", "⟶", "⮕"].iter().fold(step, |s, arrow| s.replace(arrow, "→"));
        let step = with_formula_subscripts(&whole_at_the_limit(&step).replace(" -- ", " → "));
        // The diamond is the question: "Pregunta: ¿Está lloviendo?" said so twice.
        let asked = match step.split_once(':') {
            Some((label, question)) if step.ends_with('?') && ["pregunta", "question", "decision", "decisión", "condición", "condicion", "condition"].contains(&label.trim().to_lowercase().as_str()) => Some(question.trim().to_string()),
            _ => None,
        };
        let step = asked.unwrap_or(step);
        if step.chars().count() >= 2 && !steps.iter().any(|s| s.eq_ignore_ascii_case(&step)) {
            let answers = steps.last().filter(|last| last.ends_with('?')).and_then(|_| split_answers(&step));
            match answers {
                Some((yes, no)) => steps.extend([yes, no]),
                None => steps.push(step),
            }
        }
    }
    if steps.len() < 3 {
        return None;
    }
    let cycle = form.get("cycle").and_then(Value::as_bool).unwrap_or(false);
    steps.truncate(if cycle { 8 } else { 10 });
    Some(json!({ "type": "flow", "title": title, "cycle": cycle, "steps": steps }))
}

/// The steps written out in arrows above the drawing of them: "→ Sí", "↓", "Quedarse
/// en casa", "↓", "Fin" ran down the chat beside the flowchart card (robot, 2026-11-04).
/// A run of short lines where arrows stand alone on at least a third of them goes.
/// Prose with an arrow in it stays.
pub fn without_text_flow(reply: &str) -> Option<String> {
    let reply = plain_arrows(reply);
    let reply = reply.as_str();
    let arrow_line = |l: &str| {
        let t = l.trim().trim_start_matches(['-', '*', '•']).trim();
        !t.is_empty()
            && t.chars().count() <= 40
            && (t.chars().all(|c| "↓→↑←⬇⬆|v^▼▲ ".contains(c) || c == '\u{FE0F}')
                || ["->", "=>", "-->", "==>"].contains(&t)
                || t.starts_with("→ ")
                || t.starts_with("↓ ")
                || t.starts_with("-> "))
    };
    let short = |l: &str| l.trim().chars().count() <= 70 && !l.trim().ends_with(['.', ':']);
    let lines: Vec<&str> = reply.lines().collect();
    let mut drop = vec![false; lines.len()];
    let mut i = 0;
    while i < lines.len() {
        if !arrow_line(lines[i]) {
            i += 1;
            continue;
        }
        // Widen to the short lines around the first arrow.
        let mut start = i;
        while start > 0 && (lines[start - 1].trim().is_empty() || short(lines[start - 1])) && !lines[start - 1].trim().starts_with('#') {
            start -= 1;
        }
        let mut end = i;
        while end + 1 < lines.len() && (lines[end + 1].trim().is_empty() || short(lines[end + 1]) || arrow_line(lines[end + 1])) && !lines[end + 1].trim().starts_with('#') {
            end += 1;
        }
        let filled: Vec<&str> = lines[start..=end].iter().copied().filter(|l| !l.trim().is_empty()).collect();
        let arrows = filled.iter().filter(|l| arrow_line(l)).count();
        if filled.len() >= 4 && arrows >= 2 && arrows * 3 >= filled.len() {
            // From its first written line to its last: the blank lines around it stay.
            let from = (start..=end).find(|&at| !lines[at].trim().is_empty()).unwrap_or(start);
            let to = (start..=end).rev().find(|&at| !lines[at].trim().is_empty()).unwrap_or(end);
            drop[from..=to].iter_mut().for_each(|d| *d = true);
        }
        i = end + 1;
    }
    if !drop.iter().any(|d| *d) {
        return None;
    }
    let kept: Vec<&str> = lines.iter().zip(&drop).filter(|(_, d)| !**d).map(|(l, _)| *l).collect();
    let mut text = kept.join("\n");
    while text.contains("\n\n\n") {
        text = text.replace("\n\n\n", "\n\n");
    }
    Some(text)
}

/// Lines that are the drawing's steps strung on arrows: "Start → Ticket Received →
/// Check Urgency → Is Urgent?" above the flowchart of exactly that (robot, 2026-11-04).
/// A line goes when half or more of its parts, and at least two, are the card's steps.
pub fn without_steps_in_arrows(reply: &str, steps: &[String]) -> Option<String> {
    let plain = plain_arrows(reply);
    let parts_of_steps: Vec<String> = steps
        .iter()
        .flat_map(|step| {
            let step = answer_at_start(step).map_or(step.clone(), |(_, rest)| rest);
            step.split(" → ").map(str::to_string).collect::<Vec<_>>()
        })
        .collect();
    let mut dropped = false;
    let kept: Vec<&str> = plain
        .lines()
        .filter(|line| {
            let segments: Vec<String> = line
                .split('→')
                .flat_map(|part| part.split("->"))
                .map(|segment| {
                    let s = segment.trim().trim_start_matches(['-', '*', '•', ' ']).replace("**", "");
                    answer_at_start(&format!("{s}:")).map_or(s.trim().to_string(), |(_, rest)| rest)
                })
                .filter(|s| !s.is_empty() && !["yes", "no", "sí", "si"].contains(&s.to_lowercase().trim_end_matches(':')))
                .collect();
            if line.matches('→').count() + line.matches("->").count() < 2 {
                return true;
            }
            let matched = segments.iter().filter(|s| parts_of_steps.iter().any(|p| same_step(p, s))).count();
            let goes = matched >= 2 && matched * 2 >= segments.len();
            dropped |= goes;
            !goes
        })
        .collect();
    if !dropped {
        return None;
    }
    let mut text = kept.join("\n");
    while text.contains("\n\n\n") {
        text = text.replace("\n\n\n", "\n\n");
    }
    Some(text)
}

/// A message that asks for steps drawn in order: a flowchart, a process
/// diagram, a cycle ("draw me a diagram of the water cycle", "hazme un
/// diagrama de flujo de…", "el ciclo de vida de la mariposa en un esquema").
/// A cycle or a process alone is a question about it ("what is the water
/// cycle?"): it needs a word for drawing it too.
pub fn asks_for_a_flow(message: &str) -> bool {
    let plain = crate::routing::normalize(message);
    let words: Vec<&str> = plain.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    let has = |list: &[&str]| words.iter().any(|w| list.contains(w));
    let phrase = |p: &str| format!(" {} ", words.join(" ")).contains(&format!(" {p} "));
    const MADE: &[&str] = &["web", "webpage", "website", "html", "app", "pagina", "codigo", "code", "python", "javascript", "mermaid"];
    if has(MADE) {
        return false;
    }
    // Talk about a diagram, not a request for one: "cómo se llama el diagrama ese de
    // causas con forma de espina de pez" drew a flowchart (robot, 2026-11-07).
    if crate::visual_intent::talks_about_a_visual(message) {
        return false;
    }
    // A concept map asked for by name is one, not a flowchart: "make me a concept map
    // of the causes of World War 1" was drawn as a ring of steps (robot, 2026-11-06).
    if ["concept map", "mind map", "mapa conceptual", "mapa mental", "mapas conceptuales", "carte mentale", "mappa concettuale", "mindmap"].iter().any(|p| phrase(p) || words.contains(p)) {
        return false;
    }
    // A question about flowcharts is not one to draw: "what is a flowchart
    // and what are the different shapes used for" drew a coffee recipe
    // (robot, 2026-10-30).
    let about_them = ["what is", "what are", "que es", "que son", "explain what", "explica que"].iter().any(|p| phrase(p))
        && !has(&["make", "draw", "create", "hazme", "haz", "dibuja", "dibujame", "crea", "creame"]);
    if has(&["flowchart", "flowcharts"]) || phrase("flow chart") || phrase("diagrama de flujo") || phrase("diagramas de flujo") {
        return !about_them;
    }
    const DRAW: &[&str] = &[
        "diagram", "diagrams", "diagrama", "diagramas", "draw", "dibuja", "dibujame", "dibujalo", "dibujala", "dibujalos", "dibujalas", "dibujamelo", "dibujamela", "dibujar", "dibujo", "esquema", "chart", "sketch",
        "map", "mapa", "illustrate", "ilustra", "visual", "visualize", "visualiza", "pinta", "pintame", "pintas", "dibujado", "dibujada",
    ];
    const SEQUENCE: &[&str] = &["cycle", "cycles", "ciclo", "ciclos", "process", "proceso", "steps", "pasos", "stages", "etapas", "fases", "phases", "causes", "causas", "consequences", "consecuencias"];
    (has(DRAW) || words.iter().any(|w| crate::routing::draw_word(w))) && has(SEQUENCE)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_flowchart_ends_and_a_cut_step_ends_whole() {
        let form = json!({"title":"T","cycle":true,"steps":["Inicio","Entrada","Fin"]});
        assert_eq!(card_for(&form, "diagrama de flujo para saber si un numero es par", "").unwrap().get("cycle"), Some(&json!(false)));
        assert_eq!(card_for(&form, "dibuja los pasos para hacer una tortilla", "").unwrap().get("cycle"), Some(&json!(false)));
        assert_eq!(card_for(&form, "draw the phases of the moon as a cycle", "").unwrap().get("cycle"), Some(&json!(true)));
        assert_eq!(card_for(&form, "hazme un diagrama del ciclo del nitrogeno", "").unwrap().get("cycle"), Some(&json!(true)));
        assert_eq!(card_for(&form, "dibuja el proceso de la fotosíntesis paso a paso", "").unwrap().get("cycle"), Some(&json!(false)));
        assert_eq!(whole_at_the_limit("Waning Crescent: Small sliver visible in the sky before dawn, shrinking back to a"), "Waning Crescent: Small sliver visible in the sky before dawn");
        assert_eq!(whole_at_the_limit("Acetyl-CoA + Oxaloacetate (C4) -- Condensation reaction in the matrix -- Citrate ("), "Acetyl-CoA + Oxaloacetate (C4) -- Condensation reaction in the matrix");
        assert_eq!(whole_at_the_limit("Fijación del Nitrógeno: Conversión del N2 que hay en el aire atmosférico a am"), "Fijación del Nitrógeno: Conversión del N2 que hay en el aire atmosférico");
        assert_eq!(with_formula_subscripts("Conversión de N2 en NH3 y luego NO3, con CO2"), "Conversión de N₂ en NH₃ y luego NO₃, con CO₂");
        assert_eq!(with_formula_subscripts("Vitamina B12 en papel A4, paso 2, PS"), "Vitamina B12 en papel A4, paso 2, PS");
        assert_eq!(whole_at_the_limit("Short step"), "Short step");
        assert_eq!(whole_at_the_limit("Fase Luminosa: Captura de energía solar para romper H₂O y generar ATP y"), "Fase Luminosa: Captura de energía solar para romper H₂O");
        assert_eq!(whole_at_the_limit("Fase Oscura (Ciclo de Calvin): Uso de energía para fijar CO₂ y crear glu"), "Fase Oscura (Ciclo de Calvin): Uso de energía para fijar CO₂");
        assert_eq!(with_formula_subscripts("Succinato a Fumarato, produce FADH2"), "Succinato a Fumarato, produce FADH₂");
        assert!(asks_for_a_flow("diagrama de las causas y consecuencias de la revolucion francesa"));
        assert!(!asks_for_a_flow("make me a concept map of the causes of world war 1"));
        assert!(!asks_for_a_flow("hazme un mapa conceptual de las causas de la guerra civil"));
        assert_eq!(card_for(&json!({"title":"T","cycle":true,"steps":["Militarism","Alliances","Imperialism"]}), "draw the causes of world war 1", "").unwrap().get("cycle"), Some(&json!(false)));
        assert!(!asks_for_a_flow("cuales son las causas de la revolucion francesa"));
    }

    #[test]
    fn the_steps_in_arrows_go_beside_the_drawing() {
        let reply = "Aquí tienes el diagrama:\n\nInicio\n↓\n¿Llueve?\n→ Sí\n↓\nQuedarse en casa\n↓\nFin\n→ No\n↓\nSalir a correr\n\nSuerte con el plan.";
        assert_eq!(without_text_flow(reply).unwrap(), "Aquí tienes el diagrama:\n\nSuerte con el plan.");
        assert!(without_text_flow("Water evaporates → clouds form. Then it rains.\n\nThat is the cycle.").is_none());
        let card = card_from_form(&json!({"title":"Krebs","cycle":true,"steps":["Citrato ➡️ Isocitrato","Isocitrato ➡ alfa","Malato"]})).unwrap();
        assert_eq!(card["steps"][0], json!("Citrato → Isocitrato"));
    }

    #[test]
    fn a_question_gets_its_branches_from_the_reply() {
        let reply = "Here is a flowchart:\n\nStart $\\rightarrow$ Ticket Received $\\rightarrow$ Check Urgency $\\rightarrow$ Is Urgent?\n\nYes $\\rightarrow$ Assign to On-Call Person $\\rightarrow$ Handle Ticket $\\rightarrow$ Close Ticket\nNo $\\rightarrow$ Add to Queue $\\rightarrow$ Wait for Assignment $\\rightarrow$ Handle Ticket $\\rightarrow$ Close Ticket";
        let form = json!({"title":"Tickets","cycle":false,"steps":["Ticket Received","Check Urgency","Is Urgent?","Assign to On-Call Person","Handle Ticket","Close Ticket","Add to Queue","Wait for Assignment"]});
        let card = card_for(&form, "make a flowchart for how our support team handles a ticket", reply).unwrap();
        assert_eq!(
            card["steps"],
            json!(["Ticket Received", "Check Urgency", "Is Urgent?", "Yes: Assign to On-Call Person", "No: Add to Queue → Wait for Assignment", "Handle Ticket", "Close Ticket"])
        );
        let steps: Vec<String> = card["steps"].as_array().unwrap().iter().map(|s| s.as_str().unwrap().to_string()).collect();
        assert_eq!(without_steps_in_arrows(reply, &steps).unwrap().trim(), "Here is a flowchart:");
        // Prose with arrows in it, and a flow with no question, stay as they are.
        assert!(without_steps_in_arrows("Light → sugar, the plant's food.", &steps).is_none());
        let plain = card_for(&json!({"title":"T","cycle":false,"steps":["Mix","Bake","Eat"]}), "flowchart of baking", "Yes → Mix").unwrap();
        assert_eq!(plain["steps"], json!(["Mix", "Bake", "Eat"]));
        // Both answers in one step, and the question's label.
        let even = card_from_form(&json!({"title":"T","cycle":false,"steps":["Start","Decision: Is number % 2 == 0?","Output: If Yes, print 'Even'; If No, print 'Odd'","End"]})).unwrap();
        assert_eq!(even["steps"], json!(["Start", "Is number % 2 == 0?", "Yes: print 'Even'", "No: print 'Odd'", "End"]));
        // Arrows written as formulas are arrows.
        let latex = "Aquí tienes el diagrama:\n\nInicio\n$\\downarrow$\n¿Llueve?\n$\\rightarrow$ Sí\n$\\downarrow$\nQuedarse en casa\n$\\downarrow$\nFin\n\nSuerte.";
        assert_eq!(without_text_flow(latex).unwrap(), "Aquí tienes el diagrama:\n\nSuerte.");
        assert_eq!(with_formula_subscripts("6CO2 + 6H2O = C6H12O6 + 6O2"), "6CO₂ + 6H₂O = C₆H₁₂O₆ + 6O₂");
        assert_eq!(grammar_for("dibuja el proceso de la fotosíntesis paso a paso"), LONG_FORM_GRAMMAR);
        assert_eq!(grammar_for("draw the water cycle"), FORM_GRAMMAR);
        assert_eq!(
            crate::graph::without_visual_offer("The steps are:\n\nProphase: condenses.\n\nIf you need a visual representation, I can describe the key features of each stage in detail.").unwrap(),
            "The steps are:\n\nProphase: condenses."
        );
        assert!(crate::graph::without_visual_offer("Draw the forces first. Then add them.").is_none());
        assert!(crate::graph::without_visual_offer("If you want to graph it by hand, start at (0, -2).").is_none());
        // Words that stand in for the graph drawn beside them go (robot r068, 2026-11-09).
        let kept = crate::graph::without_visual_offer(
            "Para explicar la oferta y la demanda en un gráfico, te describiré cómo se representa y qué significa cada curva.\n\nEl eje vertical es el **Precio**.\n\n**Ejemplo visual:**\n\nImagina un gráfico con el eje Y como Precio y el eje X como Cantidad. Dibujas una línea que baja (Demanda).\n\nSi necesitas que te ayude a dibujar un ejemplo específico, dímelo.",
        )
        .unwrap();
        assert_eq!(kept, "El eje vertical es el **Precio**.");
        // Imagining something that is no drawing stays, and so does a plain heading.
        assert!(crate::graph::without_visual_offer("Imagine a market with one seller. Prices rise.").is_none());
        assert!(crate::graph::without_visual_offer("**Example:**\n\nImagine you sell lemonade.").is_none());
        assert!(!answer_at_start("No hay nada que hacer").is_some());
        assert!(!answer_at_start("Si llueve, me quedo").is_some());
    }

    #[test]
    fn a_flow_card_keeps_real_steps_only() {
        let card = card_from_form(&json!({"title":"Water","cycle":true,"steps":["1. Evaporation","-> Condensation","condensation","→ Precipitation"," ","• Collection"]})).unwrap();
        assert_eq!(card["steps"], json!(["Evaporation", "Condensation", "Precipitation", "Collection"]));
        assert_eq!(card["cycle"], json!(true));
        let quoted = card_from_form(&json!({"title":"T","cycle":false,"steps":["Entrevistas","Oferta de Empleo (Formalización)','Aceptación de la Oferta","Step 4: Primer día"]})).unwrap();
        assert_eq!(quoted["steps"], json!(["Entrevistas", "Oferta de Empleo (Formalización)", "Aceptación de la Oferta", "Primer día"]));
        let chain = card_from_form(&json!({"title":"Water","cycle":true,"steps":["Evaporation -> Condensation → Rain"]})).unwrap();
        assert_eq!(chain["steps"], json!(["Evaporation", "Condensation", "Rain"]));
        assert!(card_from_form(&json!({"title":"","cycle":false,"steps":["A step","A step"]})).is_none());
    }

    #[test]
    fn steps_drawn_in_order_are_told_from_questions_about_them() {
        for asked in [
            "make a flowchart of how a bill becomes a law",
            "hazme un diagrama de flujo para hacer una tortilla",
            "draw me a diagram of the water cycle",
            "dibuja el ciclo de vida de una mariposa",
            "can you make a diagram of the steps of mitosis",
            "haz un esquema de las etapas de la fotosíntesis",
        ] {
            assert!(asks_for_a_flow(asked), "{asked}");
        }
        for not in [
            "what is the water cycle?",
            "explain the steps of mitosis",
            "draw me a diagram of an animal cell",
            "hazme un diagrama de un circuito en serie",
            "make a web page with a flowchart",
            "dibuja un perro",
            "what are flowcharts used for in programming?",
            "¿qué es un diagrama de flujo?",
        ] {
            assert!(!asks_for_a_flow(not), "{not}");
        }
    }
}
