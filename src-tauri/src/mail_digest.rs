//! Two inbox answers the app writes itself, with no engine:
//! - "tell me everything new in my email": the newest emails as a clear list (who, subject,
//!   date, what it says). The engine told one of ten as "Email 1, from SaaSHub, contains a
//!   notice stating..." (Hector, 29 Nov: "hard to read, it should be clear where it's from").
//! - "how many people have I reached out to that haven't reached out back?": the Sent folder
//!   checked against the inbox. It went to a file search (Hector, 29 Nov).

use crate::app_lang::Lang;
use crate::mail_agent::Mail;

fn plain(message: &str) -> String {
    format!(" {} ", crate::routing::normalize(message))
}

/// A look at what is new, with nothing to work out: "tell me everything new in my email",
/// "what's in my inbox", "novedades del correo". Not "anything important?" or "what do I have to
/// answer?", which need the engine's judgement.
pub fn digest_asked(message: &str) -> bool {
    if !matches!(crate::mail_agent::asked(message), Some(crate::mail_agent::MailAsk::Recent)) {
        return false;
    }
    let plain = plain(message);
    const JUDGE: &[&str] = &[
        " important", " urgent", " need to", " needs me", " need me", " have to", " do i ", " should i", " tengo que", " debo ", " hay que", " he de ", " pendiente", " pendent",
        " reply", " answer", " contestar", " responder", " contesta", " respon", " deadline", " plazo", " pay", " pagar", " bill", " factura", " when ", " cuando ", " quan ",
        " who ", " quien ", " qui ", " which ", " cual", " quin", " why ", " por que ", " per que ", " how much ", " cuanto ", " quant", " spam", " publi", " ads ", " except",
        " menos ", " without ", " only ", " solo ", " nomes ",
    ];
    if JUDGE.iter().any(|w| plain.contains(w)) {
        return false;
    }
    const LOOK: &[&str] = &[
        " new ", " whats new", " what s new", " everything", " everythig", " everyting", " evrything", " todo lo", " tot el", " novedades", " novetats", " nuevo", " nuevos",
        " nou ", " nous ", " check my", " check ", " latest", " recent", " unread", " sin leer", " no llegits", " read my", " lee mis", " llegeix", " summar", " resum",
        " que hay", " que tinc", " whats in", " what s in", " what is in", " anything", " algo ", " alguna cosa", " show me", " ensename", " muestrame", " mira mi", " revisa",
    ];
    LOOK.iter().any(|w| plain.contains(w))
}

/// "Name <address>" as the name, else the address.
pub fn name_of(from: &str) -> String {
    let name = from.split('<').next().unwrap_or("").trim().trim_matches('"').trim();
    if name.is_empty() {
        from.trim().trim_matches(['<', '>']).to_string()
    } else {
        name.to_string()
    }
}

const MONTHS_EN: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
const MONTHS_ES: [&str; 12] = ["ene", "feb", "mar", "abr", "may", "jun", "jul", "ago", "sep", "oct", "nov", "dic"];
const MONTHS_CA: [&str; 12] = ["gen", "febr", "març", "abr", "maig", "juny", "jul", "ag", "set", "oct", "nov", "des"];

/// "2026-11-28T10:00:00+01:00" as "28 Nov" ("28 nov" in Spanish and Catalan).
pub fn short_date(rfc3339: &str, lang: Lang) -> String {
    let date = rfc3339.get(..10).unwrap_or("");
    let mut parts = date.split('-');
    let (_, month, day) = (parts.next(), parts.next().and_then(|m| m.parse::<usize>().ok()), parts.next().and_then(|d| d.parse::<u32>().ok()));
    match (month, day) {
        (Some(m @ 1..=12), Some(d)) => {
            let names = match lang {
                Lang::Es => MONTHS_ES,
                Lang::Ca => MONTHS_CA,
                _ => MONTHS_EN,
            };
            format!("{d} {}", names[m - 1])
        }
        _ => String::new(),
    }
}

