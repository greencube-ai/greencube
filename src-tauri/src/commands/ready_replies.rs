//! What the app does or says by itself before any engine is asked: a file opened, bookings listed, a price, the
//! steps of a feature. One turn reads its chat once; each reply is one function, and `Turn::ready` holds their order.

use super::*;
use crate::agent_core::{say, set_reply_lang};
use crate::app_lang::{es_or_ca_by_words, of_chat, Lang};
use crate::{app_howto, connector_booking, files_agent, folder_tidy, mail_agent, mail_digest, pc_facts, subscriptions};

/// An action done here: its name, and what to say about it.
type Done = (String, Result<String, String>);

fn done(action: &str, reply: String) -> Done {
    (action.to_string(), Ok(reply))
}

fn when(asked: bool, reply: impl FnOnce() -> Option<String>) -> Option<String> {
    if asked { reply() } else { None }
}

fn name_of(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()
}

fn has_spanish_letters(text: &str) -> bool {
    text.chars().any(|c| "áéíóúñ¿¡".contains(c))
}

/// "es" or "ca" as the text shows it, by its accents and then its words.
fn es_or_ca(by_accents: Lang, words_of: &str) -> Option<&'static str> {
    match by_accents {
        Lang::Es => Some("es"),
        Lang::Ca => Some("ca"),
        _ => match es_or_ca_by_words(words_of) {
            Some(Lang::Ca) => Some("ca"),
            Some(Lang::Es) => Some("es"),
            _ => None,
        },
    }
}

/// What this turn has ready without an engine.
pub(super) struct Ready {
    /// A dangerous action on an account was refused.
    pub refused: bool,
    pub done: Option<Done>,
    pub sources_again: Option<String>,
    pub reply: Option<String>,
    /// Whoever the last question was about, for "reply saying I'll sign it".
    pub last_asked_about: Option<String>,
}

pub(super) struct Turn<'a> {
    state: &'a State<'a, AppState>,
    app: &'a AppHandle,
    conversation_id: Option<&'a str>,
    /// What the engine would read.
    prompt: &'a str,
    /// What the person typed.
    typed: &'a str,
    has_file: bool,
    home: PathBuf,
    stored: Option<Vec<db::StoredMessage>>,
}

impl<'a> Turn<'a> {
    pub fn new(state: &'a State<'a, AppState>, app: &'a AppHandle, conversation_id: Option<&'a str>, prompt: &'a str, typed: &'a str) -> Self {
        let stored = conversation_id.and_then(|conv| state.db.lock().ok()?.load_messages(conv).ok());
        Self { state, app, conversation_id, prompt, typed, has_file: prompt.contains("<file name=\""), home: agent_home(), stored }
    }

    /// The newest messages of one side first.
    fn said_by(&self, role: &'static str) -> impl Iterator<Item = &str> {
        self.stored.iter().flatten().rev().filter(move |m| m.role == role).map(|m| m.content.as_str())
    }

    fn last_answer(&self) -> Option<&str> {
        self.said_by("assistant").next()
    }

    fn question_before(&self, this: &str) -> Option<&str> {
        self.said_by("user").find(|asked| asked.trim() != this.trim())
    }

    fn last_questions(&self) -> String {
        self.said_by("user").take(3).collect::<Vec<_>>().join(" ")
    }

    fn cards(&self) -> Option<Vec<db::Artifact>> {
        self.state.db.lock().ok()?.list_artifacts_for_conversation(self.conversation_id?).ok()
    }

    fn lang(&self) -> Lang {
        reply_lang_of(self.typed)
    }

    pub fn ready(&self, which_inbox: bool) -> Ready {
        // Guard only dangerous external-account actions (whole-inbox forward, someone else's account),
        // inspecting ONLY what the user typed — never attached files or documents.
        let typed_only = attachment_free_classification_text(self.prompt);
        let refusal = app_howto::harmful_message(&typed_only).or_else(|| app_howto::pushes_back(&typed_only, self.last_answer().unwrap_or_default()));
        let refused = refusal.is_some();
        if refused {
            log_activity("agent", "refused dangerous external account action".to_string());
        }
        let done = refusal.map(|refusal| done("refused", refusal)).or_else(|| self.done(which_inbox));
        let sources_again = if done.is_none() && !which_inbox { self.sources_again() } else { None };
        if let Some((action, outcome)) = &done {
            log_activity("agent", format!("{action}: {}", if outcome.is_ok() { "done" } else { "failed" }));
        }
        let reply = if done.is_none() { self.reply(which_inbox, sources_again.is_some()) } else { None };
        Ready { refused, done, sources_again, reply, last_asked_about: self.last_asked_about() }
    }

