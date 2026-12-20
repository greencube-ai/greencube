//! Function graphs drawn by code. The engine names the functions and the
//! range; this reads each formula, works out the points, the visible y range
//! and where each curve crosses the x axis, and hands the screen lines to
//! draw. Small engines cannot draw (VGBench, SVGenius), but they can fill a
//! short form, and then the precision lives here, for any engine
//! (research: ~/reports/AI diagrams for students.md, 2026-10-16).

use serde_json::{json, Value};

/// A formula in x, read once: numbers, x, + - * / ^, brackets, and the
/// usual functions. Anything else is refused, never guessed.
#[derive(Debug, Clone)]
enum Expr {
    Number(f64),
    X,
    Neg(Box<Expr>),
    Binary(char, Box<Expr>, Box<Expr>),
    Call(Func, Box<Expr>),
}

#[derive(Debug, Clone, Copy)]
enum Func {
    Sin,
    Cos,
    Tan,
    Sqrt,
    Cbrt,
    Ln,
    Log10,
    Exp,
    Abs,
}

impl Expr {
    fn at(&self, x: f64) -> f64 {
        match self {
            Expr::Number(n) => *n,
            Expr::X => x,
            Expr::Neg(e) => -e.at(x),
            Expr::Binary(op, a, b) => {
                let (a, b) = (a.at(x), b.at(x));
                match op {
                    '+' => a + b,
                    '-' => a - b,
                    '*' => a * b,
                    '/' => a / b,
                    _ => a.powf(b),
                }
            }
            Expr::Call(f, e) => {
                let v = e.at(x);
                match f {
                    Func::Sin => v.sin(),
                    Func::Cos => v.cos(),
                    Func::Tan => v.tan(),
                    Func::Sqrt => v.sqrt(),
                    Func::Cbrt => v.cbrt(),
                    Func::Ln => v.ln(),
                    Func::Log10 => v.log10(),
                    Func::Exp => v.exp(),
                    Func::Abs => v.abs(),
                }
            }
        }
    }

    fn uses_x(&self) -> bool {
        match self {
            Expr::X => true,
            Expr::Number(_) => false,
            Expr::Neg(e) | Expr::Call(_, e) => e.uses_x(),
            Expr::Binary(_, a, b) => a.uses_x() || b.uses_x(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Token {
    Number(f64),
    Name(String),
    Op(char),
    Open,
    Close,
}

fn tokens(text: &str) -> Option<Vec<Token>> {
    let mut out = Vec::new();
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        match c {
            ' ' => i += 1,
            '0'..='9' | '.' => {
                let start = i;
                while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '.') {
                    i += 1;
                }
                out.push(Token::Number(chars[start..i].iter().collect::<String>().parse().ok()?));
            }
            'a'..='z' | 'A'..='Z' | 'π' => {
                if c == 'π' {
                    out.push(Token::Name("pi".into()));
                    i += 1;
                    continue;
                }
                let start = i;
                while i < chars.len() && chars[i].is_ascii_alphabetic() {
                    i += 1;
                }
                out.push(Token::Name(chars[start..i].iter().collect::<String>().to_lowercase()));
            }
            '+' | '-' | '*' | '/' | '^' => {
                out.push(Token::Op(c));
                i += 1;
            }
            '·' | '×' => {
                out.push(Token::Op('*'));
                i += 1;
            }
            '−' => {
                out.push(Token::Op('-'));
                i += 1;
            }
            '²' | '³' => {
                out.push(Token::Op('^'));
                out.push(Token::Number(if c == '²' { 2.0 } else { 3.0 }));
                i += 1;
            }
            '(' | '[' => {
                out.push(Token::Open);
                i += 1;
            }
            ')' | ']' => {
                out.push(Token::Close);
                i += 1;
            }
            _ => return None,
        }
    }
    // "2x", "3(x+1)", "x(x-2)", ")(" mean multiplication.
    let mut joined = Vec::with_capacity(out.len());
    for token in out {
        let starts_value = matches!(token, Token::Number(_) | Token::Name(_) | Token::Open);
        let ends_value = matches!(joined.last(), Some(Token::Number(_) | Token::Close))
            || matches!(joined.last(), Some(Token::Name(n)) if n == "x" || n == "pi" || n == "e");
        if starts_value && ends_value {
            joined.push(Token::Op('*'));
        }
        joined.push(token);
    }
    Some(joined)
}

struct Parser {
    tokens: Vec<Token>,
    at: usize,
}

impl Parser {
    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.at)
    }

    fn next(&mut self) -> Option<Token> {
        let token = self.tokens.get(self.at).cloned();
        self.at += 1;
        token
    }

    // sum := product (('+'|'-') product)*
    fn sum(&mut self) -> Option<Expr> {
        let mut left = self.product()?;
        while let Some(Token::Op(op @ ('+' | '-'))) = self.peek().cloned() {
            self.at += 1;
            left = Expr::Binary(op, Box::new(left), Box::new(self.product()?));
        }
        Some(left)
    }

    // product := unary (('*'|'/') unary)*
    fn product(&mut self) -> Option<Expr> {
        let mut left = self.unary()?;
        while let Some(Token::Op(op @ ('*' | '/'))) = self.peek().cloned() {
            self.at += 1;
            left = Expr::Binary(op, Box::new(left), Box::new(self.unary()?));
        }
        Some(left)
    }

    // unary := '-' unary | power   ("-x^2" is -(x^2))
    fn unary(&mut self) -> Option<Expr> {
        match self.peek() {
            Some(Token::Op('-')) => {
                self.at += 1;
                Some(Expr::Neg(Box::new(self.unary()?)))
            }
            Some(Token::Op('+')) => {
                self.at += 1;
                self.unary()
            }
            _ => self.power(),
        }
    }

    // power := atom ('^' unary)?   (right-associative)
    fn power(&mut self) -> Option<Expr> {
        let base = self.atom()?;
        if let Some(Token::Op('^')) = self.peek() {
            self.at += 1;
            return Some(Expr::Binary('^', Box::new(base), Box::new(self.unary()?)));
        }
        Some(base)
    }

    fn atom(&mut self) -> Option<Expr> {
        match self.next()? {
            Token::Number(n) => Some(Expr::Number(n)),
            Token::Open => {
                let inner = self.sum()?;
                (self.next()? == Token::Close).then_some(inner)
            }
            Token::Name(name) => {
                let func = match name.as_str() {
                    "x" => return Some(Expr::X),
                    "pi" => return Some(Expr::Number(std::f64::consts::PI)),
                    "e" => return Some(Expr::Number(std::f64::consts::E)),
                    "sin" | "sen" => Func::Sin,
                    "cos" => Func::Cos,
                    "tan" | "tg" => Func::Tan,
                    "sqrt" | "raiz" => Func::Sqrt,
                    "cbrt" => Func::Cbrt,
                    "ln" => Func::Ln,
                    "log" => Func::Log10,
                    "exp" => Func::Exp,
                    "abs" => Func::Abs,
                    _ => return None,
                };
                // "sin x" as well as "sin(x)".
                let argument = if self.peek() == Some(&Token::Open) { self.atom()? } else { self.power()? };
                Some(Expr::Call(func, Box::new(argument)))
            }
            _ => None,
        }
    }
}

/// "|x-2|" as "abs(x-2)": bars in pairs, the first opens and the second closes.
fn with_abs_written_out(text: &str) -> String {
    let mut open = false;
    text.chars()
        .map(|c| {
            if matches!(c, '|' | '∣') {
                open = !open;
                if open { "abs(".to_string() } else { ")".to_string() }
            } else {
                c.to_string()
            }
        })
        .collect()
}

/// A group in braces starting at `at` (the "{"): its inside, converted, and
/// where it ends. None when it never closes.
fn brace_group(chars: &[char], at: usize) -> Option<(String, usize)> {
    if chars.get(at) != Some(&'{') {
        return None;
    }
    let mut depth = 0;
    for (i, c) in chars.iter().enumerate().skip(at) {
        match c {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    let inside: String = chars[at + 1..i].iter().collect();
                    return Some((plain_maths(&inside)?, i + 1));
                }
            }
            _ => {}
        }
    }
    None
}

/// A part in brackets unless it is one number or x: "(x - 2)", "3".
fn wrapped(inside: &str) -> String {
    let inside = inside.trim();
    if inside == "x" || (!inside.is_empty() && inside.chars().all(|c| c.is_ascii_digit() || c == '.')) {
        inside.to_string()
    } else {
        format!("({inside})")
    }
}

/// Maths as engines and textbooks write it, in the reader's own words:
/// "\sqrt{x - 5}" is "sqrt(x - 5)", "\frac{x + 1}{x - 2}" "(x + 1)/(x - 2)",
/// "x^{4}" "x^4", "√x" "sqrt(x)", "∛x" "cbrt(x)", "x⁴" "x^4". A radical
/// function written in LaTeX was never drawn: 2 of 10 radical and 4 of 8
/// rational forms read (Hector, 2026-11-06). None when a command is not one
/// it knows, or a brace never closes: never guessed.
fn plain_maths(text: &str) -> Option<String> {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    // One thing after a root sign with no brackets: "√x", "√2", "∛27".
    let atom_after = |i: usize| -> (String, usize) {
        let mut j = i;
        while chars.get(j) == Some(&' ') {
            j += 1;
        }
        let start = j;
        if chars.get(j).is_some_and(|c| c.is_ascii_digit() || *c == '.') {
            while chars.get(j).is_some_and(|c| c.is_ascii_digit() || *c == '.') {
                j += 1;
            }
        } else if chars.get(j).is_some_and(|c| c.is_ascii_alphabetic()) {
            j += 1;
        }
        (chars[start..j].iter().collect(), j)
    };
    while i < chars.len() {
        let c = chars[i];
        match c {
            '\\' => {
                let start = i + 1;
                let mut j = start;
                while chars.get(j).is_some_and(|c| c.is_ascii_alphabetic()) {
                    j += 1;
                }
                let name: String = chars[start..j].iter().collect();
                if name.is_empty() {
                    // "\,", "\;", "\ ", "\!" are spaces; "\(" "\)" "\[" "\]" mark maths.
                    match chars.get(start) {
                        Some(',' | ';' | ':' | '!' | ' ' | '(' | ')' | '[' | ']') => out.push(' '),
                        Some('{') => out.push('('),
                        Some('}') => out.push(')'),
                        Some('|') => out.push('|'),
                        _ => return None,
                    }
                    i = start + 1;
                    continue;
                }
                i = j;
                match name.as_str() {
                    "sqrt" => {
                        while chars.get(i) == Some(&' ') {
                            i += 1;
                        }
                        let mut index = String::from("2");
                        if chars.get(i) == Some(&'[') {
                            let close = chars[i..].iter().position(|c| *c == ']')? + i;
                            index = chars[i + 1..close].iter().collect::<String>().trim().to_string();
                            i = close + 1;
                            while chars.get(i) == Some(&' ') {
                                i += 1;
                            }
                        }
                        let (inside, next) = match brace_group(&chars, i) {
                            Some(group) => group,
                            None => {
                                let (atom, next) = atom_after(i);
                                if atom.is_empty() {
                                    return None;
                                }
                                (atom, next)
                            }
                        };
                        i = next;
                        match index.as_str() {
                            "2" => out.push_str(&format!(" sqrt({inside})")),
                            "3" => out.push_str(&format!(" cbrt({inside})")),
                            n if n.parse::<f64>().is_ok() => out.push_str(&format!("({inside})^(1/{n})")),
                            _ => return None,
                        }
                    }
                    "frac" | "dfrac" | "tfrac" => {
                        while chars.get(i) == Some(&' ') {
                            i += 1;
                        }
                        let part = |i: &mut usize| -> Option<String> {
                            while chars.get(*i) == Some(&' ') {
                                *i += 1;
                            }
                            if let Some((inside, next)) = brace_group(&chars, *i) {
                                *i = next;
                                return Some(inside);
                            }
                            // "\frac12": one character each.
                            let c = *chars.get(*i).filter(|c| c.is_ascii_alphanumeric())?;
                            *i += 1;
                            Some(c.to_string())
                        };
                        let top = part(&mut i)?;
                        let bottom = part(&mut i)?;
                        let fraction = format!("{}/{}", wrapped(&top), wrapped(&bottom));
                        if out.trim_end().ends_with('^') {
                            out.push_str(&format!("({fraction})"));
                        } else {
                            out.push_str(&fraction);
                        }
                    }
                    "cdot" | "times" | "ast" => out.push('*'),
                    "div" => out.push('/'),
                    "left" | "right" | "big" | "Big" | "bigl" | "bigr" | "Bigl" | "Bigr" => {
                        // "\left." is no bracket at all.
                        if chars.get(i) == Some(&'.') {
                            i += 1;
                        }
                    }
                    "pi" => out.push_str(" pi "),
                    "sin" | "cos" | "tan" | "ln" | "log" | "exp" | "sen" | "tg" => {
                        out.push(' ');
                        out.push_str(&name);
                        out.push(' ');
                    }
                    "operatorname" | "mathrm" | "text" | "mathit" => {
                        let (inside, next) = brace_group(&chars, i)?;
                        i = next;
                        out.push(' ');
                        out.push_str(&inside);
                        out.push(' ');
                    }
                    "quad" | "qquad" => out.push(' '),
                    "mid" | "vert" | "lvert" | "rvert" => out.push('|'),
                    _ => return None,
                }
            }
            '{' => {
                let (inside, next) = brace_group(&chars, i)?;
                i = next;
                out.push_str(&wrapped(&inside));
            }
            '}' => return None,
            '$' => {
                out.push(' ');
                i += 1;
            }
            '√' | '∛' => {
                let name = if c == '√' { "sqrt" } else { "cbrt" };
                let mut j = i + 1;
                while chars.get(j) == Some(&' ') {
                    j += 1;
                }
                if chars.get(j) == Some(&'{') {
                    let (inside, next) = brace_group(&chars, j)?;
                    out.push_str(&format!(" {name}({inside})"));
                    i = next;
                } else if chars.get(j) == Some(&'(') {
                    // The bracket that follows is its argument.
                    out.push_str(&format!(" {name}"));
                    i = j;
                } else {
                    let (atom, next) = atom_after(j);
                    if atom.is_empty() {
                        return None;
                    }
                    out.push_str(&format!(" {name}({atom})"));
                    i = next;
                }
            }
            '⁰' | '¹' | '²' | '³' | '⁴' | '⁵' | '⁶' | '⁷' | '⁸' | '⁹' => {
                out.push('^');
                while let Some(d) = chars.get(i).and_then(|c| "⁰¹²³⁴⁵⁶⁷⁸⁹".chars().position(|s| s == *c)) {
                    out.push(char::from(b'0' + d as u8));
                    i += 1;
                }
            }
            '–' | '−' => {
                out.push('-');
                i += 1;
            }
            '⋅' | '∙' | '·' | '×' => {
                out.push('*');
                i += 1;
            }
            '÷' => {
                out.push('/');
                i += 1;
            }
            other => {
                out.push(other);
                i += 1;
            }
        }
    }
    Some(out)
}

/// How a formula is shown on the graph: "sqrt(x - 5)" as "√(x - 5)", "2*x" as
/// "2·x". It reads back to the same formula.
fn pretty_formula(plain: &str) -> String {
    let squeezed = plain.split_whitespace().collect::<Vec<_>>().join(" ");
    squeezed.replace("cbrt", "∛").replace("sqrt", "√").replace(" pi ", " π ").replace('*', "·").replace("( ", "(").replace(" )", ")").trim().to_string()
}

