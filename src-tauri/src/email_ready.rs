//! An email the engine wrote, made ready for the Send card. One press sends it, so what can be known to be wrong by its
//! shape is put right here, in any language: the last person's email in front of this one, "Re:" on an email that
//! answers nothing, an address for a name, a signature nobody gave, and a subject that still says what the change took out.

use std::ops::Range;

use crate::mail_agent::addresses_in;
use crate::new_email::{opens_with_a_subject, subject_line};
use crate::routing::normalize;

/// What the email is measured against.
pub struct Asked<'a> {
    /// The message that asked for it.
    pub message: &'a str,
    /// All they wrote in this chat, this message too.
    pub said: &'a str,
    /// All the engine was given, the chat too. A name that is not in it was made up.
    pub given: &'a str,
    /// The email on the card, when this one changes it: its subject and its text.
    pub before: Option<(&'a str, &'a str)>,
    /// Their own name, when the app knows it.
    pub own_name: Option<&'a str>,
}

pub fn ready(email: &str, asked: &Asked) -> String {
    let email = from_its_subject(email);
    // A change to the card may add an email to the one there: both stay.
    let email = if asked.before.is_some() { email } else { without_earlier_emails(email, asked) };
    // Two new ones: they stay as they are, and the screen makes no card of them (`more_than_one`).
    if emails(email).len() > 1 {
        return email.to_string();
    }
    // Without its subject line it is no email yet, and the screen leaves it in the chat.
    let Some((first, body)) = email.split_once('\n') else { return email.to_string() };
    let Some((label, subject)) = subject_line(first) else { return email.to_string() };
    let body = without_address_as_name(without_a_remark(without_a_last_mark(body), asked));
    let body = without_made_up_name(&body, asked);
    let body = asked.before.and_then(|(_, old_body)| with_the_addition_inside(&body, old_body)).unwrap_or(body);
    let body = if asked.before.is_none() { without_an_earlier_person(body, asked) } else { body };
    let subject = without_answer_mark(subject, asked);
    let subject = match asked.before {
        Some((old_subject, old_body)) if old_subject.trim() == subject => subject_after_change(subject, old_body, &body),
        _ => None,
    }
    .unwrap_or_else(|| subject.to_string());
    format!("{label}: {subject}\n{body}")
}

/// Whether the engine wrote the new email it was asked for, a subject line and a text, and not "Done, I have sent it".
pub fn is_an_email(answer: &str) -> bool {
    let Some((first, body)) = from_its_subject(answer).trim_start().split_once('\n') else { return false };
    subject_line(first).is_some() && body.chars().any(char::is_alphanumeric)
}

/// The answer from the email's subject line on: "Assuming you want the same for Elena, here it is:" is said to the person,
/// and with that above it there was no card. An answer without such an email stays whole.
fn from_its_subject(answer: &str) -> &str {
    if answer.trim_start().lines().next().and_then(subject_line).is_some() {
        return answer;
    }
    let mut at = 0;
    let mut own_paragraph = false;
    for line in answer.split_inclusive('\n') {
        if own_paragraph && opens_with_a_subject(&answer[at..]) {
            return &answer[at..];
        }
        own_paragraph = line.trim().is_empty();
        at += line.len();
    }
    answer
}

/// The email without the name of somebody the chat wrote to before: "the same to Greta" came back as "Hi Frank," on her card.
fn without_an_earlier_person(body: String, asked: &Asked) -> String {
    let now = addresses_in(asked.message);
    let message = format!(" {} ", normalize(asked.message));
    let named_now = |address: &String| first_name(address).is_some_and(|name| message.contains(&format!(" {name} ")));
    let earlier: Vec<String> = addresses_in(asked.said).into_iter().filter(|address| !now.contains(address) && !named_now(address)).collect();
    if now.is_empty() || earlier.is_empty() {
        return body;
    }
    // Nor signed by them: "Dan" stood under the email to Kate, once meant for Dan. A name said outside an address may be
    // the person's own ("im kim").
    let without_addresses = asked.said.split_whitespace().filter(|word| !word.contains('@')).collect::<Vec<_>>().join(" ");
    let said = format!(" {} ", normalize(&without_addresses));
    let signed_by_them = body.trim_end().rsplit_once('\n').filter(|(_, last)| {
        let last = normalize(last);
        let theirs = earlier.iter().filter_map(|address| first_name(address)).any(|name| name == last.trim());
        theirs && !said.contains(&format!(" {} ", last.trim())) && !asked.own_name.is_some_and(|own| normalize(own).split_whitespace().next() == Some(last.trim()))
    });
    let body = signed_by_them.map_or(body.as_str(), |(text, _)| text.trim_end());
    let text = body.trim_start();
    let above = body[..body.len() - text.len()].to_string();
    above + &email_for_another(text.to_string(), earlier.join(", "))
}

/// The text without "(Note: I do not know your name, so…)" under it, said to the person: one press would have sent it, or
/// it read as a second email and there was no card. Set apart by brackets or stars, or under the goodbye; a note the person
/// asked for stays.
fn without_a_remark<'a>(body: &'a str, asked: &Asked) -> &'a str {
    let text = body.trim_end();
    let Some((above, last)) = text.rsplit_once("\n\n") else { return body };
    let last = last.trim();
    let inside = last.trim_matches(['*', '_', '(', ')', ' ']);
    let goodbye = above.trim_end().rsplit("\n\n").next().and_then(|paragraph| paragraph.trim().lines().next());
    let set_apart = !last.starts_with(|c: char| c.is_alphanumeric()) || goodbye.is_some_and(|line| line.trim_end().ends_with(',') && has_few_words(line));
    let label = inside.lines().next().and_then(subject_line).map(|(label, _)| normalize(label));
    let their_own = label.as_ref().is_some_and(|label| format!(" {} ", normalize(asked.message)).contains(&format!(" {} ", label.trim())));
    let a_remark = label.is_some() && !their_own && set_apart && !is_a_postscript(inside) && inside.split_whitespace().count() >= 8;
    if a_remark && above.chars().any(char::is_alphanumeric) { above.trim_end() } else { body }
}

/// What a change added under the goodbye, above it: "Best,\n\nAlso, you can write to…" read as two emails, and the change
/// was not made.
fn with_the_addition_inside(body: &str, old_body: &str) -> Option<String> {
    let (text, goodbye) = old_body.trim().rsplit_once("\n\n")?;
    let added = body.trim().strip_prefix(old_body.trim())?.strip_prefix("\n\n")?.trim();
    let says_goodbye = goodbye.lines().next().is_some_and(|line| line.trim_end().ends_with(',')) && goodbye.lines().all(|line| has_few_words(line.trim()));
    let more_text = !added.is_empty() && !is_a_postscript(added) && !added.lines().any(|line| subject_line(line).is_some());
    (says_goodbye && more_text).then(|| format!("\n{}\n\n{added}\n\n{goodbye}", text.trim_end()))
}

fn has_few_words(line: &str) -> bool {
    (1..=5).contains(&line.split_whitespace().count()) && line.chars().count() <= 60
}

/// "P.S.", "P. D.", "PS:"
fn is_a_postscript(line: &str) -> bool {
    let line = line.replace(['.', ' '], "");
    let after = line.strip_prefix("PS").or_else(|| line.strip_prefix("PD"));
    after.is_some_and(|after| !after.starts_with(char::is_lowercase))
}

/// Of the reasons to ask once more, the one the second answer may have too.
const ONE_THE_CHAT_HAS: &str = "the new email is one the chat has";

/// Whether the second answer is good enough to stand for the first: asked again for Hugo's, Gemma E4B wrote "Hola Hugo,"
/// and no more, and that went on the card.
pub fn is_better(again: &str, asked: &Asked, order: &str, to: &str) -> bool {
    opens_with_a_subject(again) && address_left_out(again, asked).is_none() && why_again(again, asked, order, to).is_none_or(|why| why == ONE_THE_CHAT_HAS)
}

/// Why the engine is asked once more for a new email to `to`, if it has to be; `order` is what it was told to do.
pub fn why_again(email: &str, asked: &Asked, order: &str, to: &str) -> Option<&'static str> {
    if asked.before.is_some() {
        None
    } else if repeats_the_order(email, order) {
        Some("the new email has the app's own order in it")
    } else if !is_an_email(email) || is_a_blank_to_fill(email) {
        // "What should I tell her?" is a fair answer.
        (!email.trim_end().ends_with(['?', '？', '؟'])).then_some("no new email was written")
    } else {
        let theirs = addresses_in(asked.message).is_empty() && greets(email, to);
        (repeats_the_last(email, asked) && !theirs).then_some(ONE_THE_CHAT_HAS)
    }
}