    fn done(&self, which_inbox: bool) -> Option<Done> {
        let by_itself = self.next_booking().or_else(|| if self.has_file { None } else { self.from_files_or_mail() });
        if by_itself.is_some() || which_inbox || self.next_under_a_card() {
            return by_itself;
        }
        self.bookings_on_a_day().or_else(|| self.whatsapp_card()).or_else(|| crate::agent_core::act_in_code(self.prompt))
    }

    /// "next" under a quiz or flashcards is the next question, not the next song: it pressed the
    /// media key and said "Next song." (fresh set, m32 and m33, 23 Nov).
    /// And "ok next" in a chat of answers with no music asked in it is the next part (enemy set, m70, 6 Dec: four
    /// "Next song." in study chats).
    fn next_under_a_card(&self) -> bool {
        bare_next(self.prompt)
            && self.conversation_id.is_some()
            && (self.cards().and_then(|mut cards| cards.pop()).is_some_and(|card| matches!(card.kind.as_str(), "quiz" | "flashcards" | "test"))
                || self.last_answer().is_some() && {
                    let mut asked: Vec<String> = self.said_by("user").map(str::to_string).collect();
                    asked.reverse();
                    chat_without_music(&asked)
                })
    }

    /// "and the one after that?" under the bookings just listed (see `after_listed`).
    fn next_booking(&self) -> Option<Done> {
        let last = self.last_answer().filter(|last| connector_booking::is_bookings_list(last))?;
        set_reply_lang(self.prompt);
        connector_booking::after_listed(self.prompt, last).map(|next| done("bookings.next", next))
    }