/// A formula and the name an engine wrote beside it: "Linear: y = 2x + 1", "y = 2^x
/// (exponential)", "y = x^2 - quadratic". Asked what linear, quadratic and exponential
/// functions look like, Cube 4B labelled all three and nothing was drawn (robot hunt,
/// 13 Nov). A bracket with maths in it ("(x)", "(2)^x") is no name.
fn without_label(text: &str) -> (String, Option<String>) {
    let mut body = text.trim().to_string();
    let mut label = None;
    let wordy = |t: &str| {
        let t = t.trim();
        t.chars().filter(|c| c.is_alphabetic()).count() >= 3 && t.chars().all(|c| c.is_alphabetic() || c == ' ' || c == '-')
    };
    if let Some((left, right)) = body.split_once(':') {
        if wordy(left) && !right.trim().is_empty() {
            label = Some(left.trim().to_string());
            body = right.trim().to_string();
        }
    }
    if body.ends_with(')') {
        if let Some(open) = body.rfind('(') {
            let inside = body[open + 1..body.len() - 1].to_string();
            if wordy(&inside) && open > 0 {
                label.get_or_insert_with(|| inside.trim().to_string());
                body = body[..open].trim().to_string();
            }
        }
    }
    for dash in [" - ", " \u{2013} ", " \u{2014} "] {
        let split = body.rsplit_once(dash).map(|(l, r)| (l.to_string(), r.to_string()));
        if let Some((left, right)) = split {
            if wordy(&right) && left.contains(['x', '=']) {
                label.get_or_insert_with(|| right.trim().to_string());
                body = left.trim().to_string();
            }
        }
    }
    (body, label)
}

/// A formula as written by a person or an engine: "x^2 - 4x + 3",
/// "y = 2sin(x)", "f(x) = e^x". None when any part of it is not maths.
fn read_formula(text: &str) -> Option<Expr> {
    let mut body = text.trim();
    // "y =", "f(x) =", "g(x)="
    if let Some((left, right)) = body.split_once('=') {
        let left = left.trim().to_lowercase();
        if left == "y" || (left.len() <= 5 && left.ends_with("(x)")) {
            body = right.trim();
        } else {
            return None;
        }
    }
    // Long text is no formula; checked before reading, as braces nest one call
    // deep each (review, 2026-11-07).
    if body.len() > 240 {
        return None;
    }
    let body = plain_maths(body)?;
    let body = body.trim();
    if body.is_empty() || body.len() > 80 {
        return None;
    }
    let body = with_abs_written_out(body);
    let mut parser = Parser { tokens: tokens(&body)?, at: 0 };
    let expr = parser.sum()?;
    (parser.at == parser.tokens.len()).then_some(expr)
}

/// A general form with numbers put in for its letters: asked what linear,
/// quadratic and exponential functions look like, E4B filled the form with
/// "mx + b"-like formulas and nothing was drawn (robot, 2026-10-29). "mx + b"
/// becomes "2*x + 1", "ab^x" "1*2^x" (a base is 2, so the curve grows); None
/// when a word is not one of those letters. Only tried when the formula
/// itself does not read.
fn with_example_numbers(text: &str) -> Option<String> {
    const EXAMPLE: &[(char, &str)] = &[('m', "2"), ('k', "2"), ('n', "2"), ('a', "1"), ('b', "1"), ('c', "1"), ('d', "1"), ('h', "1"), ('p', "1"), ('q', "1")];
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    let mut changed = false;
    while i < chars.len() {
        if !chars[i].is_ascii_alphabetic() {
            out.push(chars[i]);
            i += 1;
            continue;
        }
        let start = i;
        while i < chars.len() && chars[i].is_ascii_alphabetic() {
            i += 1;
        }
        let run: String = chars[start..i].iter().collect::<String>().to_lowercase();
        if matches!(run.as_str(), "x" | "y" | "e" | "pi" | "sin" | "sen" | "cos" | "tan" | "tg" | "sqrt" | "raiz" | "ln" | "log" | "exp" | "abs" | "f") {
            out.push_str(&run);
            continue;
        }
        let (letters, then_x) = match run.strip_suffix('x') {
            Some(letters) if !letters.is_empty() => (letters, true),
            _ => (run.as_str(), false),
        };
        let base = !then_x && chars.get(i) == Some(&'^');
        let count = letters.chars().count();
        let mut parts = Vec::new();
        for (j, letter) in letters.chars().enumerate() {
            let (_, number) = EXAMPLE.iter().find(|(name, _)| *name == letter)?;
            parts.push(if base && j + 1 == count { "2" } else { number });
        }
        if then_x {
            parts.push("x");
        }
        if out.ends_with(|c: char| c.is_ascii_digit() || c == ')') {
            out.push('*');
        }
        out.push_str(&parts.join("*"));
        if chars.get(i) == Some(&'(') {
            out.push('*');
        }
        changed = true;
    }
    changed.then_some(out)
}