/// What an email says, in a line: its first sentence or two, without the "view in browser"
/// line, links or the greeting. The email's own words, so nothing is made up.
pub fn gist(text: &str) -> String {
    let words: Vec<&str> = text.split_whitespace().filter(|w| !w.starts_with("http") && !w.starts_with("www.") && !w.starts_with('<') && !w.contains('@')).collect();
    let mut text = words.join(" ");
    const JUNK: &[&str] = &[
        "view this email in your browser", "view in browser", "view it in your browser", "having trouble viewing", "if you can't see this email", "ver en el navegador",
        "ver este correo en tu navegador", "si no ves bien este correo", "veure al navegador",
    ];
    for junk in JUNK {
        if let Some(at) = text.to_lowercase().find(junk) {
            if at < 40 {
                text = text.get(at + junk.len()..).unwrap_or("").trim_start_matches(['.', ':', '-', ' ', '|']).to_string();
            }
        }
    }
    // "Hi Hector," / "Hola Ana," / "Dear all,": the greeting says nothing.
    const HELLO: &[&str] = &["hi", "hello", "hey", "dear", "hola", "buenas", "buenos", "querido", "querida", "estimado", "estimada", "bon", "benvolgut", "benvolguda", "good"];
    if let Some(first) = text.split_whitespace().next() {
        let first = first.trim_matches(|c: char| !c.is_alphabetic()).to_lowercase();
        if HELLO.contains(&first.as_str()) {
            if let Some(comma) = text.find([',', '!']).filter(|&i| i < 40) {
                text = text[comma + 1..].trim_start().to_string();
            }
        }
    }
    let chars: Vec<char> = text.chars().collect();
    let mut end = chars.len().min(180);
    if let Some(stop) = (25..end).find(|&i| matches!(chars[i], '.' | '!' | '?') && chars.get(i + 1).map_or(true, |c| c.is_whitespace())) {
        end = stop + 1;
    }
    let mut out: String = chars[..end].iter().collect();
    if end < chars.len() && !out.ends_with(['.', '!', '?']) {
        out = format!("{}…", out.trim_end());
    }
    out.trim().to_string()
}

/// The newest emails as a list: people first, each with who, subject, date and a line of what
/// it says; then receipts and newsletters, one line each.
pub fn digest_reply(inboxes: &[(Option<String>, Vec<Mail>)], lang: Lang) -> String {
    let (es, ca) = (lang == Lang::Es, lang == Lang::Ca);
    let total: usize = inboxes.iter().map(|(_, m)| m.len()).sum();
    if total == 0 {
        return if es {
            "No he encontrado correos nuevos de otras personas en tu bandeja de entrada.".to_string()
        } else if ca {
            "No he trobat correus nous d'altres persones a la safata d'entrada.".to_string()
        } else {
            "I found no new emails from other people in your inbox.".to_string()
        };
    }
    let mut out = Vec::new();
    let mut n = 0;
    for (label, mails) in inboxes {
        if mails.is_empty() {
            continue;
        }
        out.push(match (label, es, ca) {
            (Some(label), true, _) => format!("**{label}**: tus {} correos más recientes", mails.len()),
            (Some(label), _, true) => format!("**{label}**: els teus {} correus més recents", mails.len()),
            (Some(label), _, _) => format!("**{label}**: your {} newest emails", mails.len()),
            (None, true, _) => format!("Tus {} correos más recientes:", mails.len()),
            (None, _, true) => format!("Els teus {} correus més recents:", mails.len()),
            (None, _, _) => format!("Your {} newest emails:", mails.len()),
        });
        let (routine, people): (Vec<&Mail>, Vec<&Mail>) = mails.iter().partition(|m| crate::mail_agent::is_routine_pub(m));
        for mail in &people {
            n += 1;
            let date = short_date(&mail.date, lang);
            let from = if es { "De" } else if ca { "De" } else { "From" };
            let what = gist(&mail.text);
            let mut block = format!("**{n}. {}**\n{from} **{}**{}", mail.subject.trim(), name_of(&mail.from), if date.is_empty() { String::new() } else { format!(" · {date}") });
            if !what.is_empty() {
                block.push_str(&format!("\n{what}"));
            }
            out.push(block);
        }
        if !routine.is_empty() {
            let mut lines = vec![if es { "**Avisos, recibos y boletines**" } else if ca { "**Avisos, rebuts i butlletins**" } else { "**Updates, receipts and newsletters**" }.to_string()];
            for mail in &routine {
                n += 1;
                let date = short_date(&mail.date, lang);
                lines.push(format!("{n}. {}: {}{}", name_of(&mail.from), mail.subject.trim(), if date.is_empty() { String::new() } else { format!(" ({date})") }));
            }
            out.push(lines.join("\n"));
        }
    }
    out.push(
        if es {
            "Pregúntame por cualquiera de ellos o pídeme que conteste uno."
        } else if ca {
            "Pregunta'm per qualsevol o demana'm que en contesti un."
        } else {
            "Ask me about any of them, or to answer one."
        }
        .to_string(),
    );
    out.join("\n\n")
}