    fn from_files_or_mail(&self) -> Option<Done> {
        let (prompt, home) = (self.prompt, self.home.as_path());
        // A file's word count, counted in code (see `word_count_answer`).
        if let Some(reply) = files_agent::word_count_answer(prompt, home) {
            set_reply_lang(prompt);
            return Some(done("files.words", reply));
        }
        // What the email says about one written date (see `day_asked`).
        if let Some(reply) = mail_agent::day_asked(prompt, local_now().date()).and_then(|day| upcoming_dates_answer_on(self.state, prompt, day)) {
            return Some(done("mail.day", reply));
        }
        // Every date ahead in the recent inbox, sorted in code (see `deadlines_asked`).
        if let Some(reply) = when(mail_agent::deadlines_asked(prompt), || upcoming_dates_answer(self.state, prompt)) {
            return Some(done("mail.dates", reply));
        }
        // "do i have any new emails?": the latest emails as squares to open (see `checks_inbox`).
        if let Some(reply) = inbox_check_answer(self.state, prompt) {
            return Some(done("mail.latest", reply));
        }
        if let Some(last) = self.last_answer() {
            // "abre el primero" under the squares: that email, open (see `opened_from_squares`).
            set_reply_lang(prompt);
            if let Some(reply) = mail_agent::opened_from_squares(prompt, last) {
                log_activity("mail", "opened one of the emails shown".to_string());
                return Some(done("mail.open", reply));
            }
            // "ábrelo" under "Está aquí: - Documents\..." opens that file (see `open_it_asked`).
            if let Some(file) = files_agent::open_it_asked(prompt, last, home) {
                return Some(self.opened("files.open", "opened", &file));
            }
        }
        // "abreme la carpeta de descargsa": the folder opens in Explorer (see `open_folder_asked`).
        if let Some(folder) = folder_tidy::open_folder_asked(prompt, home) {
            return Some(self.opened("files.open_folder", "opened the folder", &folder));
        }
        // "abre el contrato del piso": that file opens. It was summarised instead (set j, Qwen, m55, 30 Nov).
        if let Some(file) = files_agent::open_named_asked(prompt, home) {
            return Some(self.opened("files.open", "opened the file named,", &file));
        }
        if let Some(reply) = self.what_takes_most_space() {
            set_reply_lang(prompt);
            log_activity("files", "measured what takes the most space".to_string());
            return Some(done("files.biggest", reply));
        }
        // What is in one of their folders, from the disk (see `listing_asked`).
        if let Some(folder) = folder_tidy::listing_asked(prompt, home) {
            set_reply_lang(prompt);
            let (names, name) = (folder_tidy::listing(&folder), name_of(&folder));
            log_activity("files", format!("listed {} item(s) in {name}", names.len()));
            let reply = if names.is_empty() {
                say(&format!("{name} is empty."), &format!("{name} está vacía."), &format!("{name} és buida."))
            } else {
                format!("{}\n- {}", say(&format!("In {name}:"), &format!("En {name}:"), &format!("A {name}:")), names.join("\n- "))
            };
            return Some(done("files.list", reply));
        }
        if let Some(folder) = folder_tidy::duplicates_asked(prompt, home) {
            return Some(self.exact_copies_in(&folder));
        }
        // Nothing to make from a file that cannot be read: said plainly, no card (see `unreadable_to_make`).
        let (name, ext) = files_agent::unreadable_to_make(prompt, home)?;
        log_activity("files", format!("{name} could not be read, so nothing was made from it"));
        set_reply_lang(prompt);
        Some(done(
            "files.unreadable",
            say(
                &format!("I found {name}, but I can't read it: it looks damaged, empty or not really a {ext} file, so I haven't made anything from it. Open it and save it again, or paste its text here, and I'll make it."),
                &format!("He encontrado {name}, pero no lo puedo leer: parece dañado, vacío o no es de verdad un archivo {ext}, así que no he hecho nada con él. Ábrelo y guárdalo de nuevo, o pega aquí su texto, y lo hago."),
                &format!("He trobat {name}, però no el puc llegir: sembla malmès, buit o no és de debò un fitxer {ext}, així que no n'he fet res. Obre'l i desa'l de nou, o enganxa'n aquí el text, i ho faig."),
            ),
        ))
    }

    fn opened(&self, action: &str, what: &str, path: &Path) -> Done {
        set_reply_lang(self.prompt);
        let name = name_of(path);
        let opened = std::process::Command::new("explorer.exe").arg(path).spawn().is_ok();
        log_activity("files", format!("{what} {name}: {opened}"));
        done(
            action,
            if opened {
                say(&format!("Opened {name}."), &format!("He abierto {name}."), &format!("He obert {name}."))
            } else {
                say(&format!("I couldn't open {name}."), &format!("No he podido abrir {name}."), &format!("No he pogut obrir {name}."))
            },
        )
    }

    /// "q es lo q mas ocupa en mi ordenador", then "y en descargas?": measured by the app.
    fn what_takes_most_space(&self) -> Option<String> {
        let (prompt, home) = (self.prompt, self.home.as_path());
        if pc_facts::biggest_asked(prompt) {
            return Some(pc_facts::biggest_reply(home, folder_tidy::folder_named(prompt, home).as_deref(), reply_lang_of(prompt)));
        }
        if prompt.split_whitespace().count() > 6 {
            return None;
        }
        let folder = folder_tidy::folder_named(prompt, home)?;
        pc_facts::biggest_asked(self.question_before(prompt)?).then(|| pc_facts::biggest_reply(home, Some(&folder), reply_lang_of(prompt)))
    }

