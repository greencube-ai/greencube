//! Punnett squares worked out by code. A genetics cross is exact: from the two
//! parents' genotypes the square follows by rule, so the app fills it in and the
//! engine spends nothing on it and cannot get a cell wrong. A question crossing
//! two heterozygous pea plants came back with the ratio in words and no square
//! on E2B and Qwen alike (graders, 2026-11-05).

use serde_json::{json, Value};

/// Words that say the message is about a genetic cross, accents already gone.
const CROSS_WORDS: &[&str] = &[
    "cross", "crosses", "crossed", "cruce", "cruces", "cruza", "cruzar", "cruzamos", "cruzan", "cruzo",
    "punnett", "offspring", "descendencia", "descendientes", "progeny", "progenie",
    "heterozygous", "heterocigoto", "heterocigotos", "heterocigota", "heterocigotas",
    "homozygous", "homocigoto", "homocigotos", "homocigota", "homocigotas",
    "genotype", "genotypes", "genotipo", "genotipos", "f1", "f2",
    "dominant", "recessive", "dominante", "dominantes", "recesivo", "recesiva", "recesivos", "allele", "alleles", "alelo", "alelos",
    "inherit", "inherits", "inherited", "hereda", "heredan", "herencia",
];

/// The square for the first cross the message names, as a table card.
pub fn square_to_show(message: &str, spanish: bool) -> Option<Value> {
    let plain = crate::routing::normalize(message);
    if !plain.split_whitespace().any(|word| CROSS_WORDS.contains(&word)) {
        return None;
    }
    let (mother, father) = first_cross(message)?;
    let mut card = square(&mother, &father, spanish);
    // Asked for the F2 too ("AA con aa, qué sale en la F1 y luego en la F2"): the F1
    // is all one genotype, so the F2 is that genotype crossed with itself. E2B gave
    // the F2 in words and wrong, "3 heterozygous to 1 homozygous" (robot, 2026-11-05).
    let f1 = card["rows"].as_array().and_then(|rows| {
        let cells: Vec<&str> = rows.iter().filter_map(|row| row.as_array()).flat_map(|row| row.iter().skip(1).filter_map(|c| c.as_str())).collect();
        let first = *cells.first()?;
        cells.iter().all(|c| *c == first).then(|| first.to_string())
    });
    if let Some(f1) = f1.filter(|f1| plain.split_whitespace().any(|w| w == "f2") && (f1 != &mother || f1 != &father)) {
        let mut second = square(&f1, &f1, spanish);
        second["title"] = json!(format!("F2: {}", second["title"].as_str().unwrap_or_default()));
        card["then"] = second;
    }
    Some(card)
}

/// The square of one cross, as a table card titled with its genotype ratio.
fn square(mother: &str, father: &str, spanish: bool) -> Value {
    let (mother, father) = (mother.to_string(), father.to_string());
    let (rows, columns) = (gametes(&mother), gametes(&father));
    let children: Vec<Vec<String>> = rows.iter().map(|a| columns.iter().map(|b| child(a, b)).collect()).collect();
    let mut header = vec!["♀ \\ ♂".to_string()];
    header.extend(columns.iter().cloned());
    let table: Vec<Vec<String>> = rows
        .iter()
        .zip(&children)
        .map(|(gamete, cells)| std::iter::once(gamete.clone()).chain(cells.iter().cloned()).collect())
        .collect();
    let name = if spanish { "Cuadro de Punnett" } else { "Punnett square" };
    let mut title = format!("{name}: {mother} × {father}");
    // One gene: the genotype ratio fits the title (1 TT : 2 Tt : 1 tt).
    if mother.len() == 2 {
        let mut counts: Vec<(String, usize)> = Vec::new();
        for genotype in children.iter().flatten() {
            match counts.iter_mut().find(|(seen, _)| seen == genotype) {
                Some((_, n)) => *n += 1,
                None => counts.push((genotype.clone(), 1)),
            }
        }
        counts.sort_by_key(|(genotype, _)| std::cmp::Reverse(genotype.chars().filter(char::is_ascii_uppercase).count()));
        let ratio: Vec<String> = counts.iter().map(|(genotype, n)| format!("{n} {genotype}")).collect();
        title.push_str(&format!(" ({})", ratio.join(" : ")));
    }
    json!({ "type": "table", "title": title, "columns": header, "rows": table })
}

/// A genotype as written: one gene ("Tt") or two ("AaBb"), each a capital or
/// small form of one letter, dominant first.
fn genotype(word: &str) -> Option<String> {
    let letters: Vec<char> = word.chars().collect();
    if !(letters.len() == 2 || letters.len() == 4) || !letters.iter().all(char::is_ascii_alphabetic) {
        return None;
    }
    let genes: Vec<[char; 2]> = letters.chunks(2).map(|pair| [pair[0], pair[1]]).collect();
    if genes.iter().any(|[a, b]| a.to_ascii_lowercase() != b.to_ascii_lowercase()) {
        return None;
    }
    if genes.len() == 2 && genes[0][0].to_ascii_lowercase() == genes[1][0].to_ascii_lowercase() {
        return None;
    }
    // "aa" or "AA" alone could be a word ("AA batteries"); a genotype written with
    // one letter twice counts only beside the other form of it elsewhere.
    Some(genes.iter().map(|gene| ordered(gene[0], gene[1])).collect())
}