/// "how many people have I reached out to that haven't reached out back?", "who hasn't replied
/// to my emails?", "quién no me ha contestado?": people the person wrote to who never wrote back.
/// Not a complaint to the app ("you haven't answered my question") or another channel.
pub fn waiting_asked(message: &str) -> bool {
    let plain = plain(message);
    const NOT: &[&str] = &[
        " you haven", " you havent", " you didn", " you didnt", " you never", " you have not", " you did not", " no me has ", " no has ", " no m has ", " whatsapp", " wasap",
        " text ", " texts ", " sms", " dm ", " dms ", " instagram", " insta ", " tiktok", " discord", " telegram", " linkedin", " how do i ", " how to ", " what should i ",
        " que hago ", " que le digo ",
    ];
    if NOT.iter().any(|w| plain.contains(w)) {
        return false;
    }
    const BACK: &[&str] = &[
        " reached out back", " reach out back", " written back", " wrote back", " write back", " gotten back", " got back", " get back", " replied", " replyed", " reply",
        " responded", " answered", " answer ", " heard back", " hear back", " contestado", " contesta", " respondido", " responde", " contestat", " respost", " respon",
        " escrito de vuelta", " devuelto ", " ghosted",
    ];
    const NEG: &[&str] = &[
        " haven t", " havent", " hasn t", " hasnt", " have not", " has not", " not ", " never ", " didn t", " didnt", " did not", " no ", " todavia no", " aun no", " encara no",
        " sin ", " still waiting", " waiting", " esperando", " pendiente", " ghosted", " owe me",
    ];
    const WHO: &[&str] = &[
        " people ", " person ", " who ", " whom ", " anyone ", " anybody ", " how many ", " which ", " quien", " quienes ", " gente ", " personas ", " cuantos ", " cuantas ",
        " qui ", " quants ", " quantes ", " emails", " email ", " mails", " mail ", " correos", " correo ", " correus", " correu ", " ghosted",
    ];
    BACK.iter().any(|w| plain.contains(w)) && NEG.iter().any(|w| plain.contains(w)) && WHO.iter().any(|w| plain.contains(w))
}

/// One person written to who has not written back since.
#[derive(Debug, Clone)]
pub struct Waiting {
    pub name: String,
    pub address: String,
    pub subject: String,
    /// "2026-11-28"
    pub day: String,
}

pub fn waiting_reply(checked: usize, waiting: &[Waiting], lang: Lang) -> String {
    let (es, ca) = (lang == Lang::Es, lang == Lang::Ca);
    if checked == 0 {
        return if es {
            "No he encontrado correos enviados recientes en tu carpeta de Enviados.".to_string()
        } else if ca {
            "No he trobat correus enviats recents a la carpeta d'Enviats.".to_string()
        } else {
            "I found no recent emails in your Sent folder.".to_string()
        };
    }
    if waiting.is_empty() {
        return if es {
            format!("De tus últimos {checked} correos enviados, todos te han contestado después.")
        } else if ca {
            format!("Dels teus últims {checked} correus enviats, tothom t'ha contestat després.")
        } else {
            format!("From your last {checked} sent emails, everyone you wrote to has written back since.")
        };
    }
    let k = waiting.len();
    let mut out = vec![if es {
        format!("De tus últimos {checked} correos enviados, **{k} {} no {} contestado** desde entonces:", if k == 1 { "persona" } else { "personas" }, if k == 1 { "te ha" } else { "te han" })
    } else if ca {
        format!("Dels teus últims {checked} correus enviats, **{k} {} no t'{} contestat** des de llavors:", if k == 1 { "persona" } else { "persones" }, if k == 1 { "ha" } else { "han" })
    } else {
        format!("From your last {checked} sent emails, **{k} {} written back** since:", if k == 1 { "person hasn't" } else { "people haven't" })
    }];
    for w in waiting {
        let date = short_date(&w.day, lang);
        let name = if w.name.is_empty() || w.name == w.address { w.address.clone() } else { format!("{} ({})", w.name, w.address) };
        out.push(format!("- **{name}**: \"{}\"{}", w.subject.trim(), if date.is_empty() { String::new() } else { format!(", {date}") }));
    }
    out.push(
        if es {
            "Miro si te han escrito desde la misma dirección después de tu correo. Si quieres, te preparo un recordatorio para alguno."
        } else if ca {
            "Miro si t'han escrit des de la mateixa adreça després del teu correu. Si vols, et preparo un recordatori per a algú."
        } else {
            "I looked for an email from the same address after yours. Ask me to write a follow-up to any of them."
        }
        .to_string(),
    );
    out.join("\n")
}