    /// Exact copies in a folder, from the tidy plan's own check (see `duplicates_asked`).
    fn exact_copies_in(&self, folder: &Path) -> Done {
        set_reply_lang(self.prompt);
        let copies: Vec<String> = folder_tidy::plan(folder)
            .map(|plan| plan.moves.iter().filter(|m| m.why.starts_with("a copy of ")).map(|m| format!("{} ({})", name_of(&m.from), m.why)).collect())
            .unwrap_or_default();
        let name = name_of(folder);
        log_activity("files", format!("looked for exact copies in {name}: {}", copies.len()));
        let reply = if copies.is_empty() {
            say(
                &format!("I found no exact copies in {name}."),
                &format!("No he encontrado copias exactas en {name}."),
                &format!("No he trobat còpies exactes a {name}."),
            )
        } else {
            let head = say(
                &format!("Yes, exact copies in {name}:"),
                &format!("Sí, copias exactas en {name}:"),
                &format!("Sí, còpies exactes a {name}:"),
            );
            let tail = say(
                "I don't delete files. Say \"tidy my Downloads\" and copies go to a folder for you to check.",
                "No borro archivos. Di «ordena Descargas» y las copias van a una carpeta para que las revises.",
                "No esborro fitxers. Digues «endreça les Baixades» i les còpies van a una carpeta perquè les revisis.",
            );
            format!("{head}\n- {}\n\n{tail}", copies.join("\n- "))
        };
        done("files.copies", reply)
    }

    /// "que tengo esta semana", "tengo algo el jueves?": the connected bookings, that day's only.
    fn bookings_on_a_day(&self) -> Option<Done> {
        let (prompt, today) = (self.prompt, local_now().date());
        let day = connector_booking::schedule_asked(prompt, today).or_else(|| {
            // "¿y el miércoles?" after "¿Tengo algún plan el sábado?" lost the question (fresh set f).
            let last = self.last_answer()?;
            let after_bookings = connector_booking::is_bookings_list(last)
                || ["Nothing booked on ", "No tienes nada reservado", "No tens res reservat"].iter().any(|h| last.trim_start().starts_with(h));
            (after_bookings && prompt.split_whitespace().count() <= 5).then(|| connector_booking::schedule_asked(&format!("tengo algo {prompt}"), today)).flatten()
        })?;
        let connectors = crate::agent_core::connectors();
        let bookings = connectors.iter().find(|c| c.id() == "bookings").filter(|c| c.connected())?;
        crate::agent_core::set_reply_lang_in_chat(prompt, "");
        let listed = bookings.run("bookings.upcoming", &serde_json::json!({}));
        Some((
            "bookings.upcoming".to_string(),
            listed.map(|text| match day {
                None => text,
                // A day already gone: the services list what is coming, so "nothing" would be a guess.
                // "What did I have booked yesterday?" got the next ones, then "yes, yesterday's was
                // Calendly" (fresh set d, m36, 24 Nov).
                Some(d) if d < today => say(
                    "I can only see bookings from today on in Cal.com and Calendly, not past ones. Past bookings are in each service's own page.",
                    "Solo veo las reservas de hoy en adelante en Cal.com y Calendly, no las pasadas. Las pasadas están en la página de cada servicio.",
                    "Només veig les reserves d'avui endavant a Cal.com i Calendly, no les passades. Les passades són a la pàgina de cada servei.",
                ),
                Some(d) => self.booked_on(&text, d),
            }),
        ))
    }

    fn booked_on(&self, listed: &str, day: time::Date) -> String {
        // People's emails that name that day, said apart from the bookings.
        let in_mail = {
            let mails = match gmail_token(self.state) {
                Some(token) => mail_agent::gmail_recent(&token, 60).unwrap_or_default(),
                None => mail_accounts_for_turn(self.state).into_iter().flat_map(|(_, email, password)| mail_agent::recent(&email, &password, 60).unwrap_or_default()).collect(),
            };
            let own = self.state.db.lock().ok().and_then(|db| connected_mail_address(&db)).unwrap_or_default();
            mail_agent::people_mail_on(&mail_agent::not_from_themselves(mails, &own), day)
        };
        let mail_note = if in_mail.is_empty() {
            String::new()
        } else {
            log_activity("mail", format!("{} email(s) name that day", in_mail.len()));
            let head = say("In your email, about that day:", "En tu correo, sobre ese día:", "Al teu correu, sobre aquell dia:");
            format!("\n\n{head}\n- {}", in_mail.join("\n- "))
        };
        let (mut lines, mut label) = connector_booking::on_day(listed, day);
        // The days after it that were asked for too: "next week" from its Monday, "the weekend" from its Saturday.
        let mut and_the_next = |days: usize| {
            let (mut last, mut last_label) = (day, None);
            for _ in 0..days {
                let Some(next) = last.next_day() else { break };
                let (more, its_label) = connector_booking::on_day(listed, next);
                lines.extend(more);
                (last, last_label) = (next, Some(its_label));
            }
            if let Some(last_label) = last_label {
                label = format!("{label} – {last_label}");
            }
        };
        if day.weekday() == time::Weekday::Monday && connector_booking::next_week_asked(self.prompt) {
            and_the_next(6);
        }
        if day.weekday() == time::Weekday::Saturday && connector_booking::weekend_asked(self.prompt) {
            and_the_next(1);
        }
        let said = if lines.is_empty() {
            say(
                &format!("Nothing booked on {label} in Cal.com or Calendly."),
                &format!("No tienes nada reservado el {label} en Cal.com ni en Calendly."),
                &format!("No tens res reservat el {label} a Cal.com ni a Calendly."),
            )
        } else {
            let head = say(&format!("Booked on {label}:"), &format!("Reservado el {label}:"), &format!("Reservat el {label}:"));
            format!("{head}\n- {}", lines.join("\n- "))
        };
        format!("{said}{mail_note}")
    }