fn ordered(a: char, b: char) -> String {
    if b.is_ascii_uppercase() && a.is_ascii_lowercase() {
        format!("{b}{a}")
    } else {
        format!("{a}{b}")
    }
}

/// The first cross named, whichever way it comes first:
/// - two genotypes joined by a word that crosses them ("Tt × tt", "Aa con aa", "the
///   father is Ff and the mother ff"). Not any two in a row: in "two Bb mice are
///   crossed; what is the chance of a bb pup?" the second is the child asked about;
/// - one genotype said of both parents ("two Bb mice", "dos plantas Aa");
/// - two heterozygous parents of a gene the message gives a letter for ("tall (T)
///   … cross two heterozygous plants"). "A heterozygous plant crossed with a short
///   one" is a testcross, not this: no square rather than the wrong one.
fn first_cross(message: &str) -> Option<(String, String)> {
    let spaced = message.replace('×', " x ");
    let message = spaced.as_str();
    let mut words: Vec<(usize, &str)> = Vec::new();
    let mut start: Option<usize> = None;
    for (at, c) in message.char_indices().chain(std::iter::once((message.len(), ' '))) {
        match (c.is_alphanumeric(), start) {
            (true, None) => start = Some(at),
            (false, Some(from)) => {
                words.push((from, &message[from..at]));
                start = None;
            }
            _ => {}
        }
    }
    let lower: Vec<String> = words.iter().map(|(_, w)| crate::routing::normalize(w)).collect();
    let genotypes: Vec<(usize, String)> = words
        .iter()
        .enumerate()
        .filter_map(|(i, (_, word))| genotype(word).map(|g| (i, g)))
        .collect();
    let mixed = |g: &str| g.chars().any(|c| c.is_ascii_uppercase()) && g.chars().any(|c| c.is_ascii_lowercase());
    let any_mixed = genotypes.iter().any(|(_, g)| mixed(g.as_str()));
    const JOINS: &[&str] = &["x", "with", "and", "by", "vs", "versus", "con", "y", "por"];
    const BOTH: &[&str] = &["two", "both", "dos", "ambos", "ambas", "pair"];
    let named = genotypes
        .windows(2)
        .find(|pair| {
            let (i, j) = (pair[0].0, pair[1].0);
            genes_of(&pair[0].1) == genes_of(&pair[1].1)
                && (any_mixed || pair[0].1 != pair[1].1)
                && j - i <= 6
                && lower[i + 1..j].iter().any(|w| JOINS.contains(&w.as_str()))
        })
        .map(|pair| (pair[0].0, (pair[0].1.clone(), pair[1].1.clone())));
    let said_of_both = genotypes
        .iter()
        .find(|(i, g)| mixed(g) && lower[i.saturating_sub(3)..*i].iter().any(|w| BOTH.contains(&w.as_str())))
        .map(|(i, g)| (*i, (g.clone(), g.clone())));
    let selfed = lower.iter().any(|w| w.starts_with("self"))
        || lower.windows(2).any(|w| (w[0] == "each" && w[1] == "other") || (w[0] == "entre" && w[1] == "si"));
    let described = lower
        .iter()
        .enumerate()
        .find(|(i, w)| {
            (w.starts_with("heterozyg") || w.starts_with("heterocigot"))
                && (selfed || lower[i.saturating_sub(3)..*i].iter().any(|b| BOTH.contains(&b.as_str())))
        })
        .and_then(|(i, _)| gene_letter(message).map(|letter| (i, letter)))
        .map(|(i, letter)| {
            let parent = format!("{}{}", letter.to_ascii_uppercase(), letter.to_ascii_lowercase());
            (i, (parent.clone(), parent))
        });
    [named, said_of_both, described].into_iter().flatten().min_by_key(|(at, _)| *at).map(|(_, cross)| cross)
}

fn genes_of(genotype: &str) -> String {
    genotype.to_ascii_lowercase().chars().step_by(2).collect()
}

/// The letter the message gives a gene: "(T)", or the small form "(t)".
fn gene_letter(message: &str) -> Option<char> {
    let chars: Vec<char> = message.chars().collect();
    chars.windows(3).find(|w| w[0] == '(' && w[1].is_ascii_alphabetic() && w[2] == ')').map(|w| w[1])
}

