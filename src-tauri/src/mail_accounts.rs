//! Named email accounts: "school", "personal", "work" (Hector, 17 Nov). Each is an address with
//! its app password, sealed for this Windows user. The chat says which one ("check my school
//! email"); when it does not and there are several, the app asks, so a small engine reads one
//! inbox, not three. Reading can use them all; a change (archive, move, unsubscribe) always
//! names one inbox.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Account {
    pub label: String,
    pub email: String,
    /// The app password, sealed (see `secret_store`).
    pub sealed: String,
}

/// What a message means for which inbox to read.
#[derive(Debug, Clone, PartialEq)]
pub enum Choice {
    /// This account (its index).
    One(usize),
    /// Every account: "all my emails", "no sé", "don't know".
    All,
    /// Several accounts and none named: ask which.
    Ask,
}

/// The words that name each usual label, in the languages the app speaks.
fn label_words(label: &str) -> Vec<&'static str> {
    match crate::routing::normalize(label).as_str() {
        "school" | "escuela" | "escola" | "uni" | "university" | "universidad" => {
            vec!["school", "uni", "university", "college", "cole", "colegio", "escuela", "instituto", "insti", "universidad", "escola", "institut", "facultad", "class", "clase", "classe"]
        }
        "work" | "trabajo" | "feina" | "job" => vec!["work", "job", "office", "trabajo", "curro", "oficina", "empresa", "feina", "faena", "travail", "lavoro", "trabalho"],
        "personal" | "private" | "privado" => vec!["personal", "private", "privado", "privat", "own", "propio", "mio", "meu", "mi correo", "my email"],
        _ => Vec::new(),
    }
}

/// The account a message names, by its label or the label's usual words: "check my school
/// email", "mira el correo del trabajo", "my uni inbox". None when it names none.
pub fn named(message: &str, accounts: &[Account]) -> Option<usize> {
    let plain = format!(" {} ", crate::routing::normalize(message));
    // The label itself first ("check gmail2", a custom label), then its usual words. "my email"
    // alone names nothing when there are several (it is the question itself).
    accounts
        .iter()
        .position(|a| {
            let label = crate::routing::normalize(&a.label);
            !label.is_empty() && plain.contains(&format!(" {label} "))
        })
        .or_else(|| {
            accounts.iter().position(|a| {
                label_words(&a.label).iter().filter(|w| !matches!(**w, "my email" | "mi correo" | "own")).any(|w| plain.contains(&format!(" {w} ")))
            })
        })
}

/// "all of them", "todas", "no sé", "don't know": every account.
pub fn means_all(message: &str) -> bool {
    let plain = format!(" {} ", crate::routing::normalize(message));
    [" all ", " every ", " todas ", " todos ", " totes ", " tots ", " both ", " ambas ", " ambos ", " dont know ", " don t know ", " no se ", " ni idea ", " whatever ", " any ", " cualquiera "]
        .iter()
        .any(|w| plain.contains(w))
}

/// "connect my school email", "add another inbox", "añade mi correo del trabajo": another inbox
/// to connect, even with one connected already.
pub fn adds_one(message: &str) -> bool {
    let plain = format!(" {} ", crate::routing::normalize(message));
    const ADD: &[&str] = &[" connect ", " add ", " link ", " set up ", " conecta ", " conectar ", " anade ", " anadir ", " vincula ", " afegeix ", " connecta ", " ajoute ", " connecte "];
    const WHICH: &[&str] = &[
        " another ", " other ", " second ", " my school ", " my work ", " my personal ", " my uni ", " otro ", " otra ", " segundo ", " segunda ", " del trabajo ", " de clase ",
        " del cole ", " de la escuela ", " personal ", " de la uni ", " un altre ", " de la feina ", " de l escola ", " un autre ",
    ];
    const INBOX: &[&str] = &[" email ", " emails ", " inbox ", " mail ", " correo ", " correu ", " cuenta de correo ", " account ", " gmail ", " outlook "];
    ADD.iter().any(|w| plain.contains(w)) && WHICH.iter().any(|w| plain.contains(w)) && INBOX.iter().any(|w| plain.contains(w))
}

/// Which inbox a message reads.
pub fn choose(message: &str, accounts: &[Account]) -> Choice {
    match accounts.len() {
        0 | 1 => Choice::One(0),
        _ => named(message, accounts).map(Choice::One).unwrap_or_else(|| if means_all(message) { Choice::All } else { Choice::Ask }),
    }
}

/// A label for a new account from its address: a school or university domain is "School", the
/// big free providers are "Personal", any other domain is "Work". The person can change it.
pub fn suggested_label(email: &str) -> &'static str {
    let domain = email.rsplit_once('@').map(|(_, d)| d.to_lowercase()).unwrap_or_default();
    const FREE: &[&str] = &["gmail.com", "googlemail.com", "hotmail.com", "hotmail.es", "outlook.com", "outlook.es", "live.com", "yahoo.com", "yahoo.es", "icloud.com", "me.com", "proton.me", "protonmail.com", "gmx.com", "aol.com"];
    if domain.ends_with(".edu") || domain.contains(".edu.") || domain.starts_with("edu.") || domain.contains("school") || domain.contains("uni") || domain.contains("alumno") || domain.contains("alumnes") || domain.contains("estudiant") || domain.contains("student") || domain.contains("xtec.") {
        "School"
    } else if FREE.contains(&domain.as_str()) {
        "Personal"
    } else {
        "Work"
    }
}