    /// A WhatsApp message: the card first, with Send on it (Hector, 23 Nov). Nothing opens before.
    fn whatsapp_card(&self) -> Option<Done> {
        let with_file = files_agent::whatsapp_with_file(self.prompt, &self.home);
        if with_file.is_some() {
            log_activity("files", "a WhatsApp message written from a file of theirs".to_string());
        }
        crate::agent_core::plan_in_code(with_file.as_deref().unwrap_or(self.prompt))
            .filter(|(action, _)| action.id == "whatsapp.send")
            .and_then(|(_, form)| whatsapp_card_reply(self.app, self.prompt, &form))
            .map(|reply| done("whatsapp.draft", reply))
    }

    fn sources_again(&self) -> Option<String> {
        let (mut answers, mut questions) = (self.said_by("assistant"), self.said_by("user"));
        let (answer, question) = (answers.next()?, questions.next().unwrap_or_default());
        // The last answer was the one before in another language ("i en castella?"): its
        // sources are that one's. "d'on ho has tret?" got "no source" (Breaker R9-11, 20 Nov).
        let (answer, question) = match (answers.next(), questions.next()) {
            (Some(before), Some(asked_before)) if only_asks_another_language(question) && !answer.contains("Sources: ") => (before, asked_before),
            _ => (answer, question),
        };
        sources_asked_again(answer, question, self.prompt)
    }

    /// "reply saying I'll sign it": to whoever the last question was about ("what did laura send me").
    fn last_asked_about(&self) -> Option<String> {
        if !mail_agent::replies_without_a_name(self.prompt) {
            return None;
        }
        let asked = self.said_by("user").take(3).find_map(|asked| {
            mail_agent::reply_asked(asked).or_else(|| mail_agent::personal_question(asked)).or_else(|| match mail_agent::asked(asked) {
                Some(mail_agent::MailAsk::About(about)) => Some(about),
                _ => None,
            })
        })?;
        asked.split_whitespace().next().map(str::to_string)
    }

    fn reply(&self, which_inbox: bool, sources_again: bool) -> Option<String> {
        // Under an earlier answer "it" and "this" are what that answer is about, unless it or they name GreenCube: "Is it even a
        // subscription?" after the gym's charge got GreenCube's own price. A hello is about nothing yet.
        let price_asked = app_howto::greencube_price_asked(self.prompt);
        let price_of_something_else = (price_asked || app_howto::refund_asked(self.prompt))
            && !app_howto::names_greencube(self.prompt)
            && self.last_answer().is_some_and(app_howto::is_about_something_else);
        let greencube_price = price_asked && !price_of_something_else;

        let (no_file, no_question) = (!self.has_file, !which_inbox);
        let alone = no_question && !sources_again;
        when(alone && !greencube_price && !app_howto::pays_asked(self.prompt), || self.subscriptions())
            .or_else(|| when(alone, || self.where_a_file_is().or_else(|| self.costliest_subscription())))
            .or_else(|| when(alone && no_file, || app_howto::days_until_answer(self.typed, local_now().date(), self.lang())))
            .or_else(|| when(alone, || self.no_sources_offline().or_else(|| self.this_pc())))
            .or_else(|| when(no_question, || self.their_files_too()))
            .or_else(|| when(no_question && no_file, || self.no_such_file().or_else(|| self.short_thanks())))
            .or_else(|| when(no_question, || self.version_before()))
            .or_else(|| when(alone && no_file, || self.newest_emails().or_else(|| self.who_has_not_written_back())))
            .or_else(|| when(no_file, || self.why_files_are_shown()))
            .or_else(|| when(alone, || self.how_to_do_it(price_of_something_else)))
    }

