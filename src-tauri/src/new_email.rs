//! "Send an email to ana@example.com saying...", "email me this list": a new email to write for the Send card. Heard by
//! meaning, because a list of opening words never keeps up with how people ask: a greeting or a "no, but" before the
//! verb was enough to be told the app cannot send emails. Who it goes to is never guessed: an address typed in the
//! message, or the person's own connected one. Nothing is sent until they press Send.

use crate::mail_agent;
use crate::new_email_weights::{
    ABOUT_BIAS, ABOUT_WEIGHTS, NEXT_BIAS, NEXT_WEIGHTS, OTHER_BIAS, OTHER_WEIGHTS, SAID_BIAS, SAID_WEIGHTS, SELF_BIAS, SELF_WEIGHTS, SEND_BIAS, SEND_WEIGHTS,
    THEIRS_BIAS, THEIRS_WEIGHTS,
};

#[derive(Debug, PartialEq)]
pub enum To {
    Addresses(Vec<String>),
    /// "to myself": the address they connected.
    Themselves,
}

/// The name the engine gets its order to write a new email under. The app's own words, never a file of theirs.
pub const ORDER: &str = "Email to write.txt";

/// Who a new email is asked for, or None when the message asks for no such thing.
pub fn asked(message: &str) -> Option<To> {
    if mail_agent::is_no_new_email(message) {
        return None;
    }
    let to = mail_agent::addresses_in(message);
    let Some(vector) = crate::embed_router::for_classifier(&with_one_address(message)) else {
        // A computer without room for the meaning model: the opening words decide.
        return (!to.is_empty() && mail_agent::opens_with_sending(message)).then_some(To::Addresses(to));
    };
    // An address is there or it is not: only what is asked is heard by meaning. A wrong yes shows a card that sends
    // nothing; a wrong no says "I cannot send emails".
    if to.is_empty() {
        says_yes(SELF_BIAS, &SELF_WEIGHTS, &vector).then_some(To::Themselves)
    } else {
        says_yes(SEND_BIAS, &SEND_WEIGHTS, &vector).then(|| To::Addresses(who_it_goes_to(message, to)))
    }
}

/// The addresses the next email goes to, in a chat that is about an email already: "and one to ana@example.com, thank
/// her", "ana@example.com" alone. Such a message says nothing about email, so on its own it is no ask; not every
/// address there is one either ("sign it with ana@example.com").
pub fn next_to(message: &str) -> Option<Vec<String>> {
    let to = mail_agent::addresses_in(message);
    if to.is_empty() || mail_agent::is_no_new_email(message) {
        return None;
    }
    let asked = match crate::embed_router::for_classifier(&with_one_address(message)) {
        Some(vector) => says_yes(NEXT_BIAS, &NEXT_WEIGHTS, &vector),
        None => message.split_whitespace().count() <= 6,
    };
    asked.then(|| who_it_goes_to(message, to))
}

/// How sure an address has to be said in the email rather than one it goes to. A wrong guess leaves somebody out.
const SAID_FLOOR: f32 = 0.7;

/// The addresses typed without those the email only says: "tell zoe@… she can reach me at nico@…" went to both, and
/// the one email for two people got no card.
fn who_it_goes_to(message: &str, typed: Vec<String>) -> Vec<String> {
    if typed.len() < 2 {
        return typed;
    }
    let is_said = |address: &String| {
        crate::embed_router::for_classifier(&asking_about(message, address)).is_some_and(|vector| 1.0 / (1.0 + (-score(SAID_BIAS, &SAID_WEIGHTS, &vector)).exp()) >= SAID_FLOOR)
    };
    let to: Vec<String> = typed.iter().filter(|address| !is_said(address)).cloned().collect();
    if to.is_empty() { typed } else { to }
}

/// The message as the examples had it: one address the same in all of them, any other a name.
fn asking_about(message: &str, address: &str) -> String {
    message
        .split_inclusive(char::is_whitespace)
        .map(|word| {
            let there = mail_agent::addresses_in(word);
            there.iter().fold(if there.is_empty() { word.to_string() } else { word.to_lowercase() }, |word, one| {
                word.replace(one.as_str(), if one == address { "ana@example.com" } else { "Bob" })
            })
        })
        .collect()
}

/// Emails for several people were asked for (`people`, their addresses) and the message wants the one of them it names:
/// "ok, only Laia's". They stand in the chat with no card, and it says to ask for one at a time.
pub fn theirs_of(message: &str, people: &[String]) -> Option<String> {
    if people.len() < 2 || message.split_whitespace().count() > 12 || !mail_agent::addresses_in(message).is_empty() {
        return None;
    }
    let mut named = people.iter().filter_map(|address| {
        let name = crate::email_ready::first_name(address)?;
        with_address_for_name(message, &name).map(|said| (address, said))
    });
    let (address, said) = named.next()?;
    if named.next().is_some() {
        return None;
    }
    let sure = |text: &str| crate::embed_router::for_classifier(text).map(|vector| 1.0 / (1.0 + (-score(THEIRS_BIAS, &THEIRS_WEIGHTS, &vector)).exp()));
    let wanted = match sure(&said) {
        // "Ivan's, but friendlier": what he is to get drowns that it is his, and the email to Lola was made friendlier.
        Some(whole) => whole >= 0.5 || (whole >= 0.35 && sure(up_to_the_name(&said)).is_some_and(|name| name >= 0.9)),
        None => said.split_whitespace().count() <= 5,
    };
    wanted.then(|| address.clone())
}

