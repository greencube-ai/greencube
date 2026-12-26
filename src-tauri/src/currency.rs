//! Reads a currency question: which currency is changed into which, and how much of it.

use crate::commands::without_accents;

/// Longest first: "canadian dollar" is not "canadian" and a US dollar.
const NAMES: &[(&str, &str)] = &[
    ("united states dollars", "usd"), ("united states dollar", "usd"), ("us dollars", "usd"), ("us dollar", "usd"),
    ("canadian dollars", "cad"), ("canadian dollar", "cad"), ("australian dollars", "aud"), ("australian dollar", "aud"),
    ("british pounds", "gbp"), ("british pound", "gbp"), ("pounds sterling", "gbp"), ("pound sterling", "gbp"),
    ("japanese yen", "jpy"), ("swiss francs", "chf"), ("swiss franc", "chf"), ("chinese yuan", "cny"),
    ("indian rupees", "inr"), ("indian rupee", "inr"), ("mexican pesos", "mxn"), ("mexican peso", "mxn"),
    ("dolares estadounidenses", "usd"), ("dolar estadounidense", "usd"), ("dolares canadienses", "cad"), ("dolar canadiense", "cad"),
    ("dolares australianos", "aud"), ("dolar australiano", "aud"), ("libras esterlinas", "gbp"), ("libra esterlina", "gbp"),
    ("francos suizos", "chf"), ("franco suizo", "chf"), ("pesos mexicanos", "mxn"), ("peso mexicano", "mxn"),
    ("lliures esterlines", "gbp"), ("francs suissos", "chf"),
    ("dollars", "usd"), ("dollar", "usd"), ("dollari", "usd"), ("dollaro", "usd"), ("dolares", "usd"), ("dolar", "usd"), ("dolars", "usd"),
    ("euros", "eur"), ("euro", "eur"), ("pounds", "gbp"), ("pound", "gbp"), ("libras", "gbp"), ("lliures", "gbp"),
    ("yen", "jpy"), ("yens", "jpy"), ("yenes", "jpy"), ("iens", "jpy"), ("ien", "jpy"),
    ("yuan", "cny"), ("yuans", "cny"), ("yuanes", "cny"), ("renminbi", "cny"),
    ("rupees", "inr"), ("rupee", "inr"), ("rupias", "inr"), ("rupies", "inr"),
    ("usd", "usd"), ("eur", "eur"), ("gbp", "gbp"), ("jpy", "jpy"), ("cad", "cad"), ("aud", "aud"), ("chf", "chf"),
    ("cny", "cny"), ("inr", "inr"), ("mxn", "mxn"),
    ("us$", "usd"), ("ca$", "cad"), ("au$", "aud"), ("mx$", "mxn"),
    ("usd$", "usd"), ("cad$", "cad"), ("aud$", "aud"), ("mxn$", "mxn"),
    ("€", "eur"), ("$", "usd"), ("£", "gbp"), ("¥", "jpy"),
];

/// Whether a price is written in this text: the name or the sign of a currency.
pub fn names_money(text: &str) -> bool {
    let plain = without_accents(&text.to_lowercase());
    plain.contains(['€', '$', '£', '¥']) || plain.split(|c: char| !c.is_alphanumeric()).any(|word| NAMES.iter().any(|(name, _)| *name == word))
}

const INTO: &[&str] = &["to", "in", "into", "en", "a", "->", "em", "naar"];
const HOW_MANY: &[&str] = &["many", "much", "cuantos", "cuantas", "quants", "quantes", "combien", "viel", "viele", "quanti", "quante", "quantos", "quantas", "hoeveel"];

/// Every non-amount, non-currency word allowed in a bare conversion that skips the router.
/// Anything outside this list (names, verbs like owe/save/remind/send/translate, extra context)
/// goes through the normal router instead of firing a live rate lookup directly.
const CONVERSION_WORDS: &[&str] = &[
    // Connectors, articles and apostrophe contractions ("what's", "d'euros", "l'euro")
    "to", "in", "into", "en", "a", "->", "em", "naar", "of", "from", "de", "del", "d", "l", "s", "du", "des",
    "von", "nach", "zu", "van", "di", "della", "do", "da", "for", "para", "por", "per", "pour",
    "the", "an", "el", "la", "los", "las", "els", "les", "al", "als", "le", "der", "die", "das",
    "il", "o", "os", "as", "het", "un", "una", "ein", "eine", "um", "uma", "een",
    // Question / conversion words (EN)
    "how", "much", "many", "what", "whats", "is", "are", "be", "would", "does", "do",
    "can", "could", "you", "please", "pls", "me", "worth", "equal", "equals", "cost", "costs",
    "get", "gives", "give", "make", "makes", "convert", "change", "exchange", "rate", "rates",
    "current", "today", "todays", "now", "live", "right",
    // ES / CA
    "cuanto", "cuantos", "cuantas", "cual", "que", "es", "son", "esta", "estan", "seria", "serian",
    "equivale", "equivalen", "vale", "valen", "cuesta", "cuestan", "da", "dan",
    "puedes", "puede", "favor", "convierte", "convertir", "cambia", "cambiar",
    "pasa", "pasar", "cambio", "tipo", "tasa", "actual", "hoy", "ahora",
    "quant", "quants", "quantes", "com", "quin", "quina", "val", "costa", "costen",
    "pots", "converteix", "canvia", "canviar", "passa", "passar", "avui", "ara",
    // FR / DE / IT / PT / NL
    "combien", "font", "fait", "vaut", "valent", "est", "sont", "convertis", "changer", "taux", "aujourdhui", "svp",
    "wie", "viel", "viele", "wieviel", "wieviele", "sind", "ist", "entspricht", "entsprechen", "umrechnen", "rechnen", "rechne", "wechseln", "heute", "kurs", "bitte",
    "quanto", "quanti", "quante", "fa", "fanno", "valgono", "sono", "converti", "convertire", "cambiare", "oggi",
    "quantos", "quantas", "e", "sao", "valem", "converte", "converter", "muda", "mudar", "hoje",
    "hoeveel", "zijn", "omrekenen", "vandaag", "koers",
];