/// The list kept in settings, read; the old single account (one address, one sealed password)
/// comes back as "Personal" so nothing connected before is lost.
pub fn parse(stored: Option<&str>, old_email: Option<&str>, old_sealed: Option<&str>) -> Vec<Account> {
    let mut accounts: Vec<Account> = stored.and_then(|s| serde_json::from_str(s).ok()).unwrap_or_default();
    if let (Some(email), Some(sealed)) = (old_email, old_sealed) {
        if !accounts.iter().any(|a| a.email.eq_ignore_ascii_case(email)) {
            accounts.insert(0, Account { label: "Personal".to_string(), email: email.to_string(), sealed: sealed.to_string() });
        }
    }
    accounts
}

/// The list with this account added, or replacing the one with the same address; a label
/// already used by another address gets a number ("Work 2").
pub fn with_account(mut accounts: Vec<Account>, account: Account) -> Vec<Account> {
    accounts.retain(|a| !a.email.eq_ignore_ascii_case(&account.email));
    let mut label = account.label.trim().to_string();
    if label.is_empty() {
        label = suggested_label(&account.email).to_string();
    }
    let base = label.clone();
    let mut n = 2;
    while accounts.iter().any(|a| a.label.eq_ignore_ascii_case(&label)) {
        label = format!("{base} {n}");
        n += 1;
    }
    accounts.push(Account { label, ..account });
    accounts
}

/// The question when the inbox is unclear: "Which inbox: School, Personal or Work?" (with All).
pub fn which_question(accounts: &[Account], spanish: bool) -> String {
    let labels: Vec<&str> = accounts.iter().map(|a| a.label.as_str()).collect();
    if spanish {
        format!("¿Qué correo miro: {}? También puedo mirarlos todos.", labels.join(", "))
    } else {
        format!("Which inbox should I check: {}? I can also check all of them.", labels.join(", "))
    }
}

/// Whether the app's last message was that question, so the next message ("personal") is read
/// as its answer.
pub fn is_which_question(text: &str) -> bool {
    let t = text.trim_start();
    t.starts_with("Which inbox should I check:") || t.starts_with("¿Qué correo miro:")
}

/// For a change (archive, move, unsubscribe): it always names one inbox.
pub fn which_inbox_for_a_change(accounts: &[Account], spanish: bool) -> String {
    let labels: Vec<&str> = accounts.iter().map(|a| a.label.as_str()).collect();
    if spanish {
        format!("¿En qué correo lo hago: {}? Dilo en el mensaje, por ejemplo «en el correo de {}».", labels.join(", "), labels.first().copied().unwrap_or("trabajo"))
    } else {
        format!("Which inbox should I do it in: {}? Say it in the message, for example \"in my {} email\".", labels.join(", "), labels.first().copied().unwrap_or("work").to_lowercase())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn three() -> Vec<Account> {
        ["School", "Personal", "Work"].iter().map(|l| Account { label: l.to_string(), email: format!("{}@x.com", l.to_lowercase()), sealed: "s".to_string() }).collect()
    }

    #[test]
    fn the_inbox_a_message_names_or_the_question() {
        let a = three();
        assert_eq!(choose("check my school email", &a), Choice::One(0));
        assert_eq!(choose("mira el correo del trabajo", &a), Choice::One(2));
        assert_eq!(choose("anything new in my uni inbox?", &a), Choice::One(0));
        assert_eq!(choose("personal", &a), Choice::One(1));
        assert_eq!(choose("check my email", &a), Choice::Ask);
        assert_eq!(choose("no sé, míralos todos", &a), Choice::All);
        assert_eq!(choose("check my email", &a[..1]), Choice::One(0), "one account: no question");
    }

    #[test]
    fn another_inbox_to_connect() {
        assert!(adds_one("connect my school email"));
        assert!(adds_one("add another inbox"));
        assert!(adds_one("añade mi correo del trabajo"));
        assert!(!adds_one("check my school email"), "reading, not adding");
        assert!(!adds_one("add a reminder to email my teacher"), "no inbox to connect");
    }

    #[test]
    fn a_new_account_gets_a_label_and_the_old_one_is_kept() {
        assert_eq!(suggested_label("ana@alumnes.xtec.cat"), "School");
        assert_eq!(suggested_label("ana@gmail.com"), "Personal");
        assert_eq!(suggested_label("ana@acme-design.es"), "Work");
        let migrated = parse(None, Some("me@gmail.com"), Some("sealed"));
        assert_eq!(migrated.len(), 1);
        assert_eq!(migrated[0].label, "Personal");
        let two = with_account(migrated, Account { label: "Personal".into(), email: "other@gmail.com".into(), sealed: "s2".into() });
        assert_eq!(two[1].label, "Personal 2", "a used label gets a number");
        let replaced = with_account(two.clone(), Account { label: "School".into(), email: "ME@gmail.com".into(), sealed: "s3".into() });
        assert_eq!(replaced.len(), 2, "same address replaces");
    }
}