/// The message up to the name in it, as `with_address_for_name` writes it.
fn up_to_the_name(said: &str) -> &str {
    const NAME: &str = "ana@example.com";
    said.find(NAME).map_or(said, |at| &said[..at + NAME.len()])
}

/// The message with the address the examples had where it says the name; None when it does not say it.
fn with_address_for_name(message: &str, name: &str) -> Option<String> {
    let mut said = String::new();
    let mut found = false;
    for part in message.split_inclusive(|c: char| !c.is_alphanumeric()) {
        let word = part.trim_end_matches(|c: char| !c.is_alphanumeric());
        if !word.is_empty() && crate::routing::normalize(word).trim() == name {
            found = true;
            said.push_str("ana@example.com");
            said.push_str(&part[word.len()..]);
        } else {
            said.push_str(part);
        }
    }
    found.then_some(said)
}

/// An email to somebody whose address is not there: "email the school that he is ill today". It is written, and its
/// address asked for; "email" and "today" in it read the inbox instead.
pub fn to_somebody_else(message: &str) -> bool {
    message.split_whitespace().count() <= 60
        && mail_agent::addresses_in(message).is_empty()
        && crate::embed_router::for_classifier(message)
            .is_some_and(|vector| says_yes(OTHER_BIAS, &OTHER_WEIGHTS, &vector) && !says_yes(SELF_BIAS, &SELF_WEIGHTS, &vector))
}

/// Whether an answer opens as an email does: a word or two, a colon and the subject, alone on the first line. By its
/// shape, as "Subject" is written in the language of the email ("Тема: Ключи", "件名：鍵").
pub fn opens_with_a_subject(answer: &str) -> bool {
    let mut lines = answer.trim_start().lines();
    lines.next().and_then(subject_line).is_some() && lines.next().is_some_and(|line| line.trim().is_empty())
}

/// A line shaped as a subject line, as its label and its subject.
pub fn subject_line(line: &str) -> Option<(&str, &str)> {
    let (label, subject) = line.split_once([':', '：'])?;
    let (label, subject) = (label.trim().trim_matches(['*', ' ']), subject.trim().trim_matches(['*', ' ']));
    let is_a_label = !label.is_empty() && label.chars().count() <= 16 && label.split_whitespace().count() <= 2 && !label.contains(|c: char| c.is_ascii_punctuation() || c.is_ascii_digit());
    (is_a_label && !subject.is_empty()).then_some((label, subject))
}

/// Whether the message is about email in any way ("can you send mail?", "write an email to my boss"), so the engine is
/// told what GreenCube does with email. By meaning: 0 of 900 other messages were taken for one.
pub fn is_about_email(message: &str) -> bool {
    // Pasted text is long to read and says little about what is asked.
    if message.split_whitespace().count() > 150 {
        return false;
    }
    match crate::embed_router::for_classifier(&with_one_address(message)) {
        Some(vector) => says_yes(ABOUT_BIAS, &ABOUT_WEIGHTS, &vector),
        None => crate::routing::normalize(message).contains("mail"),
    }
}

/// What the engine is told about email on a message about it that asks for no new one yet. Said nowhere, it answered
/// "I cannot send emails" with the account connected and the Send card one message away.
pub fn what_it_can_do(sends_from: Option<&str>, reads_inbox: bool) -> String {
    let account = match sends_from {
        Some(address) => format!("your email tool is connected ({address})"),
        None => "once the user connects an account in Settings > Connections".to_string(),
    };
    let inbox = if reads_inbox { "can" } else { "cannot yet" };
    format!(
        "\n- You can send emails: {account}. Given an address, what you write goes on a card and leaves when the user presses \
         Send. You {inbox} read their inbox. If they ask whether you can send emails, begin with \"yes\" in their language and \
         say how."
    )
}

/// What the engine is told when an email is wanted for somebody whose address is not there yet.
pub const WRITE_IT_AND_ASK: &str = "\n- They want an email and gave no address. Write the whole email now, its \"Subject:\" line first. \
     Keep to what they told you, with a greeting and a goodbye; add no date, reason or blank to fill in. After it, on a last line, ask \
     which address it goes to.";