/// The address a change was to put in the email, when it is still not there: asked to add that he can write to office@…,
/// Gemma E2B wrote the same email again. One the email had before is on its way out.
pub fn address_left_out(email: &str, asked: &Asked) -> Option<String> {
    let (_, old_body) = asked.before?;
    let (old, new) = (addresses_in(old_body), addresses_in(email));
    addresses_in(asked.message).into_iter().find(|address| !old.contains(address) && !new.contains(address))
}

/// Whether a text says the app's own order: asked to forward "the same thing", Gemma E4B took the order for that thing, and
/// it stood on the card. Eight words in a row are nobody's by chance.
pub fn repeats_the_order(text: &str, order: &str) -> bool {
    const IN_A_ROW: usize = 8;
    let text = format!(" {} ", normalize(text).split_whitespace().collect::<Vec<_>>().join(" "));
    let order = normalize(order);
    let order: Vec<&str> = order.split_whitespace().collect();
    order.windows(IN_A_ROW).any(|words| text.contains(&format!(" {} ", words.join(" "))))
}

/// An email that says the order all the same goes on no card with it: a change is not made, and of a new one the lines that
/// say it go.
pub fn without_the_order(email: String, asked: &Asked, order: &str) -> String {
    if !repeats_the_order(&email, order) {
        return email;
    }
    match asked.before {
        Some((subject, body)) => format!("Subject: {subject}\n\n{body}"),
        None => email.lines().filter(|line| !repeats_the_order(line, order)).collect::<Vec<_>>().join("\n").trim_end().to_string(),
    }
}

/// The email the chat has for `to` already, when the message only names them: Marta's and Hugo's were written in one answer,
/// and asked for "now Hugo's", Gemma E2B wrote Marta's again. `answers` are the engine's, the newest first. `also_labelled`:
/// one under "To Hugo:" will do as well, without a greeting, when the engine wrote nothing better.
pub fn theirs_in_the_chat<'a>(mut answers: impl Iterator<Item = &'a str>, asked: &Asked, to: &str, also_labelled: bool) -> Option<String> {
    let people = addresses_in(asked.said);
    // Their own address, for "email me that", was never typed.
    if asked.before.is_some() || addresses_in(to).len() != 1 || !addresses_in(asked.message).is_empty() || !people.iter().any(|address| address == to) {
        return None;
    }
    let others: Vec<&String> = people.iter().filter(|address| *address != to).collect();
    let theirs = |answer: &'a str| {
        let whole = |email: &String| is_an_email(email) && !is_a_blank_to_fill(email);
        let own = |email: &str| only_theirs(email, to, &others).filter(whole).or_else(|| under_their_name(email, to, &others).filter(|email| also_labelled && whole(email)));
        emails(from_its_subject(answer)).into_iter().rev().find_map(own)
    };
    answers.find_map(theirs)
}

/// What stands under or after "To Hugo:", up to the next such label.
fn under_their_name(email: &str, to: &str, others: &[&String]) -> Option<String> {
    let (subject, body) = email.split_once('\n')?;
    let labels = |line: &str, address: &str| line.split_once(':').is_some_and(|(label, _)| has_few_words(label) && who_is_named(label, address) == Named::All);
    let lines: Vec<&str> = body.lines().collect();
    let start = lines.iter().position(|line| labels(line, to) && !others.iter().any(|other| labels(line, other)))?;
    let next = lines[start + 1..].iter().position(|line| others.iter().any(|other| labels(line, other)));
    let end = next.map_or(lines.len(), |next| start + 1 + next);
    let text = [&[lines[start].split_once(':')?.1], &lines[start + 1..end]].concat().join("\n");
    Some(format!("{subject}\n\n{}", text.trim()))
}

/// The part of an answer that is for `to`, from their greeting to that of one of the others: Gemma E4B wrote "Hi Nadia," and
/// "Hi Felix," under one subject. None when nobody is greeted alone.
fn only_theirs(email: &str, to: &str, others: &[&String]) -> Option<String> {
    let (subject, body) = email.split_once('\n')?;
    let greets = |line: &&str| has_few_words(line) && line.trim_end().ends_with([',', '!', '，']);
    let names = |line: &str, address: &str| who_is_named(line, address) == Named::All;
    let to_another = |line: &str| others.iter().any(|other| names(line, other));
    let lines: Vec<&str> = body.lines().collect();
    let start = lines.iter().position(|line| greets(line) && names(line, to))?;
    if to_another(lines[start]) {
        return None;
    }
    // The other email begins at its greeting, or above it at "For ivan@…:" or a subject line of its own.
    let label = subject_line(subject).map(|(label, _)| label.to_lowercase());
    let a_subject = |line: &&str| subject_line(line).is_some_and(|(other, _)| label.as_ref() == Some(&other.to_lowercase()));
    let begins = |line: &&str| {
        a_subject(line) || (greets(line) && to_another(line)) || line.split_once(':').is_some_and(|(label, _)| has_few_words(label) && to_another(label))
    };
    let next = lines[start + 1..].iter().position(|line| begins(line));
    let own = &lines[start..next.map_or(lines.len(), |next| start + 1 + next)];
    // "Felix, when do you land?" in the middle of hers: the two are not to be told apart, and the engine writes it.
    if own.iter().any(|line| line.split_once(',').is_some_and(|(name, _)| name.split_whitespace().count() == 1 && to_another(name))) {
        return None;
    }
    let subject = lines[..start].iter().copied().rfind(a_subject).unwrap_or(subject);
    Some(format!("{subject}\n\n{}", without_a_last_mark(&own.join("\n"))))
}

/// The text without a line of nothing but Markdown's marks at its end: "*" stood under the goodbye.
fn without_a_last_mark(text: &str) -> &str {
    let mut text = text.trim_end();
    while let Some((above, _)) = text.rsplit_once('\n').filter(|(_, last)| last.trim().chars().all(|c| matches!(c, '*' | '_' | '-' | '=' | '#' | ' '))) {
        text = above.trim_end();
    }
    text
}

/// Whether an email greets everybody it goes to by name. One the chat has already, "Hola Hugo," and all, is Hugo's: written
/// next to Marta's when both were asked for, and "now Hugo's", with no address, asks for just that.
fn greets(email: &str, to: &str) -> bool {
    let greeting = email.lines().skip(1).map(str::trim).find(|line| !line.is_empty()).filter(|line| has_few_words(line));
    greeting.is_some_and(|line| who_is_named(line, to) == Named::All)
}

/// Whether an email is not written out: a greeting and no more, "[Previous Subject]" for its subject, or one "[Content of
/// the email the user asked for]" with little around it.
fn is_a_blank_to_fill(email: &str) -> bool {
    let (first, body) = email.split_once('\n').unwrap_or((email, ""));
    // "Hola Hugo,", also with "Saludos," and a name under it.
    let lines: Vec<&str> = body.lines().map(str::trim).filter(|line| !line.is_empty()).collect();
    let no_text = |lines: &[&str]| !lines.is_empty() && lines.iter().all(|line| line.ends_with(',') && has_few_words(line));
    let only_a_greeting = no_text(&lines) || lines.split_last().is_some_and(|(name, above)| above.len() >= 2 && no_text(above) && name.split_whitespace().count() <= 3);
    if only_a_greeting || subject_line(first).is_some_and(|(_, subject)| subject.starts_with('[') && subject.ends_with(']')) {
        return true;
    }
    let Some((before, rest)) = body.split_once('[') else { return false };
    let Some((blank, after)) = rest.split_once(']') else { return false };
    let words = |text: &str| text.split_whitespace().count();
    words(blank) >= 4 && words(before) + words(after) <= 6
}

/// The emails in an answer, each from its subject line on.
fn emails(text: &str) -> Vec<&str> {
    let Some((label, _)) = text.lines().next().and_then(subject_line) else { return vec![text] };
    let mut starts = vec![0];
    let mut at = 0;
    let mut own_paragraph = false;
    for line in text.split_inclusive('\n') {
        let again = subject_line(line).is_some_and(|(other, _)| other.to_lowercase() == label.to_lowercase());
        let email = text[at..].split_once('\n').is_some_and(|(_, body)| body.chars().any(char::is_alphanumeric));
        if own_paragraph && again && email && opens_with_a_subject(&text[at..]) {
            starts.push(at);
        }
        own_paragraph = !line.chars().any(char::is_alphanumeric);
        at += line.len();
    }
    let ends = starts.iter().skip(1).copied().chain([text.len()]);
    starts.iter().zip(ends).map(|(&start, end)| &text[start..end]).collect()
}

