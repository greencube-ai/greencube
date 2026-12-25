//! "Send an email to ana@example.com saying...", "email me this list": a new email to write for the Send card. Heard by
//! meaning, because a list of opening words never keeps up with how people ask: a greeting or a "no, but" before the
//! verb was enough to be told the app cannot send emails. Who it goes to is never guessed: an address typed in the
//! message, or the person's own connected one. Nothing is sent until they press Send.

use crate::mail_agent;
use crate::new_email_weights::{ABOUT_BIAS, ABOUT_WEIGHTS, BIAS, WEIGHTS};

#[derive(Debug, PartialEq)]
pub enum To {
    Addresses(Vec<String>),
    /// "to myself": the address they connected.
    Themselves,
}

/// The name the engine gets its order to write a new email under. The app's own words, never a file of theirs.
pub const ORDER: &str = "Email to write.txt";

/// How sure the meaning must be. A wrong yes shows a card that sends nothing; a wrong no says "I cannot send emails".
const FLOOR: f32 = 0.5;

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
    let [_, to_address, to_themselves] = chances(&vector);
    if to.is_empty() {
        (to_themselves >= FLOOR).then_some(To::Themselves)
    } else {
        (to_address >= FLOOR).then_some(To::Addresses(to))
    }
}

/// Whether the message is about email in any way ("can you send mail?", "write an email to my boss"), so the engine is
/// told what GreenCube does with email. By meaning: 0 of 900 other messages were taken for one.
pub fn is_about_email(message: &str) -> bool {
    // Pasted text is long to read and says little about what is asked.
    if message.split_whitespace().count() > 150 {
        return false;
    }
    match crate::embed_router::for_classifier(&with_one_address(message)) {
        // The logistic's half, before its curve.
        Some(vector) => ABOUT_BIAS + ABOUT_WEIGHTS.iter().zip(&vector).map(|(w, x)| w * x).sum::<f32>() >= 0.0,
        None => crate::routing::normalize(message).contains("mail"),
    }
}

/// What the engine is told about email on a message about it that asks for no new one yet. Said nowhere, it answered
/// "I cannot send emails" with the account connected and the Send card one message away.
pub fn what_it_can_do(sends_from: Option<&str>, reads_inbox: bool) -> String {
    let account = match sends_from {
        Some(address) => format!("it sends from {address}"),
        None => "no account is connected yet (Settings > Connections)".to_string(),
    };
    let inbox = if reads_inbox { "It can read their inbox." } else { "It cannot read their inbox yet." };
    format!(
        "\n- GreenCube sends email: {account}. Once the person gives an email address, what you write goes on a card and \
         leaves when they press Send. If they want it sent and gave no address, write the email first, then ask for the address \
         of the person it goes to. {inbox}"
    )
}

/// The message with every address as the one the examples had, so the ask is read and not the name in it.
fn with_one_address(message: &str) -> String {
    message
        .split_inclusive(char::is_whitespace)
        .map(|word| match mail_agent::addresses_in(word).first() {
            Some(address) => word.to_lowercase().replace(address.as_str(), "ana@example.com"),
            None => word.to_string(),
        })
        .collect()
}

/// How likely each is: no new email, one to an address, one to themselves.
fn chances(vector: &[f32]) -> [f32; 3] {
    let score = |row: usize| BIAS[row] + WEIGHTS[row].iter().zip(vector).map(|(w, x)| w * x).sum::<f32>();
    let scores = [score(0), score(1), score(2)];
    let top = scores.iter().copied().fold(f32::MIN, f32::max);
    let weights = scores.map(|s| (s - top).exp());
    weights.map(|w| w / weights.iter().sum::<f32>())
}

#[cfg(test)]
mod tests {
    use super::*;

    // Tests run without the meaning model, so these are the rules around it.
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
        assert!(connected.contains("sends from me@example.com") && connected.contains("cannot read their inbox"));
        let not_yet = what_it_can_do(None, false);
        assert!(not_yet.contains("Settings > Connections") && !not_yet.contains("sends from"));
        assert!(what_it_can_do(Some("me@example.com"), true).contains("can read their inbox"));
    }

    #[test]
    fn every_address_reads_as_the_same_one() {
        assert_eq!(with_one_address("Mail Bob@Work.example.org, now"), "Mail ana@example.com, now");
        assert_eq!(with_one_address("no address here"), "no address here");
    }

    #[test]
    fn the_chances_add_up_to_one() {
        assert!((chances(&[0.0; 768]).iter().sum::<f32>() - 1.0).abs() < 1e-5);
    }
}
