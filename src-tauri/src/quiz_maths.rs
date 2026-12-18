//! Arithmetic a quiz question asks, worked out exactly by the app, so a wrong answer
//! key can be set right: small engines keyed "5/6 - 1/3" as 1/6 and "1/2 + 1/3" as
//! 2/5 (v153, d13, 11-11). Whole numbers, decimals, fractions and mixed numbers with
//! + - x * / ÷ : and brackets. Anything else is left to the engine (None).

#[derive(Clone, Copy, Debug)]
pub struct Q {
    n: i128,
    d: i128,
}

impl PartialEq for Q {
    fn eq(&self, o: &Self) -> bool {
        self.n * o.d == o.n * self.d
    }
}

fn gcd(a: i128, b: i128) -> i128 {
    if b == 0 { a.abs().max(1) } else { gcd(b, a % b) }
}

impl Q {
    fn new(n: i128, d: i128) -> Option<Q> {
        if d == 0 || n.abs() > 1_000_000_000_000 || d.abs() > 1_000_000_000_000 {
            return None;
        }
        let g = gcd(n, d);
        let s = if d < 0 { -1 } else { 1 };
        Some(Q { n: s * n / g, d: s * d / g })
    }
}

/// The value of a choice: "1/2", "0.5", "2 1/3", "-3", "8/3".
pub fn value_of(text: &str) -> Option<Q> {
    let t = text.trim().trim_end_matches(['.', ' ']).replace(',', ".");
    let t = t.trim_start_matches(|c: char| c == '=' || c.is_whitespace());
    let parts: Vec<&str> = t.split_whitespace().collect();
    match parts.as_slice() {
        [whole, frac] if frac.contains('/') => {
            let w = number(whole)?;
            let f = number(frac)?;
            Q::new(w.n * f.d + if w.n < 0 { -f.n } else { f.n }, f.d)
        }
        [one] => number(one),
        _ => None,
    }
}

fn number(t: &str) -> Option<Q> {
    if let Some((a, b)) = t.split_once('/') {
        let (a, b) = (a.trim().parse::<i128>().ok()?, b.trim().parse::<i128>().ok()?);
        return Q::new(a, b);
    }
    if let Some((a, b)) = t.split_once('.') {
        let neg = a.starts_with('-');
        let whole = a.trim_start_matches('-').parse::<i128>().ok().unwrap_or(0);
        if b.is_empty() || b.len() > 6 || !b.chars().all(|c| c.is_ascii_digit()) {
            return None;
        }
        let d = 10i128.pow(b.len() as u32);
        let n = whole * d + b.parse::<i128>().ok()?;
        return Q::new(if neg { -n } else { n }, d);
    }
    Q::new(t.parse::<i128>().ok()?, 1)
}

