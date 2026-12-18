//! Simple maths written as LaTeX, turned into plain text a card can show.
//!
//! Slides, quizzes and documents came out with "$\text{CO}_2$" and
//! "$\rightarrow$" in them (blind conversations, Bloc 2, 11-11): a slide and a
//! PowerPoint file show that as code. Inside $...$ the common pieces become
//! their characters (CO₂, →, x², ½, √x, ·, ×); anything else is left alone.

/// The text with its simple $...$ maths made plain, or None when nothing changed.
pub fn plain(text: &str) -> Option<String> {
    if !text.contains('$') && !text.contains("\\(") {
        return None;
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    let mut changed = false;
    loop {
        let (open, close, len) = match (rest.find('$'), rest.find("\\(")) {
            (Some(d), Some(p)) if p < d => (p, "\\)", 2),
            (Some(d), _) => (d, if rest[d..].starts_with("$$") { "$$" } else { "$" }, if rest[d..].starts_with("$$") { 2 } else { 1 }),
            (None, Some(p)) => (p, "\\)", 2),
            (None, None) => break,
        };
        let body_start = open + len;
        let Some(end) = rest[body_start..].find(close).map(|e| body_start + e) else { break };
        let body = &rest[body_start..end];
        // Money and other plain dollars ("$5 and $10") are not maths.
        if body.is_empty() || body.len() > 120 || (!body.contains('\\') && !body.contains('^') && !body.contains('_')) {
            out.push_str(&rest[..end]);
            rest = &rest[end..];
            continue;
        }
        out.push_str(&rest[..open]);
        out.push_str(&convert(body));
        changed = true;
        rest = &rest[end + close.len()..];
    }
    out.push_str(rest);
    changed.then_some(out)
}

/// "y = 2x + 1", "f(x)=x^2": an equals sign between two terms.
pub fn holds_an_equation(text: &str) -> bool {
    let term_before = |c: char| c.is_alphanumeric() || matches!(c, ')' | '}' | ']');
    let term_after = |c: char| c.is_alphanumeric() || matches!(c, '-' | '(' | '\\' | '√' | '−');
    text.match_indices('=').any(|(at, _)| {
        text[..at].trim_end().chars().next_back().is_some_and(term_before) && text[at + 1..].trim_start().chars().next().is_some_and(term_after)
    })
}

fn convert(body: &str) -> String {
    let mut s = body.trim().to_string();
    for (from, to) in [
        ("\\rightarrow", "→"), ("\\to", "→"), ("\\leftarrow", "←"), ("\\leftrightarrow", "↔"), ("\\Rightarrow", "⇒"), ("\\cdot", "·"),
        ("\\times", "×"), ("\\div", "÷"), ("\\pm", "±"), ("\\leq", "≤"), ("\\le", "≤"), ("\\geq", "≥"), ("\\ge", "≥"), ("\\neq", "≠"),
        ("\\approx", "≈"), ("\\infty", "∞"), ("\\pi", "π"), ("\\alpha", "α"), ("\\beta", "β"), ("\\gamma", "γ"), ("\\Delta", "Δ"),
        ("\\delta", "δ"), ("\\theta", "θ"), ("\\lambda", "λ"), ("\\mu", "μ"), ("\\sigma", "σ"), ("\\Omega", "Ω"), ("\\omega", "ω"),
        ("\\degree", "°"), ("^\\circ", "°"), ("\\%", "%"), ("\\,", " "), ("\\;", " "), ("\\quad", " "), ("\\left", ""), ("\\right", ""),
    ] {
        s = s.replace(from, to);
    }
    // \text{CO}, \mathrm{H}: the words inside.
    for command in ["\\text", "\\mathrm", "\\textbf", "\\mathbf", "\\textit", "\\operatorname"] {
        while let Some(at) = s.find(&format!("{command}{{")) {
            let inner_start = at + command.len() + 1;
            let Some(inner_end) = s[inner_start..].find('}').map(|e| inner_start + e) else { break };
            let inner = s[inner_start..inner_end].to_string();
            s.replace_range(at..=inner_end, &inner);
        }
    }
    // \frac{a}{b} -> a/b, \sqrt{x} -> √x
    while let Some(at) = s.find("\\frac{") {
        let a0 = at + 6;
        let Some(a1) = s[a0..].find('}').map(|e| a0 + e) else { break };
        if !s[a1 + 1..].starts_with('{') {
            break;
        }
        let b0 = a1 + 2;
        let Some(b1) = s[b0..].find('}').map(|e| b0 + e) else { break };
        let (a, b) = (s[a0..a1].to_string(), s[b0..b1].to_string());
        let pretty = match (a.as_str(), b.as_str()) {
            ("1", "2") => "½".to_string(),
            ("1", "4") => "¼".to_string(),
            ("3", "4") => "¾".to_string(),
            _ => format!("{a}/{b}"),
        };
        s.replace_range(at..=b1, &pretty);
    }
    while let Some(at) = s.find("\\sqrt{") {
        let x0 = at + 6;
        let Some(x1) = s[x0..].find('}').map(|e| x0 + e) else { break };
        let x = s[x0..x1].to_string();
        s.replace_range(at..=x1, &format!("√{x}"));
    }
    // Sub- and superscripts: _2, _{12}, ^2, ^{-1}.
    s = scripts(&s, '_', "₀₁₂₃₄₅₆₇₈₉", "₊₋");
    s = scripts(&s, '^', "⁰¹²³⁴⁵⁶⁷⁸⁹", "⁺⁻");
    // Whatever command is left keeps its name, without the backslash; braces go.
    s = s.replace('\\', "").replace(['{', '}'], "");
    s
}

fn scripts(s: &str, mark: char, digits: &str, signs: &str) -> String {
    let digits: Vec<char> = digits.chars().collect();
    let signs: Vec<char> = signs.chars().collect();
    let small = |c: char| match c {
        '0'..='9' => Some(digits[c as usize - '0' as usize]),
        '+' => Some(signs[0]),
        '-' => Some(signs[1]),
        _ => None,
    };
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == mark {
            if chars.get(i + 1) == Some(&'{') {
                if let Some(close) = chars[i + 2..].iter().position(|c| *c == '}') {
                    let inner: Vec<char> = chars[i + 2..i + 2 + close].to_vec();
                    if inner.iter().all(|c| small(*c).is_some()) {
                        out.extend(inner.iter().filter_map(|c| small(*c)));
                        i += close + 3;
                        continue;
                    }
                }
            } else if let Some(c) = chars.get(i + 1).and_then(|c| small(*c)) {
                out.push(c);
                i += 2;
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

/// Every string in a card (titles, bullets, questions, choices, fronts,
/// backs, markdown), made plain. True when anything changed.
pub fn plain_card(card: &mut serde_json::Value) -> bool {
    match card {
        serde_json::Value::String(text) => match plain(text) {
            Some(clean) => {
                *text = clean;
                true
            }
            None => false,
        },
        serde_json::Value::Array(items) => items.iter_mut().fold(false, |changed, item| plain_card(item) || changed),
        serde_json::Value::Object(map) => map.iter_mut().fold(false, |changed, (key, value)| {
            // A graph's formula is read by code as it is.
            if matches!(key.as_str(), "formula" | "expression" | "latex" | "equation") {
                changed
            } else {
                plain_card(value) || changed
            }
        }),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::plain;

    #[test]
    fn simple_maths_becomes_text() {
        assert_eq!(plain("Plants take in $\\text{CO}_2$ and water").as_deref(), Some("Plants take in CO₂ and water"));
        assert_eq!(plain("Sol $\\rightarrow$ planta $\\rightarrow$ conejo").as_deref(), Some("Sol → planta → conejo"));
        assert_eq!(plain("Area = $\\pi r^2$").as_deref(), Some("Area = π r²"));
        assert_eq!(plain("$\\frac{1}{2}$ of $\\sqrt{16}$").as_deref(), Some("½ of √16"));
        assert_eq!(plain("$H_{2}O$ boils at 100$^\\circ$C").as_deref(), Some("H₂O boils at 100°C"));
        assert_eq!(plain("$$6CO_2 + 6H_2O \\rightarrow C_6H_{12}O_6 + 6O_2$$").as_deref(), Some("6CO₂ + 6H₂O → C₆H₁₂O₆ + 6O₂"));
        // Money stays money.
        assert_eq!(plain("It costs $5 and $10."), None);
        assert_eq!(plain("No maths here."), None);
    }

    #[test]
    fn every_string_of_a_card() {
        let mut deck = serde_json::json!({"type":"slides","title":"$\\text{CO}_2$","slides":[{"title":"x","bullets":["a $\\rightarrow$ b"]}]});
        assert!(super::plain_card(&mut deck));
        assert_eq!(deck["title"], "CO₂");
        assert_eq!(deck["slides"][0]["bullets"][0], "a → b");
        let mut graph = serde_json::json!({"type":"graph","formula":"x^2"});
        assert!(!super::plain_card(&mut graph));
    }
}