    /// "what am I paying for every month", "cancel my netflix": answered in code, no engine.
    fn subscriptions(&self) -> Option<String> {
        let prompt = self.prompt;
        // "cuánto me cobra fibrasur este mes y qué día?": FibraSur writes to the inbox and is no
        // subscription the app knows; the list of subscriptions came back without it (m46 check set
        // C18, both engines). Their email answers instead.
        let ask = subscriptions::asked(prompt)
            .filter(|ask| {
                !(matches!(ask, subscriptions::Ask::List)
                    && !subscriptions::names_a_paid_service(prompt)
                    && (!mail_agent::senders_named(prompt, &inbox_senders(self.state, prompt)).is_empty()
                        // "¿cuánto me he gastado este mes y en qué se me va más el dinero?" got "I read receipts from your
                        // email" with the budget CSV on the PC (hater set, m53, 30 Nov): their files answer it.
                        || !files_agent::own_life(&self.home, prompt).is_empty()))
            })
            .or_else(|| {
                // "cancel the second one" under the list the app just showed; "y netflix?" after an answer
                // about one service (fresh set b, m34, 23 Nov: "y netflix?" got "I have no access").
                let last = self.last_answer()?;
                subscriptions::ordinal_cancel(prompt, last)
                    .or_else(|| subscriptions::one_more(prompt, last))
                    .or_else(|| subscriptions::pronoun_cancel(prompt, self.question_before(prompt).unwrap_or(""), last))
            })?;
        emit_chat_activity(self.app, "planning", "Reading your receipts");
        // "qué estoy pagando cada mes" read as English (robot, 21 Nov): Spanish by its
        // accents and words too.
        // A short follow-up ("y netflix?") shows no language: the chat's last question does
        // (it came back in English in a Spanish chat, fresh set c, m35, 23 Nov).
        let typed = self.typed;
        let before = self.question_before(typed).unwrap_or_default();
        let lang = es_or_ca(crate::app_lang::of(typed), typed)
            .or_else(|| {
                if reads_as_spanish(typed) || has_spanish_letters(typed) {
                    Some("es")
                } else if typed.split_whitespace().count() <= 3 && !before.is_empty() {
                    es_or_ca(of_chat(typed, before), before)
                } else {
                    None
                }
            })
            .unwrap_or("en");
        Some(subscriptions_answer(self.state, &ask, lang))
    }

    /// "where is my essay", "on m'has posat la foto de la festa?": the path, from the app.
    fn where_a_file_is(&self) -> Option<String> {
        if !files_agent::where_asked(self.typed) {
            return None;
        }
        let named = files_agent::files_named(self.typed, &files_agent::name_words(&self.home));
        let words = if named.is_empty() { files_agent::asked(self.typed)? } else { named.join(" ") };
        let found = files_agent::search(&self.home, &words);
        if found.is_empty() {
            return None;
        }
        if let Some(missing) = files_agent::word_in_none(&found, &words) {
            log_activity("files", format!("\"{missing}\" is in none of the {} file(s) found ({words})", found.len()));
            return Some(files_agent::not_in_files_reply(&missing, self.lang()));
        }
        log_activity("files", format!("said where {} file(s) are ({words})", found.len()));
        self.app.emit("files-found", found.iter().take(8).map(|f| f.path.to_string_lossy().to_string()).collect::<Vec<_>>()).ok();
        Some(files_agent::where_reply(&self.home, &found, self.lang()))
    }

    /// "which of those could I ditch and save the most?" under the list: worked out in code.
    fn costliest_subscription(&self) -> Option<String> {
        let last = self.last_answer()?;
        let lang = es_or_ca(crate::app_lang::of(self.typed), self.typed).unwrap_or("en");
        subscriptions::costliest_from(self.typed, last, lang).or_else(|| subscriptions::yearly_total_from(self.typed, last, lang))
    }