/// Relative past markers and past-tense verbs that mean the user is asking about a historical
/// rate rather than today's live rate.
const PAST_WORDS: &[&str] = &[
    "yesterday", "ayer", "anteayer", "antier", "ahir", "hier", "gestern", "vorgestern", "ieri", "ontem", "gisteren", "eergisteren",
    "last", "pasado", "pasada", "passat", "passada", "dernier", "derniere", "letzten", "letzte", "scorso", "scorsa",
    "ago", "hace", "before", "earlier", "previously", "previous", "antes", "anterior", "abans", "avant", "vorher", "prima",
    "was", "were", "did", "era", "eran", "fue", "fueron", "estaba", "estaban", "estuvo", "estuvieron",
    "valia", "valian", "costaba", "costaban", "etait", "etaient", "war", "waren",
    "historic", "historical", "historico", "historica", "history", "historia",
];

/// Month names across supported languages: a conversion naming a month asks for a specific date's rate,
/// not today's live rate.
const MONTHS: &[&str] = &[
    "january", "february", "march", "april", "may", "june", "july", "august", "september", "october", "november", "december",
    "jan", "feb", "mar", "apr", "jun", "jul", "aug", "sep", "sept", "oct", "nov", "dec",
    "enero", "febrero", "marzo", "abril", "mayo", "junio", "julio", "agosto", "septiembre", "setiembre", "octubre", "noviembre", "diciembre",
    "ene", "abr", "dic",
    "gener", "febrer", "marc", "maig", "juny", "juliol", "setembre", "desembre",
    "janvier", "fevrier", "mars", "avril", "mai", "juin", "juillet", "aout", "septembre", "octobre", "novembre", "decembre",
    "januar", "februar", "marz", "juni", "juli", "oktober", "dezember",
    "gennaio", "febbraio", "aprile", "maggio", "giugno", "luglio", "settembre", "ottobre", "dicembre",
    "janeiro", "fevereiro", "marco", "maio", "junho", "julho", "setembro", "outubro", "novembro", "dezembro",
];

/// Scale, fraction, decimal-word, and operator tokens that we refuse to guess an amount around,
/// so the router/model answers instead of converting a wrong number.
const UNPARSED_SCALES: &[&str] = &[
    "mille", "tausend", "duizend", "mila", "hundert", "cento", "honderd",
    "milliard", "milliards", "milliarde", "milliarden", "miliardo", "miliardi",
    "milhao", "milhoes", "milione", "milioni", "miljoen", "miljoenen",
    "bilhao", "bilhoes", "biljoen",
    // Decimal words ("four point eight thousand", "seis coma tres mil").
    "point", "punto", "coma", "comma", "virgule", "komma", "virgola", "punt",
    // Fractions, vague plural scales, grouped quantities, and math words.
    "dozen", "dozens", "docena", "docenas", "dotzena", "dotzenes", "douzaine", "dutzend", "dozzina", "duzia",
    "quarter", "quarters", "cuarto", "cuartos", "quart", "quarts",
    "third", "thirds", "tercio", "tercios",
    "mitad", "meitat", "moitie", "halfte", "meta", "metade",
    "demi", "demie", "halb", "halbe", "halben", "mezzo", "mezza", "meio", "meia",
    "couple", "pair", "par", "parell",
    "thousands", "millions", "billions", "miles", "cientos", "centenares", "decenas",
    "centimo", "centimos", "centim", "centims", "centime", "centimes", "centavo", "centavos", "pence", "penny", "pennies",
    "percent", "porcentaje", "plus", "minus", "times", "double", "triple", "doble",
    "%", "+", "*",
];

/// Short suffixes/operators that mean multiplication or a larger scale when touching an amount
/// (e.g. "4m", "3,5 M€", "6mn", "2bn", "3x"): refuse rather than dropping the suffix.
const AMOUNT_TOUCHING_UNPARSED: &[&str] = &[
    "m", "mn", "mm", "mln", "mio", "bn", "b", "mrd", "k", "x",
];