/// The message with every address as the one the examples had, so the ask is read and not the name in it.
pub(crate) fn with_one_address(message: &str) -> String {
    message
        .split_inclusive(char::is_whitespace)
        .map(|word| match mail_agent::addresses_in(word).first() {
            Some(address) => word.to_lowercase().replace(address.as_str(), "ana@example.com"),
            None => word.to_string(),
        })
        .collect()
}

/// A logistic at its half: more likely than not.
fn says_yes(bias: f32, weights: &[f32; 768], vector: &[f32]) -> bool {
    score(bias, weights, vector) >= 0.0
}

fn score(bias: f32, weights: &[f32; 768], vector: &[f32]) -> f32 {
    bias + weights.iter().zip(vector).map(|(w, x)| w * x).sum::<f32>()
}

#[cfg(test)]
mod tests {
    use super::*;

    // Tests run without the meaning model, so these are the rules around it.
    #[test]
    fn each_address_is_asked_about_as_the_examples_were() {
        let message = "write to Zoe@Example.org, nico@example.org has the key";
        assert_eq!(asking_about(message, "zoe@example.org"), "write to ana@example.com, Bob has the key");
        assert_eq!(asking_about(message, "nico@example.org"), "write to Bob, ana@example.com has the key");
        let both = vec!["zoe@example.org".to_string(), "nico@example.org".to_string()];
        assert_eq!(who_it_goes_to(message, both.clone()), both, "nobody is left out without the meaning model");
    }

    #[test]
    fn one_of_several_people_is_named() {
        let people = ["laia@example.org".to_string(), "biel.puig@example.org".to_string()];
        assert_eq!(theirs_of("vale, solo el de Laia", &people).as_deref(), Some("laia@example.org"));
        assert_eq!(theirs_of("now Biel's", &people).as_deref(), Some("biel.puig@example.org"));
        assert_eq!(theirs_of("Laia's and Biel's", &people), None, "both: which of them?");
        assert_eq!(theirs_of("only Nora's", &people), None, "nobody of them");
        assert_eq!(theirs_of("only Laia's", &people[..1]), None, "one person: the email has its card");
        assert_eq!(theirs_of("Laia", &[]), None);
        assert_eq!(up_to_the_name("el de ana@example.com pero mas amable"), "el de ana@example.com");
        assert_eq!(with_address_for_name("l'email d'Oná, sisplau", "ona").as_deref(), Some("l'email d'ana@example.com, sisplau"));
    }

    #[test]
    fn who_it_goes_to_is_typed_never_guessed() {
        assert_eq!(asked("Email Ana@Example.com that the meeting moved to 5."), Some(To::Addresses(vec!["ana@example.com".to_string()])));
        assert_eq!(asked("write an email to my boss saying I'm sick"), None, "no address: a document");
        assert_eq!(asked("send me the notes"), None);
        assert_eq!(asked("reply to ana@example.com saying yes"), None, "a reply, not a new email");
        assert_eq!(asked("send a whatsapp to ana@example.com"), None, "another channel");
    }

    #[test]
    fn the_engine_is_told_what_is_true_now() {
        let connected = what_it_can_do(Some("me@example.com"), false);
        assert!(connected.contains("connected (me@example.com)") && connected.contains("cannot yet read their inbox"));
        assert!(what_it_can_do(None, false).contains("Settings > Connections"));
        assert!(what_it_can_do(Some("me@example.com"), true).contains("You can read their inbox"));
    }

    #[test]
    fn the_next_email_needs_an_address() {
        assert_eq!(next_to("it's Ana@example.com"), Some(vec!["ana@example.com".to_string()]));
        assert_eq!(next_to("and one for my sister too"), None);
        assert!(!to_somebody_else("email ana@example.com that he is ill"), "the address is there");
    }

    #[test]
    fn an_email_opens_with_its_subject() {
        for email in ["Subject: Keys\n\nHi Bo,", "**Asunto:** Llaves\n\nHola", "Тема: Ключи\n\nПривет", "件名：鍵\n\nこんにちは", "विषय: चाबी\n\nनमस्ते", "Tiêu đề: Chìa khóa\n\nChào"] {
            assert!(opens_with_a_subject(email), "{email}");
        }
        for other in ["Which address should it go to?", "Note: the shop is closed", "Subject:", "", "Hi Bo,\n\nThe keys are here."] {
            assert!(!opens_with_a_subject(other), "{other}");
        }
    }

    #[test]
    fn every_address_reads_as_the_same_one() {
        assert_eq!(with_one_address("Mail Bob@Work.example.org, now"), "Mail ana@example.com, now");
        assert_eq!(with_one_address("no address here"), "no address here");
    }

    #[test]
    fn a_message_that_says_nothing_asks_for_no_email() {
        let nothing = [0.0; 768];
        assert!(!says_yes(SEND_BIAS, &SEND_WEIGHTS, &nothing) && !says_yes(SELF_BIAS, &SELF_WEIGHTS, &nothing));
    }
}