    /// Sources with DOIs offline, a quote put into their essay: the honest line, not an invented reference.
    fn no_sources_offline(&self) -> Option<String> {
        if online_lookups_active() || !app_howto::unverifiable_sources_asked(self.typed) {
            return None;
        }
        log_activity("chat", "real sources or a quote asked with Online off: said so".to_string());
        Some(
            match self.lang() {
                Lang::Es => "Sin conexión no puedo comprobar fuentes, y cualquier DOI, artículo o cita que escribiera podría ser inventado. Activa **Online** (arriba a la derecha) y busco fuentes reales con su enlace.",
                Lang::Ca => "Sense connexió no puc comprovar fonts, i qualsevol DOI, article o cita que escrivís podria ser inventat. Activa **Online** (a dalt a la dreta) i busco fonts reals amb el seu enllaç.",
                _ => "Offline I can't check sources, so any DOI, paper or quote I wrote could be made up. Turn on **Online** (top right) and I'll find real ones with their links.",
            }
            .to_string(),
        )
    }

    /// "how much space does my lapotp hav available": this PC's disks and memory, read by the app
    /// (it said "I do not have access to your device's storage", Hector, 29 Nov).
    fn this_pc(&self) -> Option<String> {
        if !pc_facts::asked(self.typed) {
            return None;
        }
        log_activity("chat", "said this PC's free space".to_string());
        Some(pc_facts::reply(self.typed, self.lang()))
    }

    /// "¿y mis archivos también?" after the answer about deleting what it knows: their files are never touched.
    fn their_files_too(&self) -> Option<String> {
        when(app_howto::asks_about_own_files_too(self.typed), || app_howto::files_never_touched(self.last_answer()?, self.lang()))
    }

    /// "resúmeme mi archivo 'Informe laboratorio química 2.docx'" with no such file: said plainly (hater X025, m57).
    fn no_such_file(&self) -> Option<String> {
        let name = files_agent::missing_quoted_file(self.typed, &self.home)?;
        log_activity("files", format!("the file named in quotes is not there: {name}"));
        // Outside the quotes: "resúmeme mi archivo '...'" was answered in English (X025, m58).
        let outside = self.typed.replace(&name, " ");
        let lang = match reply_lang_of(&outside) {
            Lang::En if has_spanish_letters(&outside) => Lang::Es,
            other => other,
        };
        Some(files_agent::missing_file_reply(&name, lang))
    }

    /// "k", "ok", "lol", "gracias" after an answer that asked nothing: a short line from the app. Qwen echoed "k" back
    /// and others wrote a feature list (hater set X076, X068, Qwen, m57, 1 Dec). After a question, "ok" may be a yes:
    /// that stays the engine's.
    fn short_thanks(&self) -> Option<String> {
        let kind = ack_kind(self.typed)?;
        // A new chat asked nothing: "k" as the first message was echoed back (X076 on m58, every robot item is a new chat).
        if let Some(last) = self.last_answer() {
            if last.chars().rev().take(240).any(|c| c == '?') || last.contains("<greencube_artifact>") && kind == "ok" {
                return None;
            }
        }
        log_activity("chat", format!("answered a short '{kind}' itself"));
        Some(ack_reply(kind, of_chat(self.typed, &self.last_questions())))
    }

    /// "undo that, I liked the first version better": the card before the last change, from the chat.
    fn version_before(&self) -> Option<String> {
        if !undo_asked(self.typed) {
            return None;
        }
        let artifacts = self.cards()?;
        self.stored.as_ref()?;
        // The card two or three replies back too: "put the original back" came after two questions about the CV (enemy set, m73, 6 Dec).
        let last = self.said_by("assistant").take(3).collect::<Vec<_>>().join("\n");
        let reply = undo_reply(&artifacts, &last, self.typed, of_chat(self.typed, &self.last_questions()))?;
        // One version only, and the chat went on past the card: "go back to the one before" is the answer before (E06 T4, m78).
        if !self.last_answer().is_some_and(contains_artifact_block) && !contains_artifact_block(&reply) {
            return None;
        }
        log_activity("artifact", "showed the version before the last change again".to_string());
        Some(reply)
    }