#[derive(Clone, Debug, PartialEq)]
enum Word {
    Amount(f64),
    Currency(&'static str),
    Other(String),
    /// A written-out number or scale we could not safely multiply (e.g. a foreign number word
    /// before "thousand"/"mil"). Forces both `asked` and `is_only_a_conversion` to abstain.
    UnparsedAmount,
}
use Word::{Amount, Currency, Other, UnparsedAmount};

/// Basic written number word value in English, Spanish and Catalan (0..=900, excluding
/// standalone articles "a"/"un"/"una" which only mean 1 directly before a scale).
fn small_number_word(word: &str) -> Option<f64> {
    Some(match word {
        "zero" | "cero" => 0.0,
        "one" | "uno" => 1.0,
        "two" | "dos" | "dues" => 2.0,
        "three" | "tres" => 3.0,
        "four" | "cuatro" | "quatre" => 4.0,
        "five" | "cinco" | "cinc" => 5.0,
        "six" | "seis" | "sis" => 6.0,
        "seven" | "siete" | "set" => 7.0,
        "eight" | "ocho" | "vuit" => 8.0,
        "nine" | "nueve" | "nou" => 9.0,
        "ten" | "diez" | "deu" => 10.0,
        "eleven" | "once" | "onze" => 11.0,
        "twelve" | "doce" | "dotze" => 12.0,
        "thirteen" | "trece" | "tretze" => 13.0,
        "fourteen" | "catorce" | "catorze" => 14.0,
        "fifteen" | "quince" | "quinze" => 15.0,
        "sixteen" | "dieciseis" | "setze" => 16.0,
        "seventeen" | "diecisiete" | "disset" => 17.0,
        "eighteen" | "dieciocho" | "divuit" => 18.0,
        "nineteen" | "diecinueve" | "dinou" => 19.0,
        "twenty" | "veinte" | "vint" => 20.0,
        "veintiuno" | "veintiun" | "veintiuna" => 21.0,
        "veintidos" => 22.0,
        "veintitres" => 23.0,
        "veinticuatro" => 24.0,
        "veinticinco" => 25.0,
        "veintiseis" => 26.0,
        "veintisiete" => 27.0,
        "veintiocho" => 28.0,
        "veintinueve" => 29.0,
        "thirty" | "treinta" | "trenta" => 30.0,
        "forty" | "cuarenta" | "quaranta" => 40.0,
        "fifty" | "cincuenta" | "cinquanta" => 50.0,
        "sixty" | "sesenta" | "seixanta" => 60.0,
        "seventy" | "setenta" | "setanta" => 70.0,
        "eighty" | "ochenta" | "vuitanta" => 80.0,
        "ninety" | "noventa" | "noranta" => 90.0,
        "cien" | "ciento" | "cent" => 100.0,
        "doscientos" | "doscientas" | "doscents" | "duescents" => 200.0,
        "trescientos" | "trescientas" | "trescents" => 300.0,
        "cuatrocientos" | "cuatrocientas" | "quatrecents" => 400.0,
        "quinientos" | "quinientas" | "cinccents" => 500.0,
        "seiscientos" | "seiscientas" | "siscents" => 600.0,
        "setecientos" | "setecientas" | "setcents" => 700.0,
        "ochocientos" | "ochocientas" | "vuitcents" => 800.0,
        "novecientos" | "novecientas" | "noucents" => 900.0,
        _ => return None,
    })
}

fn half_word(word: &str) -> bool {
    matches!(word, "half" | "medio" | "media" | "mig" | "mitja")
}

fn hundred_multiplier(word: &str) -> bool {
    matches!(word, "hundred" | "hundreds" | "cents")
}

fn large_scale(word: &str) -> Option<f64> {
    Some(match word {
        "mil" | "thousand" => 1e3,
        "million" | "millon" | "millones" | "milio" | "milions" => 1e6,
        "billion" => 1e9,
        _ => return None,
    })
}

fn bare_singular_scale(word: &str) -> Option<f64> {
    Some(match word {
        "mil" | "thousand" => 1e3,
        "million" | "millon" | "milio" => 1e6,
        "billion" => 1e9,
        _ => return None,
    })
}

fn singular_article(word: &str) -> bool {
    matches!(word, "a" | "an" | "un" | "una")
}

/// Whether `val` (from `small_number_word`) can legally follow `current` inside a 0..999 group.
/// Rejects year-style or malformed pairs like "eighteen ninety" or "two three" instead of summing them.
fn can_append_small_number(current: f64, val: f64) -> bool {
    if val >= 100.0 {
        current == 0.0
    } else if val >= 10.0 {
        // Tens (20..=90), teens (10..=19), and Spanish 21..=29 only start a group or follow an exact hundred.
        current % 100.0 == 0.0
    } else {
        // Units (0..=9) only start a group, follow an exact hundred, or follow 20/30/.../90 (never 10..19 or 1..9).
        current % 10.0 == 0.0 && current % 100.0 != 10.0
    }
}

enum WordNumber {
    Valid(f64, usize),
    Invalid(usize),
}

/// Parse a written-out number phrase starting at `raw[start]` (e.g. "three thousand",
/// "setecientos mil", "half a billion", "a million and a half", "mil quinientos", "dos millones y medio").
/// Returns `Valid(value, tokens)` for well-formed numbers, or `Invalid(tokens)` for malformed /
/// year-style written sequences (e.g. two tens in a row) so we abstain instead of guessing.
fn parse_word_number(raw: &[String], start: usize) -> Option<WordNumber> {
    let token = |idx: usize| raw.get(idx).map(|s| s.trim_end_matches(['.', ',']));
    let first = token(start)?;

    // "half a billion", "medio millón", "mig milió".
    if half_word(first) {
        let mut idx = start + 1;
        if token(idx).is_some_and(singular_article) {
            idx += 1;
        }
        if let Some(scale) = token(idx).and_then(large_scale) {
            return Some(WordNumber::Valid(0.5 * scale, idx + 1 - start));
        }
        if token(idx).is_some_and(|w| hundred_multiplier(w) || matches!(w, "cien" | "ciento" | "cent")) {
            return Some(WordNumber::Valid(50.0, idx + 1 - start));
        }
        return None;
    }

    let mut total = 0.0_f64;
    let mut current = 0.0_f64;
    let mut last_scale = 0.0_f64;
    let mut idx = start;

    // "a thousand", "un millón", "a hundred", "a million and a half":
    // an article only starts a number when immediately followed by a scale or hundred.
    if singular_article(first) {
        let next = token(start + 1)?;
        if hundred_multiplier(next) || bare_singular_scale(next).is_some() {
            current = 1.0;
            idx = start + 1;
        } else if matches!(next, "cien" | "ciento" | "cent") {
            idx = start + 1;
        } else {
            return None;
        }
    } else if small_number_word(first).is_none() && bare_singular_scale(first).is_none() && first != "hundred" {
        return None;
    }

    while let Some(w) = token(idx) {
        if let Some(val) = small_number_word(w) {
            if !can_append_small_number(current, val) {
                return Some(WordNumber::Invalid(idx + 1 - start));
            }
            current += val;
            idx += 1;
        } else if matches!(w, "un" | "una") && current >= 20.0 && can_append_small_number(current, 1.0) {
            // Compound Spanish numbers like "treinta y un mil" or "ciento un euros".
            current += 1.0;
            idx += 1;
        } else if hundred_multiplier(w) {
            if current == 0.0 {
                current = 100.0;
            } else if (1.0..=19.0).contains(&current) {
                current *= 100.0;
            } else {
                return Some(WordNumber::Invalid(idx + 1 - start));
            }
            idx += 1;
        } else if let Some(scale) = large_scale(w) {
            if scale > last_scale && last_scale > 0.0 {
                // "mil millones", "dos mil millones".
                total = (total + current) * scale;
            } else {
                let factor = if current == 0.0 { 1.0 } else { current };
                total += factor * scale;
            }
            current = 0.0;
            last_scale = scale;
            idx += 1;
        } else if matches!(w, "and" | "y" | "i") {
            // "two hundred and fifty", "two and a half million", "dos millones y medio", "treinta y un mil".
            let mut next_idx = idx + 1;
            if token(next_idx).is_some_and(singular_article) && token(next_idx + 1).is_some_and(half_word) {
                next_idx += 1;
            }
            if token(next_idx).is_some_and(half_word) {
                if let Some(scale) = token(next_idx + 1).and_then(large_scale) {
                    total += (current + 0.5) * scale;
                    current = 0.0;
                    last_scale = scale;
                    idx = next_idx + 2;
                    continue;
                } else if last_scale > 0.0 {
                    total += 0.5 * last_scale;
                    last_scale = 0.0;
                    idx = next_idx + 1;
                    continue;
                } else if current > 0.0 {
                    current += 0.5;
                    idx = next_idx + 1;
                    continue;
                }
            }
            if token(next_idx).is_some_and(|n| {
                small_number_word(n).is_some_and(|val| can_append_small_number(current, val))
                    || (matches!(n, "un" | "una") && current >= 20.0 && can_append_small_number(current, 1.0))
            }) {
                idx = next_idx;
            } else {
                break;
            }
        } else {
            break;
        }
    }

    if idx == start {
        return None;
    }
    Some(WordNumber::Valid(total + current, idx - start))
}

/// Split a trailing space-grouped decimal chunk like "456,78" or "500.75" into ("456", "78").
fn split_grouped_decimal(token: &str) -> Option<(&str, &str)> {
    let sep_idx = token.find(['.', ','])?;
    let (int_part, rest) = token.split_at(sep_idx);
    let frac_part = &rest[1..];
    if int_part.len() == 3
        && !frac_part.is_empty()
        && int_part.chars().all(|c| c.is_ascii_digit())
        && frac_part.chars().all(|c| c.is_ascii_digit())
    {
        Some((int_part, frac_part))
    } else {
        None
    }
}

/// The words of a question: currencies as their codes, a number whole however it is written
/// ("1.500", "3 456,78", "10 000", "20 mil", "three thousand", "half a billion", "5k").
fn words(query: &str) -> Vec<Word> {
    let plain = without_accents(&query.to_lowercase());
    // "20euros" is two words, "eur/usd" too, "€250" and "100€ -> $" keep their symbols; a number keeps its separators.
    let mut raw: Vec<String> = vec![];
    let mut last = ' ';
    let mut chars = plain.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '$' && last.is_ascii_alphabetic() {
            // Keep currency prefixes joined ("US$", "CA$", and unsupported ones like "NZ$"/"HK$"
            // so they don't turn into USD), while leaving scale suffixes after digits ("3,5M$") separate.
            let is_scale_after_amount = raw.len() >= 2
                && raw.last().is_some_and(|w| AMOUNT_TOUCHING_UNPARSED.contains(&w.as_str()))
                && raw[raw.len() - 2].starts_with(|c: char| c.is_ascii_digit());
            if !is_scale_after_amount {
                raw.last_mut().unwrap().push('$');
                last = ' ';
                continue;
            }
        }
        if matches!(ch, '€' | '$' | '£' | '¥' | '%' | '+' | '*') {
            raw.push(ch.to_string());
            last = ' ';
            continue;
        }
        if ch == '.' && chars.peek() == Some(&'.') {
            // Pause dots ("...400", "..80") are punctuation, never a leading decimal point.
            while chars.next_if_eq(&'.').is_some() {}
            last = ' ';
            continue;
        }
        if matches!(ch, '.' | ',') && !last.is_ascii_alphanumeric() && chars.peek().is_some_and(char::is_ascii_digit) {
            // Leading decimal like ".75" or "$.25" means "0.75", never "75".
            raw.push("0.".to_string());
            last = '.';
            continue;
        }
        if ch == '→' || (ch == '-' && chars.peek() == Some(&'>')) {
            if ch == '-' {
                chars.next();
            }
            raw.push("->".to_string());
            last = ' ';
            continue;
        }
        let in_word = ch.is_ascii_alphanumeric() || (matches!(ch, '.' | ',') && last.is_ascii_digit());
        let joins = in_word && (last.is_ascii_alphanumeric() || matches!(last, '.' | ','));
        let splits = joins && ch.is_ascii_alphabetic() && ch != 'k' && !last.is_ascii_alphabetic();
        if in_word && (!joins || splits) {
            raw.push(String::new());
        }
        if in_word {
            raw.last_mut().unwrap().push(ch);
        }
        last = if in_word { ch } else { ' ' };
    }
    let mut out = vec![];
    let mut at = 0;
    while at < raw.len() {
        let named = NAMES.iter().find(|(name, _)| name.split(' ').enumerate().all(|(i, part)| raw.get(at + i).is_some_and(|word| word == part)));
        if let Some((name, code)) = named {
            out.push(Currency(code));
            at += name.split(' ').count();
            continue;
        }
        let word = raw[at].trim_end_matches(['.', ',']);
        if UNPARSED_SCALES.contains(&word) {
            out.push(UnparsedAmount);
            at += 1;
            continue;
        }
        if AMOUNT_TOUCHING_UNPARSED.contains(&word) && matches!(out.last(), Some(Amount(_))) {
            out.push(UnparsedAmount);
            at += 1;
            continue;
        }
        if word == "x" && raw.get(at + 1).is_some_and(|n| n.starts_with(|c: char| c.is_ascii_digit())) {
            out.push(UnparsedAmount);
            at += 1;
            continue;
        }
        let preceded_by_unknown = matches!(out.last(), Some(Other(prev)) if !CONVERSION_WORDS.contains(&prev.as_str()));
        if word == "hundred" {
            if let Some(Amount(amount)) = out.last_mut() {
                *amount *= 100.0;
                at += 1;
                continue;
            }
            if preceded_by_unknown {
                out.push(UnparsedAmount);
                at += 1;
                continue;
            }
        } else if matches!(word, "hundreds" | "cents") || (word == "cent" && preceded_by_unknown) {
            // Bare "cents" (either French "cinq cents" or fractional "50 cents USD"), "hundreds",
            // or "cent" after an unparsed word ("deux cent") must never silently convert as 1 or 100.
            out.push(UnparsedAmount);
            at += 1;
            continue;
        }
        if let Some(times) = large_scale(word) {
            if let Some(Amount(amount)) = out.last_mut() {
                *amount *= times;
                at += 1;
                continue;
            }
            if preceded_by_unknown || bare_singular_scale(word).is_none() {
                // An unknown word before a scale or a bare plural scale without a count
                // (e.g. "millones de euros"): never guess 1,000 or 1,000,000.
                out.push(UnparsedAmount);
                at += 1;
                continue;
            }
        }
        if let Some(parsed) = parse_word_number(&raw, at) {
            match parsed {
                WordNumber::Valid(value, consumed) => {
                    out.push(Amount(value));
                    at += consumed;
                }
                WordNumber::Invalid(consumed) => {
                    out.push(UnparsedAmount);
                    at += consumed;
                }
            }
            continue;
        }
        if half_word(word) {
            // Standalone "half"/"medio" without a scale (e.g. "half a euro"): never default to 1.
            out.push(UnparsedAmount);
            at += 1;
            continue;
        }
        at += 1;
        if let Some(thousands) = word.strip_suffix('k').and_then(written_number) {
            out.push(Amount(thousands * 1e3));
        } else if word.starts_with(|c: char| c.is_ascii_digit()) {
            // "10 000" and "3 456,78": groups of three after the first belong to the same number.
            let mut whole = word.to_string();
            let grouped = |text: &str| text.len() <= 3 && !text.starts_with('0') && text.chars().all(|c| c.is_ascii_digit());
            if grouped(&whole) && raw[at - 1] == word {
                while let Some(next) = raw.get(at) {
                    let trimmed = next.trim_end_matches(['.', ',']);
                    if trimmed.len() == 3 && trimmed.chars().all(|c| c.is_ascii_digit()) {
                        whole.push_str(trimmed);
                        at += 1;
                    } else if let Some((int_part, frac_part)) = split_grouped_decimal(trimmed) {
                        whole.push_str(int_part);
                        whole.push('.');
                        whole.push_str(frac_part);
                        at += 1;
                        break;
                    } else {
                        break;
                    }
                }
            }
            out.push(written_number(&whole).map_or_else(|| Other(whole), Amount));
        } else {
            out.push(Other(word.to_string()));
        }
    }
    out
}