/// Whether an answer holds a second email under the first, as far as its shape shows. On one card, one press would send
/// both texts to everybody on it, so in doubt it does: a card less costs one more message. `answer` has the subject line
/// the email began with, `body` is what would go on the card, `to` who it would go to, `message` what asked for it (empty
/// for a change to the card).
pub fn more_than_one(answer: &str, body: &str, to: &str, message: &str) -> bool {
    let lines: Vec<&str> = body.lines().map(str::trim).collect();
    let few_words = has_few_words;
    // Something is said after this line, not only a name, a telephone number or a postscript.
    let text_follows = |at: usize| {
        lines[at + 1..].iter().any(|line| {
            let line = line.trim_end_matches(['*', '"', '”', '»', ')']);
            let long = line.split_whitespace().count() >= 3 || (!line.is_ascii() && line.chars().count() >= 8);
            long && line.ends_with(['.', '!', '?', '…', '。', '！', '？', '।', '؟']) && !is_a_postscript(line)
        })
    };
    let label = |line: &str| subject_line(line).map(|(label, _)| label.to_lowercase());
    // The words this answer has for "To" and "Subject".
    let labels: Vec<String> = answer.lines().filter(|line| !line.trim().is_empty()).map_while(label).take(3).collect();
    let first_word = |line: &str| normalize(line).split_whitespace().next().map(str::to_string);
    let names_who = |line: &str| subject_line(line).is_some_and(|(_, who)| !addresses_in(who).is_empty());
    let is_a_label = |line: &str| label(line).is_some_and(|label| labels.contains(&label));
    // Its own "To" and "Subject" may still stand above it.
    let start = lines.iter().position(|line| !line.is_empty() && !names_who(line) && !is_a_label(line)).unwrap_or(lines.len());
    // They name somebody the card does not go to: asked to add an email to Mia, Gemma E2B wrote hers, "To: mia@…" above
    // it, and one press would have sent it to Bo. A card that goes to nobody yet is no such card.
    let goes_to = addresses_in(to);
    let mut named = lines[..start].iter().filter(|line| names_who(line)).flat_map(|line| addresses_in(line));
    if !goes_to.is_empty() && named.any(|who| !goes_to.contains(&who)) {
        return true;
    }
    let greeting = lines[start..].iter().find(|line| !line.is_empty()).filter(|line| few_words(line)).and_then(|line| first_word(line));
    // Asked for one to Ana and one to Leo, Gemma E2B wrote only Leo's, and the card had both addresses. Qwen greeted
    // nobody and put the name under it, where the screen takes it off the text, so that is read in the answer.
    let greeted = lines.get(start).filter(|line| few_words(line)).map_or(Named::Nobody, |line| who_is_named(line, to));
    let signed = answer.lines().map(str::trim).rfind(|line| !line.is_empty()).filter(|line| few_words(line) && !line.ends_with(['.', '!', '?']));
    if greeted == Named::Some || signed.is_some_and(|line| who_is_named(line, to) == Named::Some) {
        return true;
    }
    if greeted == Named::Nobody && each_their_own(message, to) {
        return true;
    }
    // The greeting, however it ends, and then the goodbye or the next greeting.
    let mut commas = 0;
    for (at, line) in lines.iter().enumerate().skip(start).filter(|(_, line)| !line.is_empty()) {
        if is_a_label(line) {
            return true;
        }
        let begins = at > start && lines[at - 1].is_empty();
        let greets = at == start && !line.ends_with(['.', '?', '。', '？', '।', '؟']);
        commas += usize::from(few_words(line) && (greets || line.ends_with([',', '，', '،', '、'])));
        let second = names_who(line) || commas >= 2 || (begins && few_words(line) && greeting.is_some() && first_word(line) == greeting);
        if second && text_follows(at) {
            return true;
        }
    }
    false
}

/// `more_than_one`, for the screen.
#[tauri::command]
pub fn more_than_one_email(answer: String, body: String, to: String, message: String) -> bool {
    more_than_one(&answer, &body, &to, &message)
}

/// The text of a card that goes to somebody else from now on: its greeting no longer names the one it went to. "Hola Pablo,"
/// stood on the card moved to Clara. The new name is not guessed from the address ("office@…"): "Hola,". "Dear," is no
/// greeting without a name, and goes.
#[tauri::command]
pub fn email_for_another(body: String, to: String) -> String {
    let start = body.len() - body.trim_start().len();
    let end = body[start..].find('\n').map_or(body.len(), |line| start + line);
    let greeting = &body[start..end];
    let names: Vec<String> = addresses_in(&to).iter().filter_map(|address| first_name(address)).collect();
    let words: Vec<&str> = greeting.split_whitespace().collect();
    let named = |word: &&str| normalize(word).split_whitespace().any(|part| names.iter().any(|name| name == part));
    let Some(at) = words.iter().position(named).filter(|_| words.len() <= 5) else { return body };
    const STAND_ALONE: &[&str] = &["hi", "hello", "hey", "hola", "ei", "bones", "buenas", "bonjour", "salut", "coucou", "hallo", "moin", "servus", "ciao", "salve", "ola", "hoi", "hej", "czesc"];
    if at == 0 || (at == 1 && !STAND_ALONE.contains(&normalize(words[0]).trim())) {
        return body[end..].trim_start().to_string();
    }
    let mark = greeting.trim_end().chars().next_back().filter(|c| !c.is_alphanumeric()).map(String::from).unwrap_or_default();
    format!("{}{mark}{}", words[..at].join(" ").trim_end_matches([',', ':']), &body[end..])
}

#[derive(PartialEq)]
enum Named {
    Nobody,
    Some,
    All,
}

/// How many of the people an email goes to a line names, by the name an address begins with.
fn who_is_named(line: &str, to: &str) -> Named {
    let line = format!(" {} ", normalize(line));
    let names: Vec<String> = addresses_in(to).iter().filter_map(|address| first_name(address)).collect();
    match names.iter().filter(|name| line.contains(&format!(" {name} "))).count() {
        0 => Named::Nobody,
        named if named < names.len() => Named::Some,
        _ => Named::All,
    }
}

/// Whether the message may ask for an email of their own for each of the people on the card. People who get the same one
/// stand side by side: "to ana@… and also to leo@…". Four words or more between two addresses, or between two of the
/// names, say something about one of them: "tell Ana the class is off and Leo that I am late".
fn each_their_own(message: &str, to: &str) -> bool {
    const APART: usize = 4;
    let people = addresses_in(to);
    let names: Vec<Option<String>> = people.iter().map(|address| first_name(address)).collect();
    // Who was named last and at which word, by address and by name.
    let mut last: [Option<(usize, usize)>; 2] = [None, None];
    for (at, word) in message.split_whitespace().filter(|word| word.chars().any(char::is_alphanumeric)).enumerate() {
        let addresses = addresses_in(word);
        let (by, found): (usize, Vec<usize>) = if addresses.is_empty() {
            (1, normalize(word).split_whitespace().filter_map(|part| names.iter().position(|name| name.as_deref() == Some(part))).collect())
        } else {
            (0, addresses.iter().filter_map(|address| people.iter().position(|who| who == address)).collect())
        };
        for who in found {
            if last[by].is_some_and(|(before, then)| before != who && at - then > APART) {
                return true;
            }
            last[by] = Some((who, at));
        }
    }
    false
}

/// The answer without the emails of the chat it repeats before the new one: asked for the third email of a chat, Gemma
/// E2B wrote the second person's again, a line, and then the right one with a subject line of its own. An email is known
/// by its longest line. Two new ones, asked for in one message, both stay.
fn without_earlier_emails<'a>(text: &'a str, asked: &Asked) -> &'a str {
    let emails = emails(text);
    let repeated: usize =
        emails.windows(2).take_while(|pair| stands_in_the_chat(pair[0], asked) && longest_line(pair[0]) != longest_line(pair[1])).map(|pair| pair[0].len()).sum();
    &text[repeated..]
}