    /// "tell me everything new in my email": the newest emails as a clear list, from the app.
    fn newest_emails(&self) -> Option<String> {
        if !mail_digest::digest_asked(self.typed) {
            return None;
        }
        emit_chat_activity(self.app, "planning", "Reading your email");
        let inboxes = recent_mail_for_digest(self.state)?;
        log_activity("mail", format!("listed {} newest message(s)", inboxes.iter().map(|(_, m)| m.len()).sum::<usize>()));
        let reply = mail_digest::digest_reply(&inboxes, self.lang());
        // The squares to open under its first line, like "do i have new emails" (Hector, 6 Dec: "these are the two
        // emails and two squares u can open"); the numbered list with each email's opening lines was a wall of text.
        set_reply_lang(self.typed);
        let mails: Vec<mail_agent::Mail> = inboxes.into_iter().flat_map(|(_, mails)| mails).collect();
        Some(match mail_agent::emails_card(&mails) {
            Some(card) => format!("{}\n\n{card}", reply.lines().next().unwrap_or("").trim()),
            None => reply,
        })
    }

    /// "how many people have I reached out to that haven't reached out back?": the Sent folder
    /// against the inbox, from the app (it searched the files, Hector, 29 Nov).
    fn who_has_not_written_back(&self) -> Option<String> {
        if !mail_digest::waiting_asked(self.typed) {
            return None;
        }
        let accounts = mail_accounts_for_turn(self.state);
        if accounts.is_empty() {
            return None;
        }
        emit_chat_activity(self.app, "planning", "Checking who wrote back");
        let said: Vec<String> = accounts
            .iter()
            .map(|(label, email, password)| {
                let text = match mail_digest::unanswered(email, password, 30) {
                    Ok((checked, waiting)) => mail_digest::waiting_reply(checked, &waiting, self.lang()),
                    Err(error) => format!("{MAIL_UNREADABLE} {error}"),
                };
                if accounts.len() > 1 { format!("**{label}**\n{text}") } else { text }
            })
            .collect();
        log_activity("mail", "checked who has not written back".to_string());
        Some(said.join("\n\n"))
    }

    /// "why are you showing me my files??" with none shown: the engine said it cannot see files at all, which is false
    /// (E17, m86 Qwen). The app says what happened and when it looks at files.
    fn why_files_are_shown(&self) -> Option<String> {
        if !asks_why_files_are_shown(self.typed) {
            return None;
        }
        const FILE_MARKS: &[&str] = &["<file name=\"", "[Attached file:", "Show in folder", ":\\", "Documents\\", "Downloads\\"];
        let shown = self.stored.as_ref()?.iter().any(|m| FILE_MARKS.iter().any(|mark| m.content.contains(mark)));
        if shown {
            return None;
        }
        log_activity("chat", "asked why files are shown, none was: the app said so".to_string());
        Some(crate::app_lang::no_files_shown_note(self.lang()).to_string())
    }

    /// "add pictures to the slides", "how do I add a memory": the steps in the app, from the app.
    fn how_to_do_it(&self, price_of_something_else: bool) -> Option<String> {
        if let Some(steps) = app_howto::answer(self.typed, crate::image_gen::machine_can_make_pictures()).filter(|_| !price_of_something_else) {
            log_activity("chat", "answered how to do it in the app".to_string());
            return Some(steps);
        }
        // "search online" / "it is on" while the switch is off: the app knows, so the app says it. "it is on" got a
        // description of Excel files in Downloads (Hector, 0.1.52, 4 Dec).
        if !online_mode_enabled() {
            if let Some(said) = online_is_off_reply(self.typed, self.lang()) {
                log_activity("chat", "asked for the web with Online off: said where the switch is".to_string());
                return Some(said);
            }
        }
        let last_card = self.cards().and_then(|mut cards| cards.pop());
        let said = fixed_drawing_change_reply(last_card.as_ref().map(|card| card.kind.as_str()), self.typed)?;
        log_activity("chat", "a change to a ready-made drawing: said what it can do".to_string());
        Some(said)
    }
}