/// A number as people write it: "1,000", "1.000", "1.250,50", "12,5". Groups of three after a
/// separator are thousands.
fn written_number(token: &str) -> Option<f64> {
    if !token.starts_with(|c: char| c.is_ascii_digit()) || !token.chars().all(|c| c.is_ascii_digit() || c == '.' || c == ',') {
        return None;
    }
    let Some(last) = token.rfind(['.', ',']) else { return token.parse().ok() };
    let (whole, end) = (&token[..last], &token[last + 1..]);
    let separator = &token[last..=last];
    let digits: String = whole.chars().filter(char::is_ascii_digit).collect();
    let thousands = end.len() == 3 && digits != "0" && whole.split(separator).next().is_some_and(|first| first.len() <= 3);
    if thousands { format!("{digits}{end}").parse().ok() } else { format!("{digits}.{end}").parse().ok() }
}

fn is(word: Option<&Word>, any: &[&str]) -> bool {
    matches!(word, Some(Other(word)) if any.contains(&word.as_str()))
}

fn could_be_a_year(amount: f64) -> bool {
    (1900.0..2100.0).contains(&amount) && amount.fract() == 0.0
}

/// Whether the query asks for a historical or dated exchange rate (yesterday, last month,
/// a month name, or a past year that is not itself the amount being converted).
fn asks_about_past_date(words: &[Word], priced: &[(f64, &'static str, usize, usize)], current_year: i32) -> bool {
    for (idx, word) in words.iter().enumerate() {
        match word {
            Other(w) if PAST_WORDS.contains(&w.as_str()) || MONTHS.contains(&w.as_str()) => return true,
            Amount(val) if could_be_a_year(*val) && (*val as i32) < current_year => {
                let is_priced = priced.iter().any(|&(_, _, start, end)| (start..end).contains(&idx));
                if !is_priced {
                    return true;
                }
            }
            _ => {}
        }
    }
    false
}

/// Every amount that has a currency, and where the two of them begin and end: "250 pounds",
/// "2,000 of dollars", "EUR 2000", "€250".
fn priced(words: &[Word]) -> Vec<(f64, &'static str, usize, usize)> {
    let mut found = vec![];
    for (at, word) in words.iter().enumerate() {
        let Amount(amount) = word else { continue };
        let linked = usize::from(is(words.get(at + 1), &["of", "from", "de", "d"]));
        if let Some(Currency(code)) = words.get(at + 1 + linked) {
            found.push((*amount, *code, at, at + 2 + linked));
        } else if let Some(Currency(code)) = at.checked_sub(1).and_then(|before| words.get(before)) {
            // "pounds to euros 2026" is a year; "USD 1950 in EUR" is not.
            let more = words[at..].iter().any(|word| matches!(word, Currency(_)));
            let pair_before = at >= 3 && matches!(words[at - 3], Currency(_)) && is(words.get(at - 2), INTO)
                || at >= 2 && matches!(words[at - 2], Currency(_));
            if !pair_before && (more || !could_be_a_year(*amount)) {
                found.push((*amount, *code, at - 1, at + 1));
            }
        }
    }
    found
}

/// The first currency a question names.
pub fn first_named(query: &str) -> Option<String> {
    words(query).iter().find_map(|word| match word {
        Currency(code) => Some(code.to_uppercase()),
        _ => None,
    })
}

/// From, to and how much, for today's live exchange rate.
pub fn asked(query: &str) -> Option<(String, String, f64)> {
    asked_in_year(query, time::OffsetDateTime::now_utc().year())
}

fn asked_in_year(query: &str, current_year: i32) -> Option<(String, String, f64)> {
    let words = words(query);
    if words.iter().any(|w| matches!(w, UnparsedAmount)) {
        return None;
    }
    let mut codes: Vec<&str> = vec![];
    for word in &words {
        if let Currency(code) = word {
            if !codes.contains(code) {
                codes.push(code);
            }
        }
    }
    let priced = priced(&words);
    // Multiple amounts (two currencies, a range like "20-30 euros", or a sum) or a past date
    // cannot use today's single-amount live rate.
    let non_year_amounts = words
        .iter()
        .enumerate()
        .filter(|(idx, word)| match word {
            Amount(v) => {
                let is_current_year = could_be_a_year(*v)
                    && (*v as i32) == current_year
                    && !priced.iter().any(|&(_, _, start, end)| (start..end).contains(idx));
                !is_current_year
            }
            _ => false,
        })
        .count();
    if codes.len() < 2
        || priced.iter().any(|one| one.1 != priced[0].1)
        || non_year_amounts > 1
        || asks_about_past_date(&words, &priced, current_year)
    {
        return None;
    }
    // "75 pounds, how many yen": an amount of one, asked in the other.
    let asked_in = words.windows(2).find_map(|w| match &w[1] {
        Currency(code) if is(w.first(), HOW_MANY) => Some(*code),
        _ => None,
    });
    // "francos suizos a euros" or "€250 a dólares": "a" joins them right between two currencies or after a priced amount.
    let joined_by_a = priced.iter().any(|&(_, _, _, end)| is(words.get(end), &["a"]) && matches!(words.get(end + 1), Some(Currency(_))))
        || words.windows(3).any(|w| matches!((&w[0], &w[2]), (Currency(_), Currency(_))) && is(w.get(1), &["a"]));
    let lower = crate::text_safe::lower(&query);
    if !joined_by_a
        && !(asked_in.is_some() && !priced.is_empty())
        && !["exchange rate", "convert", " to ", " in ", " into ", " en ", " em ", " naar ", "cambio", "convierte", "/", "->", "→"]
            .iter()
            .any(|joint| lower.contains(joint))
    {
        return None;
    }
    // "How many euros are 250 pounds": the amount's own currency is the one changed, and the one
    // asked "how many" of is what it is changed into, whichever is written first.
    let from = priced.first().map(|one| one.1);
    if from == Some(codes[1]) || (from.is_none() && asked_in == Some(codes[0])) {
        codes.swap(0, 1);
    }
    // An amount anywhere else in the question, but never a year.
    let loose = words.iter().find_map(|word| match word {
        Amount(amount) if !could_be_a_year(*amount) => Some(*amount),
        _ => None,
    });
    let amount = priced.first().map(|one| one.0).or(loose).unwrap_or(1.0);
    Some((codes[0].to_uppercase(), codes[1].to_uppercase(), amount))
}

/// Whether the message is nothing but "this much of one currency in another" for today's rate.
/// Only then does it skip the router: every non-amount, non-currency word must be a known
/// conversion word or filler, so stories, reminders, translations, past-date questions, or
/// personal statements always go through the router.
pub fn is_only_a_conversion(message: &str) -> bool {
    is_only_a_conversion_in_year(message, time::OffsetDateTime::now_utc().year())
}

fn is_only_a_conversion_in_year(message: &str, current_year: i32) -> bool {
    let words = words(message);
    if words.iter().any(|w| matches!(w, UnparsedAmount)) {
        return false;
    }
    let priced = priced(&words);
    let [(_, from, start, end)] = priced[..] else { return false };
    if asks_about_past_date(&words, &priced, current_year) {
        return false;
    }
    let currencies = words.iter().filter(|word| matches!(word, Currency(_))).count();
    let amounts = words.iter().filter(|word| matches!(word, Amount(_))).count();
    let others = words.len() - currencies - amounts;
    let only_conversion_words = words.iter().all(|word| match word {
        Other(w) => CONVERSION_WORDS.contains(&w.as_str()),
        Amount(_) | Currency(_) => true,
        UnparsedAmount => false,
    });
    let is_target = |at: usize| matches!(words.get(at), Some(Currency(code)) if *code != from);
    let into = is(words.get(end), INTO) && is_target(end + 1) && !is(words.get(end + 2), INTO);
    let how_many = (0..words.len()).any(|at| is(words.get(at), HOW_MANY) && is_target(at + 1) && !(start..end).contains(&at));
    let quotes_something = message.trim().contains(['\n', ':', ';', '"', '\u{201c}', '\u{ab}']);
    currencies == 2 && amounts == 1 && (into || how_many) && others <= 6 && only_conversion_words && !quotes_something
}

#[cfg(test)]
mod tests {
    use super::{asked_in_year, first_named, is_only_a_conversion_in_year};

    const YEAR: i32 = 2026;

    fn pair(query: &str) -> Option<(String, String, f64)> {
        asked_in_year(query, YEAR)
    }
    fn bare(query: &str) -> bool {
        is_only_a_conversion_in_year(query, YEAR)
    }
    fn is(from: &str, to: &str, amount: f64) -> Option<(String, String, f64)> {
        Some((from.into(), to.into(), amount))
    }

    #[test]
    fn the_pair_and_the_amount() {
        assert_eq!(pair("what is the exchange rate from usd to eur"), is("USD", "EUR", 1.0));
        assert_eq!(pair("convert 100 usd to jpy"), is("USD", "JPY", 100.0));
        // In Spanish, with accents, and the longest name first (2026-10-11).
        assert_eq!(pair("¿A cuánto está el dólar en euros?"), is("USD", "EUR", 1.0));
        assert_eq!(pair("convierte 50 libras esterlinas a euros"), is("GBP", "EUR", 50.0));
        assert_eq!(pair("tipo de cambio euro peso mexicano"), is("EUR", "MXN", 1.0));
        assert_eq!(pair("canadian dollar to euro"), is("CAD", "EUR", 1.0));
        assert_eq!(pair("100 australian dollars in us dollars"), is("AUD", "USD", 100.0));
        assert_eq!(pair("EUR/GBP"), is("EUR", "GBP", 1.0));
        assert_eq!(pair("cuánto cuesta un café en Madrid"), None);
        assert_eq!(pair("price of bitcoin in dollars"), None);
        // A currency is a whole word.
        assert_eq!(pair("the euros spent in neuroscience"), None);
        assert_eq!(pair("una leyenda en euros"), None);
        assert_eq!(first_named("cuánto cuesta una leyenda en libras").as_deref(), Some("GBP"));
    }

    #[test]
    fn a_number_as_people_write_it() {
        assert_eq!(pair("1,500 dollars in yen"), is("USD", "JPY", 1500.0));
        assert_eq!(pair("1.500 dólares en euros"), is("USD", "EUR", 1500.0));
        assert_eq!(pair("12,5 francos suizos a euros"), is("CHF", "EUR", 12.5));
        assert_eq!(pair("1,250.75 usd to cad"), is("USD", "CAD", 1250.75));
        assert_eq!(pair("0.125 usd to jpy"), is("USD", "JPY", 0.125));
        assert_eq!(pair(".75 euros in dollars"), is("EUR", "USD", 0.75));
        assert_eq!(pair("$.25 to eur"), is("USD", "EUR", 0.25));
        assert_eq!(pair(",5 pounds to eur"), is("GBP", "EUR", 0.5));
        assert_eq!(pair("...400 yen in euros"), is("JPY", "EUR", 400.0));
        assert_eq!(pair("uh..80 dollars in euros"), is("USD", "EUR", 80.0));
        assert_eq!(pair("well...50 pounds to eur"), is("GBP", "EUR", 50.0));
        assert_eq!(pair("40 euros into dollars"), is("EUR", "USD", 40.0));
        assert!(bare("40 euros into dollars"));
        assert!(bare(".75 euros in dollars"));
        assert_eq!(pair("35 000 rupees in pounds"), is("INR", "GBP", 35000.0));
        assert_eq!(pair("4 200 000 yenes en dólares"), is("JPY", "USD", 4_200_000.0));
        assert_eq!(pair("3 456,78 euros en dólares"), is("EUR", "USD", 3456.78));
        assert_eq!(pair("2 500.25 pounds to yen"), is("GBP", "JPY", 2500.25));
        assert_eq!(pair("60 mil libras en euros"), is("GBP", "EUR", 60000.0));
        assert_eq!(pair("2,5 millones de euros en dólares"), is("EUR", "USD", 2_500_000.0));
        assert_eq!(pair("3 million yen to euros"), is("JPY", "EUR", 3_000_000.0));
        assert_eq!(pair("7k gbp to usd"), is("GBP", "USD", 7000.0));
        assert_eq!(pair("75euros in dollars"), is("EUR", "USD", 75.0));
    }

    #[test]
    fn written_number_words_are_multiplied_or_refused() {
        assert_eq!(pair("three thousand pounds in euros"), is("GBP", "EUR", 3000.0));
        assert_eq!(pair("cuatro mil euros en dólares"), is("EUR", "USD", 4000.0));
        assert_eq!(pair("seis millones de pesos mexicanos a euros"), is("MXN", "EUR", 6_000_000.0));
        assert_eq!(pair("half a billion yen in euros"), is("JPY", "EUR", 500_000_000.0));
        assert_eq!(pair("medio millón de dólares en euros"), is("USD", "EUR", 500_000.0));
        assert_eq!(pair("forty thousand rupees to pounds"), is("INR", "GBP", 40_000.0));
        assert_eq!(pair("setecientos mil yenes en euros"), is("JPY", "EUR", 700_000.0));
        assert_eq!(pair("eight hundred euros in dollars"), is("EUR", "USD", 800.0));
        assert_eq!(pair("mil euros en dólares"), is("EUR", "USD", 1000.0));
        assert_eq!(pair("mil quinientos euros en dólares"), is("EUR", "USD", 1500.0));
        assert_eq!(pair("cuánto son mil euros en dólares"), is("EUR", "USD", 1000.0));
        assert_eq!(pair("a thousand six hundred pounds in euros"), is("GBP", "EUR", 1600.0));
        assert_eq!(pair("a million and a half dollars in euros"), is("USD", "EUR", 1_500_000.0));
        assert_eq!(pair("un millón y medio de euros a dólares"), is("EUR", "USD", 1_500_000.0));
        assert_eq!(pair("a hundred and fifty euros in dollars"), is("EUR", "USD", 150.0));
        assert_eq!(pair("treinta y un mil euros en dólares"), is("EUR", "USD", 31_000.0));
        assert_eq!(pair("dos mil millones de yenes en euros"), is("JPY", "EUR", 2_000_000_000.0));
        assert_eq!(pair("two and a half million yen to euros"), is("JPY", "EUR", 2_500_000.0));
        assert_eq!(pair("dos millones y medio de euros a dólares"), is("EUR", "USD", 2_500_000.0));
        // Unparsed foreign number word before a scale must never default to 1, 100 or 1,000.
        assert_eq!(pair("cinq mille euros en dollars"), None);
        assert!(!bare("cinq mille euros en dollars"));
        assert_eq!(pair("vier tausend euro in dollar"), None);
        assert!(!bare("vier tausend euro in dollar"));
        assert_eq!(pair("cinq cents euros en dollars"), None);
        assert_eq!(pair("deux cent euros en dollars"), None);
        assert_eq!(pair("cinq million euros en dollars"), None);
        assert_eq!(pair("50 cents USD in EUR"), None);
        assert_eq!(pair("5 hundred euros in dollars"), is("EUR", "USD", 500.0));
        assert_eq!(pair("dos cents euros en dòlars"), is("EUR", "USD", 200.0));
        // Short scale letters, decimal words, standalone fractions/quantities, math ops, and malformed tens must abstain.
        assert_eq!(pair("4m pounds in euros"), None);
        assert_eq!(pair("3,5 M$ to eur"), None);
        assert_eq!(pair("6mn usd to gbp"), None);
        assert_eq!(pair("2bn eur in usd"), None);
        assert_eq!(pair("three point four million dollars in euros"), None);
        assert_eq!(pair("cuatro coma ocho millones de euros en dólares"), None);
        assert_eq!(pair("medio euro en dólares"), None);
        assert_eq!(pair("una docena de libras en euros"), None);
        assert_eq!(pair("eighteen eighty five euros in dollars"), None);
        assert!(!bare("eighteen eighty five euros in dollars"));
        assert_eq!(pair("twenty forty pounds in euros"), None);
        assert_eq!(pair("20% of 100 euros in dollars"), None);
        assert_eq!(pair("100 + 50 euros in dollars"), None);
        assert_eq!(pair("3x 40 euros in dollars"), None);
        assert_eq!(pair("20-30 euros in dollars"), None);
        assert_eq!(pair("50 euros and 20 euros in dollars"), None);
        assert_eq!(pair("NZ$40 to euros"), None);
        assert_eq!(pair("B$40 to euros"), None);
        assert_eq!(pair("30 centimos de euro en dolares"), None);
    }

    #[test]
    fn a_year_and_past_dates_never_use_todays_rate() {
        // Current year in a search query is fine.
        assert_eq!(pair("pounds to euros 2026"), is("GBP", "EUR", 1.0));
        // Priced amounts between 1900 and 2099 are amounts, not years.
        assert_eq!(pair("change GBP 2020 to CHF"), is("GBP", "CHF", 2020.0));
        assert_eq!(pair("CAD 1999 in EUR"), is("CAD", "EUR", 1999.0));
        assert_eq!(pair("convert 2050 from pounds to dollars"), is("GBP", "USD", 2050.0));
        assert_eq!(pair("eur to usd 500"), is("EUR", "USD", 500.0));
        // Historical / dated queries must NOT get today's live rate.
        assert_eq!(pair("swiss francs to yen rate August 2024"), None);
        assert_eq!(pair("2000 yen to euros in 2024"), None);
        assert_eq!(pair("what was 50 GBP in EUR last October"), None);
        assert_eq!(pair("80 euros in dollars yesterday"), None);
        assert_eq!(pair("cuánto eran 90 dólares en euros ayer"), None);
        assert!(!bare("80 euros in dollars yesterday"));
        assert!(!bare("2000 yen to euros in 2024"));
    }

    #[test]
    fn changed_from_the_currency_of_the_amount() {
        assert_eq!(pair("cuántos dólares son 80 euros"), is("EUR", "USD", 80.0));
        assert_eq!(pair("how many yen in 20 dollars"), is("USD", "JPY", 20.0));
        assert_eq!(pair("how many yen in a dollar"), is("USD", "JPY", 1.0));
        assert_eq!(pair("how many euros are GBP 250"), is("GBP", "EUR", 250.0));
        assert_eq!(pair("quantes lliures són 90 dòlars"), is("USD", "GBP", 90.0));
        assert_eq!(pair("80 euros en dólares"), is("EUR", "USD", 80.0));
        assert_eq!(pair("got 30 swiss francs how many dollars"), is("CHF", "USD", 30.0));
        assert_eq!(pair("si cambio 60 dólares cuántos yenes son"), is("USD", "JPY", 60.0));
    }

    #[test]
    fn an_amount_of_each_is_not_a_conversion() {
        assert_eq!(pair("tengo 5 euros a mano y 3 dólares"), None);
        assert_eq!(pair("it cost 5 euros and 3 dollars more"), None);
        assert_eq!(pair("should I take 80 pounds or 90 euros in cash to Dublin"), None);
        assert_eq!(pair("it cost $5 and €3"), None);
    }

    #[test]
    fn only_a_bare_conversion_skips_the_router() {
        for q in [
            "40 yen in euros",
            "how much is 65 pounds in euros?",
            "cuántos euros son 45 libras",
            "quants euros són 45 lliures?",
            "can you convert 70 CAD to EUR for me",
            "change GBP 2020 to CHF",
            "35 000 rupees in pounds",
            "3 456,78 euros en dólares",
            "three thousand pounds in euros",
            "eight hundred euros in dollars",
            "€250 in pounds",
            "250€ a dólares",
            "$50 to €",
            "100€ -> $",
            "CA$50 in euros",
            "what's €50 in dollars?",
            "a million and a half dollars in euros",
        ] {
            assert!(bare(q), "{q}");
        }
        assert_eq!(pair("€250 in pounds"), is("EUR", "GBP", 250.0));
        assert_eq!(pair("250€ a dólares"), is("EUR", "USD", 250.0));
        assert_eq!(pair("€250 a dólares"), is("EUR", "USD", 250.0));
        assert_eq!(pair("$50 to €"), is("USD", "EUR", 50.0));
        assert_eq!(pair("£40 in usd"), is("GBP", "USD", 40.0));
        assert_eq!(pair("¥10 000 to eur"), is("JPY", "EUR", 10_000.0));
        assert_eq!(pair("CA$50 in euros"), is("CAD", "EUR", 50.0));
        assert_eq!(pair("US$80 to EUR"), is("USD", "EUR", 80.0));
        assert_eq!(pair("100€ -> $"), is("EUR", "USD", 100.0));
        for other in [
            "give us $50 in euros",
            "is the euro in better shape than the dollar",
            "Put this into Italian: the room is 70 pounds in cash, no euros",
            "write a poem about a tourist who loses 30 euros in Boston and finds a dollar",
            "write a joke about 20 dollars in euros",
            "explain 100€ in dollars",
            "I owe Carlos 300 euros in dollars",
            "my rent is 1400 euros in dollars",
            "set aside 150 dollars in euros each month",
            "alert me to swap 180 euros to dollars",
            "transfer Luis 60 euros in dollars",
            "translate 35 euros in dollars to German",
            "how do you spell 35 euros in dollars",
            "is 35 dollars in euros enough for dinner",
            "it cost $5 and €3",
            "Dile a Nuria que le debo 40 euros y que se los pago en dólares cuando vuelva de viaje",
            "my rent went up 90 pounds in May, should I ask to pay it in euros instead?",
            "should I take 80 pounds or 90 euros in cash to Dublin",
            "2000 yen to euros in 2024",
            "say it costs 30 pounds in euros in Portuguese",
            "corrige esta frase: \"cuesta 30 euros en dólares\"",
        ] {
            assert!(!bare(other), "{other}");
        }
    }
}