/// Whether a new email is one the chat has already: asked for one to thank Ruth, Gemma E2B wrote the one before, to Sam,
/// again word for word. "The same to Ruth" asks for just that, so it is only a reason to ask once more.
fn repeats_the_last(email: &str, asked: &Asked) -> bool {
    asked.before.is_none() && email.lines().next().and_then(subject_line).is_some() && stands_in_the_chat(email, asked)
}

fn longest_line(email: &str) -> String {
    email.lines().skip(1).map(normalize).max_by_key(|line| line.chars().count()).unwrap_or_default()
}

fn stands_in_the_chat(email: &str, asked: &Asked) -> bool {
    let line = longest_line(email);
    // "Kind regards" stands in every email. Thai, Chinese, Japanese and Korean write few spaces or none.
    let few_spaces = line.contains(|c| c >= '\u{0E00}') && line.chars().count() >= 6;
    if line.split_whitespace().count() <= 3 && !few_spaces {
        return false;
    }
    let holds = |text: &str| format!(" {} ", normalize(text)).contains(&format!(" {line} "));
    holds(asked.given) && !holds(asked.message)
}

/// "Re: Keys" on a new email reads as an answer to one that was never sent. Kept when the person or the card has it.
fn without_answer_mark<'a>(subject: &'a str, asked: &Asked) -> &'a str {
    const MARKS: &[&str] = &["re", "fw", "fwd", "rv", "tr", "aw", "wg"];
    let mark = |text: &str| text.split_once(':').is_some_and(|(mark, _)| MARKS.contains(&mark.trim().to_lowercase().as_str()));
    let asked_for = asked.message.to_lowercase().contains("re:") || asked.before.is_some_and(|(subject, _)| mark(subject));
    match subject.split_once(':') {
        Some((_, rest)) if !asked_for && mark(subject) && !rest.trim().is_empty() => rest.trim(),
        _ => subject,
    }
}

/// A greeting to an address, "office@school.example," or "Hi office@school.example,": the greeting stays, the address goes.
fn without_address_as_name(body: &str) -> String {
    let mut lines: Vec<String> = body.lines().map(str::to_string).collect();
    let Some(at) = lines.iter().position(|line| !line.trim().is_empty()) else { return body.to_string() };
    let greeting = lines[at].trim();
    let addresses = addresses_in(greeting);
    if addresses.is_empty() || greeting.split_whitespace().count() > 4 || !greeting.ends_with([',', ':', '!', '，', '،']) {
        return body.to_string();
    }
    let kept: Vec<&str> = greeting.split_whitespace().filter(|word| addresses_in(word).is_empty()).collect();
    // "To: ana@example.com" is no greeting: the card shows who it goes to.
    if kept.is_empty() {
        lines.remove(at);
        while lines.get(at).is_some_and(|line| line.trim().is_empty()) {
            lines.remove(at);
        }
    } else {
        let end = greeting.chars().last().unwrap_or(',');
        lines[at] = format!("{}{end}", kept.join(" ").trim_end_matches(end));
    }
    lines.join("\n")
}

/// "Best regards,\nSarah Miller" for a person who never said a name: the name goes, the goodbye stays. A name is known by
/// its capitals, alone on the last line under a goodbye. One the engine was given, or that stood on the card, stays, but
/// not the name of somebody an email of the chat goes to, nor "Your assistant" or "Your name", unless they typed it themselves in the chat.
fn without_made_up_name(body: &str, asked: &Asked) -> String {
    let lines: Vec<&str> = body.trim_end().lines().collect();
    let Some((name, above)) = lines.split_last() else { return body.to_string() };
    let name = name.trim();
    let written: Vec<&str> = name.split_whitespace().collect();
    let short = (1..=4).contains(&written.len()) && name.chars().all(|c| c.is_alphabetic() || matches!(c, ' ' | '.' | '-' | '\'' | '’' | '/'));
    let a_name = written.len() <= 3 && written.iter().all(|word| word.starts_with(char::is_uppercase));
    // The word is nearly the same in most languages.
    let an_assistant = normalize(name).split_whitespace().any(|word| ["assist", "asist", "asyst", "ассист"].iter().any(|start| word.starts_with(start)));
    // So is this one: "Your name" is a blank to fill in.
    let a_blank = written.len() <= 3 && normalize(name).split_whitespace().any(|word| ["name", "nombre", "nom", "nome", "naam", "navn", "namn", "имя"].contains(&word));
    let goodbye = above.iter().rev().find(|line| !line.trim().is_empty()).map(|line| line.trim());
    let under_a_goodbye = goodbye.is_some_and(|line| line.ends_with([',', '，', '،']) && line.split_whitespace().count() <= 5);
    // Without accents: people leave them out of their own name, and the engine puts them back.
    let own_words = |text: &str| -> Vec<String> {
        // Whole and in its parts: a name with a mark inside is also typed in one piece.
        let whole = text.split_whitespace().map(|word| normalize(word).replace(' ', ""));
        normalize(text).split_whitespace().map(str::to_string).chain(whole).filter(|w| w.chars().count() >= 2).collect()
    };
    let signed = own_words(name);
    let in_it = |words: &[String]| signed.iter().any(|word| words.contains(word));
    let typed: String = asked.said.split_whitespace().filter(|word| addresses_in(word).is_empty()).collect::<Vec<_>>().join(" ");
    // Of a blank, all of it: "your" and "name" are typed in many a message.
    let typed_it = if a_blank { format!(" {} ", normalize(&typed)).contains(&format!(" {} ", normalize(name))) } else { in_it(&own_words(&typed)) };
    let theirs = typed_it || asked.own_name.is_some_and(|own| in_it(&own_words(own)));
    let of_a_recipient = || in_it(&addresses_in(asked.given).iter().filter_map(|address| first_name(address)).collect::<Vec<_>>());
    // "Parent/Guardian Name" is a blank to fill in, whatever the instructions say about parents and names.
    let known = theirs || (!an_assistant && !a_blank && !name.contains('/') && !of_a_recipient() && in_it(&own_words(asked.given)));
    let on_the_card = asked.before.is_some_and(|(_, before)| before.trim_end().ends_with(name));
    // The greeting is theirs, not the end of a one-line email: "Hi Ana,\nThanks" keeps both.
    let has_a_text = above.iter().filter(|line| !line.trim().is_empty()).count() >= 2;
    if !short || !(a_name || an_assistant || a_blank) || !under_a_goodbye || !has_a_text || on_the_card || known {
        return body.to_string();
    }
    above.join("\n").trim_end().to_string()
}

/// The name an address begins with: "ana" of "ana.perez@example.com".
pub(crate) fn first_name(address: &str) -> Option<String> {
    normalize(address.split('@').next()?).split_whitespace().next().filter(|name| name.chars().count() >= 2).map(str::to_string)
}

/// "Room B" became "Room D" in the text and stayed in the subject: what the change put in the place of other words goes
/// there too. None when nothing in the subject was changed, or the text was written anew.
fn subject_after_change(subject: &str, old_body: &str, new_body: &str) -> Option<String> {
    let (old_words, new_words) = (words(old_body), words(new_body));
    let changes = replaced(&old_words, &new_words)?;
    let mut now = subject.to_string();
    for (old, new) in changes {
        let (old, new) = (&old_words[old], &new_words[new]);
        // Still said somewhere in the text: the subject may mean that one.
        if places(&new_words, old).next().is_some() {
            continue;
        }
        let there = words(&now);
        let Some(at) = places(&there, old).find(|&at| same_number(&there, at, old, &old_words)) else { continue };
        let (first, last) = (there[at], there[at + old.len() - 1]);
        let mut put = new_body[new[0].at..new[new.len() - 1].end()].to_string();
        if first.at == 0 && first.text.starts_with(char::is_uppercase) {
            put = put.chars().take(1).flat_map(char::to_uppercase).chain(put.chars().skip(1)).collect();
        }
        now = format!("{}{put}{}", &now[..first.at], &now[last.end()..]);
    }
    (now != subject).then_some(now)
}

/// A word of a text and where it stands.
#[derive(Clone, Copy)]
struct Word<'a> {
    at: usize,
    text: &'a str,
}

impl Word<'_> {
    fn end(&self) -> usize {
        self.at + self.text.len()
    }
}

