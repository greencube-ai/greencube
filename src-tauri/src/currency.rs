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
    ("yen", "jpy"), ("yens", "jpy"), ("yenes", "jpy"), ("yuan", "cny"), ("yuans", "cny"), ("yuanes", "cny"), ("renminbi", "cny"),
    ("rupees", "inr"), ("rupee", "inr"), ("rupias", "inr"),
    ("usd", "usd"), ("eur", "eur"), ("gbp", "gbp"), ("jpy", "jpy"), ("cad", "cad"), ("aud", "aud"), ("chf", "chf"),
    ("cny", "cny"), ("inr", "inr"), ("mxn", "mxn"),
    ("us $", "usd"), ("ca $", "cad"), ("au $", "aud"), ("mx $", "mxn"),
    ("€", "eur"), ("$", "usd"), ("£", "gbp"), ("¥", "jpy"),
];

#[derive(Clone, Debug, PartialEq)]
enum Word {
    Amount(f64),
    Currency(&'static str),
    Other(String),
}
use Word::{Amount, Currency, Other};

/// The words of a question: currencies as their codes, a number whole however it is written
/// ("1.500", "10 000", "20 mil", "2 million", "5k").
fn words(query: &str) -> Vec<Word> {
    let plain = without_accents(&query.to_lowercase());
    // "20euros" is two words, "eur/usd" too, "€250" and "100€ -> $" keep their symbols; a number keeps its separators.
    let mut raw: Vec<String> = vec![];
    let mut last = ' ';
    let mut chars = plain.chars().peekable();
    while let Some(ch) = chars.next() {
        if matches!(ch, '€' | '$' | '£' | '¥') {
            raw.push(ch.to_string());
            last = ' ';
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
        at += 1;
        let times = match word {
            "mil" | "thousand" => 1e3,
            "million" | "millions" | "millon" | "millones" | "milio" | "milions" => 1e6,
            _ => 0.0,
        };
        if times > 0.0 {
            match out.last_mut() {
                Some(Amount(amount)) => *amount *= times,
                _ => out.push(Amount(times)),
            }
        } else if let Some(thousands) = word.strip_suffix('k').and_then(written_number) {
            out.push(Amount(thousands * 1e3));
        } else if word.starts_with(|c: char| c.is_ascii_digit()) {
            // "10 000": groups of three after the first belong to the same number.
            let mut whole = word.to_string();
            let grouped = |text: &str| text.len() <= 3 && !text.starts_with('0') && text.chars().all(|c| c.is_ascii_digit());
            if grouped(&whole) && raw[at - 1] == word {
                while let Some(next) = raw.get(at) {
                    let digits = next.trim_end_matches(['.', ',']);
                    if digits.len() != 3 || !digits.chars().all(|c| c.is_ascii_digit()) {
                        break;
                    }
                    whole.push_str(digits);
                    at += 1;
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

const INTO: &[&str] = &["to", "in", "into", "en", "a", "->"];
const HOW_MANY: &[&str] = &["many", "much", "cuantos", "cuantas", "quants", "quantes"];
/// Short creative, editing or explanation asks ("write a joke about 20 dollars in euros")
/// are not rate conversions and must go through the normal router.
const NON_CONVERSION: &[&str] = &[
    "joke", "chiste", "acudit", "poem", "poema", "story", "cuento", "historia",
    "translate", "traduce", "tradueix", "explain", "explica", "write", "escribe", "escriu",
    "email", "correo", "correu", "essay", "article", "song", "cancion", "canco",
    "riddle", "adivinanza",
];

fn could_be_a_year(amount: f64) -> bool {
    (1900.0..2100.0).contains(&amount) && amount.fract() == 0.0
}

/// Every amount that has a currency, and where the two of them begin and end: "250 pounds",
/// "2,000 of dollars", "EUR 2000".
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

/// From, to and how much.
pub fn asked(query: &str) -> Option<(String, String, f64)> {
    let words = words(query);
    let mut codes: Vec<&str> = vec![];
    for word in &words {
        if let Currency(code) = word {
            if !codes.contains(code) {
                codes.push(code);
            }
        }
    }
    let priced = priced(&words);
    // An amount of each is a comparison, a bill or a story.
    if codes.len() < 2 || priced.iter().any(|one| one.1 != priced[0].1) {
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
        && !["exchange rate", "convert", " to ", " in ", " en ", "cambio", "convierte", "/", "->", "→"].iter().any(|joint| lower.contains(joint))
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

/// Whether the message is nothing but "this much of one currency in another". Only then does it
/// skip the router: a translation, a story or a letter with prices in it is not a question about
/// rates, and what it says is nobody else's business.
pub fn is_only_a_conversion(message: &str) -> bool {
    let words = words(message);
    let priced = priced(&words);
    let [(_, from, start, end)] = priced[..] else { return false };
    let currencies = words.iter().filter(|word| matches!(word, Currency(_))).count();
    let amounts = words.iter().filter(|word| matches!(word, Amount(_))).count();
    let others = words.len() - currencies - amounts;
    let is_target = |at: usize| matches!(words.get(at), Some(Currency(code)) if *code != from);
    let into = is(words.get(end), INTO) && is_target(end + 1) && !is(words.get(end + 2), INTO);
    let how_many = (0..words.len()).any(|at| is(words.get(at), HOW_MANY) && is_target(at + 1) && !(start..end).contains(&at));
    let quotes_something = message.trim().contains(['\n', ':', ';', '"', '\u{201c}', '\u{ab}']);
    let asks_something_else = words.iter().any(|word| matches!(word, Other(w) if NON_CONVERSION.contains(&w.as_str())));
    currencies == 2 && amounts == 1 && (into || how_many) && others <= 6 && !quotes_something && !asks_something_else
}

#[cfg(test)]
mod tests {
    use super::{asked, first_named, is_only_a_conversion};

    fn pair(query: &str) -> Option<(String, String, f64)> {
        asked(query)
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
        assert_eq!(pair("35 000 rupees in pounds"), is("INR", "GBP", 35000.0));
        assert_eq!(pair("4 200 000 yenes en dólares"), is("JPY", "USD", 4_200_000.0));
        assert_eq!(pair("60 mil libras en euros"), is("GBP", "EUR", 60000.0));
        assert_eq!(pair("2,5 millones de euros en dólares"), is("EUR", "USD", 2_500_000.0));
        assert_eq!(pair("3 million yen to euros"), is("JPY", "EUR", 3_000_000.0));
        assert_eq!(pair("7k gbp to usd"), is("GBP", "USD", 7000.0));
        assert_eq!(pair("75euros in dollars"), is("EUR", "USD", 75.0));
    }

    #[test]
    fn a_year_is_not_an_amount_unless_it_has_a_currency() {
        assert_eq!(pair("swiss francs to yen rate March 2025"), is("CHF", "JPY", 1.0));
        assert_eq!(pair("pounds to euros 2026"), is("GBP", "EUR", 1.0));
        assert_eq!(pair("2000 yen to euros in 2025"), is("JPY", "EUR", 2000.0));
        assert_eq!(pair("change GBP 2020 to CHF"), is("GBP", "CHF", 2020.0));
        assert_eq!(pair("CAD 1999 in EUR"), is("CAD", "EUR", 1999.0));
        assert_eq!(pair("convert 2050 from pounds to dollars"), is("GBP", "USD", 2050.0));
        assert_eq!(pair("eur to usd 500"), is("EUR", "USD", 500.0));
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
    }

    #[test]
    fn only_a_bare_conversion_skips_the_router() {
        for bare in [
            "40 yen in euros",
            "how much is 65 pounds in euros?",
            "cuántos euros son 45 libras",
            "quants euros són 45 lliures?",
            "can you convert 70 CAD to EUR for me",
            "change GBP 2020 to CHF",
            "35 000 rupees in pounds",
            "€250 in pounds",
            "250€ a dólares",
            "$50 to €",
            "100€ -> $",
            "CA$50 in euros",
        ] {
            assert!(is_only_a_conversion(bare), "{bare}");
        }
        assert_eq!(pair("€250 in pounds"), is("EUR", "GBP", 250.0));
        assert_eq!(pair("250€ a dólares"), is("EUR", "USD", 250.0));
        assert_eq!(pair("€250 a dólares"), is("EUR", "USD", 250.0));
        assert_eq!(pair("$50 to €"), is("USD", "EUR", 50.0));
        assert_eq!(pair("£40 in usd"), is("GBP", "USD", 40.0));
        assert_eq!(pair("¥10 000 to eur"), is("JPY", "EUR", 10_000.0));
        assert_eq!(pair("CA$50 in euros"), is("CAD", "EUR", 50.0));
        assert_eq!(pair("100€ -> $"), is("EUR", "USD", 100.0));
        assert_eq!(pair("it cost $5 and €3"), None);
        for other in [
            "is the euro in better shape than the dollar",
            "Put this into Italian: the room is 70 pounds in cash, no euros",
            "write a poem about a tourist who loses 30 euros in Boston and finds a dollar",
            "write a joke about 20 dollars in euros",
            "explain 100€ in dollars",
            "it cost $5 and €3",
            "Dile a Nuria que le debo 40 euros y que se los pago en dólares cuando vuelva de viaje",
            "my rent went up 90 pounds in May, should I ask to pay it in euros instead?",
            "should I take 80 pounds or 90 euros in cash to Dublin",
            "2000 yen to euros in 2025",
            "say it costs 30 pounds in euros in Portuguese",
            "corrige esta frase: \"cuesta 30 euros en dólares\"",
        ] {
            assert!(!is_only_a_conversion(other), "{other}");
        }
    }
}