/// The value of the arithmetic a question asks, when it asks plain arithmetic:
/// "¿Cuánto es 5/6 - 1/3?", "What is 12 x 3?", "Calcula 2 1/3 + 1/2". None for
/// anything with letters inside the sum (equations, units) or no operator.
pub fn value_asked(question: &str) -> Option<Q> {
    // The longest run of sum characters.
    let allowed = |c: char| c.is_ascii_digit() || " +-−x×*/÷:().,".contains(c);
    let mut best = "";
    let mut start = None;
    let chars: Vec<(usize, char)> = question.char_indices().collect();
    for (k, &(i, c)) in chars.iter().enumerate() {
        // "x" counts only between numbers ("12 x 3"), not in a word.
        let ok = allowed(c) && (c != 'x' || (k > 0 && !chars[k - 1].1.is_alphabetic() && chars.get(k + 1).is_some_and(|n| !n.1.is_alphabetic())));
        match (ok, start) {
            (true, None) => start = Some(i),
            (false, Some(s)) => {
                if question[s..i].trim().len() > best.trim().len() {
                    best = &question[s..i];
                }
                start = None;
            }
            _ => {}
        }
    }
    if let Some(s) = start {
        if question[s..].trim().len() > best.trim().len() {
            best = &question[s..];
        }
    }
    let expr = best.trim().trim_end_matches(['.', ',', '?', ' ']).trim();
    let has_operator = expr.chars().skip(1).any(|c| "+-−x×*÷:".contains(c)) || (expr.matches('/').count() >= 2);
    if !has_operator || !expr.chars().any(|c| c.is_ascii_digit()) {
        return None;
    }
    // Letters right next to the sum ("2x + 3 = 7", "5 cm + 3 cm") make it not plain arithmetic.
    let tokens = tokenize(expr)?;
    let mut at = 0;
    let v = sum(&tokens, &mut at)?;
    (at == tokens.len()).then_some(v)
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum T {
    Num(Q),
    Op(char),
    Open,
    Close,
}

fn tokenize(expr: &str) -> Option<Vec<T>> {
    let mut out = Vec::new();
    let cs: Vec<char> = expr.chars().collect();
    let mut i = 0;
    while i < cs.len() {
        let c = cs[i];
        if c.is_whitespace() {
            i += 1;
            continue;
        }
        if c.is_ascii_digit() {
            let mut j = i;
            while j < cs.len() && (cs[j].is_ascii_digit() || cs[j] == '.' || cs[j] == ',') {
                j += 1;
            }
            let text: String = cs[i..j].iter().collect();
            let mut value = number(&text.replace(',', "."))?;
            // A mixed number "2 1/3": a whole number, a space, then a fraction.
            let mut k = j;
            while k < cs.len() && cs[k] == ' ' {
                k += 1;
            }
            if k > j && k < cs.len() && cs[k].is_ascii_digit() {
                let mut m = k;
                while m < cs.len() && cs[m].is_ascii_digit() {
                    m += 1;
                }
                if m < cs.len() && cs[m] == '/' && m + 1 < cs.len() && cs[m + 1].is_ascii_digit() {
                    let mut e = m + 1;
                    while e < cs.len() && cs[e].is_ascii_digit() {
                        e += 1;
                    }
                    let frac = number(&cs[k..e].iter().collect::<String>())?;
                    value = Q::new(value.n * frac.d + frac.n, frac.d)?;
                    j = e;
                }
            }
            out.push(T::Num(value));
            i = j;
            continue;
        }
        let op = match c {
            '+' => '+',
            '-' | '−' => '-',
            'x' | '×' | '*' => '*',
            '/' | '÷' | ':' => '/',
            '(' => {
                out.push(T::Open);
                i += 1;
                continue;
            }
            ')' => {
                out.push(T::Close);
                i += 1;
                continue;
            }
            _ => return None,
        };
        out.push(T::Op(op));
        i += 1;
    }
    Some(out)
}

fn sum(t: &[T], at: &mut usize) -> Option<Q> {
    let mut v = product(t, at)?;
    while let Some(T::Op(op @ ('+' | '-'))) = t.get(*at) {
        *at += 1;
        let r = product(t, at)?;
        v = if *op == '+' { Q::new(v.n * r.d + r.n * v.d, v.d * r.d)? } else { Q::new(v.n * r.d - r.n * v.d, v.d * r.d)? };
    }
    Some(v)
}

fn product(t: &[T], at: &mut usize) -> Option<Q> {
    let mut v = atom(t, at)?;
    while let Some(T::Op(op @ ('*' | '/'))) = t.get(*at) {
        *at += 1;
        let r = atom(t, at)?;
        v = if *op == '*' { Q::new(v.n * r.n, v.d * r.d)? } else { Q::new(v.n * r.d, v.d * r.n)? };
    }
    Some(v)
}

fn atom(t: &[T], at: &mut usize) -> Option<Q> {
    match t.get(*at)? {
        T::Num(q) => {
            *at += 1;
            Some(*q)
        }
        T::Op('-') => {
            *at += 1;
            let v = atom(t, at)?;
            Q::new(-v.n, v.d)
        }
        T::Open => {
            *at += 1;
            let v = sum(t, at)?;
            (t.get(*at) == Some(&T::Close)).then(|| *at += 1)?;
            Some(v)
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sums_are_worked_out_exactly() {
        assert_eq!(value_asked("¿Cuánto es 5/6 - 1/3?"), value_of("1/2"));
        assert_eq!(value_asked("Calcula 1/2 + 1/3"), value_of("5/6"));
        assert_eq!(value_asked("What is 12 x 3?"), value_of("36"));
        assert_eq!(value_asked("Converteix 2 1/3 a fracció: 2 1/3"), None);
        assert_eq!(value_asked("Quant és 3/4 - 1/6?"), value_of("7/12"));
        assert_eq!(value_asked("(2 + 3) × 4 = ?"), value_of("20"));
        assert_eq!(value_asked("Resuelve 2x + 3 = 7"), None);
        assert_eq!(value_asked("In which year did WW1 start?"), None);
        assert_eq!(value_of("2 1/3"), value_of("7/3"));
        assert_eq!(value_of("0.5"), value_of("1/2"));
    }
}