/// The words without the marks around them, a number apart from its letters: "8am" and "8 am" say the same. "7:30" is
/// one number, so it can take the place of "7".
fn words(text: &str) -> Vec<Word<'_>> {
    let kind = |c: char| if c.is_numeric() { 2 } else { u8::from(c.is_alphanumeric()) };
    let mut words = Vec::new();
    let mut open: Option<(usize, u8)> = None;
    for (at, c) in text.char_indices().chain([(text.len(), ' ')]) {
        let in_a_number = matches!(open, Some((_, 2))) && matches!(c, ':' | '.' | ',') && text[at + 1..].starts_with(char::is_numeric);
        if in_a_number {
            continue;
        }
        if let Some((start, _)) = open.filter(|&(_, of)| of != kind(c)) {
            words.push(Word { at: start, text: &text[start..at] });
            open = None;
        }
        if open.is_none() && kind(c) > 0 {
            open = Some((at, kind(c)));
        }
    }
    words
}

fn same(a: &Word, b: &Word) -> bool {
    a.text.to_lowercase() == b.text.to_lowercase()
}

/// Where a phrase stands in a text.
fn places<'t>(text: &'t [Word], phrase: &'t [Word]) -> impl Iterator<Item = usize> + 't {
    text.windows(phrase.len().max(1)).enumerate().filter(move |(_, window)| window.iter().zip(phrase).all(|(a, b)| same(a, b))).map(|(at, _)| at)
}

/// A number alone may count something else in the subject ("7 euros", with 7 the hour in the text): it is the same one
/// when a word beside it is the same. Anything but a number is the same.
fn same_number(subject: &[Word], at: usize, old: &[Word], body: &[Word]) -> bool {
    if old.len() > 1 || !old[0].text.chars().all(char::is_numeric) {
        return true;
    }
    let beside = |text: &[Word], at: usize| (at.checked_sub(1).map(|i| text[i].text.to_lowercase()), text.get(at + 1).map(|word| word.text.to_lowercase()));
    let (before, after) = beside(subject, at);
    let found = places(body, old).any(|i| {
        let (b, a) = beside(body, i);
        (before.is_some() && before == b) || (after.is_some() && after == a)
    });
    found
}

