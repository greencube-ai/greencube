//! The emails or the files of theirs a message is about, read here and handed to the engine the way an attached
//! file is. `Turn::material` holds the order in which the rules are asked.

use super::turn::Turn;
use super::*;
use crate::files_agent::{self, Found};
use crate::mail_agent::{self, Mail, MailAsk};

impl Turn<'_> {
    /// The block for the engine, and the app's own warning when the email to answer looks like a scam (that is the
    /// reply then, see `scam_warning`).
    pub(super) fn material(&self, which_inbox: bool, answered: bool, last_asked_about: Option<String>) -> (Option<String>, Option<String>) {
        // "Mention he can ask at ana@example.com" sounds like an email to her too, and reading it as one put a card to her
        // on the screen: heard first.
        let waiting = || card_being_edited(self.state, self.conversation_id, self.stored.as_ref().map_or(0, Vec::len), self.prompt);
        if let Some(card) = Some(self.typed).filter(|typed| !self.has_file && crate::card_reply::says_an_address(typed)).and_then(|_| waiting()) {
            log_activity("mail", "an address to say in the card on screen: nothing else read".to_string());
            return (changed_email_file(&card), None);
        }
        let block = if self.has_file || which_inbox || answered { None } else { self.read(last_asked_about) };
        let scam_reply = block.as_deref().and_then(|block| block.strip_prefix(SCAM_WARNING_MARK)).map(str::to_string);
        // "vale ahora añade al final que le pago los 200 con el alquiler de diciembre" under a reply card read the
        // lease and rewrote the contract: an edit of a waiting card reads nothing. With an address typed it may be the next
        // email: "and one to ana@example.com" is no change of the one before.
        let next_email = block.as_deref().is_some_and(is_an_email_order) && (!mail_agent::addresses_in(self.prompt).is_empty() || self.one_of_several().is_some());
        let card = if next_email { None } else { waiting() };
        if let Some(card) = card {
            log_activity("mail", "an edit of the card on screen: nothing else read".to_string());
            return (changed_email_file(&card), scam_reply);
        }
        let block = block.filter(|_| scam_reply.is_none()).map(|block| {
            let block = self.and_their_email(self.and_the_file_named(block));
            // A scam asked about: the app's own check beside every email read, whichever way they were found
            // (see `mail_agent::with_scam_checks`).
            if mail_agent::asks_if_scam(self.prompt) && block.contains("(These are emails people sent to the user.") {
                mail_agent::with_scam_checks(&block)
            } else {
                block
            }
        });
        (block, scam_reply)
    }

    fn doing(&self, what: &str) {
        emit_chat_activity(self.app, "planning", what);
    }

    /// The files found, for the engine, and for "Show in folder" under the answer.
    fn hand_over(&self, found: &[Found], words: &str) -> String {
        self.show_files(found);
        self.as_block(found, words)
    }

    fn as_block(&self, found: &[Found], words: &str) -> String {
        files_agent::as_attached_file_for(&self.home, found, words, &attachment_free_classification_text(self.typed))
    }

    fn read(&self, last_asked_about: Option<String>) -> Option<String> {
        let (state, app, prompt) = (self.state, self.app, self.prompt);
        if let Some(to) = new_email_goes_to(state, prompt).or_else(|| crate::new_email::next_to(prompt).filter(|_| self.on_an_email())) {
            self.doing("Writing your email");
            return mail_new_attached(state, app, &to);
        }
        if let Some(to) = self.one_of_several() {
            self.doing("Writing your email");
            let new = mail_new_attached(state, app, &to);
            return self.theirs_to_change(&to).or(new);
        }
        if let Some((what, to)) = mail_agent::forward_asked(prompt) {
            self.doing("Reading your email");
            return mail_forward_attached(state, app, &what, &to);
        }
        if let Some(who) = mail_agent::reply_asked(prompt).or(last_asked_about).or_else(|| tells_a_sender(state, prompt)) {
            self.doing("Reading your email");
            return mail_reply_attached(state, app, &who, prompt);
        }
        if let Some(ask) = mail_agent::asked(prompt) {
            self.doing("Reading your email");
            // Someone who writes to this inbox, named, before a search for the words: "¿qué me ha mandado la de
            // recursos humanos?" searched "oye recursos humanos" and read nothing.
            let named = if matches!(ask, MailAsk::About(_)) { mail_from_named_sender(state, prompt) } else { None };
            return named.or_else(|| mail_attached_for(state, &ask));
        }
        if let Some(words) = files_agent::asked(prompt) {
            // "Find my notes about photosynthesis": the person's own files, by name, read here.
            self.doing("Looking through your files");
            let mut looked_for = (files_agent::search(&self.home, &words), words);
            // The words after "about" found nothing: every word of the message that names something
            // ("what does my lease say about pets" looked for "pets" and missed "flat lease 2026").
            if looked_for.0.is_empty() {
                if let Some(loose) = files_agent::loose_words(prompt).filter(|loose| *loose != looked_for.1) {
                    looked_for = (files_agent::search(&self.home, &loose), loose);
                }
            }
            let (found, words) = looked_for;
            log_activity("files", format!("found {} file(s) for this question", found.len()));
            return Some(self.hand_over(&found, &words));
        }
        // The file the question just before was about, before any email: see `file_followup_words`.
        if let Some(block) = self.file_of_the_question_before(1, |words| {
            if mail_agent::senders_named(prompt, &inbox_senders(state, prompt)).is_empty() { files_agent::search(&self.home, words) } else { Vec::new() }
        }) {
            return Some(block);
        }
        // "cuándo tengo la cita del dentista?": email connected and the inbox holds it.
        let found = mail_agent::personal_question(prompt)
            // A weather ask is the weather, even with a family plan in it: "qué tiempo hará en Alcoi el sábado, que no
            // sé qué ponerme para la comida de la iaia" read the mail.
            .filter(|_| !asks_about_weather(prompt))
            .and_then(|words| mail_found_for(state, &words))
            // "cuanto le debo al banco", "y Ana?": someone who writes to this inbox, named.
            .or_else(|| mail_from_named_sender(state, prompt))
            // "y que queria?" after "quien me escribio de la clinica": the same email again.
            .or_else(|| mail_followup_of(state, self.conversation_id, prompt))
            // "What were my most played songs this year? I got an email about it.": their email, named, got the canned
            // "ask me about the email itself".
            .or_else(|| mail_they_mention(state, prompt));
        if found.is_some() {
            self.doing("Reading your email");
            return found;
        }
        // Not in a chat about a document they gave, unless a file is asked for (see `asks_for_a_file`).
        let about_their_document = chat_about_their_material(state, self.conversation_id, prompt);
        let asks_for_a_file = files_agent::asks_for_a_file(prompt);
        self.file_they_name(about_their_document, asks_for_a_file)
            // "¿Y un gato pequeño?": the file the question before was about (see `file_followup_words`).
            .or_else(|| self.file_of_the_question_before(2, |words| files_agent::filter_stale_auto_files(files_agent::search(&self.home, words), prompt)))
            .or_else(|| {
                // "open my lab report": asked by name and nothing has it; the file says it was not found.
                let words = files_agent::open_asked(prompt)?;
                let found = files_agent::search(&self.home, &words);
                log_activity("files", format!("asked to open \"{words}\": {} file(s)", found.len()));
                self.doing("Looking through your files");
                Some(self.as_block(&found, &words))
            })
            .or_else(|| self.mail_whose_subject_they_name())
            .or_else(|| self.files_that_mention_it(about_their_document || !asks_for_a_file))
            .or_else(|| self.as_the_classifier_hears_it())
    }

    /// The chat is about an email: one was written in the last two answers, or asked about in the last two questions.
    fn on_an_email(&self) -> bool {
        self.said_by("assistant").take(2).any(crate::new_email::opens_with_a_subject)
            || self.said_by("user").filter(|asked| asked.trim() != self.typed.trim()).take(2).any(crate::new_email::is_about_email)
    }

    /// "Vale, solo el de Laia" after emails for Laia and Biel were asked for: hers (see `new_email::theirs_of`).
    fn one_of_several(&self) -> Option<Vec<String>> {
        let mut people: Vec<String> = Vec::new();
        for address in self.said_by("user").filter(|asked| asked.trim() != self.typed.trim()).take(3).flat_map(mail_agent::addresses_in) {
            if !people.contains(&address) {
                people.push(address);
            }
        }
        crate::new_email::theirs_of(self.prompt, &people).map(|address| vec![address])
    }

    /// "Now Louis's, but shorter": the email the chat has for him, to be changed. Asked for a new one, Gemma E4B wrote him
    /// "Hi Emma, great news!".
    fn theirs_to_change(&self, to: &[String]) -> Option<String> {
        let [to] = to else { return None };
        if !crate::card_reply::changes_theirs(self.typed, &crate::email_ready::first_name(to)?) {
            return None;
        }
        let said = self.said_by("user").collect::<Vec<_>>().join("\n");
        let asked = crate::email_ready::Asked { message: self.typed, said: &said, given: "", before: None, own_name: None };
        let theirs = crate::email_ready::theirs_in_the_chat(self.said_by("assistant"), &asked, to, false)?;
        let (subject, body) = theirs.split_once('\n')?;
        let (_, subject) = crate::new_email::subject_line(subject)?;
        changed_email_file(&serde_json::json!({ "kind": "mail", "to": to, "subject": subject, "body": body.trim() }))
    }

    /// The file one of the last questions was about. Only after a question that asked for a file (Hector, 6 Dec: files
    /// only when asked; "el punto 4 explicamelo mejor" read a zip, email run, m73), or one that opened a file of theirs
    /// by name in a chat already on their files (see `file_turns_before`).
    fn file_of_the_question_before(&self, turns: usize, search: impl FnOnce(&str) -> Vec<Found>) -> Option<String> {
        let names = files_agent::name_words(&self.home);
        let before: Vec<String> = self.said_by("user").filter(|asked| asked.trim() != self.prompt.trim()).take(3).map(str::to_string).collect();
        let before: Vec<String> = file_turns_before(&before, &names).into_iter().filter(|(i, _)| *i < turns).map(|(_, asked)| asked).collect();
        let words = file_followup_words(&before, self.prompt, &names)?;
        let found = search(&words);
        if found.is_empty() {
            return None;
        }
        self.doing("Looking through your files");
        log_activity("files", format!("a follow-up: read {} file(s) the question before was about ({words})", found.len()));
        Some(self.hand_over(&found, &words))
    }

    /// "¿puedo tener perro en el piso?", "wheres the beach pic": one of their own files, named.
    fn file_they_name(&self, about_their_document: bool, asks_for_a_file: bool) -> Option<String> {
        if about_their_document {
            log::info!("[files] no file lookup: the chat is about the document they gave");
            return None;
        }
        // Only when they ask for a file or their own things (see `asks_for_a_file`).
        if !asks_for_a_file && !files_agent::asks_after_their_own(self.prompt) {
            log::info!("[files] no file lookup: no file or thing of theirs asked for");
            return None;
        }
        let named = files_agent::files_named(self.prompt, &files_agent::name_words(&self.home));
        let words = if named.is_empty() { files_agent::file_named_twice(self.prompt, &self.home)? } else { named.join(" ") };
        let found = files_agent::filter_stale_auto_files(files_agent::search(&self.home, &words), self.prompt);
        if found.is_empty() {
            return None;
        }
        self.doing("Looking through your files");
        log_activity("files", format!("found {} file(s) named in the message ({words})", found.len()));
        Some(self.hand_over(&found, &words))
    }

    pub(super) fn mail_connected(&self) -> bool {
        self.state.db.lock().ok().is_some_and(|db| connected_mail_address(&db).is_some())
    }

    /// "qué me toca hacer en el trabajo de fisiología vegetal?": an email's subject, named.
    fn mail_whose_subject_they_name(&self) -> Option<String> {
        if !self.mail_connected() || !(self.prompt.contains('?') || mail_agent::about_themselves(self.prompt)) {
            return None;
        }
        let found: Vec<Mail> = mail_agent::by_subject_words(self.prompt, &self.recent_mail());
        if found.is_empty() {
            return None;
        }
        self.doing("Reading your email");
        log_activity("mail", format!("read {} message(s) whose subject the question names", found.len()));
        Some(mail_agent::as_attached_file(&found, None))
    }

    /// "explícame el 23-F como si tuviera 12 años": the topic is inside one of their files.
    fn files_that_mention_it(&self, none_asked_for: bool) -> Option<String> {
        let prompt = self.prompt;
        // Not in a chat about material they gave: "whats important for the exam" in a philosophy study chat read the
        // Biology exam calendar and a history zip, twice (replay of Hector's chat, m70 Cube 4B, 6 Dec). And only when a
        // file or their own things are asked for: the photosynthesis answer showed his English essay and his notes
        // under it, which "might scare someone".
        if none_asked_for {
            log::info!("[files] no search inside files: no file asked for, or the chat is about the material they gave");
        }
        let mut found = Vec::new();
        // Never a forecast: "qué tiempo hará en Alcoi el sábado, que no sé qué ponerme para la comida de la iaia" read
        // two files and said it found nothing.
        if !none_asked_for && !asks_about_weather(prompt) {
            found = files_agent::files_mentioning(&self.home, prompt);
            // "cuánto me gasté en ocio", "qué tengo que hacer esta semana": their own files answer it (see `own_life`).
            if found.is_empty() {
                found = files_agent::own_life(&self.home, prompt);
            }
        }
        // "i sense comptar el lloguer?", "y sin contar la hucha?" after a money question: that question's files again,
        // not the lease its words name.
        if files_agent::leaves_one_out(prompt) {
            let again = files_agent::own_life(&self.home, self.question_before(self.typed).unwrap_or_default());
            if !again.is_empty() {
                found = again;
            }
        }
        if found.is_empty() {
            return None;
        }
        self.doing("Looking through your files");
        log_activity("files", format!("found {} file(s) that mention what the message asks about", found.len()));
        Some(self.hand_over(&found, "what the message asks about"))
    }

    /// The rules said nothing: the classifier may still hear an ask they cannot word
    /// ("did Laura from HR ever send me that contract?"). A reply it hears reads the latest
    /// mail, with no Send card: who to answer is not sure.
    fn as_the_classifier_hears_it(&self) -> Option<String> {
        match crate::agent_intent::classified(self.prompt) {
            Some("mail_read") | Some("mail_reply") => {
                log_activity("agents", "the classifier heard a mail ask".to_string());
                self.doing("Reading your email");
                mail_attached_for(self.state, &MailAsk::Recent)
            }
            Some("files") => {
                let words = files_agent::loose_words(self.prompt)?;
                log_activity("agents", "the classifier heard a files ask".to_string());
                self.doing("Looking through your files");
                Some(self.hand_over(&files_agent::search(&self.home, &words), &words))
            }
            // Their own mail asked about and nothing in it: said plainly. "me ha llegado ya la nota del examen de
            // mates??" got "no tengo acceso a tus documentos".
            _ => {
                let words = mail_agent::personal_question(self.prompt).filter(|_| mail_agent::about_themselves(self.prompt) && self.mail_connected())?;
                log_activity("mail", format!("looked in the email for \"{words}\": nothing"));
                Some(mail_agent::as_attached_file(&[], Some(&words)))
            }
        }
    }

    /// "Al contracte del pis, puc tenir un hàmster?": Laura's contract email was read and the lease file was not. A
    /// file of theirs named in a mail question goes too.
    fn and_the_file_named(&self, block: String) -> String {
        let prompt = self.prompt;
        let written_for = |name: &str| block.contains(name);
        if written_for("Email to forward.txt")
            || written_for(crate::new_email::ORDER)
            || written_for("Your files.txt")
            || (written_for("Email to answer.txt") && !asks_for_the_document(prompt))
            || !files_agent::asks_for_a_file(prompt)
        {
            return block;
        }
        // Only a file the message names in its own words: "Em vaig quedar que m'enviarien el contracte" read the flat
        // lease, through "contracte" = "lease".
        let typed_plain = format!(" {} ", crate::routing::normalize(prompt.rsplit("</file>").next().unwrap_or(prompt)));
        // A clear word for it counts too ("piso", "alquiler" for the flat lease); a word for two different things does
        // not ("contrato": the lease or the job contract). "¿En qué dirección está el piso que figura en mi contrato de
        // alquiler?" lost the lease.
        const TWO_THINGS: &[&str] = &["contrato", "contracte", "contract", "trabajo", "treball", "casa", "home", "super", "tema", "project", "proyecto", "projecte"];
        let typed_it = |word: &str| typed_plain.contains(&format!(" {word} "));
        let named: Vec<String> = files_agent::files_named(prompt, &files_agent::name_words(&self.home))
            .into_iter()
            .filter(|w| typed_it(w) || files_agent::same_in_other_languages(w).iter().any(|twin| !TWO_THINGS.contains(twin) && typed_it(twin)))
            .collect();
        if named.is_empty() {
            return block;
        }
        let words = named.join(" ");
        let found = files_agent::search(&self.home, &words);
        if found.is_empty() {
            return block;
        }
        log_activity("files", format!("also read {} file(s) named in the message ({words})", found.len()));
        // The file is what was asked about: the emails give it room. Eight emails left the lease cut off, and the
        // engine said it was not provided.
        let room = (crate::inference::attach_room(14_000) / 4).clamp(1_200, 2_500);
        format!("{}\n\n{}", shortened_file_block(&block, room), self.hand_over(&found, &words))
    }

    /// "revisa mi essay final con lo que pide la profe": the essay was read and the teacher's brief, an email, was not.
    /// A file question naming who wrote about it gets that email.
    fn and_their_email(&self, block: String) -> String {
        const WHO: &[(&str, &str)] = &[
            (" profe", "brief"), (" teacher", "brief"), (" profesora", "brief"), (" profesor", "brief"), (" lo que pide", "brief"), (" lo que piden", "brief"),
            (" the brief", "brief"), (" el enunciado", "brief"), (" la rubrica", "brief"), (" the rubric", "brief"), (" casera", "alquiler"), (" casero", "alquiler"),
            (" landlord", "alquiler"), (" landlady", "alquiler"), (" la jefa", "turnos"), (" el jefe", "turnos"), (" my boss", "shifts"), (" los recibos", "pedido compra"),
            (" receipts", "order purchase"), (" del correo", ""), (" in my email", ""), (" en el correo", ""),
        ];
        if !block.starts_with("<file name=\"Your files.txt\">") {
            return block;
        }
        let plain = format!(" {} ", crate::routing::normalize(self.prompt));
        let ask = match WHO.iter().find(|(who, _)| plain.contains(who)) {
            None => return block,
            // A landlord writes about the deposit and repairs, not "contrato alquiler": the job offer came instead. The
            // file's words help only for the brief.
            Some((_, "alquiler")) => "fianza casera reparacion arreglo inquilino averia deposit repair landlord".to_string(),
            Some((_, extra)) => format!("{} {extra}", files_agent::files_named(self.prompt, &files_agent::name_words(&self.home)).join(" ")).trim().to_string(),
        };
        if ask.is_empty() {
            return block;
        }
        let found = match gmail_token(self.state) {
            Some(token) => mail_agent::gmail_search_any(&token, &ask),
            None => mail_account(self.state).map_or(Ok(Vec::new()), |(email, password)| mail_agent::search_any(&email, &password, &ask)),
        };
        let mails: Vec<Mail> = found.unwrap_or_default().into_iter().take(1).collect();
        if mails.is_empty() {
            return block;
        }
        log_activity("mail", format!("also read {} email(s) about \"{ask}\"", mails.len()));
        format!("{block}\n\n{}", mail_agent::as_attached_file_within(&mails, Some(&ask), 3_000))
    }
}