/// The gametes a parent makes, one allele of each gene, in the usual order.
fn gametes(genotype: &str) -> Vec<String> {
    let genes: Vec<Vec<char>> = genotype.as_bytes().chunks(2).map(|pair| pair.iter().map(|b| *b as char).collect()).collect();
    genes.iter().fold(vec![String::new()], |made, alleles| {
        made.iter().flat_map(|start| alleles.iter().map(move |allele| format!("{start}{allele}"))).collect()
    })
}

/// The child's genotype from one gamete of each parent, dominant first per gene.
fn child(a: &str, b: &str) -> String {
    a.chars().zip(b.chars()).map(|(x, y)| ordered(x, y)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cross_of_two_heterozygous_parents_is_worked_out_in_code() {
        let card = square_to_show("in mice black (B) is dominant over white (b). we cross two heterozygous mice, what fraction is white?", false).unwrap();
        assert_eq!(card["title"], "Punnett square: Bb × Bb (1 BB : 2 Bb : 1 bb)");
        assert_eq!(card["columns"], json!(["♀ \\ ♂", "B", "b"]));
        assert_eq!(card["rows"], json!([["B", "BB", "Bb"], ["b", "Bb", "bb"]]));
    }

    #[test]
    fn named_genotypes_in_either_language_and_two_genes() {
        let card = square_to_show("si cruzo Aa con aa que genotipos salen?", true).unwrap();
        assert_eq!(card["title"], "Cuadro de Punnett: Aa × aa (2 Aa : 2 aa)");
        let two = square_to_show("dihybrid cross RrYy x RrYy punnett square please", false).unwrap();
        assert_eq!(two["columns"], json!(["♀ \\ ♂", "RY", "Ry", "rY", "ry"]));
        assert_eq!(two["rows"][3], json!(["ry", "RrYy", "Rryy", "rrYy", "rryy"]));
        // Written small-first, it is still read dominant-first.
        assert_eq!(square_to_show("cross tT with tt", false).unwrap()["title"], "Punnett square: Tt × tt (2 Tt : 2 tt)");
    }

    #[test]
    fn the_f2_asked_for_comes_under_the_f1() {
        let card = square_to_show("en el examen me van a poner cruces de mendel, si cruzo AA con aa que sale en la F1 y luego en la F2??", true).unwrap();
        assert_eq!(card["title"], "Cuadro de Punnett: AA × aa (4 Aa)");
        assert_eq!(card["then"]["title"], "F2: Cuadro de Punnett: Aa × Aa (1 AA : 2 Aa : 1 aa)");
        // No F2 asked, or an F1 that is not all one genotype: one square.
        assert!(square_to_show("si cruzo AA con aa que sale?", true).unwrap().get("then").is_none());
        assert!(square_to_show("cross Aa with aa, what is the F2?", false).unwrap().get("then").is_none());
    }

    #[test]
    fn no_square_without_a_cross() {
        assert!(square_to_show("I need AA batteries for the cross-country race", false).is_none());
        assert!(square_to_show("what is a genotype?", false).is_none());
        assert!(square_to_show("cross the road twice", false).is_none());
        assert!(square_to_show("heterozygous means two different alleles", false).is_none());
    }

    #[test]
    fn parents_named_with_dominance_and_no_cross_word() {
        let card = square_to_show("freckles F are dominant over no freckles f. if the father is Ff and the mother ff, what fraction of the children have freckles?", false).unwrap();
        assert_eq!(card["title"], "Punnett square: Ff × ff (2 Ff : 2 ff)");
    }

    #[test]
    fn the_child_asked_about_is_not_a_parent() {
        let card = square_to_show("Two Bb mice are crossed; what is the chance of a bb pup?", false).unwrap();
        assert_eq!(card["title"], "Punnett square: Bb × Bb (1 BB : 2 Bb : 1 bb)");
        let card = square_to_show("If two Tt plants are crossed, what fraction will be TT, Tt or tt?", false).unwrap();
        assert_eq!(card["title"], "Punnett square: Tt × Tt (1 TT : 2 Tt : 1 tt)");
        let card = square_to_show("se cruzan dos plantas Rr, ¿qué proporción será rr?", true).unwrap();
        assert_eq!(card["title"], "Cuadro de Punnett: Rr × Rr (1 RR : 2 Rr : 1 rr)");
    }

    #[test]
    fn a_testcross_is_not_drawn_as_two_heterozygous_parents() {
        assert!(square_to_show("Tall (T) is dominant. A heterozygous tall plant is crossed with a short plant. Show the two possible offspring", false).is_none());
        assert!(square_to_show("Tall (T) is dominant. The plant crosses itself? No: a heterozygous plant meets a short one", false).is_none());
        let card = square_to_show("Tall (T) is dominant over short. A heterozygous plant is self-pollinated, what offspring?", false).unwrap();
        assert_eq!(card["title"], "Punnett square: Tt × Tt (1 TT : 2 Tt : 1 tt)");
    }
}