/// How a formula with numbers put in reads: "2*x + 1" as "2x + 1", "1*x^2"
/// as "x^2".
fn shown_formula(text: &str) -> String {
    let mut out = String::new();
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let after_number = i > 0 && (chars[i - 1].is_ascii_digit() || chars[i - 1] == '.');
        if chars[i] == '1' && chars.get(i + 1) == Some(&'*') && !after_number {
            i += 2;
            continue;
        }
        if chars[i] == '*' && matches!(chars.get(i + 1), Some('x') | Some('(')) {
            i += 1;
            continue;
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

/// The functions the person typed: "graph y = x^2 - 4x + 3 and show where…"
/// gives "y = x^2 - 4x + 3", "representa la recta y = -2x + 4 y dime…" gives
/// "y = -2x + 4" (that "y" is Spanish for "and"). The longest stretch after
/// "y =" or "f(x) =" that reads as maths in x. They win over the engine's form:
/// E2B filled forms the code could not read for both of those, and nothing
/// was drawn though the function was right there (robot, 2026-10-29).
pub fn functions_in(message: &str) -> Vec<String> {
    // The marks around maths are not maths: "$f(x) = \sqrt{x}$", "\(y = x^2\)".
    let message = &message.replace("\\(", " ").replace("\\)", " ").replace("\\[", " ").replace("\\]", " ").replace('$', " ");
    let mut found = Vec::new();
    for (at, _) in message.match_indices('=') {
        let left = message[..at].trim_end();
        // Past the separator, however many bytes it takes: a non-breaking
        // space is two, and "+ 1" sliced inside it (review, 2026-10-29).
        let after = |text: &str, i: usize| i + text[i..].chars().next().map_or(1, char::len_utf8);
        let name_start = left.rfind(|c: char| c.is_whitespace() || matches!(c, ',' | ':' | ';' | '(' )).map_or(0, |i| after(left, i));
        // "f(x)" keeps its bracket: look back past it.
        let name_start = if left.ends_with("(x)") {
            let head = &left[..left.len() - 3];
            head.rfind(char::is_whitespace).map_or(0, |i| after(head, i))
        } else {
            name_start
        };
        let name = &left[name_start..];
        let lower = crate::text_safe::lower(&name);
        if !(lower == "y" || (lower.len() <= 5 && lower.ends_with("(x)"))) {
            continue;
        }
        let words: Vec<&str> = message[at + 1..].split_whitespace().take(24).collect();
        for n in (1..=words.len()).rev() {
            let candidate = words[..n].join(" ");
            let candidate = candidate.trim_end_matches([',', '.', ';', '?', '!', ':']);
            if read_formula(candidate).is_some_and(|expr| expr.uses_x()) {
                // The maths goes on past what reads: "3x^4 \cdot (x - 1)" was read as
                // 3x^4, a different curve (2026-11-06). Nothing is drawn rather than
                // part of it.
                let ended = candidate.len() < words[..n].join(" ").len();
                if !ended && words.get(n).is_some_and(|next| maths_goes_on(next, words.get(n + 1).copied())) {
                    log::info!("[graph] not drawn: the formula goes on past what reads ({candidate} | {})", words[n]);
                    break;
                }
                let shown = plain_maths(candidate).map(|plain| pretty_formula(&plain)).unwrap_or_else(|| candidate.to_string());
                found.push(format!("{name} = {shown}"));
                break;
            }
        }
        if found.len() == 4 {
            break;
        }
    }
    if found.is_empty() {
        found.extend(formula_named(message));
    }
    found
}

/// Whether the word after a formula carries it on: an operator, a bracket
/// opening more maths, a number, x, a LaTeX command or a root sign. "and",
/// "y" (Spanish), "(the parabola)" and "g(x) = …" end it.
fn maths_goes_on(next: &str, after: Option<&str>) -> bool {
    let mathy = |w: &str| w.chars().any(|c| c.is_ascii_digit()) || w == "x" || w.contains(['^', '\\', '√', '∛']) || w.starts_with("x") && w.len() > 1 && !w.chars().nth(1).is_some_and(|c| c.is_ascii_alphabetic());
    if next.contains('=') || after.is_some_and(|w| w.starts_with('=')) {
        return false;
    }
    let mut chars = next.chars();
    let Some(first) = chars.next() else { return false };
    let rest: String = chars.collect();
    match first {
        '+' | '-' | '*' | '/' | '^' | '·' | '×' | '−' | '⋅' | '÷' => {
            if rest.is_empty() { after.is_some_and(mathy) } else { true }
        }
        '\\' | '√' | '∛' => true,
        '(' | '[' | '{' => rest.chars().next().is_some_and(|c| c.is_ascii_digit() || matches!(c, 'x' | '-' | '(' | '\\')),
        c if c.is_ascii_digit() || "∫∑∏∞±".contains(c) => true,
        _ => next == "x",
    }
}

/// A graph that helps, asked for or not: the function the person typed in a question
/// about it ("tengo examen mañana y no entiendo f(x) = x^2 - 4x + 3"), or, when they
/// asked about functions without one, the example the answer worked with. Drawn by
/// code from the formula itself, so the engine spends nothing on it (Hector,
/// 2026-11-03). None when no formula reads whole: no wrong graph is ever shown.
pub fn function_to_show(message: &str, answer: &str) -> Option<Value> {
    let plain = crate::routing::normalize(message);
    let words: Vec<&str> = plain.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    let has = |list: &[&str]| words.iter().any(|w| list.contains(w));
    const MADE: &[&str] = &["web", "webpage", "website", "html", "app", "pagina", "codigo", "code", "python", "javascript", "excel", "matplotlib", "program", "programa"];
    if has(MADE) {
        return None;
    }
    // A sum to work out is not a curve to look at: "find the derivative of
    // √(2x + 1)" is answered by working, and a graph beside it is noise. Its
    // shape, domain, range or vertex is about the curve, and gets it.
    const WORK_OUT: &[&str] = &[
        "derivative", "derivada", "derive", "deriva", "differentiate", "integral", "integrate", "integra", "simplify", "simplifica", "factor", "factorise", "factorize", "factoriza", "expand",
        "desarrolla", "solve", "resuelve", "calculate", "calcula", "evaluate", "evalua", "limit", "limite",
    ];
    const ABOUT_THE_CURVE: &[&str] = &[
        "graph", "graphs", "plot", "sketch", "grafica", "graficas", "shape", "forma", "domain", "dominio", "range", "recorrido", "rango", "vertex", "vertice", "asymptote", "asymptotes", "asintota",
        "asintotas", "intercept", "intercepts", "corte", "cortes", "increasing", "decreasing", "creciente", "decreciente", "maximum", "minimum", "maximo", "minimo", "behaviour", "behavior",
    ];
    let visual = matches!(crate::visual_intent::asked(message), crate::visual_intent::Visual::Diagram | crate::visual_intent::Visual::Drawing);
    if has(WORK_OUT) && !has(ABOUT_THE_CURVE) && !visual {
        return None;
    }
    if crate::forces::asked(message) && functions_in(message).is_empty() {
        return None;
    }
    let typed = functions_in(message);
    let functions = if !typed.is_empty() {
        typed
    } else {
        const ABOUT: &[&str] = &[
            "function", "functions", "funcion", "funciones", "parabola", "parabolas", "quadratic", "cuadratica", "cuadraticas", "linear", "lineal", "lineales", "exponential", "exponencial",
            "exponenciales", "logarithmic", "logaritmica", "logaritmicas", "slope", "pendiente", "vertex", "vertice", "intercept", "corte", "cortes", "domain", "dominio", "range", "recorrido",
            "asymptote", "asymptotes", "asintota", "asintotas", "polynomial", "polynomials", "polinomio", "polinomios", "polinomica", "polinomicas",
        ];
        if !has(ABOUT) {
            return None;
        }
        // Words with an everyday meaning are a function only beside some maths: "mi calle
        // tiene tanta pendiente que el coche patina" drew y = 2x + 1 (robot, 13 Nov).
        const EVERYDAY: &[&str] = &["slope", "pendiente", "intercept", "corte", "cortes", "domain", "dominio", "range", "recorrido", "vertex", "vertice"];
        const MATHS: &[&str] = &[
            "function", "functions", "funcion", "funciones", "line", "lines", "linea", "recta", "rectas", "graph", "graphs", "grafica", "graficas", "equation", "ecuacion",
            "gradient", "x", "y", "axis", "eje", "maths", "math", "matematicas", "mates", "algebra", "parabola", "quadratic", "cuadratica", "linear", "lineal", "polynomial",
            "exponential", "exponencial", "asymptote", "asintota", "plot", "coordinates", "coordenadas", "fonction", "droite", "funzione", "retta",
        ];
        if !words.iter().any(|w| ABOUT.contains(w) && !EVERYDAY.contains(w)) && !has(MATHS) {
            return None;
        }
        // The answer's maths, without the marks around it: "$f(x) = x^2 - 4x + 3$".
        let bare = answer.replace("\\(", " ").replace("\\)", " ").replace('$', " ").replace("\\cdot", "*").replace("\\,", "");
        let from_answer: Vec<String> = functions_in(&bare).into_iter().take(2).collect();
        if from_answer.is_empty() {
            // The answer wrote the general form ("f(x) = a·b^x") or its own letter
            // ("P(t) = 100·2^t"): the family's plainest member, as a textbook draws it
            // (robot, 2026-11-04).
            // Radical, rational and polynomial only as functions: "rational numbers",
            // "números racionales" and "dividing polynomials" draw nothing.
            let as_functions = has(&["function", "functions", "funcion", "funciones", "graph", "graphs", "grafica", "graficas", "domain", "dominio", "range", "recorrido", "asymptote", "asymptotes", "asintota", "asintotas", "end", "behaviour", "behavior", "comportamiento"]);
            const FUNCTION_FAMILIES: &[(&[&str], &str)] = &[
                (&["radical", "radicals", "radicales", "irracional", "irracionales", "sqrt"], "y = √x"),
                (&["rational", "racional", "racionales", "asymptote", "asymptotes", "asintota", "asintotas"], "y = (x + 1)/(x - 2)"),
                (&["quartic", "cuartica", "cuarticas"], "y = x^4 - 5x^2 + 4"),
                (&["quintic", "quintica", "quinticas"], "y = x^5 - 5x^3 + 4x"),
                (&["polynomial", "polynomials", "polinomio", "polinomios", "polinomica", "polinomicas"], "y = x^3 - 4x"),
            ];
            // About that family in the answer too: a pasted maths study guide naming "radical, rational and quadratic
            // functions" drew y = √x beside "which section would you like to start with?" (Hector, 0.1.53, 9 Dec).
            let answer_plain = crate::routing::normalize(answer);
            let answer_words: Vec<&str> = answer_plain.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
            // Only under pasted material (its "sketch graphs of..." asks nothing now): a short "funciones irracionales, dominio" is
            // about that family already.
            let pasted = words.len() > 60 || message.lines().filter(|line| !line.trim().is_empty()).count() >= 5;
            let in_answer = |family: &[&str]| !pasted || answer_words.iter().any(|w| family.contains(w));
            if as_functions {
                if let Some(family) = FUNCTION_FAMILIES.iter().find(|family| has(family.0) && in_answer(family.0)) {
                    let shown = family.1.to_string();
                    return card_from_form(&json!({ "type": "graph", "title": shown, "functions": [shown] }), false);
                }
            }
            const FAMILIES: &[(&[&str], &str)] = &[
                (&["exponential", "exponencial", "exponenciales"], "y = 2^x"),
                (&["logarithmic", "logaritmica", "logaritmicas", "logarithm", "logaritmo", "logaritmos"], "y = ln(x)"),
                (&["quadratic", "cuadratica", "cuadraticas", "parabola", "parabolas", "vertex", "vertice"], "y = x^2"),
                (&["cubic", "cubica", "cubicas"], "y = x^3"),
                (&["linear", "lineal", "lineales", "slope", "pendiente"], "y = 2x + 1"),
            ];
            FAMILIES.iter().find(|family| has(family.0) && in_answer(family.0)).map(|family| family.1.to_string()).into_iter().collect()
        } else {
            from_answer
        }
    };
    if functions.is_empty() {
        return None;
    }
    let title = functions.join(", ");
    card_from_form(&json!({ "type": "graph", "title": title, "functions": functions }), false)
}

/// A curve known by name, with no maths in the message: "show me a sigmoid curve",
/// "la curva de campana de Gauss". No engine could fill a form for these (robot,
/// 2026-11-01). A changed one is not this one: "skewed" stays with the engine.
fn curve_named(message: &str) -> Option<&'static str> {
    let plain = crate::routing::normalize(message);
    let words: Vec<&str> = plain.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    let has = |list: &[&str]| words.iter().any(|w| list.contains(w));
    if words.iter().any(|w| w.starts_with("skew") || w.starts_with("sesgad") || w.starts_with("asimetri") || w.starts_with("asymmetr")) {
        return None;
    }
    let a_curve = has(&["curve", "curves", "curva", "curvas"]);
    let bell = (a_curve && has(&["bell", "campana", "gauss", "normal"]))
        || has(&["gaussian", "gaussiana"])
        || (has(&["distribution", "distribucion"]) && has(&["normal"]));
    if bell {
        return Some("y = e^(-x^2/8)");
    }
    (has(&["sigmoid", "sigmoide"]) || (a_curve && has(&["logistic", "logistica"]))).then_some("y = 1/(1 + e^(-x))")
}

/// One formula named with no "y =": "the graph of 1/x", "la parábola de x al
/// cuadrado". E2B and E4B filled forms the code could not read for "e^x" and
/// nothing was drawn (robot, 2026-10-31). Only when it is the only maths in the
/// message: "of sin(x) and cos(x)" is two, and left to the form.
fn formula_named(message: &str) -> Option<String> {
    if let Some(formula) = curve_named(message) {
        return Some(formula.to_string());
    }
    let mut text = message.to_lowercase();
    for (said, written) in [
        ("raíz cuadrada de x", "sqrt(x)"), ("raiz cuadrada de x", "sqrt(x)"), ("raíz de x", "sqrt(x)"), ("raiz de x", "sqrt(x)"), ("square root of x", "sqrt(x)"),
        (" al cuadrado", "^2"), (" al cubo", "^3"), (" squared", "^2"), (" cubed", "^3"),
    ] {
        text = text.replace(said, written);
    }
    let words: Vec<&str> = text.split_whitespace().map(|w| w.trim_matches([',', '.', ';', '?', '!', ':'])).filter(|w| !w.is_empty()).collect();
    let mathy = |w: &str| w == "x" || w.contains(['^', '/', '(', '|', '∣']) || (w.contains('x') && w.chars().any(|c| c.is_ascii_digit()));
    const BEFORE: &[&str] = &["of", "de", "del", "graph", "plot", "grafica", "gráfica", "sketch", "dibuja", "draw"];
    for (i, word) in words.iter().enumerate() {
        if !BEFORE.contains(word) {
            continue;
        }
        let rest = &words[i + 1..];
        for n in (1..=rest.len().min(8)).rev() {
            let candidate = rest[..n].join(" ");
            if read_formula(&candidate).is_some_and(|expr| expr.uses_x()) {
                let inside = rest[..n].iter().filter(|w| mathy(w)).count();
                let all = words.iter().filter(|w| mathy(w)).count();
                return (inside == all).then(|| format!("y = {candidate}"));
            }
        }
    }
    None
}

/// A range end the engine wrote: "0", "-3.5", "2pi", "2π".
fn read_bound(text: &str) -> Option<f64> {
    let expr = read_formula(text)?;
    if expr.uses_x() {
        return None;
    }
    Some(expr.at(0.0)).filter(|v| v.is_finite())
}

const SAMPLES: usize = 240;

fn rounded(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

/// Where something worth seeing happens on [from, to]: the x of every zero,
/// turning point and crossing of two curves, found by a fine scan and
/// narrowed down. Used to choose the range and to mark the points.
fn interesting_xs(exprs: &[Expr], from: f64, to: f64, samples: usize) -> (Vec<(usize, f64)>, Vec<(usize, f64)>, Vec<(usize, usize, f64)>) {
    let step = (to - from) / samples as f64;
    let xs: Vec<f64> = (0..=samples).map(|i| from + step * i as f64).collect();
    let narrow = |f: &dyn Fn(f64) -> f64, mut a: f64, mut b: f64| {
        for _ in 0..60 {
            let m = (a + b) / 2.0;
            if f(a) * f(m) <= 0.0 { b = m } else { a = m }
        }
        (a + b) / 2.0
    };
    let sign_changes = |f: &dyn Fn(f64) -> f64| -> Vec<f64> {
        let mut found: Vec<f64> = Vec::new();
        for pair in xs.windows(2) {
            let (y0, y1) = (f(pair[0]), f(pair[1]));
            if !(y0.is_finite() && y1.is_finite()) || (y0 - y1).abs() > 1e3 {
                continue;
            }
            let x = if y0 == 0.0 {
                pair[0]
            } else if y0 * y1 < 0.0 {
                narrow(f, pair[0], pair[1])
            } else {
                continue;
            };
            if found.last().is_none_or(|last| (x - last).abs() > step) {
                found.push(x);
            }
        }
        found
    };
    let mut zeros = Vec::new();
    let mut turns = Vec::new();
    for (i, expr) in exprs.iter().enumerate() {
        zeros.extend(sign_changes(&|x| expr.at(x)).into_iter().map(|x| (i, x)));
        let h = step / 4.0;
        turns.extend(sign_changes(&|x| expr.at(x + h) - expr.at(x - h)).into_iter().map(|x| (i, x)));
    }
    let mut crossings = Vec::new();
    for i in 0..exprs.len() {
        for j in i + 1..exprs.len() {
            let (a, b) = (&exprs[i], &exprs[j]);
            crossings.extend(sign_changes(&|x| a.at(x) - b.at(x)).into_iter().map(|x| (i, j, x)));
        }
    }
    (zeros, turns, crossings)
}

fn shown(v: f64) -> String {
    let v = if (v - v.round()).abs() < 1e-6 { v.round() } else { v };
    if v == v.round() { format!("{}", v as i64) } else { format!("{v:.2}").trim_end_matches('0').trim_end_matches('.').to_string() }
}

fn snapped(v: f64) -> f64 {
    if (v - v.round()).abs() < 1e-6 { v.round() } else { rounded(v) }
}

/// The card the screen draws, from the form the engine filled:
/// {"type":"graph","title":…,"functions":["…"],"from":"…","to":"…"}.
/// The range is the engine's only when the person named one ("between 0 and
/// 2π"); otherwise code frames what matters, zeros, turning points and where
/// the curves cross: E4B framed y = 2x - 3 and y = -x^2 + 4 on [-10, 0],
/// which hid the top of the parabola and one crossing (2026-10-29).
/// Functions that do not read are left out; None when none is left, or the
/// range does not make sense, so no wrong graph is ever shown.
pub fn card_from_form(form: &Value, range_named: bool) -> Option<Value> {
    let title = form.get("title").and_then(Value::as_str).unwrap_or("").trim().to_string();
    let bound = |key: &str| form.get(key).and_then(|v| v.as_str().map(str::to_string).or_else(|| v.as_f64().map(|n| n.to_string()))).and_then(|t| read_bound(&t));
    let (mut from, mut to) = (bound("from").unwrap_or(-10.0), bound("to").unwrap_or(10.0));
    if from > to {
        std::mem::swap(&mut from, &mut to);
    }
    let mut exprs = Vec::new();
    let mut labels = Vec::new();
    for labelled in form.get("functions")?.as_array()?.iter().filter_map(Value::as_str).take(4) {
        let (formula, name) = without_label(labelled);
        let written = formula.as_str();
        let (expr, written) = match read_formula(written) {
            Some(expr) => (expr, written.trim().to_string()),
            None => {
                let Some(filled) = with_example_numbers(written) else { continue };
                let Some(expr) = read_formula(&filled) else { continue };
                (expr, shown_formula(filled.trim()))
            }
        };
        // The same function twice is one curve: E2B's form for "find the roots and the
        // vertex" listed f(x) = x^2 - 5x + 6 twice (robot, 2026-11-04).
        if exprs.iter().any(|seen: &Expr| [-2.3, 0.7, 1.9, 3.1].iter().all(|x| (seen.at(*x) - expr.at(*x)).abs() < 1e-9)) {
            continue;
        }
        let written = if written.contains('=') { written } else { format!("y = {written}") };
        labels.push(match &name {
            Some(name) => format!("{written} ({})", name.to_lowercase()),
            None => written,
        });
        exprs.push(expr);
    }
    if exprs.is_empty() {
        return None;
    }
    if !range_named {
        let (zeros, turns, crossings) = interesting_xs(&exprs, -50.0, 50.0, 4000);
        let mut xs: Vec<f64> = zeros.iter().map(|(_, x)| *x).chain(turns.iter().map(|(_, x)| *x)).chain(crossings.iter().map(|(_, _, x)| *x)).collect();
        // Where a curve shoots off is worth seeing too, with room on both sides:
        // (x + 1)/(x - 2) was framed to end at x = 2, its asymptote.
        let wide_step = 100.0 / 4000.0;
        let mut poles: Vec<f64> = Vec::new();
        for e in &exprs {
            for k in 0..4000 {
                let x = -50.0 + wide_step * k as f64;
                if let Some(pole) = pole_between(e, (x, e.at(x)), (x + wide_step, e.at(x + wide_step))) {
                    if !poles.iter().any(|p| (p - pole).abs() < 2.0 * wide_step) {
                        poles.push(pole);
                    }
                }
            }
        }
        let has_poles = !poles.is_empty() && poles.len() <= 4;
        if has_poles {
            xs.extend(&poles);
        }
        // A wave has points of interest everywhere: keep the engine's frame.
        if (1..=12).contains(&xs.len()) {
            xs.push(0.0);
            let (low, high) = xs.iter().fold((f64::MAX, f64::MIN), |(lo, hi), x| (lo.min(*x), hi.max(*x)));
            let pad = ((high - low) * 0.3).max(if has_poles { 4.0 } else { 2.0 });
            (from, to) = ((low - pad).floor(), (high + pad).ceil());
        } else if xs.is_empty() && exprs.iter().any(|e| [-10.0, 10.0].iter().any(|x| e.at(*x).abs() > 200.0)) {
            // Nothing to frame it by, and it shoots off: y = 2^x on [-10, 10] was a flat
            // line and a wall (robot, 2026-11-04). Near the origin its shape shows.
            (from, to) = (-4.0, 4.0);
        }
    }
    // An engine's frame too wide to show anything, on a curve with nothing to
    // frame it by: "-1000000" to "10000000" for e^x left no picture (2026-10-31).
    if !range_named && to - from > 1000.0 {
        (from, to) = (-10.0, 10.0);
    }
    if !(to - from).is_finite() || to - from < 1e-6 || to - from > 1e6 {
        return None;
    }
    let (zeros, turns, crossings) = interesting_xs(&exprs, from, to, SAMPLES * 4);
    let step = (to - from) / SAMPLES as f64;
    let mut series = Vec::new();
    let mut ys: Vec<f64> = Vec::new();
    let mut kept = Vec::new();
    let mut poles: Vec<f64> = Vec::new();
    for (i, expr) in exprs.iter().enumerate() {
        let points: Vec<(f64, f64)> = (0..=SAMPLES).map(|k| from + step * k as f64).map(|x| (x, expr.at(x))).collect();
        let finite: Vec<f64> = points.iter().map(|(_, y)| *y).filter(|y| y.is_finite()).collect();
        // A root lives on part of the frame: √(x - 5) beside √(9 - x²) has values on
        // a fifth of it, and a rule of a quarter dropped it (Hector's chat, 2026-11-06).
        if finite.len() < SAMPLES / 10 {
            continue;
        }
        ys.extend(&finite);
        kept.push(i);
        // A curve that shoots off between two points is two branches: the line
        // breaks there, and the screen never joins them with a wall.
        let mut drawn = Vec::with_capacity(points.len() + 4);
        for (k, (x, y)) in points.iter().enumerate() {
            if k > 0 {
                if let Some(pole) = pole_between(expr, points[k - 1], (*x, *y)) {
                    drawn.push(Value::Null);
                    if !poles.iter().any(|p| (p - pole).abs() < step) {
                        poles.push(pole);
                    }
                }
            }
            drawn.push(if y.is_finite() { json!([rounded(*x), rounded(*y)]) } else { Value::Null });
        }
        series.push(json!({
            "label": labels[i],
            "points": drawn,
        }));
    }
    if series.is_empty() {
        return None;
    }
    // Marked: where each curve crosses the x axis, and where two curves meet.
    // Only a few of each, or a sine across ten periods would be all dots.
    let mut marks = Vec::new();
    for &i in &kept {
        let own: Vec<f64> = zeros.iter().filter(|(f, _)| *f == i).map(|(_, x)| *x).collect();
        if own.len() <= 6 {
            for x in own {
                marks.push(json!({ "x": snapped(x), "y": 0.0, "label": format!("({}, 0)", shown(x)) }));
            }
        }
    }
    // A straight line's y-intercept, the b of y = mx + b: "what does the slope mean in
    // y = 3x - 2" marked only (0.67, 0) (robot, 2026-11-04).
    for &i in &kept {
        let f = |x: f64| exprs[i].at(x);
        let straight = [(-1.0, 0.0, 1.0), (0.0, 1.0, 2.0)].iter().all(|(a, b, c)| (f(*a) - 2.0 * f(*b) + f(*c)).abs() < 1e-9);
        let y = f(0.0);
        if straight && y.is_finite() && y.abs() > 1e-9 && from < 0.0 && to > 0.0 {
            marks.push(json!({ "x": 0.0, "y": snapped(y), "label": format!("(0, {})", shown(y)) }));
        }
    }
    // And its turning points, the vertex of a parabola: "cómo sacar el vértice de f(x) =
    // x^2 - 6x + 5" got a graph with the roots marked and not the vertex (robot, 2026-11-04).
    for &i in &kept {
        let own: Vec<f64> = turns.iter().filter(|(f, _)| *f == i).map(|(_, x)| *x).collect();
        if own.len() <= 2 {
            let d = (to - from) / 400.0;
            for x in own {
                let (y, before, after) = (exprs[i].at(x), exprs[i].at(x - d), exprs[i].at(x + d));
                if y.is_finite() && before.is_finite() && after.is_finite() && (before - y) * (after - y) > 0.0 {
                    // Named, so the picture says which is which: Qwen's summary swapped the
                    // maximum and the minimum of x^3 - 12x beside a graph that showed them
                    // the right way round (robot, 2026-11-05). "max"/"min" read in both languages.
                    let kind = if before > y { "min" } else { "max" };
                    marks.push(json!({ "x": snapped(x), "y": snapped(y), "label": format!("{kind} ({}, {})", shown(x), shown(y)) }));
                }
            }
        }
    }
    for &i in &kept {
        for &j in &kept {
            let met: Vec<f64> = crossings.iter().filter(|(a, b, _)| *a == i && *b == j).map(|(_, _, x)| *x).collect();
            if met.len() <= 4 {
                for x in met {
                    let y = exprs[i].at(x);
                    if y.abs() > 1e-9 {
                        marks.push(json!({ "x": snapped(x), "y": snapped(y), "label": format!("({}, {})", shown(x), shown(y)) }));
                    }
                }
            }
        }
    }
    // One mark per point: y = x and y = x^2 both cross at (0, 0), and its
    // label printed twice on top of itself (Qwen, 2026-10-29).
    let mut seen: Vec<(f64, f64)> = Vec::new();
    marks.retain(|m| {
        let (x, y) = (m["x"].as_f64().unwrap_or(f64::NAN), m["y"].as_f64().unwrap_or(f64::NAN));
        let fresh = !seen.iter().any(|(sx, sy)| (sx - x).abs() < 1e-3 && (sy - y).abs() < 1e-3);
        if fresh {
            seen.push((x, y));
        }
        fresh
    });
    // The y range from the middle of the values, so a curve shooting off to
    // infinity (tan, 1/x) does not flatten the rest.
    ys.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let low = ys[ys.len() / 50];
    let high = ys[ys.len() - 1 - ys.len() / 50];
    let pad = ((high - low) * 0.1).max(0.5);
    let (mut y_from, mut y_to) = (low - pad, high + pad);
    // The points the answer is about decide the height when the curve's ends would
    // squash them: f(x) = x^3 - 3x ran from -40 to 40 and its maximum (-1, 2) and
    // minimum (1, -2) were a ripple on a flat line (graders, 2026-11-05). The curve
    // runs off the top and bottom, as in a textbook. Only with a maximum AND a
    // minimum: a parabola's one turning point is at the edge of its range already,
    // and framing x^2 - 1 on its marks cut its arms off at x = 1.4 (review, 2026-11-05).
    let mark_ys: Vec<f64> = marks.iter().filter_map(|m| m["y"].as_f64()).chain([0.0]).collect();
    let (mark_low, mark_high) = mark_ys.iter().fold((f64::MAX, f64::MIN), |(lo, hi), y| (lo.min(*y), hi.max(*y)));
    let around = ((mark_high - mark_low) * 0.6).max(1.0);
    let turns_of = |kind: &str| marks.iter().any(|m| m["label"].as_str().is_some_and(|l| l.starts_with(kind)));
    if !range_named && turns_of("max (") && turns_of("min (") && (mark_high - mark_low + 2.0 * around) * 3.0 < y_to - y_from {
        (y_from, y_to) = (mark_low - around, mark_high + around);
    }
    // Show the x axis when it is near.
    if y_from > 0.0 && y_from < (y_to - y_from) {
        y_from = -pad;
    }
    if y_to < 0.0 && -y_to < (y_to - y_from) {
        y_to = pad;
    }
    // Asymptotes, dashed, as a textbook draws them: where a curve shoots off
    // (x = 2 for 1/(x - 2)) and the height it settles at far out (y = 1 for
    // (x + 1)/(x - 2)). A wave settles nowhere, and many poles (tan) are left
    // to the breaks in the line.
    let mut asymptotes = Vec::new();
    if poles.len() <= 4 {
        for x in &poles {
            asymptotes.push(json!({ "x": snapped(*x), "label": format!("x = {}", shown(*x)) }));
        }
    }
    for &i in &kept {
        // A flat line is itself, not something a curve approaches: "y = 4" beside
        // "y = x^2" got a dashed "y = 4" on top of it (review, 2026-11-07).
        let flat = [from, (from + to) / 2.0, to, 1e6, -1e6].windows(2).all(|w| (exprs[i].at(w[0]) - exprs[i].at(w[1])).abs() < 1e-9);
        if flat {
            continue;
        }
        for far in [1e6, -1e6] {
            let (a, b) = (exprs[i].at(far), exprs[i].at(far * 10.0));
            if a.is_finite() && b.is_finite() && (a - b).abs() < 1e-4 * (1.0 + a.abs()) && a > y_from && a < y_to {
                let level = snapped(a);
                if !asymptotes.iter().any(|m| m["y"].as_f64().is_some_and(|y| (y - level).abs() < 1e-6)) {
                    asymptotes.push(json!({ "y": level, "label": format!("y = {}", shown(level)) }));
                }
            }
        }
    }
    Some(json!({
        "type": "graph",
        "title": if title.is_empty() { labels.join(", ") } else { title },
        "x": [rounded(from), rounded(to)],
        "y": [rounded(y_from), rounded(y_to)],
        "series": series,
        "marks": marks,
        "asymptotes": asymptotes,
    }))
}

/// Where a curve shoots off to infinity between two sampled points, if it
/// does: narrowed down to the x where it is largest, and only when it really
/// blows up there (a tall smooth peak does not).
fn pole_between(expr: &Expr, (x0, y0): (f64, f64), (x1, y1): (f64, f64)) -> Option<f64> {
    // Landed right on it: 1/(x - 2) at x = 2.
    if y1.is_infinite() {
        return Some(x1);
    }
    if !(y0.is_finite() && y1.is_finite()) {
        return None;
    }
    // The sign flips: a zero or a pole. Narrowed down to the flip, a pole is
    // huge on both sides of it and a zero is not. A sample landing near the pole
    // is huge itself, so the spike test below would miss it (1/(x - 2.37)).
    if y0 * y1 < 0.0 {
        let (mut a, mut b) = (x0, x1);
        for _ in 0..90 {
            let m = (a + b) / 2.0;
            let v = expr.at(m);
            if !v.is_finite() {
                return Some(m);
            }
            if (v < 0.0) == (y0 < 0.0) { a = m } else { b = m }
        }
        let (fa, fb) = (expr.at(a).abs(), expr.at(b).abs());
        return (fa.min(fb) > 1e6 || !fa.is_finite() || !fb.is_finite()).then_some((a + b) / 2.0);
    }
    let ends = y0.abs().max(y1.abs());
    let inside = (1..8).map(|k| x0 + (x1 - x0) * k as f64 / 8.0).map(|x| expr.at(x).abs()).fold(0.0_f64, |m, v| if v.is_finite() { m.max(v) } else { f64::INFINITY });
    if !(inside > 4.0 * ends.max(1.0)) {
        return None;
    }
    let (mut a, mut b) = (x0, x1);
    for _ in 0..80 {
        let (m1, m2) = (a + (b - a) / 3.0, b - (b - a) / 3.0);
        let (v1, v2) = (expr.at(m1).abs(), expr.at(m2).abs());
        let (v1, v2) = (if v1.is_finite() { v1 } else { f64::INFINITY }, if v2.is_finite() { v2 } else { f64::INFINITY });
        if v1 >= v2 { b = m2 } else { a = m1 }
    }
    let x = (a + b) / 2.0;
    let near = expr.at(x).abs();
    (!near.is_finite() || near > 1e6).then_some(x)
}

/// Parse an explicit x-range written by the user ("entre -4 y 4", "from 0 to 2π",
/// "on [-2.5, 2.5]", "between -2 and 6") so the graph never relies on the model to
/// copy bounds without clipping them.
pub fn named_range(message: &str) -> Option<(f64, f64)> {
    // 1. Explicit interval in square brackets: [-2, 2], [0, 2pi], [-π, π].
    let mut rest = message;
    while let Some(open) = rest.find('[') {
        let after = &rest[open + 1..];
        let Some(close) = after.find(']') else { break };
        let inside = &after[..close];
        if let Some((a_raw, b_raw)) = inside.split_once(',').or_else(|| inside.split_once(';')) {
            if let (Some(mut lo), Some(mut hi)) = (read_bound(a_raw.trim()), read_bound(b_raw.trim())) {
                if lo.is_finite() && hi.is_finite() && (hi - lo).abs() > 1e-9 {
                    if lo > hi {
                        std::mem::swap(&mut lo, &mut hi);
                    }
                    return Some((lo, hi));
                }
            }
        }
        rest = &after[close + 1..];
    }

    // 2. Cued numeric pair: "entre -4 y 4", "from 0 to 2π", "between -5 and 5", "de -2 a 2".
    let normalized = message.replace(['−', '–', '—'], "-");
    let tokens: Vec<String> = normalized
        .split(|c: char| !c.is_alphanumeric() && !matches!(c, '-' | '.' | 'π' | '/'))
        .filter(|w| !w.is_empty())
        .map(crate::routing::normalize)
        .collect();
    // Preserve π from the original split so read_bound sees it cleanly.
    let raw_tokens: Vec<&str> = normalized
        .split(|c: char| !c.is_alphanumeric() && !matches!(c, '-' | '.' | 'π' | '/'))
        .filter(|w| !w.is_empty())
        .collect();
    const CUES: &[&str] = &["from", "between", "entre", "desde", "interval", "intervalo", "domain", "dominio", "range", "rango", "en", "de"];
    const JOINERS: &[&str] = &["to", "and", "y", "a", "hasta", "et", "e", "bis", "tot"];
    for i in 0..tokens.len() {
        if !CUES.contains(&tokens[i].as_str()) {
            continue;
        }
        // Look up to 3 tokens after the cue for the lower bound (handles
        // "en el intervalo -2 a 2" and "from x = -3 to x = 3").
        for start in (i + 1)..(i + 4).min(raw_tokens.len()) {
            let Some(mut lo) = read_bound(raw_tokens[start]) else { continue };
            if start + 2 < raw_tokens.len() && JOINERS.contains(&tokens[start + 1].as_str()) {
                for hi_idx in (start + 2)..(start + 4).min(raw_tokens.len()) {
                    if let Some(mut hi) = read_bound(raw_tokens[hi_idx]) {
                        if lo.is_finite() && hi.is_finite() && (hi - lo).abs() > 1e-9 {
                            if lo > hi {
                                std::mem::swap(&mut lo, &mut hi);
                            }
                            return Some((lo, hi));
                        }
                    }
                }
            }
        }
    }
    None
}

/// Whether the person named the range themselves: "from 0 to 2π", "entre -3
/// y 3", "on [0, 10]". Then the engine's range is theirs and is kept.
pub fn names_a_range(message: &str) -> bool {
    if named_range(message).is_some() {
        return true;
    }
    let plain = crate::routing::normalize(message);
    let words: Vec<&str> = plain.split(|c: char| !c.is_alphanumeric() && c != '-' && c != '.').filter(|w| !w.is_empty()).collect();
    const CUES: &[&str] = &["from", "between", "entre", "desde", "interval", "intervalo", "domain", "dominio", "range", "rango"];
    let numberish = |w: &str| w.trim_start_matches('-').chars().next().is_some_and(|c| c.is_ascii_digit()) || w.contains("pi");
    let cue = words.iter().enumerate().any(|(i, w)| CUES.contains(w) && words[i + 1..].iter().take(3).any(|n| numberish(n)));
    cue || message.contains("π") || (message.contains('[') && message.contains(']'))
}

/// The grammar for the form: a title, one to four formulas from a closed set
/// of characters, and the range. Flat, as small engines fill flat forms
/// best (JSONSchemaBench).
pub const FORM_GRAMMAR: &str = r#"root ::= "{\"type\":\"graph\",\"title\":" title ",\"functions\":[" formula ("," formula){0,3} "],\"from\":" bound ",\"to\":" bound "}" "</greencube_artifact>"
title ::= "\"" [^"\\\n]{1,80} "\""
formula ::= "\"" [0-9xyfX=+*/^().| a-z-]{1,60} "\""
bound ::= "\"" [0-9pi.π-]{1,8} "\""
"#;

/// A message that asks to see a function drawn: "graph y = x^2 - 4x + 3",
/// "plot sin(x)", "hazme una gráfica de seno y coseno", "what do linear,
/// quadratic and exponential functions look like". Words for drawing alone
/// are not enough ("the plot of the novel", "dibuja un perro"): it needs a
/// function, a formula or a named curve too.
pub fn asks_for_a_graph(message: &str) -> bool {
    // Forces on a slope are arrows on a ramp, not y = mx + b: "draw the forces on a
    // sledge sliding down a snowy slope" drew y = 2x + 1 (robot, 2026-11-07).
    if crate::forces::asked(message) && functions_in(message).is_empty() {
        return false;
    }
    let plain = crate::routing::normalize(message);
    let words: Vec<&str> = plain.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    let has = |list: &[&str]| words.iter().any(|w| list.contains(w));
    const DRAW: &[&str] = &[
        "graph", "graphs", "plot", "sketch", "grafica", "graficas", "graficar", "grafico", "representa",
        "representar", "dibuja", "dibujame", "dibujalo", "dibujala", "dibujalos", "dibujalas", "dibujamelo", "dibujamela", "draw", "dibujar", "dibujo", "dibujada", "dibujado", "pinta", "pintas", "pintame", "pintar",
    ];
    const LOOK: &[&str] = &["look", "looks", "aspecto", "forma", "ve"];
    // No bare "sin", "tan" or "function": Spanish "sin" is "without", "tan"
    // is "so", and "explain its function" is biology ("dibuja un perro sin
    // cola", review 2026-10-29). Those count only written as maths.
    const CURVE: &[&str] = &[
        "parabola", "sine", "cosine", "tangent", "seno", "coseno", "tangente", "linear", "lineal", "quadratic",
        "cuadratica", "cubic", "cubica", "exponential", "exponencial", "logarithm", "logarithmic", "logaritmo",
        "logaritmica", "hyperbola", "hiperbola", "sqrt", "polynomial", "polinomio",
    ];
    let lower = crate::text_safe::lower(&message);
    let trig = ["sin(", "cos(", "tan(", "sin x", "cos x", "tan x", "sen(", "sen x"].iter().any(|t| lower.contains(t));
    // A page, an app or code that draws one is that thing, not a graph card.
    const MADE: &[&str] = &["web", "webpage", "website", "html", "app", "pagina", "codigo", "code", "python", "javascript", "excel", "matplotlib"];
    if has(MADE) {
        return false;
    }
    let formula = message.contains("y =")
        || message.contains("y=")
        || message.contains("f(x)")
        || message.contains("(x) =")
        || message.contains("(x)=")
        || message.contains("x^")
        || message.contains("x²")
        // x as the power: "2^x", "e^(x)".
        || message.contains("^x")
        || message.contains("^(x")
        // x under a number: "the graph of 1/x".
        || message.contains("/x")
        // "x al cuadrado", "x squared".
        || (words.contains(&"x") && has(&["cuadrado", "cubo", "squared", "cubed"]));
    // With maths beside them they are maths again: "graph the function 2x +
    // 3", "plot sin and cos on the same axes" (second review, 2026-10-29).
    let maths_near = message.chars().any(|c| c.is_ascii_digit()) || words.contains(&"x") || message.contains("(x)") || message.contains('=');
    let maths_words = has(&["function", "functions", "funcion", "funciones", "sin", "cos", "tan", "sen", "raiz", "curve", "curves", "curva", "curvas"]) && maths_near;
    let trig_pair = has(&["sin", "sen"]) && has(&["cos"]);
    let curve = has(CURVE) || formula || trig || maths_words || trig_pair || curve_named(message).is_some();
    let showing = has(&["show", "muestra", "muestrame", "ensena", "ensename"]);
    let shown_curve = has(&["curve", "curves", "curva", "curvas"]) && showing;
    // "muéstrame la parábola": a shape or a formula to see. Not work to do on it.
    const WORK: &[&str] = &[
        "solve", "resuelve", "resolver", "derive", "deriva", "derivada", "derivative", "simplify", "simplifica", "factor", "factoriza",
        "integral", "integrate", "calculate", "calcula", "how", "when", "cuando",
    ];
    let shown_shape = showing && !has(WORK) && (has(&["parabola", "hiperbola", "hyperbola"]) || formula);
    // "necesito una parábola que abra hacia abajo": the shape itself is what is
    // wanted, unless it is to be understood or worked on.
    let wanted_shape = has(&["necesito", "quiero", "dame", "need", "want", "give", "hazme", "haz", "make"])
        && has(&["parabola", "hiperbola", "hyperbola"])
        && !has(WORK)
        && !has(&["entender", "understand", "explica", "explain", "ecuacion", "equation", "formula"]);
    let drawn = has(DRAW)
        || words.iter().any(|w| crate::routing::draw_word(w) || w.starts_with("represent") || w.starts_with("grafi"))
        || shown_curve
        || shown_shape
        || wanted_shape
        || words.iter().any(|w| misspelt_graph(w));
    curve && (drawn || (has(LOOK) && has(&["what", "como", "que", "how"])))
}

/// "grpah", "grafca": one letter swapped or left out, as maths written beside
/// them leaves no other reading. Only ever asked with a formula in the message.
fn misspelt_graph(word: &str) -> bool {
    const WORDS: &[&str] = &["graph", "grafica", "grafico"];
    let letters: Vec<char> = word.chars().collect();
    WORDS.iter().any(|right| {
        let right: Vec<char> = right.chars().collect();
        let swapped = letters.len() == right.len()
            && (0..right.len() - 1).any(|i| {
                let mut other = right.clone();
                other.swap(i, i + 1);
                other == letters
            });
        let one_left_out = letters.len() + 1 == right.len()
            && (1..right.len()).any(|i| right[..i].iter().chain(&right[i + 1..]).copied().eq(letters.iter().copied()));
        swapped || one_left_out
    })
}

#[cfg(test)]
mod asked_tests {
    use super::asks_for_a_graph;

    #[test]
    fn a_graph_is_seen_in_other_words_and_typos() {
        assert!(asks_for_a_graph("can u grpah sin(x) from 0 to 2pi pls"));
        assert!(asks_for_a_graph("show me the curve of 1/x"));
        assert!(asks_for_a_graph("como se ve la funcion cos(x)?"));
        assert!(asks_for_a_graph("haz la grafca de f(x)=raiz de x"));
        assert!(!asks_for_a_graph("the learning curve of this course is steep"));
        assert!(!asks_for_a_graph("como se ve mejor mi perro"));
        assert!(!asks_for_a_graph("solve 2x + 3 = 7"));
        assert!(!asks_for_a_graph("what is the integral under the curve y=x^2 from 1 to 2"));
    }
}

/// A reply that opens by saying it cannot draw, with the graph card right
/// beside it: that sentence is no longer true, so it goes, and a "However,"
/// that leaned on it with it. E2B opened "Como modelo de lenguaje, no puedo
/// generar gráficos visuales directamente. Sin embargo, puedo describirte…"
/// above the graph (2026-10-29). Only the first sentence, and only when it
/// both says it cannot and names a picture.
pub fn without_cant_draw_opening(reply: &str) -> Option<String> {
    let body = reply.trim_start();
    let lead = reply.len() - body.len();
    let end = body.find(['.', '!', '\n']).map(|at| at + 1)?;
    let first = body[..end].to_lowercase();
    // "Puedo describirte cómo se vería, para que puedas dibujarlo": the same, politely.
    let cannot = ["no puedo", "can't", "cannot", "can not", "unable", "not able", "puedo describ", "can describe"].iter().any(|w| first.contains(w));
    let picture = ["gráfic", "grafic", "graph", "visual", "draw", "dibuj", "plot", "imag", "imág"].iter().any(|w| first.contains(w));
    if !(cannot && picture) || end > 220 {
        return None;
    }
    let mut rest = body[end..].trim_start();
    for lean in ["Sin embargo, ", "Sin embargo ", "However, ", "But ", "Pero ", "No entanto, ", "Contudo, ", "Cependant, ", "Toutefois, ", "Tuttavia, ", "Allerdings ", "Jedoch ", "No obstant això, ", "Tanmateix, "] {
        if let Some(after) = rest.strip_prefix(lean) {
            rest = after;
            break;
        }
    }
    let mut chars = rest.chars();
    let first_char = chars.next()?;
    Some(format!("{}{}{}", &reply[..lead], first_char.to_uppercase(), chars.as_str()))
}

/// An answer that opens on "However," with nothing before it: what it leaned against was taken out ("I can't draw
/// that. However, I can use simple text diagrams" above the bonding map, enemy set, m75, 6 Dec).
pub fn without_lean_opening(reply: &str) -> Option<String> {
    let body = reply.trim_start();
    let lead = reply.len() - body.len();
    // Portuguese, French, Italian, German too: "No entanto, posso descrever..." above the animal cell (m93 Cube 2B, 10 Dec).
    let rest = ["However, ", "However ", "Sin embargo, ", "Sin embargo ", "But ", "Pero ", "No obstant això, ", "No obstant, ", "Tanmateix, ", "That said, ", "Dicho esto, ",
        "No entanto, ", "Contudo, ", "Porém, ", "Cependant, ", "Toutefois, ", "Tuttavia, ", "Comunque, ", "Allerdings ", "Jedoch ", "Dennoch "]
        .iter()
        .find_map(|lean| body.strip_prefix(lean))?;
    let mut chars = rest.chars();
    let first = chars.next()?;
    Some(format!("{}{}{}", &reply[..lead], first.to_uppercase(), chars.as_str()))
}

/// A sentence offering to describe a picture, beside the drawing itself: "If you need a
/// visual representation, I can describe the key features of each stage" under the
/// mitosis flowchart; "I can describe the carbon cycle to you in detail, which you can
/// use to create your diagram" over the carbon cycle (robot, 2026-11-04).
pub fn without_visual_offer(reply: &str) -> Option<String> {
    let picture = |l: &str| ["visual", "diagram", "drawing", "dibujo", "dibujar", "draw", "esquema", "illustrat", "ilustra", "representation", "representaci", "gráfic", "grafic", "graph", "sketch", "boceto", "dibuix", "image", "imagen", "imatge", "imagem"].iter().any(|w| l.contains(w));
    let offer = |s: &str| {
        let l = s.to_lowercase();
        let has = |list: &[&str]| list.iter().any(|w| l.contains(w));
        // "If you want to graph it by hand, start at (0, -2)" is advice, not an offer.
        // "However, I can provide a detailed description ... so you can visualize or sketch it" above the DNA drawing
        // (replay of Hector's chats, m69 and m70 Cube 4B, 6 Dec).
        let offering = has(&["can describe", "could describe", "puedo describ", "podria describ", "podría describ", "you can use to create", "puedes usar para crear", "para que puedas dibuj", "so you can draw", "to create your", "para crear tu",
            "so you can visualiz", "so you can visualis", "so you can sketch", "so you can picture", "para que puedas visualiz", "para que puedas imagin", "perque puguis dibuix", "perquè puguis dibuix", "perque puguis visualitz", "perquè puguis visualitz"])
            || (has(&["if you need", "if you want", "if you'd like", "if you would like", "si necesitas", "si quieres", "si deseas", "si lo necesitas"])
                && has(&["i can", "i could", "puedo", "podria", "podría", "let me know", "avisame", "avísame", "tell me", "just ask", "dimelo", "dímelo", "pidemelo", "pídemelo"]))
            // Words standing in for the drawing that is there: "te describiré cómo se
            // representa", "I'll describe what the graph looks like" (robot r068, 2026-11-09).
            || has(&["te describiré", "te describire", "te voy a describir", "voy a describir", "i'll describe", "i will describe", "let me describe"])
            // Code offered in place of the drawing, or the drawing asked of them: "or I can write code that could generate
            // such an image", "Please provide the image you would like me to label" beside the heart and the eye (m93 2B).
            || has(&["write code", "escribir código", "escribir codigo", "escriure codi", "generate such an image", "programming language", "lenguaje de programación",
                "provide the image", "provide an image", "upload the image", "upload an image", "send me the image", "proporciona la imagen", "necesito una imagen", "necessito una imatge", "envíame la imagen"]);
        picture(&l) && offering && s.chars().count() <= 240
    };
    // A paragraph that asks the reader to picture the drawing: "Imagina un gráfico con
    // el eje Y como Precio…", with the graph itself right beside it (robot r068).
    let imagined = |line: &str| {
        let l = line.trim_start_matches(|c: char| !c.is_alphanumeric()).to_lowercase();
        // A short bold label first: "**Para dibujar:** Imagina un tubo largo" (n-m95-2B N11, 10 Dec).
        let l = match l.split_once(":**") {
            Some((label, rest)) if label.chars().count() <= 30 => rest.trim_start().to_string(),
            _ => l,
        };
        let first: String = l.split_inclusive(['.', '!', '?']).next().unwrap_or("").to_string();
        ["imagina ", "imagine ", "imaginate ", "imagínate ", "visualiza ", "visualize ", "picture a ", "piensa en un "].iter().any(|w| l.starts_with(w)) && picture(&first)
    };
    // A short label over such a paragraph ("**Ejemplo visual:**") goes with it.
    let label = |line: &str| {
        let t = line.trim();
        (t.starts_with("**") || t.starts_with('#')) && t.chars().count() <= 40 && picture(&t.to_lowercase())
    };
    let mut dropped = false;
    let mut lines: Vec<String> = Vec::new();
    for line in reply.lines() {
        if imagined(line) {
            dropped = true;
            while lines.last().is_some_and(|l| l.trim().is_empty()) {
                lines.pop();
            }
            if lines.last().is_some_and(|l| label(l)) {
                lines.pop();
            }
            continue;
        }
        let sentences = sentences_of(line);
        let kept: Vec<&str> = sentences.iter().copied().filter(|s| !offer(s)).collect();
        if kept.len() == sentences.len() {
            lines.push(line.to_string());
            continue;
        }
        dropped = true;
        let rest = kept.concat().trim().to_string();
        if !rest.is_empty() {
            lines.push(rest);
        }
    }
    if !dropped {
        return None;
    }
    let mut text = lines.join("\n");
    while text.contains("\n\n\n") {
        text = text.replace("\n\n\n", "\n\n");
    }
    // A first sentence gone leaves the blank line under it on top.
    Some(text.trim_end().trim_start_matches(['\n', '\r']).to_string())
}

/// A line's sentences, not broken at "e.g." or "i.e.": "If you would like me to write code (e.g., in Python...) to generate
/// a diagram, please let me know" was read as two halves and neither looked like an offer (m93 Cube 2B, 10 Dec).
fn sentences_of(line: &str) -> Vec<&str> {
    let lower = line.to_ascii_lowercase();
    let at = |s: usize, pat: &str| lower.get(s..s + pat.len()) == Some(pat);
    let mut out: Vec<&str> = Vec::new();
    let mut start = 0;
    for (i, c) in line.char_indices() {
        if !matches!(c, '.' | '!' | '?') {
            continue;
        }
        // Either dot of "e.g." or "i.e.".
        if ["e.g.", "i.e."].iter().any(|p| (i >= 1 && at(i - 1, p)) || (i >= 3 && at(i - 3, p))) {
            continue;
        }
        out.push(&line[start..i + 1]);
        start = i + 1;
    }
    if start < line.len() {
        out.push(&line[start..]);
    }
    out
}

/// The same when that sentence comes second: "El Quijote lo escribió Cervantes.
/// No puedo hacer dibujos, solo texto." (E2B, robot, 2026-11-02).
pub fn without_cant_draw_sentence(reply: &str) -> Option<String> {
    if let Some(kept) = without_cant_draw_opening(reply) {
        return Some(kept);
    }
    let end = reply.find(['.', '!', '\n']).map(|at| at + 1)?;
    let (first, rest) = reply.split_at(end);
    if rest.trim().is_empty() {
        return None;
    }
    match without_cant_draw_opening(rest) {
        Some(kept) => Some(format!("{first} {}", kept.trim_start())),
        None => {
            // Nothing left after the sentence: it goes alone.
            let body = rest.trim();
            let lower = crate::text_safe::lower(&body);
            let cannot = ["no puedo", "can't", "cannot", "unable"].iter().any(|w| lower.contains(w));
            let picture = ["dibuj", "draw", "imag", "picture"].iter().any(|w| lower.contains(w));
            (cannot && picture && !body[..body.len() - 1].contains(['.', '!', '\n'])).then(|| first.to_string())
        }
    }
}

/// A sentence anywhere that says it cannot draw, with the drawing right below it:
/// "Since I cannot draw an image, this description serves as the sketch." came
/// near the end of E2B's cubic, above its graph (robot, 2026-11-05). It needs a
/// picture word, so "we cannot draw conclusions" stays.
const CANNOT_DRAW: &[&str] = &[
    "cannot", "can't", "can not", "unable to", "i'm unable", "i am unable", "no puedo", "no es posible", "only generate text", "only produce text", "text-based",
    "solo puedo generar texto", "sólo puedo generar texto", "només puc", "no puc", "je ne peux pas", "je ne peux", "ne peut pas", "não posso", "non posso",
    "only text", "solo texto", "sólo texto", "i can only", "solo puedo", "sólo puedo", "don't have the ability to", "do not have the ability to",
    // "Als Textmodell kann ich keine Bilder zeichnen" above the plant cell (m93 Cube 2B, 10 Dec).
    "kann ich keine", "kann keine", "kann ich nicht", "não consigo", "non riesco", "non sono in grado", "je ne suis pas en mesure", "pas en mesure", "no soc capaç", "no sóc capaç",
    "ik kan geen", "kan geen",
];
const CANNOT_DRAW_PICTURE: &[&str] = &[
    "image", "picture", "visual", "graphic", "drawing", "diagram", "sketch", "illustration", "flowchart", "chart", "graph",
    "imagen", "imágen", "dibuj", "grafic", "gráfic", "diagrama", "esquema", "ilustraci", "flujograma",
    "dibuix", "dessin", "schéma", "schema", "diagramme", "graphique", "desenho", "disegno", "diagramma",
    "bild", "zeichn", "diagramm", "imagem", "immagin", "imatge", "grafiek", "teken",
];

/// The reply without a sentence saying it cannot colour or format the drawing, once
/// the app has coloured it ("como no puedo aplicar formato de color...").
pub fn without_cant_colour(reply: &str) -> Option<String> {
    let says_so = |sentence: &str| {
        let lower = crate::text_safe::lower(&sentence);
        CANNOT_DRAW.iter().any(|w| lower.contains(w))
            && ["color", "colour", "couleur", "cor ", "formato", "format"].iter().any(|w| lower.contains(w))
            && sentence.chars().count() <= 260
    };
    let sentences: Vec<&str> = reply.split_inclusive(['.', '!', '\n']).collect();
    let kept: String = sentences.iter().filter(|s| !says_so(s)).copied().collect();
    (kept.len() != reply.len()).then(|| kept.trim_start().to_string())
}

/// One sentence saying the engine cannot draw or show a picture ("Since I can only
/// generate text, I will describe the stages... so you can visualize them").
pub fn says_it_cannot_draw(sentence: &str) -> bool {
    let lower = crate::text_safe::lower(&sentence);
    sentence.chars().count() <= 260 && CANNOT_DRAW.iter().any(|w| lower.contains(w)) && CANNOT_DRAW_PICTURE.iter().any(|w| lower.contains(w))
}

pub fn without_cant_draw_anywhere(reply: &str) -> Option<String> {
    // "Since I can only generate text, I cannot provide a drawing" sat above the
    // volcano drawing of the first-try card (Hector, redesign build, 11-10).
    let says_so = |sentence: &str| says_it_cannot_draw(sentence) && sentence.chars().count() <= 220;
    let mut changed = false;
    let lines: Vec<String> = reply
        .split('\n')
        .map(|line| {
            if line.trim_start().starts_with(['|', '#', '`', '$']) {
                return line.to_string();
            }
            let sentences: Vec<&str> = line.split_inclusive(['.', '!']).collect();
            let kept: String = sentences.iter().filter(|s| !says_so(s)).copied().collect();
            if kept.len() != line.len() {
                changed = true;
                kept.trim().to_string()
            } else {
                line.to_string()
            }
        })
        .collect();
    if !changed {
        return None;
    }
    let mut text = lines.join("\n");
    while text.contains("\n\n\n") {
        text = text.replace("\n\n\n", "\n\n");
    }
    Some(text.trim_end().to_string())
}

/// A drawing made of text characters, with the real one right beside it:
/// Llama 3.2 drew a series circuit and a plant cell as boxes of "+---+" and
/// "| Lamp 1 |", which showed as broken table lines (robot, 2026-10-30).
/// Three or more lines in a row that are box edges, box rows or arrows go,
/// with a code fence around them. A Markdown table (it has a "|---|" row)
/// stays.
/// Code that plots the figure the app has just drawn, when the message asked for no code (enemy set E04, m81 Qwen).
pub fn without_plot_code(reply: &str, message: &str) -> Option<String> {
    let asked = format!(" {} ", crate::routing::normalize(message));
    const CODE: &[&str] = &[" code ", " codigo ", " codi ", " python ", " matplotlib ", " script ", " programa ", " program ", " r ", " excel ", " formula "];
    if CODE.iter().any(|w| asked.contains(w)) {
        return None;
    }
    const PLOTS: &[&str] = &["matplotlib", "plt.", "plotly", "seaborn", "ggplot", "pyplot"];
    let mut out: Vec<&str> = Vec::new();
    let mut lines = reply.lines().peekable();
    let mut changed = false;
    while let Some(line) = lines.next() {
        if !line.trim_start().starts_with("```") {
            out.push(line);
            continue;
        }
        let mut block = vec![line];
        let mut closed = false;
        for inner in lines.by_ref() {
            block.push(inner);
            if inner.trim_start().starts_with("```") {
                closed = true;
                break;
            }
        }
        let plots = block.iter().any(|l| PLOTS.iter().any(|p| l.contains(p)));
        if plots && (closed || block.len() > 3) {
            changed = true;
        } else {
            out.extend(block);
        }
    }
    changed.then(|| {
        let joined = out.join("\n");
        let mut tidy = joined.clone();
        while tidy.contains("\n\n\n") {
            tidy = tidy.replace("\n\n\n", "\n\n");
        }
        tidy
    })
}

pub fn without_text_drawing(reply: &str) -> Option<String> {
    let fenced = without_fenced_diagram(reply);
    without_drawn_lines(fenced.as_deref().unwrap_or(reply)).or(fenced)
}

/// A diagram the engine wrote as code or as text in a fence, with the real one beside
/// it: Qwen's mermaid ("graph TD", "style C fill:#9f9") and "[PUPA] | v [IMAGO]" sat
/// above the flowchart (robot, 2026-11-03). Other code in a fence stays.
fn without_fenced_diagram(reply: &str) -> Option<String> {
    const LANGS: &[&str] = &["mermaid", "graphviz", "dot", "plantuml", "flowchart"];
    const STARTS: &[&str] = &["graph ", "graph\t", "flowchart ", "sequencediagram", "classdiagram", "statediagram", "digraph", "gantt", "mindmap"];
    let arrowy = |l: &str| {
        l.chars().count() <= 48
            && (l.chars().all(|c| " +-|_=/\\<>v^*.:│─┌┐└┘├┤┬┴┼→←↑↓▼▲".contains(c))
                || (l.starts_with('[') && l.ends_with(']'))
                || l.contains("-->")
                || l.contains("->")
                || l.contains("<--")
                || l.contains('→')
                || l.contains('↓'))
    };
    // A box row with words in it: "|  HIGH TIDE  |  <-- Water bulge facing Moon".
    let boxy = |l: &str| arrowy(l) || l.starts_with('|') || l.starts_with('+') || l.starts_with('│') || l.starts_with('┌') || l.starts_with('└');
    let lines: Vec<&str> = reply.lines().collect();
    let mut drop = vec![false; lines.len()];
    let mut i = 0;
    while i < lines.len() {
        let open = lines[i].trim();
        if !open.starts_with("```") {
            i += 1;
            continue;
        }
        // Left open at the end: "```text / N   N / |   |" stayed above the DNA drawing when the engine stopped
        // mid-drawing (Qwen, replay of Hector's chat, m69, 6 Dec).
        let (close, open_at_end) = match (i + 1..lines.len()).find(|&j| lines[j].trim().starts_with("```")) {
            Some(close) => (close, false),
            None => (lines.len() - 1, true),
        };
        let lang = open.trim_start_matches('`').trim().to_lowercase();
        let body_end = if open_at_end { lines.len() } else { close };
        let body: Vec<&str> = lines[i + 1..body_end].iter().map(|l| l.trim()).filter(|l| !l.is_empty()).collect();
        let first = body.first().map(|l| l.to_lowercase()).unwrap_or_default();
        let plain = lang.is_empty() || lang == "text" || lang == "plaintext";
        // Most of its lines drawn, not all: Qwen's tides box mixed boxes with words and was
        // left beside the real figure (robot, 13 Nov).
        let drawn = body.iter().filter(|l| boxy(l)).count();
        // Letters standing alone ("N        N") are part of a drawing too.
        let sparse = |l: &str| l.split_whitespace().all(|w| w.chars().count() <= 2);
        // Said to be the drawing: "Here is a labelled diagram of the DNA double helix:" over a text block of names,
        // bars and a "Key:" list, above the real drawing (Qwen, m70 replay of Hector's chat, 6 Dec).
        let introduced = (0..i).rev().find(|&k| !lines[k].trim().is_empty()).is_some_and(|lead| {
            let l = lines[lead].trim().to_lowercase();
            l.ends_with(':')
                && l.split_whitespace().count() <= 16
                && ["diagram", "drawing", "sketch", "schematic", "diagrama", "dibujo", "esquema", "dibuix"].iter().any(|w| l.contains(w))
        });
        let diagram = LANGS.contains(&lang.as_str())
            || STARTS.iter().any(|s| first.starts_with(s))
            || (plain && body.len() >= 3 && drawn * 10 >= body.len() * 6)
            || (open_at_end && plain && body.iter().all(|l| boxy(l) || sparse(l)))
            || (plain && introduced && drawn >= 2);
        if diagram && !body.is_empty() {
            drop[i..=close].iter_mut().for_each(|d| *d = true);
            // Its lead-in goes with it: "Here is a text-based schematic:".
            if let Some(lead) = (0..i).rev().find(|&k| !lines[k].trim().is_empty()) {
                let l = lines[lead].trim().to_lowercase();
                let names_it = ["schematic", "diagram", "representation", "drawing", "sketch", "esquema", "diagrama", "dibujo", "representacion", "schema", "visual"].iter().any(|w| l.contains(w));
                if l.ends_with(':') && names_it && l.split_whitespace().count() <= 14 {
                    drop[lead] = true;
                }
            }
        }
        i = close + 1;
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

fn without_drawn_lines(reply: &str) -> Option<String> {
    let drawing_line = |line: &str| {
        let t = line.trim();
        if t.is_empty() {
            return false;
        }
        let edge = t.chars().all(|c| " +-|_=/\\<>v^*.:│─┌┐└┘├┤┬┴┼→←↑↓▼▲".contains(c));
        let row = (t.starts_with('|') && t.ends_with('|')) || (t.starts_with('+') && t.ends_with('+')) || t.starts_with("│");
        edge || row
    };
    let separator = |line: &str| {
        let t = line.trim().trim_matches('|');
        !t.is_empty() && t.contains("---") && t.chars().all(|c| matches!(c, '-' | ':' | '|' | ' '))
    };
    let lines: Vec<&str> = reply.lines().collect();
    let mut drop = vec![false; lines.len()];
    let mut i = 0;
    while i < lines.len() {
        if !drawing_line(lines[i]) {
            i += 1;
            continue;
        }
        let start = i;
        while i < lines.len() && drawing_line(lines[i]) {
            i += 1;
        }
        let block = &lines[start..i];
        // Edges only, or rows inside edges: a table's rows have no "+---+".
        let has_edge = block.iter().any(|l| l.trim().chars().all(|c| " +-|_=│─┌┐└┘├┤┬┴┼".contains(c)) && l.trim().len() >= 3);
        if block.len() >= 3 && has_edge && !block.iter().any(|l| separator(l)) {
            drop[start..i].iter_mut().for_each(|d| *d = true);
            // The fence around it, when it held nothing else.
            if start > 0 && lines[start - 1].trim().starts_with("```") && lines.get(i).is_some_and(|l| l.trim() == "```") {
                drop[start - 1] = true;
                drop[i] = true;
            }
        }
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

/// A paragraph that sends the person elsewhere for the picture, with the
/// drawing right beside it: "Si deseas un diagrama visual, te recomiendo
/// buscar en línea…" (E2B, under its circuit, 2026-10-29). Only a paragraph
/// that names both a place to look and a picture.
pub fn without_look_elsewhere(reply: &str) -> Option<String> {
    let paragraphs: Vec<&str> = reply.split("

").collect();
    // Whole words, and advice: "buscamos los valores donde la gráfica toca el
    // eje" is the answer, not a pointer elsewhere (review, 2026-10-29).
    let elsewhere = |p: &str| {
        let padded = format!(" {} ", crate::routing::normalize(&p.to_lowercase()).split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" "));
        let any = |list: &[&str]| list.iter().any(|w| padded.contains(&format!(" {w} ")));
        let place = any(&["search online", "search for", "look up", "look it up", "online", "google", "buscar en", "busca en", "buscalo", "en linea", "internet", "youtube", "a tool", "una herramienta", "herramientas", "software"]);
        let advice = any(&["recommend", "recomiendo", "suggest", "sugiero", "you can", "you could", "puedes", "podrias", "try", "prueba", "use", "usa", "usar"]);
        let picture = any(&["diagram", "diagrama", "visual", "grafica", "grafico", "graph", "image", "imagen", "dibujo", "drawing", "picture", "plot", "esquema"]);
        place && advice && picture && p.len() < 400
    };
    if !paragraphs.iter().any(|p| elsewhere(p)) {
        return None;
    }
    Some(paragraphs.into_iter().filter(|p| !elsewhere(p)).collect::<Vec<_>>().join("

"))
}

#[cfg(test)]
mod cannot_draw_sentence {
    #[test]
    fn the_sentence_is_heard_and_a_diagram_fact_is_not() {
        assert!(super::says_it_cannot_draw("Since I can only generate text, I will describe the stages of mitosis for you in a clear, sequential manner, which you can use to visualize or draw the process for your test."));
        assert!(super::says_it_cannot_draw("Como solo puedo generar texto, no puedo hacer un dibujo, pero te lo explico."));
        assert!(!super::says_it_cannot_draw("You can only see the nucleus in this diagram."));
        assert!(!super::says_it_cannot_draw("Here is the diagram of mitosis."));
    }
}

#[cfg(test)]
mod pasted_material {
    #[test]
    fn a_study_guide_draws_no_sample_graph_the_answer_is_not_about() {
        // Hector, 0.1.53, 9 Dec: y = sqrt(x) beside "Which section would you like to start with?".
        let guide = "S6 B test1 study guide\nComplex numbers:\n- Operations with complex numbers\n- Find complex solutions to quadratic equations\nAnalysis:\n- Sketch graphs of rational, radical and quadratic functions\n- Determine domain and range of basic functions\nthis is my math test study guide were gonna hit each part";
        assert!(super::function_to_show(guide, "Which section would you like to start with? We could begin with complex numbers.").is_none());
        assert!(super::function_to_show(guide, "A radical function such as y = √x starts at 0, so its domain is x ≥ 0.").is_some());
    }
}

#[cfg(test)]
mod tests {
    /// A box drawing with words in its rows is still a text drawing (Qwen, tides, 13 Nov).
    #[test]
    fn a_box_drawing_with_words_goes() {
        let reply = "The Moon pulls the water.

Here is a text-based schematic:

```text
      [ Moon ]
         |
         | (Gravitational Pull - Strongest here)
         v
   +-------------------+
   |      HIGH TIDE    |  <-- Water bulge facing Moon
   +-------------------+
```

Two tides a day.";
        let kept = super::without_text_drawing(reply).expect("removed");
        assert!(!kept.contains("HIGH TIDE") && kept.contains("Two tides a day.") && !kept.contains("schematic"), "{kept}");
        let code = "Try:

```
let a = 1;
let b = a + 2;
console.log(b);
```";
        assert!(super::without_text_drawing(code).is_none(), "real code stays");
    }

    /// A steep street is no line to graph; the slope of a line still is (robot, 13 Nov).
    #[test]
    fn everyday_slope_is_no_function() {
        assert!(super::function_to_show("mi calle tiene tanta pendiente que el coche patina cuando hiela, que neumaticos me compro?", "").is_none());
        assert!(super::function_to_show("how steep is the slope at the ski resort", "").is_none());
        assert!(super::function_to_show("what is the slope of a line, explain for maths", "").is_some());
        assert!(super::function_to_show("explica la pendiente de una recta", "").is_some());
    }

    /// How the formula reader does on the ways people and engines write radical,
    /// rational and polynomial functions (run by hand: tests-one.cmd formula_reader_probe).
    #[test]
    #[ignore]
    fn formula_reader_probe() {
        let cases: &[(&str, &str)] = &[
            ("radical", r"f(x) = \sqrt{x - 5}"),
            ("radical", "f(x) = √(x - 5)"),
            ("radical", "f(x) = √x"),
            ("radical", "y = sqrt(x + 2)"),
            ("radical", r"f(x) = \sqrt[3]{x}"),
            ("radical", "y = ∛x"),
            ("radical", r"f(x) = 2\sqrt{x - 1} + 3"),
            ("radical", "y = (x - 4)^(1/2)"),
            ("radical", r"f(x) = -\sqrt{9 - x^2}"),
            ("radical", "f(x) = raíz de x menos 2"),
            ("rational", r"f(x) = \frac{1}{x}"),
            ("rational", r"f(x) = \frac{x + 1}{x - 2}"),
            ("rational", "y = 1/(x - 3)"),
            ("rational", "f(x) = (x^2 - 1)/(x + 1)"),
            ("rational", r"y = \dfrac{2x}{x^2 - 4}"),
            ("rational", "f(x) = 3/x + 1"),
            ("rational", "f(x) = (2x + 1) / (x² − 9)"),
            ("rational", r"f(x)=\frac{3}{x-2}+1"),
            ("polynomial", "f(x) = x^4 - 5x^2 + 4"),
            ("polynomial", "y = x^5 - 3x^3 + x"),
            ("polynomial", "f(x) = (x - 1)(x + 2)(x - 3)"),
            ("polynomial", "f(x) = 2x^3 - x^2 - 7x + 6"),
            ("polynomial", "f(x) = x(x - 2)^2"),
            ("polynomial", "y = -x^4 + 2x^3"),
            ("polynomial", r"f(x) = x^{4} - 2x^{2}"),
            ("polynomial", "f(x) = x²(x − 3)"),
            ("polynomial", "y = 0.5x^3 - 2x"),
            ("polynomial", r"P(x) = x^3 - 6x^2 + 11x - 6"),
            ("polynomial", r"f(x) = 3x^4 \cdot (x - 1)"),
            ("polynomial", "f(x) = x³ − 4x"),
        ];
        let mut read = 0;
        for (kind, text) in cases {
            let found = super::functions_in(text);
            if !found.is_empty() {
                read += 1;
            }
            println!("PROBE\t{kind}\t{}\t{text}\t=> {:?}", if found.is_empty() { "MISS" } else { "ok  " }, found);
        }
        println!("PROBE\ttotal\t{read} of {} read", cases.len());
        // Asked about a family with no formula in the message, the answer giving none either.
        for (message, answer) in [
            ("i have an exam on radical functions domain and range", "The domain of a radical function needs the radicand to be non-negative."),
            ("explain rational functions and their asymptotes", "A rational function is a ratio of two polynomials; vertical asymptotes come from zeros of the denominator."),
            ("how do polynomials end behaviour work for my exam", "The leading term decides the end behaviour of a polynomial."),
            ("funciones racionales dominio y asíntotas", "Una función racional es un cociente de polinomios."),
        ] {
            let card = super::function_to_show(message, answer);
            println!("PROBE\tfamily\t{}\t{message}\t=> {:?}", if card.is_some() { "ok  " } else { "MISS" }, card.map(|c| c["title"].clone()));
        }
    }

    /// The same function: equal wherever both have a value, and missing at the same places.
    fn same_function(read: &str, expected: &str) -> bool {
        let (Some(a), Some(b)) = (super::read_formula(read), super::read_formula(expected)) else { return false };
        [-7.3, -4.1, -2.2, -0.9, -0.31, 0.27, 0.8, 1.7, 2.6, 3.4, 5.2, 8.9].iter().all(|x| {
            let (u, v) = (a.at(*x), b.at(*x));
            (u.is_nan() && v.is_nan()) || (u - v).abs() <= 1e-9 * (1.0 + v.abs())
        })
    }

    /// Radical, rational and polynomial functions however they are written: LaTeX,
    /// root signs, superscripts, Unicode minus (Hector, 2026-11-06: "radical, rational,
    /// all big polynomial"). Each one read whole and right, never part of it.
    #[test]
    fn reads_radical_rational_and_polynomial_forms() {
        let cases: &[(&str, &str)] = &[
            (r"f(x) = \sqrt{x - 5}", "sqrt(x - 5)"),
            ("f(x) = √(x - 5)", "sqrt(x - 5)"),
            ("f(x) = √x", "sqrt(x)"),
            ("y = sqrt(x + 2)", "sqrt(x + 2)"),
            (r"f(x) = \sqrt[3]{x}", "cbrt(x)"),
            ("y = ∛x", "cbrt(x)"),
            (r"f(x) = 2\sqrt{x - 1} + 3", "2*sqrt(x - 1) + 3"),
            ("y = (x - 4)^(1/2)", "(x - 4)^(1/2)"),
            (r"f(x) = -\sqrt{9 - x^2}", "-sqrt(9 - x^2)"),
            (r"f(x) = \sqrt[4]{x + 1}", "(x + 1)^(1/4)"),
            ("f(x) = √{x}", "sqrt(x)"),
            (r"f(x) = \frac{1}{x}", "1/x"),
            (r"f(x) = \frac{x + 1}{x - 2}", "(x + 1)/(x - 2)"),
            ("y = 1/(x - 3)", "1/(x - 3)"),
            ("f(x) = (x^2 - 1)/(x + 1)", "(x^2 - 1)/(x + 1)"),
            (r"y = \dfrac{2x}{x^2 - 4}", "2x/(x^2 - 4)"),
            ("f(x) = 3/x + 1", "3/x + 1"),
            ("f(x) = (2x + 1) / (x² − 9)", "(2x + 1)/(x^2 - 9)"),
            (r"f(x)=\frac{3}{x-2}+1", "3/(x - 2) + 1"),
            (r"f(x) = \left(\frac{x}{2}\right)^{3}", "(x/2)^3"),
            ("f(x) = x^4 - 5x^2 + 4", "x^4 - 5x^2 + 4"),
            ("y = x^5 - 3x^3 + x", "x^5 - 3x^3 + x"),
            ("f(x) = (x - 1)(x + 2)(x - 3)", "(x - 1)*(x + 2)*(x - 3)"),
            ("f(x) = 2x^3 - x^2 - 7x + 6", "2x^3 - x^2 - 7x + 6"),
            ("f(x) = x(x - 2)^2", "x*(x - 2)^2"),
            ("y = -x^4 + 2x^3", "-x^4 + 2x^3"),
            (r"f(x) = x^{4} - 2x^{2}", "x^4 - 2x^2"),
            ("f(x) = x²(x − 3)", "x^2*(x - 3)"),
            ("y = 0.5x^3 - 2x", "0.5x^3 - 2x"),
            ("P(x) = x^3 - 6x^2 + 11x - 6", "x^3 - 6x^2 + 11x - 6"),
            (r"f(x) = 3x^4 \cdot (x - 1)", "3x^4*(x - 1)"),
            ("f(x) = x³ − 4x", "x^3 - 4x"),
            ("f(x) = x⁴ − 16", "x^4 - 16"),
            (r"f(x) = x^{10} - x^{2}", "x^10 - x^2"),
            ("f(x) = x^6 - 14x^4 + 49x^2 - 36", "x^6 - 14x^4 + 49x^2 - 36"),
            (r"$f(x) = \frac{x^2 - 4}{x^2 - 1}$", "(x^2 - 4)/(x^2 - 1)"),
            (r"\( y = \sqrt{x} + 1 \)", "sqrt(x) + 1"),
            ("y = 2·x² − 3", "2x^2 - 3"),
        ];
        for (text, expected) in cases {
            let found = super::functions_in(text);
            assert_eq!(found.len(), 1, "{text} -> {found:?}");
            let right = found[0].split_once('=').unwrap().1;
            assert!(same_function(right, expected), "{text} read as {found:?}, not {expected}");
            // What is shown reads back to the same curve.
            assert!(super::read_formula(&found[0]).is_some(), "{text}: shown as {} which does not read", found[0]);
        }
    }

    /// Prose after a formula ends it; more maths that does not read means nothing is drawn.
    #[test]
    fn a_formula_is_never_cut_short() {
        for (text, expected) in [
            ("graph y = x^2 - 4x + 3 and show where it crosses", "x^2 - 4x + 3"),
            ("representa la recta y = -2x + 4 y dime la pendiente", "-2x + 4"),
            ("f(x) = x^2 (the parabola) what is its vertex", "x^2"),
            ("solve f(x) = x^2 - 4x + 3 = 0 please", "x^2 - 4x + 3"),
        ] {
            let found = super::functions_in(text);
            assert_eq!(found.len(), 1, "{text} -> {found:?}");
            assert!(same_function(found[0].split_once('=').unwrap().1, expected), "{text} -> {found:?}");
        }
        let two = super::functions_in("f(x) = x^2 + 3x + 2, g(x) = 2x - 1 where do they meet");
        assert_eq!(two.len(), 2, "{two:?}");
        // Maths the reader does not know, after maths it does: no graph, not part of one.
        for text in [r"f(x) = 3x^4 \foo (x - 1)", r"f(x) = x^2 + \infty", "f(x) = x^2 + 3 ∫ x dx"] {
            assert!(super::functions_in(text).is_empty(), "{text} -> {:?}", super::functions_in(text));
        }
    }

    /// Asked about a family with no formula anywhere: its plainest member, as a
    /// textbook draws it. Only as functions: "rational numbers" draw nothing.
    #[test]
    fn families_radical_rational_polynomial() {
        for (message, answer) in [
            ("i have an exam on radical functions domain and range", "The domain of a radical function needs the radicand to be non-negative."),
            ("explain rational functions and their asymptotes", "A rational function is a ratio of two polynomials."),
            ("how does the end behaviour of polynomials work", "The leading term decides the end behaviour of a polynomial."),
            ("funciones racionales dominio y asíntotas", "Una función racional es un cociente de polinomios."),
            ("funciones irracionales, dominio", "El radicando debe ser mayor o igual que cero."),
            ("what is a polynomial function of degree 3", "A cubic has up to 3 real roots."),
        ] {
            let card = super::function_to_show(message, answer);
            assert!(card.is_some(), "{message}: nothing drawn");
        }
        for (message, answer) in [
            (r"find the derivative of $f(x)=\sqrt{3x+2}$", r"Use the chain rule: $f'(x) = \frac{3}{2\sqrt{3x+2}}$."),
            ("calcula la derivada de f(x) = x^3 - 2x", "f'(x) = 3x^2 - 2"),
            ("what are rational numbers", "A rational number is a fraction of two integers."),
            ("explícame los números racionales", "Un número racional es una fracción."),
            ("how do I divide polynomials", "Use long division."),
        ] {
            assert!(super::function_to_show(message, answer).is_none(), "{message}: drew a graph");
        }
    }

    /// A rational function shows its asymptotes dashed and its two branches apart.
    #[test]
    fn asymptotes_are_marked_and_branches_kept_apart() {
        let card = super::card_from_form(&serde_json::json!({ "functions": ["y = (x + 1)/(x - 2)"] }), false).unwrap();
        let asymptotes = card["asymptotes"].as_array().unwrap();
        let labels: Vec<&str> = asymptotes.iter().filter_map(|a| a["label"].as_str()).collect();
        assert!(labels.contains(&"x = 2") && labels.contains(&"y = 1"), "{labels:?}");
        // Somewhere near x = 2 the line breaks, and no drawn step jumps across the pole.
        let points = card["series"][0]["points"].as_array().unwrap();
        let mut last: Option<(f64, f64)> = None;
        for point in points {
            match point.as_array() {
                Some(p) => {
                    let (x, y) = (p[0].as_f64().unwrap(), p[1].as_f64().unwrap());
                    if let Some((lx, ly)) = last {
                        assert!(!(lx < 2.0 && x > 2.0), "joined across the pole: ({lx}, {ly}) to ({x}, {y})");
                    }
                    last = Some((x, y));
                }
                None => last = None,
            }
        }
        // 1/(x - 2.5): a pole between two samples.
        let card = super::card_from_form(&serde_json::json!({ "functions": ["y = 1/(x - 2.37)"] }), false).unwrap();
        let labels: Vec<String> = card["asymptotes"].as_array().unwrap().iter().filter_map(|a| a["label"].as_str().map(str::to_string)).collect();
        assert!(labels.contains(&"x = 2.37".to_string()) && labels.contains(&"y = 0".to_string()), "{labels:?}");
        // None where there are none: a polynomial, a root, a parabola, a wave.
        for f in ["y = x^3 - 4x", "y = sqrt(x)", "y = x^2 - 4x + 3", "y = sin(x)", "y = x^4 - 5x^2 + 4"] {
            let card = super::card_from_form(&serde_json::json!({ "functions": [f] }), false).unwrap();
            assert!(card["asymptotes"].as_array().unwrap().is_empty(), "{f}: {:?}", card["asymptotes"]);
        }
        // A tall smooth peak is no asymptote.
        let card = super::card_from_form(&serde_json::json!({ "functions": ["y = 100/(1 + 50(x - 1)^2)"] }), false).unwrap();
        assert!(card["asymptotes"].as_array().unwrap().iter().all(|a| a.get("x").is_none()), "{:?}", card["asymptotes"]);
    }
    #[test]
    fn a_cannot_draw_sentence_anywhere_goes_beside_a_drawing() {
        let reply = "The roots are -1.73, 0 and 1.73.\n\nSince I cannot draw an image, this description serves as the sketch. If you need more, let me know.\n\nThe end.";
        assert_eq!(super::without_cant_draw_anywhere(reply).as_deref(), Some("The roots are -1.73, 0 and 1.73.\n\nIf you need more, let me know.\n\nThe end."));
        assert!(super::without_cant_draw_anywhere("From one point we cannot draw conclusions.").is_none());
        assert_eq!(super::without_cant_draw_anywhere("Hola.\nNo puedo generar imágenes.").as_deref(), Some("Hola."));
    }

    #[test]


    #[test]
    fn a_curve_known_by_name_is_drawn() {
        use super::*;
        for asked in ["dibujame la curva de campana de gauss", "show me a sigmoid curve", "draw a bell curve", "grafica la distribucion normal", "necesito una parabola que abra hacia abajo, con el vertice marcado"] {
            assert!(asks_for_a_graph(asked), "{asked}");
        }
        for not in ["what is a sigmoid", "draw a bell", "dibuja a Gauss", "necesito entender la parabola", "necesito resolver la parabola", "draw a bell curve but skewed to the right"] {
            assert!(!asks_for_a_graph(not), "{not}");
        }
        for asked in ["dibujame la curva de campana de gauss", "show me a sigmoid curve"] {
            let found = functions_in(asked);
            assert_eq!(found.len(), 1, "{asked}");
            let formula = found[0].split_once('=').unwrap().1.trim();
            assert!(read_formula(formula).is_some_and(|expr| expr.uses_x() && expr.at(0.0).is_finite()), "{formula}");
        }
        assert!(asks_for_a_graph("grafica y = x^2, dibujala"));
    }
    #[test]
    fn a_formula_named_without_y_equals_is_read() {
        assert_eq!(functions_in("show me a graph of 1/x"), vec!["y = 1/x"]);
        assert_eq!(functions_in("enseñame como se ve la grafica de e^x"), vec!["y = e^x"]);
        assert_eq!(functions_in("muestrame la parabola de x al cuadrado"), vec!["y = x^2"]);
        assert_eq!(functions_in("sketch the graph of y = |x-2| for my hw"), vec!["y = |x-2|"]);
        assert!(functions_in("graph of sin(x) and cos(x)").is_empty());
        assert!(functions_in("the plot of the novel").is_empty());
        let card = card_from_form(&json!({"title":"","functions":["y = |x-2|"],"from":"-1000000","to":"10000000"}), false).unwrap();
        assert_eq!(card["marks"][0]["x"], json!(2.0));
        assert!(card_from_form(&json!({"title":"","functions":["e^x"],"from":"-1000000","to":"10000000"}), false).is_some());
    }

    #[test]
    fn a_shape_to_see_is_a_graph_and_work_on_it_is_not() {
        for yes in ["muestrame la parabola de x al cuadrado", "show me a hyperbola", "show me y = 2x + 1", "enséñame la grafica de e^x"] {
            assert!(asks_for_a_graph(yes), "{yes}");
        }
        for no in ["show me how to solve x^2 = 4", "muestrame como resolver y = 2x + 1", "show me the derivative of x^2", "what is a parabola"] {
            assert!(!asks_for_a_graph(no), "{no}");
        }
    }

    #[test]
    fn describing_instead_of_drawing_goes_with_the_picture_there() {
        assert_eq!(without_cant_draw_opening("Puedo describirte cómo se vería el átomo para que puedas dibujarlo.\n\nTiene un núcleo.").as_deref(), Some("Tiene un núcleo."));
    }
    use super::*;

    #[test]
    fn a_drawing_in_text_characters_goes_and_a_table_stays() {
        // Llama 3.2's series circuit (robot, 2026-10-30).
        let reply = "Here is a series circuit with a battery and two lamps:\n\n+---------------+\n| Battery (12V) |\n+---------------+\n|\n|\nv\n+---------------+\n| Lamp 1 (10W) |\n+---------------+\n\nThe current is the same everywhere.\n\n| Part | Role |\n|---|---|\n| Battery | pushes |\n| Lamp | lights |";
        let kept = without_text_drawing(reply).unwrap();
        assert_eq!(
            kept,
            "Here is a series circuit with a battery and two lamps:\n\nThe current is the same everywhere.\n\n| Part | Role |\n|---|---|\n| Battery | pushes |\n| Lamp | lights |"
        );
        let fenced = "Diagram:\n```\n+--+\n|A |\n+--+\n```\nDone.";
        assert_eq!(without_text_drawing(fenced).unwrap(), "Done.", "its lead-in goes with it (13 Nov)");
        assert!(without_text_drawing("No drawing here.\n\n- a\n- b").is_none());
        let mermaid = "Aquí está:\n\n```mermaid\ngraph TD\n    A[Cliente] --> B{Revisar}\n    style C fill:#9f9,stroke:#333\n```\n\nEste flujo cubre todo.";
        assert_eq!(without_text_drawing(mermaid).unwrap(), "Aquí está:\n\nEste flujo cubre todo.");
        let arrows = "Ciclo:\n```\n[HUEVO]\n   |\n   v\n[LARVA]\n   |\n   v\n[PUPA]\n```\nFin.";
        assert_eq!(without_text_drawing(arrows).unwrap(), "Ciclo:\nFin.");
        assert!(without_text_drawing("Code:\n```python\nprint(1)\nx = 2\ny = 3\n```").is_none());
    }

    #[test]
    fn a_general_form_is_drawn_with_example_numbers() {
        let card = card_from_form(&json!({"title":"Kinds","functions":["y = mx + b","ax^2 + bx + c","a*b^x","f(x) = a(x - h)^2 + k"],"from":"-5","to":"5"}), true).unwrap();
        let labels: Vec<&str> = card["series"].as_array().unwrap().iter().map(|s| s["label"].as_str().unwrap()).collect();
        assert_eq!(labels, ["y = 2x + 1", "y = x^2 + x + 1", "y = 2^x", "f(x) = (x - 1)^2 + 2"]);
        // A word that is not a letter for a number is still not drawn.
        assert!(card_from_form(&json!({"functions":["linear"],"from":"0","to":"1"}), true).is_none());
        assert_eq!(with_example_numbers("x^2 + 1"), None);
    }

    /// The two graphs E2B drew nothing for (robot, 2026-10-29).
    #[test]
    fn the_functions_a_person_typed_are_read_from_the_message() {
        assert_eq!(functions_in("graph y = x^2 - 4x + 3 and show where it crosses the x axis"), ["y = x^2 - 4x + 3"]);
        assert_eq!(functions_in("representa la recta y = -2x + 4 y dime dónde corta los ejes"), ["y = -2x + 4"]);
        assert_eq!(functions_in("plot f(x) = sin(x) and y = 2x - 3, please"), ["f(x) = sin(x)", "y = 2x - 3"]);
        assert!(functions_in("graph the area of a circle").is_empty());
        assert!(functions_in("x = 3 is a vertical line").is_empty());
        let form = serde_json::json!({ "title": "Parabola", "functions": ["???"], "from": "-1", "to": "5" });
        let mut fixed = form.clone();
        fixed["functions"] = serde_json::json!(functions_in("graph y = x^2 - 4x + 3"));
        assert!(card_from_form(&form, false).is_none());
        assert!(card_from_form(&fixed, false).is_some());
    }

    #[test]
    fn a_paragraph_sending_the_person_elsewhere_goes() {
        let reply = "En paralelo cada bombilla tiene su propio camino.

Si deseas un diagrama visual, te recomiendo buscar en línea \"circuito en paralelo\".

¿Quieres que te explique más?";
        assert_eq!(
            without_look_elsewhere(reply).as_deref(),
            Some("En paralelo cada bombilla tiene su propio camino.

¿Quieres que te explique más?")
        );
        assert!(without_look_elsewhere("Search online for more practice problems.

The vertex is (1, 2).").is_none());
    }

    #[test]
    fn a_cant_draw_opening_goes_beside_the_graph() {
        assert_eq!(
            without_cant_draw_opening("Como modelo de lenguaje, no puedo generar gráficos visuales directamente. Sin embargo, puedo describirte cómo se vería.").as_deref(),
            Some("Puedo describirte cómo se vería.")
        );
        assert_eq!(
            without_cant_draw_opening("I cannot display images. However, the parabola opens upward.").as_deref(),
            Some("The parabola opens upward.")
        );
        assert!(without_cant_draw_opening("The parabola opens upward. I can't say more.").is_none());
        assert!(without_cant_draw_opening("I cannot answer that.").is_none());
    }

    fn at(formula: &str, x: f64) -> f64 {
        read_formula(formula).unwrap_or_else(|| panic!("{formula}")).at(x)
    }

    #[test]
    fn formulas_read_as_a_person_writes_them() {
        assert_eq!(at("x^2 - 4x + 3", 1.0), 0.0);
        assert_eq!(at("y = x^2 - 4x + 3", 3.0), 0.0);
        assert_eq!(at("f(x) = 2x + 1", 2.0), 5.0);
        assert_eq!(at("-x^2", 3.0), -9.0);
        assert_eq!(at("2^x", 3.0), 8.0);
        assert_eq!(at("x²", 4.0), 16.0);
        assert_eq!(at("3(x+1)", 1.0), 6.0);
        assert!((at("sin(x)", std::f64::consts::FRAC_PI_2) - 1.0).abs() < 1e-12);
        assert!((at("sen x", std::f64::consts::FRAC_PI_2) - 1.0).abs() < 1e-12);
        assert!((at("2cos(pi x)", 1.0) + 2.0).abs() < 1e-12);
        assert!((at("e^x", 1.0) - std::f64::consts::E).abs() < 1e-12);
        assert!((at("log(x)", 100.0) - 2.0).abs() < 1e-12);
        for refused in ["", "y = ", "x +", "(x", "x)", "alert(1)", "z = x", "x^2 % 3", "import os"] {
            assert!(read_formula(refused).is_none(), "{refused}");
        }
        assert!((read_bound("2π").unwrap() - 2.0 * std::f64::consts::PI).abs() < 1e-12);
        assert!(read_bound("x").is_none());
        assert_eq!(named_range("plot f(x) = cos(x) between -5 and 5"), Some((-5.0, 5.0)));
        assert_eq!(named_range("dibuja la curva y = 3x - 2 desde -6 hasta 6"), Some((-6.0, 6.0)));
        assert_eq!(named_range("sketch g(x) = x^3 from x = -4 to x = 6"), Some((-4.0, 6.0)));
        assert_eq!(named_range("graph x^2 on [-2.5, 2.5]"), Some((-2.5, 2.5)));
        let (lo, hi) = named_range("plot sin(x) from 0 to 2π").unwrap();
        assert!((lo - 0.0).abs() < 1e-12 && (hi - 2.0 * std::f64::consts::PI).abs() < 1e-12);
        assert_eq!(named_range("graph y = x^2"), None);
    }

    #[test]
    fn a_graph_card_has_its_points_range_and_crossings() {
        let card = card_from_form(&json!({"type":"graph","title":"Parabola","functions":["x^2 - 4x + 3"],"from":"-1","to":"5"}), true).unwrap();
        assert_eq!(card["x"], json!([-1.0, 5.0]));
        let marks: Vec<&str> = card["marks"].as_array().unwrap().iter().map(|m| m["label"].as_str().unwrap()).collect();
        assert_eq!(marks, ["(1, 0)", "(3, 0)", "min (2, -1)"]);
        let twice = card_from_form(&json!({"functions":["f(x) = x^2 - 5x + 6","x^2-5x+6"]}), false).unwrap();
        assert_eq!(twice["series"].as_array().unwrap().len(), 1);
        let line = card_from_form(&json!({"functions":["y = 3x - 2"]}), false).unwrap();
        let labels: Vec<&str> = line["marks"].as_array().unwrap().iter().map(|m| m["label"].as_str().unwrap()).collect();
        assert_eq!(labels, ["(0.67, 0)", "(0, -2)"]);
        let grows = card_from_form(&json!({"functions":["2^x"]}), false).unwrap();
        assert_eq!(grows["x"], json!([-4.0, 4.0]));
        // The turning points set the height, not the curve's far ends (graders, 2026-11-05).
        let cubic = card_from_form(&json!({"functions":["f(x) = x^3 - 3x"]}), false).unwrap();
        let (low, high) = (cubic["y"][0].as_f64().unwrap(), cubic["y"][1].as_f64().unwrap());
        assert!(low < -2.5 && low > -6.0 && high > 2.5 && high < 6.0, "{low}..{high}");
        // One turning point: the whole parabola stays in view, arms and y-intercept.
        for f in ["x^2 - 1", "x^2 - 5x + 6"] {
            let parabola = card_from_form(&json!({"functions":[f]}), false).unwrap();
            let top = parabola["series"][0]["points"].as_array().unwrap().iter().filter_map(|p| p[1].as_f64()).fold(f64::MIN, f64::max);
            assert!(parabola["y"][1].as_f64().unwrap() >= top, "{f}: {} below {top}", parabola["y"]);
        }
        assert_eq!(card["series"][0]["points"].as_array().unwrap().len(), SAMPLES + 1);
        // The x axis is in view: the lowest point is -1, at x = 2.
        assert!(card["y"][0].as_f64().unwrap() < -1.0 && card["y"][1].as_f64().unwrap() > 8.0);
        // Many crossings are not marked; a formula that does not read is left
        // out; nothing readable gives no card.
        let waves = card_from_form(&json!({"title":"","functions":["sin(x)","cos(x)","drop table"],"from":"0","to":"20pi"}), true).unwrap();
        assert_eq!(waves["series"].as_array().unwrap().len(), 2);
        assert!(waves["marks"].as_array().unwrap().is_empty());
        assert!(card_from_form(&json!({"functions":["hello"],"from":"0","to":"1"}), true).is_none());
        assert!(card_from_form(&json!({"functions":["x"],"from":"1","to":"1"}), true).is_none());
        // 1/x: the y range is not thrown off by the values near 0.
        let hyperbola = card_from_form(&json!({"functions":["1/x"],"from":"-5","to":"5"}), true).unwrap();
        assert!(hyperbola["y"][1].as_f64().unwrap() < 100.0, "{}", hyperbola["y"]);
    }

    #[test]
    fn code_frames_what_matters_unless_the_range_was_named() {
        // E4B's form for "y = 2x - 3 and y = -x^2 + 4" framed [-10, 0]
        // (2026-10-29): the parabola's top, the crossing at 2 and the meeting
        // at x = 1 were off the graph.
        let form = json!({"title":"","functions":["2x - 3","y = -x^2 + 4"],"from":"-10","to":"0"});
        let card = card_from_form(&form, false).unwrap();
        let (from, to) = (card["x"][0].as_f64().unwrap(), card["x"][1].as_f64().unwrap());
        assert!(from <= -3.83 && to >= 2.0 && to - from <= 20.0, "{}", card["x"]);
        let labels: Vec<&str> = card["marks"].as_array().unwrap().iter().map(|m| m["label"].as_str().unwrap()).collect();
        // Zeros at 1.5 and ±2; the curves meet where x^2 + 2x - 7 = 0,
        // x = -1 ± √8.
        for want in ["(1.5, 0)", "(-2, 0)", "(2, 0)", "(1.83, 0.66)", "(-3.83, -10.66)"] {
            assert!(labels.contains(&want), "{want} in {labels:?}");
        }
        assert_eq!(card["series"][0]["label"], "y = 2x - 3");
        assert_eq!(card["series"][1]["label"], "y = -x^2 + 4");
        // One mark where two curves cross zero together.
        let both = card_from_form(&json!({"functions":["x","x^2"],"from":"-2","to":"2"}), true).unwrap();
        let at_origin = both["marks"].as_array().unwrap().iter().filter(|m| m["label"] == "(0, 0)").count();
        assert_eq!(at_origin, 1, "{}", both["marks"]);
        // Named: kept as the engine wrote it.
        assert_eq!(card_from_form(&form, true).unwrap()["x"], json!([-10.0, 0.0]));
        // A wave keeps the engine's frame even when none was named.
        let waves = card_from_form(&json!({"functions":["sin(x)"],"from":"0","to":"2pi"}), false).unwrap();
        assert!((waves["x"][1].as_f64().unwrap() - 6.283).abs() < 0.01, "{}", waves["x"]);
        for named in ["plot sin(x) from 0 to 2pi", "gráfica de seno entre 0 y 2π", "graph x^2 on [-3, 3]", "representa f(x)=x^3 en el intervalo -2 a 2"] {
            assert!(names_a_range(named), "{named}");
        }
        for not in ["graph y = x^2 - 4x + 3", "plot y = 2x - 3 and y = -x^2 + 4 on the same graph", "dibuja la función exponencial"] {
            assert!(!names_a_range(not), "{not}");
        }
    }

    #[test]
    fn a_graph_asked_for_is_told_from_other_drawing() {
        for asked in [
            "graph y = x^2 - 4x + 3",
            "plot sin(x) from 0 to 2pi",
            "hazme una gráfica de la función f(x) = 2x + 1",
            "representa la parábola y = x² - 1",
            "dibuja la función exponencial",
            "what do linear and quadratic functions look like?",
            "sketch the graph of a cubic function",
            "graph the function 2x + 3",
            "dibuja la gráfica de la función 3x - 2",
            "plot sin and cos on the same axes",
            "graph g(x) = 2x + 1",
            "plot e^x for me",
            "grafica 3^x",
        ] {
            assert!(asks_for_a_graph(asked), "{asked}");
        }
        for not in [
            "what is the plot of Romeo and Juliet",
            "dibuja un perro",
            "draw me a diagram of the water cycle",
            "explain what a function is in programming",
            "make a bar chart of my expenses",
            "what does a cell look like",
            "make a web page that plots sin(x)",
            "write python code to plot y = x^2",
            "dibuja un perro sin cola",
            "dibuja algo tan bonito como un atardecer",
            "draw the heart and explain its function",
            "draw a cat with a tan coat",
        ] {
            assert!(!asks_for_a_graph(not), "{not}");
        }
        // A non-breaking space before the formula panicked (review, 2026-10-29).
        assert_eq!(functions_in("graph\u{00A0}y = x^2"), ["y = x^2"]);
        assert_eq!(functions_in("plot\u{3000}f(x) = x + 1"), ["f(x) = x + 1"]);
    }

    #[test]
    fn working_that_mentions_searching_is_kept() {
        let reply = "Para hallar los cortes, buscamos los valores donde la gráfica toca el eje x.\n\nEl vértice está en (2, -1).";
        assert!(without_look_elsewhere(reply).is_none());
        assert!(without_look_elsewhere("You can search online for an image of the graph.\n\nDone.").is_some());
    }
}

#[cfg(test)]
mod labelled_forms {
    /// Functions written with their kind's name beside them are read and keep the name
    /// (Cube 4B's "linear, quadratic and exponential" drew nothing, robot hunt 13 Nov).
    #[test]
    fn labelled_functions_are_drawn() {
        for written in ["y = mx + b (Linear)", "y = ax^2 + bx + c (Quadratic)", "y = a * b^x (Exponential)", "Linear: y = 2x + 1", "Quadratic: y = x^2", "Exponential: y = 2^x", "y=x^2 (quadratic)", "Linear: f(x) = 2x + 3", "y = x^2 - quadratic"] {
            let form = serde_json::json!({"type": "graph", "title": "t", "functions": [written]});
            assert!(super::card_from_form(&form, false).is_some(), "{written}");
        }
        let form = serde_json::json!({"type": "graph", "title": "Three kinds", "functions": ["Linear: y = 2x + 1", "y = x^2 - 3 (Quadratic)", "y = 2^x (exponential)"]});
        let text = super::card_from_form(&form, false).expect("drawn").to_string();
        assert!(text.contains("(linear)") && text.contains("(quadratic)") && text.contains("(exponential)"), "{text}");
        assert_eq!(super::without_label("y = 3(2)^x"), ("y = 3(2)^x".to_string(), None), "maths in brackets is no name");
        assert_eq!(super::without_label("f(x) = sin(x)").1, None);
        assert_eq!(super::without_label("y = x - 3").1, None, "a minus is no name");
    }
}

#[cfg(test)]
mod p_m173_tests {
    #[test]
    fn offers_beside_the_drawing_go_in_every_language() {
        let reply = "I can, however, provide a detailed description of the human heart with labels, or I can write code that could generate such an image if you specify a programming language.\n\nThe heart has four chambers.\n\nIf you would like me to write code (e.g., in Python using a library like Matplotlib) to generate a diagram of the heart, please let me know.";
        let kept = super::without_visual_offer(reply).expect("changed");
        assert_eq!(kept.trim(), "The heart has four chambers.");
        let eye = super::without_visual_offer("Please provide the image you would like me to label.").expect("changed");
        assert!(eye.trim().is_empty(), "{eye}");
        assert_eq!(super::without_lean_opening("No entanto, posso descrever as partes.").as_deref(), Some("Posso descrever as partes."));
        let de = super::without_cant_draw_anywhere("Als Textmodell kann ich keine Bilder zeichnen. Eine Pflanzenzelle hat eine Zellwand.").expect("changed");
        assert_eq!(de.trim(), "Eine Pflanzenzelle hat eine Zellwand.");
        // Not offers: advice and plain facts.
        assert!(super::without_visual_offer("The image forms on the retina. For example, e.g. a camera works the same way.").is_none());
        assert_eq!(super::sentences_of("Use code (e.g. Python) to plot. Then stop."), vec!["Use code (e.g. Python) to plot.", " Then stop."]);
    }
}