/// The Sent folder: the one the server marks as Sent, else one named like it.
fn sent_folder(session: &mut imap::Session<native_tls::TlsStream<std::net::TcpStream>>) -> Option<String> {
    let names = session.list(Some(""), Some("*")).ok()?;
    let mut by_name = None;
    for name in names.iter() {
        if format!("{:?}", name.attributes()).contains("Sent") {
            return Some(name.name().to_string());
        }
        let low = name.name().to_lowercase();
        if by_name.is_none()
            && ["sent", "sent mail", "sent messages", "sent items", "enviados", "elementos enviados", "enviats", "elements enviats", "correo enviado"].iter().any(|w| low == *w || low.ends_with(&format!("/{w}")) || low.ends_with(&format!(".{w}")))
        {
            by_name = Some(name.name().to_string());
        }
    }
    by_name
}

/// An address an answer can't come from: the person's own, or a machine's.
fn machine_or_own(address: &str, own: &str) -> bool {
    let a = address.to_lowercase();
    a == own.to_lowercase() || ["noreply", "no-reply", "no_reply", "donotreply", "do-not-reply", "mailer-daemon", "notifications@", "postmaster@"].iter().any(|w| a.contains(w))
}

/// The people in the newest `sent_n` sent emails who have sent nothing to the inbox since the
/// day they were written to. Returns (sent emails read, the people waited on, newest first).
pub fn unanswered(email: &str, app_password: &str, sent_n: usize) -> Result<(usize, Vec<Waiting>), String> {
    let provider = crate::mail_agent::provider_for(email)?;
    let mut session = crate::mail_agent::session(&provider, email, app_password)?;
    let Some(folder) = sent_folder(&mut session) else {
        let _ = session.logout();
        return Err("Could not find the Sent folder".to_string());
    };
    session.examine(&folder).map_err(|e| format!("Could not open the Sent folder: {e}"))?;
    let mut uids: Vec<u32> = session.uid_search("ALL").map_err(|e| format!("Could not list the Sent folder: {e}"))?.into_iter().collect();
    uids.sort_unstable();
    let newest: Vec<String> = uids.iter().rev().take(sent_n.clamp(1, 60)).map(|u| u.to_string()).collect();
    let mut people: Vec<(Waiting, String)> = Vec::new();
    let mut read = 0;
    if !newest.is_empty() {
        let fetched = session.uid_fetch(newest.join(","), "(UID BODY.PEEK[HEADER.FIELDS (TO CC DATE SUBJECT)])").map_err(|e| format!("Could not read the Sent folder: {e}"))?;
        let mut rows: Vec<(u32, Vec<(String, String)>, String, String, String)> = Vec::new();
        for f in fetched.iter() {
            let (Some(uid), Some(raw)) = (f.uid, f.header()) else { continue };
            let Some(parsed) = mail_parser::MessageParser::default().parse(raw) else { continue };
            let Some(date) = parsed.date() else { continue };
            let to: Vec<(String, String)> = parsed
                .to()
                .into_iter()
                .chain(parsed.cc())
                .flat_map(|list| list.iter())
                .filter_map(|a| a.address().map(|ad| (a.name().unwrap_or_default().to_string(), ad.to_string())))
                .collect();
            let day = format!("{:04}-{:02}-{:02}", date.year, date.month, date.day);
            let since = format!("{}-{}-{:04}", date.day, MONTHS_EN.get((date.month as usize).saturating_sub(1)).unwrap_or(&"Jan"), date.year);
            rows.push((uid, to, parsed.subject().unwrap_or("(no subject)").to_string(), day, since));
        }
        read = rows.len();
        rows.sort_by(|a, b| b.0.cmp(&a.0));
        for (_, to, subject, day, since) in rows {
            for (name, address) in to {
                if machine_or_own(&address, email) || people.iter().any(|(w, _)| w.address.eq_ignore_ascii_case(&address)) {
                    continue;
                }
                people.push((Waiting { name, address, subject: subject.clone(), day: day.clone() }, since.clone()));
            }
        }
    }
    people.truncate(25);
    session.examine("INBOX").map_err(|e| format!("Could not open the inbox: {e}"))?;
    let mut waiting = Vec::new();
    for (person, since) in people {
        let address: String = person.address.chars().filter(|c| !matches!(c, '"' | '\\' | '\r' | '\n' | '(' | ')' | '{' | '}')).collect();
        let found = session.uid_search(format!("FROM \"{address}\" SINCE {since}")).map(|set| !set.is_empty()).unwrap_or(true);
        if !found {
            waiting.push(person);
        }
    }
    let _ = session.logout();
    Ok((read, waiting))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mail(from: &str, subject: &str, text: &str) -> Mail {
        Mail { uid: 1, from: from.to_string(), subject: subject.to_string(), date: "2026-11-28T10:00:00+01:00".to_string(), text: text.to_string() }
    }

    #[test]
    fn a_look_at_whats_new_is_a_digest_and_a_question_is_not() {
        for ask in ["tell me everythig new in my email", "what's new in my inbox", "check my email", "novedades del correo?", "resumen de mi correo"] {
            assert!(digest_asked(ask), "{ask}");
        }
        for ask in ["anything important in my email?", "which emails do I have to answer?", "when is the dentist appointment in my email", "how much is the bill in my email"] {
            assert!(!digest_asked(ask), "{ask}");
        }
    }

    #[test]
    fn the_digest_says_who_what_and_when_for_each() {
        let said = digest_reply(
            &[(None, vec![mail("Ana López <ana@example.com>", "Dinner on Saturday?", "Hi Hector, are you free on Saturday at nine? We could try the new place."), mail("SaaSHub <noreply@saashub.com>", "New alternative listed", "View in browser. Gemini is now listed.")])],
            Lang::En,
        );
        assert!(said.contains("**1. Dinner on Saturday?**"), "{said}");
        assert!(said.contains("From **Ana López** · 28 Nov"), "{said}");
        assert!(said.contains("are you free on Saturday at nine?"), "{said}");
        assert!(!said.contains("Hi Hector"), "{said}");
        assert!(said.contains("2. SaaSHub: New alternative listed (28 Nov)"), "{said}");
        let es = digest_reply(&[(None, vec![mail("Ana <ana@example.com>", "Cena", "Hola, ¿cenamos el sábado?")])], Lang::Es);
        assert!(es.contains("De **Ana** · 28 nov"), "{es}");
    }

    #[test]
    fn people_not_written_back_is_asked_any_way() {
        for ask in [
            "only those and how many people have i reached out to that havent reached out back?",
            "who hasn't replied to my emails?",
            "quien no me ha contestado los correos?",
            "cuantas personas no me han respondido?",
            "which emails are still waiting for a reply",
            "who ghosted me",
        ] {
            assert!(waiting_asked(ask), "{ask}");
        }
        for ask in ["you haven't answered my question", "who hasn't replied on whatsapp?", "reply to Ana saying yes", "did Laura reply?", "how do I reply to an email nobody answered?"] {
            assert!(!waiting_asked(ask), "{ask}");
        }
    }

    #[test]
    fn the_waiting_list_names_each_person_and_what_was_sent() {
        let said = waiting_reply(30, &[Waiting { name: "Pawel".into(), address: "pawel@example.com".into(), subject: "Tuning report".into(), day: "2026-11-20".into() }], Lang::En);
        assert!(said.contains("From your last 30 sent emails, **1 person hasn't written back** since:"), "{said}");
        assert!(said.contains("- **Pawel (pawel@example.com)**: \"Tuning report\", 20 Nov"), "{said}");
        assert!(waiting_reply(30, &[], Lang::Es).contains("todos te han contestado"));
    }

    #[test]
    fn a_gist_is_the_emails_own_first_sentence() {
        assert_eq!(gist("Hola Ana, la reunión se mueve al jueves a las 10. Trae el informe."), "la reunión se mueve al jueves a las 10.");
        assert!(gist(&"word ".repeat(80)).ends_with('…'));
    }
}