/// Which words took the place of which between two versions of a text, at most five each; None for a text with more than
/// six such places or half of its words new: written anew, it says nothing about one word.
fn replaced(old: &[Word], new: &[Word]) -> Option<Vec<(Range<usize>, Range<usize>)>> {
    const LONGEST: usize = 600;
    if old.is_empty() || new.is_empty() || old.len() > LONGEST || new.len() > LONGEST {
        return None;
    }
    // The longest run of words both have, in order.
    let mut kept = vec![vec![0u16; new.len() + 1]; old.len() + 1];
    for i in (0..old.len()).rev() {
        for j in (0..new.len()).rev() {
            kept[i][j] = if same(&old[i], &new[j]) { kept[i + 1][j + 1] + 1 } else { kept[i + 1][j].max(kept[i][j + 1]) };
        }
    }
    if usize::from(kept[0][0]) * 2 < old.len() {
        return None;
    }
    let mut changes = Vec::new();
    let (mut i, mut j) = (0, 0);
    // Where the words both have ended last.
    let (mut gone, mut came) = (0, 0);
    loop {
        let both = i < old.len() && j < new.len() && same(&old[i], &new[j]);
        let end = i == old.len() && j == new.len();
        if both || end {
            if (1..=5).contains(&(i - gone)) && (1..=5).contains(&(j - came)) {
                changes.push((gone..i, came..j));
            }
            if end {
                break;
            }
            (i, j) = (i + 1, j + 1);
            (gone, came) = (i, j);
        } else if j == new.len() || (i < old.len() && kept[i + 1][j] >= kept[i][j + 1]) {
            i += 1;
        } else {
            j += 1;
        }
    }
    (changes.len() <= 6).then_some(changes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn new(email: &str) -> String {
        ready(email, &Asked { message: "", said: "", given: "", before: None, own_name: None })
    }

    #[test]
    fn a_card_moved_to_another_greets_nobody_by_name() {
        let moved = |body: &str, to: &str| email_for_another(body.to_string(), to.to_string());
        assert_eq!(moved("Hola Pablo,\n\nLa llave está en el buzón.", "pablo@example.org"), "Hola,\n\nLa llave está en el buzón.");
        assert_eq!(moved("Dear Pablo Ruiz:\n\nThe key is there.", "pablo.ruiz@example.org"), "The key is there.");
        assert_eq!(moved("Hi Sara and Tom,\nDinner is at 9.", "sara@example.org, tom@example.org"), "Hi,\nDinner is at 9.");
        assert_eq!(moved("Pablo,\n\nThe key is there.", "pablo@example.org"), "The key is there.");
        assert_eq!(moved("Estimado Pablo,\n\nLa llave está ahí.", "pablo@example.org"), "La llave está ahí.");
        assert_eq!(moved("Bon dia Pablo,\n\nLa clau és allà.", "pablo@example.org"), "Bon dia,\n\nLa clau és allà.");
        for as_it_is in ["Hi,\n\nPablo has the key.", "Pablo knows where the key is, so please ask him.", "Hola Marta,\n\nHola.", ""] {
            assert_eq!(moved(as_it_is, "pablo@example.org"), as_it_is);
        }
    }

    #[test]
    fn what_is_said_to_the_person_is_not_the_email() {
        let email = "Subject: Piano lesson\n\nHola,\n\nLa clase es a las 6.";
        assert_eq!(new(&format!("The file only names Rosa.\n\nAssuming you want the same for her:\n\n{email}")), email);
        assert_eq!(new(&format!("Note: I took the same text.\n\n{email}")), format!("Note: I took the same text.\n\n{email}"));
        assert!(is_an_email(&format!("Here it is.\n\n{email}")));
        // The text's own headings are no subject.
        let with_heading = "Subject: Trip\n\nWe meet early.\n\nPlace: the station\n\nSee you.";
        assert_eq!(new(&format!("Here it is.\n\n{with_heading}")), with_heading);
        for none in ["I cannot send emails.", "One thing first.\n\nWho is Rosa?", ""] {
            assert_eq!(new(none), none);
            assert!(!is_an_email(none));
        }
    }

    #[test]
    fn an_address_to_be_added_is_missed() {
        let left_out = |message: &str, old: &str, new: &str| address_left_out(new, &Asked { message, said: "", given: "", before: Some(("Keys", old)), own_name: None });
        let add = "say he can write to desk@example.org";
        assert_eq!(left_out(add, "The keys are here.", "Subject: Keys\n\nThe keys are here.").as_deref(), Some("desk@example.org"));
        assert_eq!(left_out(add, "The keys are here.", "Subject: Keys\n\nThe keys are here. Write to desk@example.org."), None);
        assert_eq!(left_out("take desk@example.org out", "Write to desk@example.org.", "Subject: Keys\n\nWrite."), None);
        assert_eq!(left_out("shorter", "The keys are here.", "Subject: Keys\n\nKeys here."), None);
    }

    #[test]
    fn an_answer_that_is_no_email_is_asked_for_once_more() {
        let order = "Write the email they want, in the words they use. Put a short subject on the first line and nothing else.";
        let why = |email: &str, before| why_again(email, &Asked { message: "the same to Rosa", said: "", given: "", before, own_name: None }, order, "rosa@example.org");
        let copied = "Subject: Forwarded\n\nWrite the email they want, in the words they use. Put a short subject on the first line.";
        assert!(why(copied, None).is_some_and(|why| why.contains("order")));
        assert!(why("I cannot send emails.", None).is_some());
        assert!(why("Subject: Permit\n\n[Content of the email the user asked for]\n\nThanks,", None).is_some());
        let left = |before| without_the_order(copied.to_string(), &Asked { message: "", said: "", given: "", before, own_name: None }, order);
        assert_eq!(left(None), "Subject: Forwarded");
        assert_eq!(left(Some(("Permit", "It is here."))), "Subject: Permit\n\nIt is here.");
        assert_eq!(why("What should I tell her?", None), None);
        assert_eq!(why("Subject: Permit\n\nHi Rosa,\n\nThe permit is here. Put a short subject on yours too.", None), None);
        assert_eq!(why("Subject: Permit\n\nThe permit for [street and number, please] is here, and you can come for it on Monday.", None), None);
        assert_eq!(why("I cannot send emails.", Some(("Permit", "Hi."))), None, "the card there keeps its text");
        for no_text in ["Hi Rosa,", "Hi Rosa,\n\n\nBest regards,", "Hi Rosa,\n\nBest regards,\nTom Reed"] {
            assert!(why(&format!("Subject: Permit\n\n{no_text}"), None).is_some());
        }
        assert_eq!(why("Subject: Permit\n\nHi,\n\nIt came.\n\nBest,", None), None);
        assert!(why("Subject: [Earlier subject]\n\nHi Rosa,\n\nThe permit is here.", None).is_some());
    }

    #[test]
    fn an_email_the_chat_has_for_them_is_theirs() {
        let chat = "Subject: Class\n\nHi Rosa,\n\nThe class is off on Monday.\n\nSubject: Chairs\n\nHi Hugo,\n\nCan you bring the six chairs?";
        let asked = Asked { message: "and now his", said: "", given: chat, before: None, own_name: None };
        let his = "Subject: Chairs\n\nHi Hugo,\n\nCan you bring the six chairs?";
        assert_eq!(why_again(his, &asked, "", "hugo@example.org"), None);
        assert_eq!(why_again(his, &asked, "", "rosa@example.org"), Some(ONE_THE_CHAT_HAS));
        let another = Asked { message: "one more to hugo@example.org, thank him", ..asked };
        assert_eq!(why_again(his, &another, "", "hugo@example.org"), Some(ONE_THE_CHAT_HAS));
        assert!(is_better(his, &asked, "", "rosa@example.org") && !is_better("Subject: Chairs\n\nHi Hugo,", &asked, "", "hugo@example.org"));
    }

    #[test]
    fn somebody_the_chat_wrote_to_before_is_not_greeted() {
        let written = |message: &str, greeting: &str| {
            let said = format!("{message}\ntell gus@example.org the hall is shut");
            let email = format!("Subject: Hall\n\n{greeting}\n\nThe hall is shut, Gus has the key.");
            ready(&email, &Asked { message, said: &said, given: "Gus Rosa", before: None, own_name: None }).lines().nth(2).unwrap_or_default().to_string()
        };
        assert_eq!(written("the same to rosa@example.org", "Hi Gus,"), "Hi,");
        assert_eq!(written("the same to rosa@example.org", "Hi Rosa,"), "Hi Rosa,");
        assert_eq!(written("one to office@example.org for gus", "Hi Gus,"), "Hi Gus,");
        assert_eq!(written("another to gus@example.org", "Hi Gus,"), "Hi Gus,");
        assert_eq!(written("now that one", "Hi Gus,"), "Hi Gus,");
        let signed = |own_name| {
            let asked = Asked { message: "to rosa@example.org instead, shorter", said: "tell gus@example.org the hall is shut", given: "Gus", before: None, own_name };
            ready("Subject: Hall\n\nHi,\n\nIt is shut.\n\nGus", &asked)
        };
        assert_eq!(signed(None), "Subject: Hall\n\nHi,\n\nIt is shut.");
        assert!(signed(Some("Gus Hall")).ends_with("Gus"), "the person has the same name");
    }

    #[test]
    fn an_email_written_next_to_another_is_found_again() {
        let both = "Subject: Class\n\nHi Rosa,\n\nThe class is off.\n\nSubject: Chairs\n\nHi Hugo,\n\nCan you bring the chairs?";
        let said = "one to rosa@example.org, the class is off, and one to hugo@example.org about the chairs";
        let found_in = |answers: &[&str], message: &str, to: &str| theirs_in_the_chat(answers.iter().rev().copied(), &Asked { message, said, given: "", before: None, own_name: None }, to, false);
        let found = |message: &str, to: &str| found_in(&["Of course.", both, "Subject: Class\n\nHi Rosa,\n\nThe class is off."], message, to);
        assert_eq!(found("and now his", "hugo@example.org").as_deref(), Some("Subject: Chairs\n\nHi Hugo,\n\nCan you bring the chairs?"));
        assert_eq!(found("and now hers", "rosa@example.org").as_deref(), Some("Subject: Class\n\nHi Rosa,\n\nThe class is off."));
        assert_eq!(found("one for hugo@example.org, thank him", "hugo@example.org"), None, "a new one");
        assert_eq!(found("and now the third", "leo@example.org"), None);
        let one_subject = "Subject: Class and chairs\n\nHi Rosa,\nThe class is off.\n\nHi Hugo,\nCan you bring the chairs?";
        assert_eq!(found_in(&[one_subject], "only hers", "rosa@example.org").as_deref(), Some("Subject: Class and chairs\n\nHi Rosa,\nThe class is off."));
        assert_eq!(found_in(&[one_subject], "now his", "hugo@example.org").as_deref(), Some("Subject: Class and chairs\n\nHi Hugo,\nCan you bring the chairs?"));
        assert_eq!(found_in(&["Subject: Class\n\nHi Rosa and Hugo,\n\nThe class is off."], "now his", "hugo@example.org"), None, "one for both");
        let for_him = "Subject: Class\n\nHi Rosa,\n\nThe class is off.\n\nBest,\n\nFor hugo@example.org:\n\nSubject: Chairs\n\nHi Hugo,\n\nCan you bring the chairs?\n\n*";
        assert_eq!(found_in(&[for_him], "only hers", "rosa@example.org").as_deref(), Some("Subject: Class\n\nHi Rosa,\n\nThe class is off.\n\nBest,"));
        assert_eq!(found_in(&[for_him], "now his", "hugo@example.org").as_deref(), Some("Subject: Chairs\n\nHi Hugo,\n\nCan you bring the chairs?"));
        let close = "Subject: Class\nHi Rosa,\n\nThe class is off.\n\nSubject: Chairs\nHi Hugo,\n\nCan you bring the chairs?";
        assert_eq!(found_in(&[close], "only hers", "rosa@example.org").as_deref(), Some("Subject: Class\n\nHi Rosa,\n\nThe class is off."));
        assert_eq!(found_in(&[close], "now his", "hugo@example.org").as_deref(), Some("Subject: Chairs\n\nHi Hugo,\n\nCan you bring the chairs?"));
        assert_eq!(found_in(&["Subject: Class\n\nHi Rosa,\n\nThe class is off.\n\nHugo, can you bring the chairs?"], "only hers", "rosa@example.org"), None, "not to be told apart");
        let labelled = "Subject: Class and chairs\n\nTo Rosa: The class is off.\n\nTo Hugo:\nCan you bring the chairs?";
        assert_eq!(found_in(&[labelled], "now his", "hugo@example.org"), None, "the engine may write it better");
        let under = |to: &str| theirs_in_the_chat([labelled].into_iter(), &Asked { message: "that one", said, given: "", before: None, own_name: None }, to, true);
        assert_eq!(under("rosa@example.org").as_deref(), Some("Subject: Class and chairs\n\nThe class is off."));
        assert_eq!(under("hugo@example.org").as_deref(), Some("Subject: Class and chairs\n\nCan you bring the chairs?"));
        assert_eq!(found_in(&["Subject: Class\n\nHi Leo,\n\nThe class is off."], "email me that", "leo@example.org"), None, "their own address");
    }

    #[test]
    fn a_remark_to_the_person_is_not_sent() {
        let email = "Subject: Boat\n\nDear Irene,\n\nThe boat leaves at 6.\n\nBest regards,";
        assert_eq!(new(&format!("{email}\n\n(Note: I do not know your name, so there is none under it.)")), email);
        for remark in ["*(Note: this was written from what you asked for before, so check it.)*", "*Note: This email is based on the previous request, so check it.*", "Note: This email is based on the previous request, so check it."] {
            assert_eq!(new(&format!("{email}\n\n{remark}")), email);
        }
        let theirs = format!("{email}\n\n*Note: bring a coat, it will be cold out there at night.*");
        assert_eq!(ready(&theirs, &Asked { message: "add a note: bring a coat", said: "", given: "", before: None, own_name: None }), theirs);
        let in_the_text = "Subject: Boat\n\nDear Irene,\n\nThe boat leaves at 6.\n\nNote: the last one back is at nine, so do not be late.";
        assert_eq!(new(in_the_text), in_the_text);
        for kept in ["(PS: bring a coat, it will be cold out there at night.)", "(Phone: ask at the desk)", "(It leaves at 7 if the wind is as strong as it was last week.)"] {
            let whole = format!("{email}\n\n{kept}");
            assert_eq!(new(&whole), whole);
        }
    }

    #[test]
    fn what_a_change_adds_stands_above_the_goodbye() {
        let old = "Hi Dan,\n\nThe van is free on Sunday.\n\nBest,";
        let changed = |body: &str| ready(&format!("Subject: Van\n\n{body}"), &Asked { message: "", said: "", given: "", before: Some(("Van", old)), own_name: None });
        assert_eq!(changed(&format!("{old}\n\nYou can also write to desk@example.org.")), "Subject: Van\n\nHi Dan,\n\nThe van is free on Sunday.\n\nYou can also write to desk@example.org.\n\nBest,");
        for as_it_is in ["P.S. The keys are in it.", "Subject: Keys\n\nHi Bo,"] {
            let body = format!("{old}\n\n{as_it_is}");
            assert_eq!(changed(&body), format!("Subject: Van\n\n{body}"));
        }
    }

    #[test]
    fn an_email_of_the_chat_is_not_written_again_before_the_new_one() {
        let given = |email: &str, given: &str, message: &str| ready(email, &Asked { message, said: message, given, before: None, own_name: None });
        let two = "Subject: Re: Bike repair\n\nHello,\n\nHow much is a new wheel?\n\n*\n\nSubject: Your cake\n\nHi Bo,\n\nIt was lovely.";
        let chat = "Subject: Bike repair\n\nHello,\n\nHow much is a new wheel?\n\nuser: and thank Bo for the cake";
        assert_eq!(given(two, chat, "and thank Bo for the cake"), "Subject: Your cake\n\nHi Bo,\n\nIt was lovely.");
        let cyrillic = "Тема: Ключи\n\nПривет,\n\nГде лежат твои ключи?\n\n---\n\nТема: Торт\n\nПривет, Бо,\n\nСпасибо.";
        assert_eq!(given(cyrillic, "Привет,\n\nГде лежат твои ключи?", ""), "Тема: Торт\n\nПривет, Бо,\n\nСпасибо.");
        // Two asked for at once, in their own words or not: both stay, as written.
        assert_eq!(given(two, "", ""), two);
        assert_eq!(given(two, "ask: how much is a new wheel? and thank Bo", "ask: how much is a new wheel? and thank Bo"), two);
        let kept = ready(two, &Asked { message: "add one for Bo", said: "add one for Bo", given: chat, before: Some(("Bike repair", "Hello,")), own_name: None });
        assert_eq!(kept, two, "added to the one on the card");
        // Lines of the email itself.
        for whole in [
            "Subject: New timetable\n\nHi Bo,\n\nSubject: Maths\nRoom: 4\n\nSee you.",
            "Subject: Trip\n\nHi Bo,\n\nTime: 5\n\nPlace: the station.",
            "Subject: Trip\n\nHi Bo,\n\nBye.\n\nSubject: Trip\n\n",
        ] {
            assert_eq!(new(whole).trim_end(), whole.trim_end());
        }
    }

    #[test]
    fn a_card_holds_one_email() {
        let first = "Hi Bo,\n\nThe tent is dry again.\n\nCheers,\nKim";
        let two = |next: &str| more_than_one("Topic: Tent\n\n…", &format!("{first}\n\n{next}"), "", "");
        for next in [
            "Topic: Boat\nThe boat is not.",
            "~~~\nTopic: Boat\n\nThe boat is not.",
            "For the neighbour\nTopic: Boat\nThe boat is not.",
            "To: Mia\nTopic: Boat\n\nThe boat is not.",
            "To: mia@example.com\n\nThe boat is not dry.",
            "Hi Mia,\n\nThe boat is not dry.",
            "Thema: Boot\n\nDas Boot ist nass.",
        ] {
            assert!(two(next), "{next}");
        }
        assert!(more_than_one("Topic: Tent", "Hi Bo!\n\nThe tent is dry.\n\nHi Mia!\n\nThe boat is not dry.", "", ""), "no goodbye");
        assert!(more_than_one("Topic: Tent", "Dear Bo:\n\nThe tent is dry.\n\nCheers,\nKim\n\nGood morning, Mia:\n\nThe boat is not dry.", "", ""), "greeted with a colon");
        assert!(more_than_one("件名：鍵", "こんにちは、\n\n鍵です。\n\n件名：船\n\n船は濡れています。", "", ""));
        for next in ["", "+34 600 000 000", "Email: kim@example.com\nPhone: 600 000 000", "P.S. The pegs are in the car.", "PS: The pegs are in the car.", "P. S. The pegs are in the car.", "Head of tents at the camp"] {
            assert!(!two(next), "{next}");
        }
        for one in [
            "Hi Bo,\n\nWhen: Friday\n\nWhere: the lake.\n\nBring a tent, please.\n\nThanks!",
            "The tent is dry again. See you.",
            "To: bo@example.com\nTopic: Tent\n\nThe tent is dry again.",
            "Hi Bo,\n\nThanks!\n\nSee you at the lake.",
        ] {
            assert!(!more_than_one("Topic: Tent\n\n…", one, "bo@example.com", ""), "{one}");
        }
        let headed = |head: &str, to: &str| more_than_one("Topic: Tent", &format!("{head}\n\nHi Mia,\n\nThe tent is dry."), to, "");
        assert!(headed("To: mia@example.com", "bo@example.com"), "somebody else's");
        assert!(headed("Para: bo@example.com, mia@example.com", "mia@example.com"), "one more than the card");
        assert!(!headed("To: Mia@Example.com", "mia@example.com") && !headed("To: mia@example.com", ""));
        let to_both = |greeting: &str| more_than_one("Topic: Tent", &format!("{greeting}\n\nThe tent is dry."), "bo.lee@example.com, mia@example.com", "");
        assert!(to_both("Hi Mia,"), "one of two people");
        for both in ["Hi Bo and Mia,", "Hi both,", "The tent, at last:"] {
            assert!(!to_both(both), "{both}");
        }
    }

    #[test]
    fn an_email_is_known_by_its_subject() {
        for email in ["Subject: Tent\n\nHi Bo,\n\nThe day has been changed to Friday.", "Asunto: Tienda\nHola Bo,\nHe enviado la tienda."] {
            assert!(is_an_email(email), "{email}");
        }
        for other in ["I have sent the email to Bo.", "Done: I have sent it.", "Subject: Tent\n\n", "Who is Bo?\n\nTell me the address."] {
            assert!(!is_an_email(other), "{other}");
        }
    }

    #[test]
    fn one_persons_email_is_not_for_both() {
        let to = "bo@example.com, mia.lee@example.com";
        let signed = |name: &str| more_than_one(&format!("Topic: Tent\n\nHello,\n\nThe tent is dry.\n\nCheers,\n{name}"), "Hello,\n\nThe tent is dry.\n\nCheers,", to, "");
        assert!(signed("Mia") && signed("Bo"), "their name where the sender's goes");
        assert!(!signed("Kim") && !signed("Bo and Mia") && !signed("Mia dries it."));
        let asked = |message: &str, greeting: &str| more_than_one("Topic: Tent", &format!("{greeting}\n\nThe tent is dry."), to, message);
        for own in [
            "one to bo@example.com that the tent is dry and one to mia.lee@example.com that the boat is not",
            "write to bo@example.com and another to mia.lee@example.com, tell bo the tent is dry again and mia that the boat is not",
            "un correo para bo@example.com y otro distinto que vaya para mia.lee@example.com",
        ] {
            assert!(asked(own, "Hello,"), "{own}");
            assert!(!asked(own, "Hi Bo and Mia,"), "greeted together: {own}");
        }
        for same in [
            "tell bo@example.com and mia.lee@example.com that the tent is dry again",
            "to bo@example.com, and also to mia.lee@example.com: the tent is dry",
            "email Bo and Mia (bo@example.com, mia.lee@example.com) that the tent is dry again",
            "the tent is dry, tell bo@example.com,mia.lee@example.com and ask mia for the pegs",
            "",
        ] {
            assert!(!asked(same, "Hello,"), "{same}");
        }
        assert!(!more_than_one("Topic: Tent", "Hello,\n\nThe tent is dry.", "bo@example.com", "tell bo@example.com the tent is dry, mia.lee@example.com is away"));
    }

    #[test]
    fn a_new_email_answers_nothing() {
        assert_eq!(new("Subject: Re: Keys\n\nHi Bo,\n\nHere."), "Subject: Keys\n\nHi Bo,\n\nHere.");
        assert_eq!(new("Asunto: RV: Llaves\n\nHola,\n\nAquí."), "Asunto: Llaves\n\nHola,\n\nAquí.");
        assert_eq!(new("Subject: Reminder: rent\n\nHi,\n\nDue."), "Subject: Reminder: rent\n\nHi,\n\nDue.");
        let kept = "Subject: Re: Keys\n\nHi Bo,\n\nHere.";
        assert_eq!(ready(kept, &Asked { message: "subject re: keys", said: "subject re: keys", given: "", before: None, own_name: None }), kept);
        assert_eq!(ready(kept, &Asked { message: "warmer", said: "warmer", given: "", before: Some(("Re: Keys", "Hi")), own_name: None }), kept);
    }

    #[test]
    fn nobody_is_greeted_by_address() {
        assert_eq!(new("Subject: Ill\n\noffice@school.example,\n\nLeo is ill."), "Subject: Ill\n\nLeo is ill.");
        assert_eq!(new("Subject: Ill\n\nDear office@school.example,\n\nLeo is ill."), "Subject: Ill\n\nDear,\n\nLeo is ill.");
        let text = "Subject: Address\n\nMy new one is bo@example.com, use it, please,\n\nBo";
        assert_eq!(new(text), text);
    }

    #[test]
    fn a_name_nobody_gave_does_not_sign() {
        let signed = "Subject: Rent\n\nDear Bo,\n\nIt is due.\n\nKind regards,\n\nSarah Miller";
        assert_eq!(new(signed), "Subject: Rent\n\nDear Bo,\n\nIt is due.\n\nKind regards,");
        let given = |given: &str| ready(signed, &Asked { message: "", said: "", given, before: None, own_name: None });
        assert_eq!(given("- The user is called Sarah."), signed, "a name the engine was given");
        assert_eq!(given("im sárah"), signed, "accents do not make another name");
        let marked = signed.replace("Sarah Miller", "D'Arcy");
        assert_eq!(ready(&marked, &Asked { message: "", said: "", given: "its darcy", before: None, own_name: None }), marked);
        let accents = signed.replace("Sarah Miller", "Zoë");
        assert_eq!(ready(&accents, &Asked { message: "", said: "", given: "from zoe", before: None, own_name: None }), accents);
        assert_eq!(ready(signed, &Asked { message: "", said: "", given: "", before: Some(("Rent", "Hi\n\nSarah Miller")), own_name: None }), signed, "it was on the card");
        for own in [
            "Subject: Rent\n\nDear Bo,\n\nIt is due.\n\nThanks",
            "Subject: Rent\n\nHi Bo,\nThanks",
            "Asunto: Hoy\n\nHola,\n\nNo voy.\n\nSaludos,\nel equipo de noche",
            "件名：鍵\n\nこんにちは、\n\n鍵です。\n\nよろしく、\n花子",
        ] {
            assert_eq!(new(own).replace(": ", ":"), own.replace(": ", ":").replace('：', ":"));
        }
    }

    #[test]
    fn nobody_else_signs() {
        let signed = |name: &str, message: &str, own_name: Option<&str>| {
            let email = format!("Topic: Tent\n\nHi Mia,\n\nThe tent is dry.\n\nCheers,\n{name}");
            let given = format!("user: write to kim.roe@example.com\nHi Kim, dear parent, your name\nThe user is called Olga.\nuser: {message}");
            ready(&email, &Asked { message, said: message, given: &given, before: None, own_name }).ends_with(name)
        };
        for other in ["Kim", "Your assistant", "Tu asistente", "Parent/Tenant Name"] {
            assert!(!signed(other, "and one to mia@example.com about the tent", None), "{other}");
        }
        for blank in ["Your name", "Tu nombre", "El teu nom", "Il tuo nome", "Name"] {
            assert!(!signed(blank, "and one to mia@example.com, your turn, tu eliges el nombre", None), "{blank}");
        }
        assert!(signed("Tu vecina", "and one to mia@example.com", None) && signed("Your name", "sign it your name for now", None));
        assert!(signed("Kim", "and one to mia@example.com, from kim", None), "typed");
        assert!(signed("Kim", "and one to mia@example.com", Some("Kim Roe")), "their own name");
        let said_before = Asked { message: "and one to mia@example.com", said: "im kim, write to kim.roe@example.com\nand one to mia@example.com", given: "", before: None, own_name: None };
        assert!(ready("Topic: Tent\n\nHi Mia,\n\nIt is dry.\n\nCheers,\nKim", &said_before).ends_with("Kim"), "said earlier in the chat");
        assert!(signed("Olga", "and one to mia@example.com", None), "known to the engine");
        assert!(signed("The assistant cook", "to mia@example.com, i am the assistant cook", None), "their job");
    }

    #[test]
    fn an_email_of_the_chat_is_known_again() {
        let chat = "Topic: Tent\n\nIs the tent dry yet?\n\nuser: and thank kim@example.com for the soup";
        let repeats = |email: &str, message: &str, before| repeats_the_last(email, &Asked { message, said: message, given: chat, before, own_name: None });
        assert!(repeats("Topic: Tent\n\nIs the tent dry yet?", "and thank kim@example.com for the soup", None));
        assert!(!repeats("Topic: Soup\n\nThe soup was lovely.", "and thank kim@example.com for the soup", None));
        assert!(!repeats("Topic: Tent\n\nIs the tent dry yet?", "to kim@example.com: is the tent dry yet?", None), "their own words");
        assert!(!repeats("Topic: Tent\n\nIs the tent dry yet?", "shorter", Some(("Tent", "Is the tent dry yet?"))), "a change that changed nothing");
        assert!(!repeats("Is the tent dry yet?", "and kim?", None), "no email");
        assert!(!repeats("Topic: Soup\n\nIs the tent?\nThanks!", "and kim?", None), "too short to tell");
    }

    #[test]
    fn the_subject_follows_the_change() {
        let changed = |subject: &str, before: &str, after: &str| {
            let email = format!("Subject: {subject}\n\n{after}");
            let out = ready(&email, &Asked { message: "", said: "", given: "", before: Some((subject, before)), own_name: None });
            out.lines().next().unwrap().to_string()
        };
        assert_eq!(changed("Lunch at 1 in Hall C", "Hi Bo,\n\nLunch is at 1 o'clock in Hall C.", "Hi Bo,\n\nLunch is at 1 o'clock in Hall F."), "Subject: Lunch at 1 in Hall F");
        assert_eq!(changed("Lunch (Hall C) – at 1", "Lunch is at 1 in Hall C. Bye.", "Lunch is at 1 in Hall F. Bye."), "Subject: Lunch (Hall F) – at 1");
        assert_eq!(changed("Lunch at 1, Hall C", "Lunch is at 1 in Hall C. Bye.", "Lunch is at 2 in Hall F. Bye."), "Subject: Lunch at 2, Hall F");
        assert_eq!(changed("Cita el lunes", "Hola, la cita es el lunes a las 5.", "Hola, la cita es el jueves a las 5."), "Subject: Cita el jueves");
        assert_eq!(changed("Monday lunch", "It is on monday at noon.", "It is on friday at noon."), "Subject: Friday lunch");
        assert_eq!(changed("Bill of 9 pounds", "The bill comes at 9 by post.", "The bill comes at 10 by post."), "Subject: Bill of 9 pounds");
        assert_eq!(changed("Bill 9", "Come at 9 with the bill.", "Come at 10 with the bill."), "Subject: Bill 9");
        assert_eq!(changed("Van at 7pm", "The van comes at 7 pm. Bye.", "The van comes at 9 pm. Bye."), "Subject: Van at 9pm");
        assert_eq!(changed("Van at 7", "The van comes at 7. Bye now.", "The van comes at 7:40. Bye now."), "Subject: Van at 7:40");
        assert_eq!(changed("Van (7:15), 7 seats", "The van comes at 7:15 today.", "The van comes at 7:40 today."), "Subject: Van (7:40), 7 seats");
        // Not in the subject, still in the text, or a text written anew: the subject stays.
        assert_eq!(changed("Lunch", "Lunch is at 1 today.", "Lunch is at 2 today."), "Subject: Lunch");
        assert_eq!(changed("Bus 4", "Take bus 4 at 9 to stop 4.", "Take bus 5 at 9 to stop 4."), "Subject: Bus 4");
        assert_eq!(changed("Rent for May", "The rent for May is late.", "Could you please pay what you still owe me this week?"), "Subject: Rent for May");
    }

    #[test]
    fn what_is_no_email_is_left_alone() {
        for other in ["Which address should it go to?", "", "Hi Bo,\n\nThe keys are here.\n\nBest,\nTom"] {
            assert_eq!(new(other), other);
        }
    }
}
