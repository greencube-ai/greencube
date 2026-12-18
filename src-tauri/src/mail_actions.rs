//! Organising the person's mail: archive, move to a folder, unsubscribe (Hector, 15 Nov: "read,
//! organise, unsubscribe and send, each confirmed in the app like the Code tab"). Every action is
//! planned by code, shown on a card listing exactly which emails change, and done only when the
//! person presses Confirm. Nothing is ever deleted; archive and move can be undone. Nothing an
//! email says can start an action: only the person's own message does, and only the app's
//! card carries it out. Unsubscribing uses the sender's own unsubscribe header (RFC 2369, and
//! the one-click POST of RFC 8058), never a link inside the email's text.

use serde::{Deserialize, Serialize};

/// What the person asked to do with some of their mail.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "folder", rename_all = "lowercase")]
pub enum Action {
    Archive,
    Move(String),
    Unsubscribe,
}

/// How a sender lets people leave its list, read from its own headers.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "way", content = "target", rename_all = "lowercase")]
pub enum Unsubscribe {
    /// RFC 8058: a POST of "List-Unsubscribe=One-Click" to this https address.
    OneClick(String),
    /// An email to this address (with the subject the sender asks for).
    Mailto { to: String, subject: String },
    /// Only a web page: the person opens it themselves.
    Page(String),
}

/// One email the plan would change.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Item {
    /// Gmail's message id, or the IMAP UID as text.
    pub id: String,
    pub from: String,
    pub subject: String,
    /// The Message-ID header, to find the message again for Undo over IMAP.
    pub message_id: String,
    pub unsubscribe: Option<Unsubscribe>,
}

/// What the card shows before anything happens.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Plan {
    pub action: Action,
    /// Who or what the person named ("linkedin", "amazon"); empty for "newsletters".
    pub about: String,
    pub items: Vec<Item>,
    /// The inbox it was made in, when several are connected (see `mail_accounts`).
    #[serde(default)]
    pub account: Option<String>,
}

/// "Unsubscribe me from the Zara emails", "archive everything from linkedin", "move the amazon
/// emails to a folder called shopping", "date de baja de las newsletters", "arxiva els correus de
/// l'escola": the action and who it is about. None for anything else, and for questions about how
/// to do it ("how do I unsubscribe from spotify").
/// "How do I archive emails in Gmail?": a how-to about something the email agent can do for the
/// person. The answer explains it and then offers to do it (Hector, 16 Nov: "the agent should
/// also be like I can do it for you"). Only how-to questions about archiving, unsubscribing,
/// moving or tidying mail; never "is it safe to...", a difference, or something already done.
pub fn could_do_it(message: &str) -> bool {
    if crate::mail_agent::is_material(message) || crate::mail_agent::writes_one(message) {
        return false;
    }
    let plain = format!(" {} ", crate::routing::normalize(message));
    const HOW: &[&str] = &[" how do i ", " how to ", " how can i ", " como ", " como puedo ", " como se ", " com puc ", " com es fa ", " comment ", " come faccio", " come si ", " como faco ", " wie kann ich ", " hoe "];
    if !HOW.iter().any(|h| plain.starts_with(h) || plain.contains(&format!(" {}", h.trim_start()))) {
        return false;
    }
    let mail = [" email", " mail", " correo", " correu", " courriel", " newsletter", " inbox", " bandeja", " safata", " caixa de entrada", " boite", " posta"].iter().any(|m| plain.contains(m));
    let task = [
        " unsubscribe", " darme de baja", " darse de baja", " de baja", " desuscrib", " baixa", " desinscri", " desabonn", " disiscriv", " abmeld", " archive", " archivar", " arxivar",
        " arquivar", " archiver", " archiviare", " organi", " clean up", " clean my", " limpiar", " ordenar", " netejar", " nettoyer", " pulire", " label", " etiquet", " move ",
        " mover", " moure", " deplacer", " spostare",
    ]
    .iter()
    .any(|t| plain.contains(t));
    let not_how = [" is it safe", " es seguro", " difference", " diferencia", " what happens", " que pasa"].iter().any(|n| plain.contains(n));
    mail && task && !not_how
}

pub fn asked(message: &str) -> Option<(Action, String)> {
    if crate::mail_agent::is_material(message) {
        return None;
    }
    let plain = format!(" {} ", crate::routing::normalize(message));
    // Two moves in one message ("los del trabajo en una carpeta que se llame Curro y lo del gimnasio en
    // otra que se llame Personal"): the first is planned on its card; the folder of the second was
    // paired with the first's emails (devil set, m32, 22 Nov).
    let plain = first_of_two_moves(&plain);
    // A question about it is advice, not an errand: "¿es seguro darle al botón de darse de baja?",
    // "come faccio a disiscrivermi", "qué diferencia hay entre archivar y borrar" (fresh set, 16 Nov).
    const QUESTION: &[&str] = &[
        " how do i ", " how to ", " how can i ", " how does ", " what happens ", " what is the difference", " is it safe", " is it worth", " should i ", " worth it",
        " como ", " como lo hago", " como se ", " que pasa si ", " que diferencia", " es seguro", " vale la pena", " deberia ", " com puc ", " com es fa ", " es segur ",
        " how do you ", " how does one ", " in general", " en general", " generally", " explain ", " explica ",
        " comment ", " est ce que ", " come faccio", " come si ", " conviene ", " como faco ", " vale a pena ", " e seguro ",
        // "¿Qué significa 'archivar una causa' en derecho?" planned an archive (fresh set c, m35, 23 Nov).
        " que significa", " what does ", " what is ", " meaning of ", " que vol dir", " que quiere decir", " definition", " definicion",
    ];
    // Nor a report of what happened, a request for help finding something, or writing an email:
    // "i archived a bunch of stuff last week and now i cant find...", "ayer archivé sin querer un
    // mail de mi madre", "escríbeme un correo para darme de baja del gimnasio" (second fresh set).
    const NOT_AN_ERRAND: &[&str] = &[
        " diferencia", " difference", " phishing", " es verdad", " is it true", " q raro", " que raro", " so weird", " help ", " ayuda", " encontrar", " encuentralo",
        " find it", " cant find", " can t find", " no encuentro", " archived", " i archived", " sin querer", " by mistake", " last week", " la semana pasada", " ayer ",
        " yesterday", " hace un mes", " a month ago", " me di de baja", " me he dado de baja", " already unsubscribed", " ja em vaig donar de baixa",
        // A question about the app or about what was done, not an errand: "¿El programa borra correos
        // sin preguntar?" planned an archive, "Entonces, ¿ya está dada de baja?" an unsubscribe (fresh
        // set e, m37, 24 Nov).
        " sin preguntar", " without asking", " sense preguntar", " el programa", " the app ", " la app ", " greencube", " ya esta ", " ja esta ", " is it ", " has it been",
        " ya me has", " ja m has", " esta dada de baja", " esta dado de baja", " ya estoy dado", " ya estoy dada",
    ];
    if QUESTION.iter().any(|q| plain.contains(q)) || NOT_AN_ERRAND.iter().any(|q| plain.contains(q)) || crate::mail_agent::writes_one(message) || crate::app_howto::in_general(message) {
        return None;
    }
    // "Deixa a la safata d'entrada només el que sigui important de veritat", "leave only what matters
    // in my inbox": the rest is archived, on a plan. It got advice on notification settings (fresh set
    // f, m38, 24 Nov).
    let keep_only = [" deixa", " deja", " dejame", " leave", " keep"].iter().any(|w| plain.contains(w))
        && [" nomes", " solo ", " only", " unicamente"].iter().any(|w| plain.contains(w))
        && [" important", " importa", " matters", " que val la pena", " que vale la pena"].iter().any(|w| plain.contains(w))
        && [" safata", " bandeja", " inbox", " correu", " correo", " mail"].iter().any(|w| plain.contains(w));
    if keep_only {
        return Some((Action::Archive, "newsletters".to_string()));
    }
    if negated_action(&plain) {
        return None;
    }
    let mail = [
        " email", " mail", " correo", " correu", " courriel", " newsletter", " inbox", " bandeja", " safata", " caixa de entrada", " boite de reception", " posta in arrivo",
        " promo", " suscripci", " subscription", " notificac", " notification", " lista de correo", " mailing list", " spam",
        // "mueve los recibos de Netflix a una carpeta 'Casa'": receipts are mail (fresh set c, m35, 23 Nov).
        " recibo", " receipt", " factura", " invoice", " rebut",
    ]
    .iter()
    .any(|m| plain.contains(m));
    // Not mail at all, with no word for mail: "darme de baja del gimnasio", "unsubscribe from that
    // youtube channel", "archiva este documento".
    const OTHER: &[&str] = &[
        " gym", " gimnasio", " gimnas", " youtube", " channel", " canal ", " netflix", " disney", " hbo", " document", " pdf", " file ", " files ", " archivo", " fichero",
        " fitxer", " arquivo", " fichier", " carpetas ", " folders ", " lista de tareas", " to do list", " todo list",
        // The person's own folders are the tidy agent's: "range mon dossier téléchargements".
        " download", " descarga", " telecharg", " transferencia", " baixad", " escriptori", " bureau ", " documentos", " my documents", " mis documentos", " scaricati",
        " meeting", " reunion", " cita ", " appointment", " chat ", " conversa", " partida", " save ", " foto", " photo", " escritorio", " desktop", " drive ",
    ];
    // A paid service's name moved to a named folder is its mail: "Move everything from Netflix into a
    // folder called Bills" got "move them yourself" (fresh set d, m36, 24 Nov).
    const SERVICES: &[&str] = &[" gym", " gimnasio", " gimnas", " youtube", " netflix", " disney", " hbo"];
    let only_services = OTHER.iter().filter(|o| plain.contains(*o)).all(|o| SERVICES.contains(o));
    let to_a_folder = [" folder", " carpeta", " label", " etiqueta"].iter().any(|f| plain.contains(f));
    if !mail && OTHER.iter().any(|o| plain.contains(o)) && !(only_services && to_a_folder) {
        return None;
    }
    // "date de baja de spotify", "unsubscribe from cursor": the plan they pay for, with no word
    // for its emails (see `subscriptions`); "las newsletters de spotify" stays here.
    let names_mail = [" email", " mail", " correo", " correu", " newsletter", " boletin", " mailing", " promo", " notificac", " notification", " spam", " inbox", " bandeja"].iter().any(|m| plain.contains(m));

    const UNSUB: &[&str] = &[
        " unsubscribe", " unsub ", " darme de baja", " dame de baja", " date de baja", " darte de baja", " baja de ", " de baja ", " desuscrib", " cancelar la suscripcion",
        " donar me de baixa", " dona m de baixa", " baixa de ", " desinscri", " me desabonner", " desabonne", " cancelar a inscricao", " cancela a minha inscricao", " descadastr",
        " disiscriv", " cancellami", " abmelden", " abbestellen", " afmelden", " get me off", " take me off", " sacame de su lista", " sacame de la lista", " quitame de la lista",
        " treu me de la llista", " off the list", " off their list",
    ];
    // Cancelling a subscription is unsubscribing only for a newsletter or mailing: "cancela mi
    // suscripción a la newsletter de xataka", not "cancela mi suscripción de netflix".
    const CANCEL: &[&str] = &[" cancela mi suscripcion", " cancel my subscription", " cancela la suscripcion", " cancela la meva subscripcio", " annule mon abonnement", " cancella l iscrizione"];
    let newsletter = [" newsletter", " boletin", " butlleti", " mailing", " lista de correo", " listas de correo", " llista de correu", " llistes de correu", " mailing list"].iter().any(|n| plain.contains(n));
    // Fed up with someone's mail, or asking it to stop: "estoy harto de que shein me mande correos",
    // "ugh nike keeps spamming me, make it stop", "no quiero recibir más correos de...".
    const STOP: &[&str] = &[
        " harto", " harta", " fart ", " farta ", " pesao", " pesado", " cansado de", " sick of", " tired of", " fed up", " spamming", " make it stop", " haz que paren", " que paren",
        " stop the ", " stop sending", " para de ", " deja de ", " dejen de ", " no quiero recibir", " no quiero mas", " dont want", " don t want", " no more ", " no en vull",
        " nao quero receber", " ne veux plus", " non voglio piu", " su lista", " sus ofertas", " their list",
    ];
    // Out of the inbox: "quitamelos de la bandeja de entrada", "get them out of my inbox".
    const OUT_OF_INBOX: &[&str] = &[
        " out of my inbox", " out of the inbox", " de la bandeja", " de mi bandeja", " da minha caixa de entrada", " da caixa de entrada", " de la safata", " de ma boite",
        " dalla posta in arrivo", " no en la bandeja", " not in the inbox", " not in my inbox",
        // "clean my inbox of the promo junk", "limpia la bandeja de publicidad" (agent set, 22 Nov).
        " clean my inbox", " clean up my inbox", " clean out my inbox", " limpia mi bandeja", " limpia la bandeja", " limpiame la bandeja", " neteja la safata", " neteja el correu",
        " quitame de la vista",
    ];
    // The verb, never the noun: "que archivos puedo borrar", "pon los archivos por fecha" are files.
    let archive_verb = plain.split_whitespace().any(|w| {
        (w.starts_with("archiv") && !w.starts_with("archivo") && !w.starts_with("archivi"))
            || w.starts_with("archve")
            || (w.starts_with("arxiv") && !w.starts_with("arxiu"))
            || (w.starts_with("arquiv") && !w.starts_with("arquivo"))
            || w == "archivia"
            || w == "archiveer"
    });
    const MOVE: &[&str] = &[
        " move ", " mueve ", " muebe ", " muevelos ", " muevelas ", " muevme ", " mou ", " deplace ", " range ", " mete ", " metelo ", " metelos ", " metelas ", " put ", " pon los ",
        " pon las ", " pasa los ", " pasa las ", " file ", " organiza ", " organize ", " organise ", " guarda ", " lo de ", " todo lo de ",
        " shove ", " sposta ", " verschieb ", " verplaats ", " mova ", " coloca ", " los de ", " las de ", " ponmelos ", " ponmelas ", " ponlos ", " ponlas ",
        " metemelos ", " metemelas ", " guardamelos ", " posa ls ", " posals ",
        // "vull guardar el correu del dentista en una carpeta que es digui Salut" (fresh set b, m34, 23 Nov).
        " guardar ", " desa ", " desar ", " moure ", " posa ", " posar ", " fica ", " ficar ",
    ];
    // "quitame de todas esas newsletters", "treu-me de les newsletters", "get me off these newsletters".
    let off_the_list = newsletter && [" quitame ", " quitame de", " kitame ", " sacame de", " treu me ", " treu me de", " get me off", " take me off", " me quiero salir", " salirme de", " borrame de", " desapuntame"].iter().any(|w| plain.contains(w));
    // "treu-me del spotify ese q m envia mails": off a sender's mail, with a word for mail (fresh set e, m37).
    let off_their_mail = names_mail && [" treu me d", " quitame d", " sacame d", " kitame d", " take me off", " get me off"].iter().any(|w| plain.contains(w));
    let unsubscribe = UNSUB.iter().any(|u| plain.contains(u)) || (STOP.iter().any(|s| plain.contains(s)) && mail) || (CANCEL.iter().any(|c| plain.contains(c)) && newsletter) || off_the_list || off_their_mail;
    // "Label everything from chase as Finance": a label from someone; "label the parts" is a drawing.
    let labels_mail = plain.contains(" label ") && plain.contains(" from ");
    let drawing = [" diagram", " draw", " dibuj", " diagrama", " dibuix", " dessin", " desenh"].iter().any(|d| plain.contains(d));
    let move_to = (!drawing && (MOVE.iter().any(|m| plain.contains(m)) || labels_mail)).then(|| quoted_folder(message).or_else(|| folder_named(&plain)).or_else(|| capitalised_target(message))).flatten();
    if unsubscribe && !names_mail && crate::subscriptions::names_a_paid_service(message) {
        return None;
    }
    // "quita lo de spam porfa", "kill all the promo emails", "get rid of the newsletters": a kind of
    // bulk mail and a verb that clears it is an archive, shown first (fresh set c, m35, 23 Nov).
    let clears = [" quita ", " quitame ", " sacame ", " remove ", " get rid of ", " kill ", " clear ", " limpia ", " limpiame ", " fuera ", " treu ", " treu me ", " elimina "]
        .iter()
        .any(|v| plain.contains(v));
    let clears_bulk = clears && is_bulk_mail(&plain) && !newsletter_unsub_words(&plain);
    // "Bórreme todos los de ShopMax, que me agobian" got "I have no access" (fresh set d, m36). GreenCube
    // archives instead of deleting; the card says so. Only with someone named (see below).
    let deletes = plain.split_whitespace().any(|w| {
        matches!(w, "borra" | "borrame" | "borreme" | "borralos" | "borralas" | "bormelos" | "delete" | "esborra" | "esborrar" | "trash" | "eliminalos" | "eliminalas" | "elimina" | "eliminame")
    }) && (mail || [" los de ", " las de ", " lo de ", " from ", " els de ", " les de ", " tot el de ", " todo lo de "].iter().any(|w| plain.contains(w)));
    let action = if unsubscribe {
        Action::Unsubscribe
    } else if clears_bulk && move_to.is_none() {
        Action::Archive
    } else if let Some(folder) = move_to.filter(|_| !archive_verb || folder_named(&plain).is_some()) {
        Action::Move(folder)
    } else if archive_verb || OUT_OF_INBOX.iter().any(|o| plain.contains(o)) {
        Action::Archive
    } else if deletes {
        Action::Archive
    } else {
        return None;
    };
    // Who it is about is never who they said to leave alone: "archive everything that isnt important
    // but DONT touch anything from the bank or HR" planned to archive the bank (devil set, m32, 22
    // Nov). Only what comes before the exception names anyone; with nobody left, the app asks.
    const EXCEPT: &[&str] = &[
        " dont touch", " don t touch", " do not touch", " except", " apart from", " other than", " but not ", " not the ones", " keep ", " no toques", " no toqueis",
        " sin tocar", " excepto", " menos ", " salvo ", " pero no ", " que no sea", " no toquis", " menys ", " excepte ", " tret de", " sauf ", " tranne ", " exceto ", " menos os ",
    ];
    let before = match EXCEPT.iter().filter_map(|e| plain.find(e)).min() {
        Some(at) => format!("{} ", &plain[..at]),
        None => plain.clone(),
    };
    let mut who = who_named(&before);
    // The folder is where they go, never whose they are: "mou els de ShopMax a Promocions" read
    // "shopmax promocions", took it for promotions and planned the Google and music emails (fresh
    // set, m33, 23 Nov).
    if let Action::Move(folder) = &action {
        let folder_words: Vec<String> = crate::routing::normalize(folder).split_whitespace().map(str::to_string).collect();
        who = who.split_whitespace().filter(|w| !folder_words.iter().any(|f| f == w)).collect::<Vec<_>>().join(" ");
    }
    // A kind of mail with no one named: "archive all the promo junk", "borra la publicitat",
    // "arxiva tot el que sigui de botigues" asked "Which emails?" (fresh set, m33, 23 Nov).
    if who.is_empty() && !matches!(action, Action::Unsubscribe) && is_bulk_mail(&before) {
        who = "newsletters".to_string();
    }
    // "arxiva tot el que no sigui important", "archive everything that isn't important": the bulk mail.
    // It asked "Which emails?" (fresh set d, m36, 24 Nov).
    const NOT_IMPORTANT: &[&str] = &[
        " no sigui important", " no es important", " no sea important", " no es importante", " not important", " isn t important", " isnt important", " unimportant",
        " no importa", " no m importa", " que no importe",
    ];
    if who.is_empty() && matches!(action, Action::Archive) && NOT_IMPORTANT.iter().any(|n| plain.contains(n)) {
        who = "newsletters".to_string();
    }
    // A delete with no one named is the app's own answer ("I don't delete emails, I archive...").
    if deletes && !archive_verb && !clears_bulk && who.is_empty() {
        return None;
    }
    Some((action, who))
}

/// "don't unsubscribe from the music one", "no archives lo del banco", "never move Ana's": the action
/// they say NOT to do. "Wait, don't unsubscribe from the music one, I like it" planned to unsubscribe
/// from the music list, and "Yes, go" did it (fresh set d, m36, 24 Nov). A "no" that opens the
/// message is a correction ("no, archive them"), not a negation.
fn negated_action(plain: &str) -> bool {
    const NEG: &[&str] = &["dont", "t", "not", "no", "never", "nunca", "mai", "ni", "jamas"];
    // The forms that only follow a "no": "no archives", "no me borres", "no em donis de baixa".
    const AFTER_NO: &[&str] = &["borres", "borreis", "muevas", "movais", "archives", "archiveis", "esborris", "moguis", "arxivis", "quites", "treguis", "elimines", "des", "desuscribas", "donis"];
    const ACT: &[&str] = &["unsubscribe", "unsub", "archive", "move", "delete", "remove"];
    let words: Vec<&str> = plain.split_whitespace().collect();
    words.iter().enumerate().any(|(i, w)| {
        let only_after_no = AFTER_NO.contains(w);
        if !only_after_no && !ACT.contains(w) {
            return false;
        }
        (1..=2).any(|back| {
            i >= back && NEG.contains(&words[i - back]) && (only_after_no || words[i - back] != "no" || i - back > 0)
        })
    })
}

/// Everyone else a mail action names after the first, joined by "and / y / i": "mete lo de Laura y
/// lo del banco en una carpeta", "move Ana's and the coach's emails" planned only one of the two
/// (fresh set b, m34, 23 Nov). Empty when there is only one.
pub fn also_named(message: &str, first: &str) -> Vec<String> {
    if first.is_empty() {
        return Vec::new();
    }
    let plain = format!(" {} ", crate::routing::normalize(message));
    let plain = first_of_two_moves(&plain);
    let Some(at) = plain.find(&format!(" {first}")) else { return Vec::new() };
    let rest = &plain[at + first.len() + 1..];
    let mut out = Vec::new();
    let mut tail = rest.to_string();
    for _ in 0..3 {
        let Some(join) = [" and ", " y ", " i ", " e ", " & "].iter().filter_map(|j| tail.find(j).map(|i| (i, j.len()))).min() else { break };
        let after = format!(" {}", &tail[join.0 + join.1..]);
        // Up to the folder or the end of the ask.
        let stop = [" en una ", " en la ", " a una ", " into ", " to a ", " to the ", " in a ", " in the ", " a la carpeta", " folder", " carpeta"].iter().filter_map(|m| after.find(m)).min().unwrap_or(after.len());
        let who = who_named(&format!("{} ", &after[..stop]));
        let who = if who.is_empty() {
            // "Ana's and the coach's emails": the name itself, without the "s".
            after[..stop].split_whitespace().filter(|w| w.chars().count() >= 3 && !["the", "los", "las", "els", "les", "del", "emails", "correos", "correus"].contains(w)).next().unwrap_or("").to_string()
        } else {
            who
        };
        if !who.is_empty() && who != first && !out.contains(&who) {
            out.push(who);
        }
        tail = after[stop.min(after.len())..].to_string();
        if stop == after.len() {
            tail = after[1..].to_string();
            if !tail.contains(" and ") && !tail.contains(" y ") && !tail.contains(" i ") {
                break;
            }
        }
    }
    out
}

/// Who they said to leave alone, after "except", "keep", "pero no", "menys"...: "archive all the promo
/// junk except the music one" archived the music newsletter with the rest (fresh set, m33, 23 Nov).
/// Words of three letters or more, to drop the emails whose sender or subject has one.
/// "Move the bank email and the Netflix receipts into Money": when receipts are asked for, a sender's
/// other emails stay out. The Netflix "Novedades" newsletter went in with the three receipts (fresh
/// set e, m37, 24 Nov). True for an item to keep.
pub fn fits_receipts_asked(message: &str, items: &[(String, String)], from: &str, subject: &str) -> bool {
    const RECEIPT: &[&str] = &["recibo", "receipt", "factura", "invoice", "rebut", "payment", "pago", "cobro", "charge", "renewal", "renovacion", "comprobante", "bill "];
    let plain = format!(" {} ", crate::routing::normalize(message));
    let asks = RECEIPT.iter().any(|w| plain.contains(&format!(" {}", w.trim())));
    let is_receipt = |s: &str| {
        let s = format!(" {} ", crate::routing::normalize(s));
        RECEIPT.iter().any(|w| s.contains(&format!(" {}", w.trim())))
    };
    if !asks || is_receipt(subject) {
        return true;
    }
    let name = |f: &str| crate::routing::normalize(f.split('<').next().unwrap_or(f)).trim().to_string();
    let who = name(from);
    // Another email of a sender whose receipts are in the plan: left out.
    !items.iter().any(|(f, s)| name(f) == who && !who.is_empty() && is_receipt(s))
}

pub fn left_alone(message: &str) -> Vec<String> {
    let plain = format!(" {} ", crate::routing::normalize(message));
    const EXCEPT: &[&str] = &[
        " dont touch", " don t touch", " do not touch", " except", " apart from", " other than", " but not ", " not the ones", " keep ", " no toques", " no toqueis",
        " sin tocar", " excepto", " menos ", " salvo ", " pero no ", " que no sea", " no toquis", " menys ", " excepte ", " tret de", " sauf ", " tranne ", " exceto ",
    ];
    let Some(at) = EXCEPT.iter().filter_map(|e| plain.find(e).map(|i| i + e.len())).min() else { return Vec::new() };
    const SKIP: &[&str] = &[
        "the", "one", "ones", "that", "this", "those", "anything", "everything", "from", "any", "email", "emails", "mail", "mails", "correo", "correos", "correu", "correus",
        "los", "las", "les", "els", "del", "uno", "una", "nada", "res", "todo", "real", "people", "gente", "only", "solo", "keep", "dont", "touch", "toques", "and", "the",
    ];
    plain[at..].split_whitespace().filter(|w| w.chars().count() >= 3 && !SKIP.contains(w)).take(4).map(str::to_string).collect()
}

/// Words that make a clear-out an unsubscribe instead ("quítame de la lista").
fn newsletter_unsub_words(plain: &str) -> bool {
    [" de la lista", " from the list", " off the list", " de baja", " unsubscribe"].iter().any(|w| plain.contains(w))
}

/// The first of two moves asked in one message, up to the "and" after its folder's name.
fn first_of_two_moves(plain: &str) -> String {
    const NAMED: &[&str] = &[" called ", " named ", " que se llame ", " llamada ", " llamado ", " anomenada ", " que s digui "];
    let marks: Vec<usize> = NAMED.iter().flat_map(|m| plain.match_indices(m).map(|(i, _)| i).collect::<Vec<_>>()).collect();
    if marks.len() < 2 {
        return plain.to_string();
    }
    let first = *marks.iter().min().unwrap_or(&0);
    let cut = [" y ", " and ", " i ", " e "].iter().filter_map(|j| plain[first + 3..].find(j).map(|i| first + 3 + i)).min();
    match cut {
        Some(at) => format!("{} ", &plain[..at]),
        None => plain.to_string(),
    }
}

/// The folder a move names: the words after "called", "named", "llamada", or after the folder
/// word itself ("a la carpeta compras"). Up to three words.
/// A folder's name in quotes after a word for folder: 'Classe i esport', "Work stuff", «Salud».
fn quoted_folder(message: &str) -> Option<String> {
    let lower = message.to_lowercase();
    let mark = ["folder", "carpeta", "label", "etiqueta", "called", "named", "llame", "digui", "anomeni", "dossier"].iter().filter_map(|m| lower.find(m).map(|i| i + m.len())).min()?;
    let rest = &message[mark..];
    let (open, close) = [('\'', '\''), ('"', '"'), ('«', '»'), ('‘', '’'), ('“', '”')].into_iter().filter_map(|(o, c)| rest.find(o).map(|at| (at, o, c))).min_by_key(|(at, _, _)| *at).map(|(_, o, c)| (o, c))?;
    let start = rest.find(open)? + open.len_utf8();
    let end = rest[start..].find(close)? + start;
    let name = rest[start..end].trim();
    (!name.is_empty() && name.chars().count() <= 40).then(|| name.to_string())
}

fn folder_named(plain: &str) -> Option<String> {
    const MARKS: &[&str] = &[
        " called ", " named ", " llamada ", " llamado ", " que se llame ", " anomenada ", " que s digui ", " que es digui ", " que se digui ", " appelé ", " appele ", " chamada ", " chiamata ",
        " folder ", " carpeta ", " label ", " etiqueta ", " dossier ", " pasta ", " cartella ", " ordner ",
    ];
    let start = MARKS.iter().filter_map(|m| plain.rfind(m).map(|i| i + m.len())).max()?;
    const SKIP: &[&str] = &["a", "the", "la", "el", "de", "del", "una", "un", "new", "nueva", "nova", "called", "named", "llamada", "llamado", "que", "se", "llame", "pls", "please", "porfa"];
    // The folder's name ends where the ask goes on: "to a Work folder and flag it" named "And flag it".
    const AFTER: &[&str] = &["and", "y", "i", "e", "then", "luego", "despues", "pero", "but", "also", "tambien", "too", "please", "porfa"];
    let words: Vec<&str> = plain[start..].split_whitespace().take_while(|w| !AFTER.contains(w)).filter(|w| !SKIP.contains(w)).take(3).collect();
    (!words.is_empty()).then(|| {
        let name = words.join(" ");
        let mut chars = name.chars();
        chars.next().map(|c| c.to_uppercase().collect::<String>() + chars.as_str()).unwrap_or(name)
    })
}

/// A folder named by its capital letter after "to", "in", "into", "a", "as", "en": "put the
/// doordash receipts in Receipts", "pasa los correos de idealista a Piso", "label everything from
/// chase as Finance".
fn capitalised_target(message: &str) -> Option<String> {
    let words: Vec<&str> = message.split_whitespace().collect();
    const BEFORE: &[&str] = &["to", "in", "into", "under", "a", "as", "en", "al", "dans", "em", "na", "no", "per", "sotto", "unter"];
    words.windows(2).rev().find_map(|pair| {
        let target = pair[1].trim_matches(|c: char| !c.is_alphanumeric());
        (BEFORE.contains(&pair[0].to_lowercase().as_str()) && target.chars().next().is_some_and(char::is_uppercase) && target.chars().count() >= 2).then(|| target.to_string())
    })
}

/// Who the mail is from or about, looked for in three places, in order: after "from", "de",
/// "of" in the same clause ("nunca leo los de glovo, quitamelos de la bandeja" is glovo, not the
/// inbox); just before a word for mail ("the twitter emails", "the doordash receipts"); as the one
/// doing it ("que shein me mande correos", "nike keeps spamming me"). Empty when none ("unsubscribe
/// me from all newsletters").
fn who_named(plain: &str) -> String {
    const NOT_WHO: &[&str] = &[
        "the", "all", "todas", "todos", "todo", "tots", "totes", "my", "mi", "mis", "els", "les", "los", "las", "baja", "baixa", "these", "those", "estas", "estos", "email", "emails",
        "borra", "borrame", "borreme", "borralos", "delete", "esborra", "elimina", "eliminalos", "trash",
        "mail", "mails", "correo", "correos", "correu", "correus", "newsletter", "newsletters", "promociones", "promotions", "suscripcion", "suscripciones", "subscription",
        "subscriptions", "inbox", "bandeja", "entrada", "everything", "everyone", "me", "them", "it", "de", "del", "la", "el", "lo", "su", "sus", "lista", "list", "mailing", "lists",
        "caixa", "safata", "o", "os", "as", "do", "da", "dos", "das", "a", "un", "una", "one", "old", "viejos", "antiguos", "ya", "leido", "read", "receipts", "facturas", "ofertas",
        "offers", "spam", "an", "minha", "meu", "teu", "que", "q", "for", "good", "nada", "only", "solo", "con", "with", "by", "por", "para", "amb", "avec", "com",
        // The asking itself is never who: "date de baja de todas las newsletters" planned for "date",
        // "dona'm de baixa de tot..." for "tot", "...y de quién" for "quien" (fresh set b, m34, 23 Nov).
        "date", "dame", "darme", "darte", "dona", "donam", "donar", "tot", "tota", "totes", "tots", "quien", "qui", "who", "cuantas", "cuantos", "quantes", "quants",
        "how", "many", "sigui", "sea", "sean", "siguin", "dime", "dimelo", "digues", "tell", "show", "ensename", "everything", "anything", "todas", "cosa", "cosas", "coses", "algo", "something", "these", "those",
        // "unsubscribe from all of them" planned for "of"; "kítame de todas las listas" for "kitame"
        // and "listas" (set d, m43, 26 Nov).
        "of", "off", "from", "listas", "llistes", "quitame", "kitame", "quitamelos", "sacame", "treume", "treu", "remove", "unsubscribe", "desuscribeme", "desuscribirme",
        // "borra el correo de correos q es un timo" planned 19 emails for "es" (set i, m53, 30 Nov).
        "es", "son", "era", "timo", "estafa", "scam", "fraude", "fake", "phishing", "engany", "engano",
    ];
    const STOP: &[&str] = &[
        "to", "al", "en", "into", "in", "and", "y", "i", "e", "folder", "carpeta", "label", "etiqueta", "please", "pls", "porfa", "xfa", "that", "called", "llamada", "as", "digo",
        "con", "with", "every", "dia", "day", "anymore", "keeps", "me", "mande", "manda", "envia", "sends", "send", "spamming", "spamea", "nos", "te", "se", "quitamelos", "quitalos",
        "arxiva", "archiva", "archive", "pls", "porfavor", "now", "ya", "mas", "more", "no", "but", "pero", "mais", "ponmelos", "ponmelas", "ponlos", "ponlas", "metemelos", "metemelas",
    ];
    let clean = |words: &[&str]| -> String { words.iter().take_while(|w| !STOP.contains(w)).filter(|w| !NOT_WHO.contains(w) && w.chars().count() >= 2).take(3).cloned().collect::<Vec<_>>().join(" ") };
    // 1. After a "from" word, in the first place that names someone.
    const FROM: &[&str] = &["from", "de", "del", "von", "van", "da", "do", "des", "du", "di", "of", "dels", "dalla", "dal"];
    let words: Vec<&str> = plain.split_whitespace().collect();
    // 0. "get me off shopmax's list", "take me off their newsletter": who comes after "off". It
    // planned every newsletter (fresh set f, m38, 24 Nov).
    if let Some(at) = words.windows(3).position(|w| matches!(w[0], "get" | "take" | "keep") && w[1] == "me" && w[2] == "off") {
        let found = clean(&words[at + 3..]);
        if !found.is_empty() && !["their", "this", "that", "your"].contains(&found.as_str()) {
            return found.split_whitespace().next().unwrap_or("").to_string();
        }
    }
    // "el correo de correos", "the email from Correos": the Spanish post office is the sender, not a word for mail.
    for (i, w) in words.iter().enumerate() {
        if FROM.contains(w) && words.get(i + 1).is_some_and(|n| matches!(*n, "correos" | "correus")) && words[..i].iter().any(|p| matches!(*p, "correo" | "correu" | "email" | "mail")) {
            return "correos".to_string();
        }
    }
    for (i, w) in words.iter().enumerate() {
        if FROM.contains(w) {
            let found = clean(&words[i + 1..]);
            if !found.is_empty() {
                return found;
            }
        }
    }
    // 2. Just before a word for mail. Never the asking or the joining words.
    const VERBS: &[&str] = &["unsubscribe", "unsub", "archive", "archva", "move", "put", "shove", "label", "archiva", "arxiva", "mueve", "muebe", "mete", "pasa", "stop", "get", "take", "tira", "treu", "dame", "darme", "quitame", "sacame", "never", "nunca", "open", "leo", "read"];
    const MAIL: &[&str] = &["email", "emails", "mail", "mails", "newsletter", "newsletters", "notifications", "promos", "receipts", "facturas", "correos", "correus", "mailing", "ofertas", "offers"];
    if let Some(at) = words.iter().position(|w| MAIL.contains(w)) {
        if let Some(name) = words[..at].iter().rev().find(|w| !NOT_WHO.contains(w) && !FROM.contains(w) && !STOP.contains(w) && !VERBS.contains(w) && w.chars().count() >= 2) {
            return name.to_string();
        }
    }
    // 3. The one doing it: "que shein me mande", "nike keeps spamming", "el decathlon con".
    for (i, w) in words.iter().enumerate() {
        if ["me", "keeps", "con", "spamming", "spamea", "sends", "manda"].contains(w) && i > 0 {
            if let Some(name) = Some(words[i - 1]).filter(|n| !NOT_WHO.contains(n) && !VERBS.contains(n) && !FROM.contains(n) && n.chars().count() >= 2 && !["harto", "harta", "pesao", "pesado", "ugh", "fart", "que", "q", "no", "not", "nunca", "never", "ya", "si"].contains(n)) {
                return name.to_string();
            }
        }
    }
    String::new()
}

/// The way out a sender offers, from the raw message's own headers (List-Unsubscribe and
/// List-Unsubscribe-Post). Only https and mailto: anything else is never followed.
pub fn unsubscribe_of(raw: &[u8]) -> Option<Unsubscribe> {
    let message = mail_parser::MessageParser::default().parse(raw)?;
    // The raw value: the parser reads List-Unsubscribe as a list of addresses, so as text it was
    // nothing and every sender was dropped from the plan (test mailbox, 16 Nov: 0 of 3 found).
    let header = |name: &str| -> Option<String> {
        let name = name.to_string();
        message.header_raw(name).map(|raw| raw.split_whitespace().collect::<Vec<_>>().join(" "))
    };
    unsubscribe_from_headers(header("List-Unsubscribe").as_deref()?, header("List-Unsubscribe-Post").as_deref())
}

/// The same from the two header values (also what Gmail's metadata gives).
pub fn unsubscribe_from_headers(list_unsubscribe: &str, post: Option<&str>) -> Option<Unsubscribe> {
    let targets: Vec<&str> = list_unsubscribe.split(',').filter_map(|part| part.trim().strip_prefix('<')?.strip_suffix('>')).map(str::trim).collect();
    let one_click = post.is_some_and(|p| p.replace(' ', "").eq_ignore_ascii_case("List-Unsubscribe=One-Click"));
    let https = targets.iter().find(|t| t.to_lowercase().starts_with("https://")).map(|t| t.to_string());
    if let (true, Some(url)) = (one_click, https.clone()) {
        return Some(Unsubscribe::OneClick(url));
    }
    if let Some(mailto) = targets.iter().find(|t| t.to_lowercase().starts_with("mailto:")) {
        let rest = &mailto[7..];
        let (to, query) = rest.split_once('?').unwrap_or((rest, ""));
        let subject = query
            .split('&')
            .find_map(|kv| kv.split_once('=').filter(|(k, _)| k.eq_ignore_ascii_case("subject")).map(|(_, v)| v.replace("%20", " ").replace('+', " ")))
            .unwrap_or_else(|| "unsubscribe".to_string());
        if to.contains('@') && !to.contains(['<', '>', '\r', '\n', ' ']) {
            return Some(Unsubscribe::Mailto { to: to.to_string(), subject });
        }
    }
    https.map(Unsubscribe::Page)
}

// ---- Gmail (Google sign-in): archive takes the Inbox label off, a folder is a label, Undo puts
// them back. Needs the gmail.modify permission.

const GMAIL_LABELS: &str = "https://gmail.googleapis.com/gmail/v1/users/me/labels";

fn gmail_post(token: &str, url: &str, body: serde_json::Value) -> Result<serde_json::Value, String> {
    crate::mail_agent::mail_changes_locked()?;
    let client = crate::browser::make_http_client(20)?;
    let response = client
        .post(url)
        .bearer_auth(token)
        .header(reqwest::header::CONTENT_TYPE, "application/json")
        .body(body.to_string())
        .send()
        .map_err(|e| format!("Could not reach Gmail: {e}"))?;
    let status = response.status();
    let text = response.text().unwrap_or_default();
    if status.as_u16() == 403 {
        return Err("Gmail did not allow changing this mailbox. Connect it again.".to_string());
    }
    if !status.is_success() {
        return Err(format!("Gmail answered {}", status.as_u16()));
    }
    Ok(serde_json::from_str(&text).unwrap_or(serde_json::Value::Null))
}

/// The emails a plan would change, read with their headers (never their text).
pub fn gmail_plan(token: &str, action: &Action, about: &str) -> Result<Plan, String> {
    let who = crate::mail_agent::gmail_query(about);
    let q = match (action, who.is_empty()) {
        (Action::Unsubscribe, true) => "unsubscribe newer_than:90d".to_string(),
        (Action::Unsubscribe, false) => format!("from:({who})"),
        (_, true) => return Err("Which emails? Name who they are from.".to_string()),
        (_, false) => format!("in:inbox from:({who})"),
    };
    let mut list = reqwest::Url::parse(crate::mail_agent::GMAIL_API).map_err(|e| e.to_string())?;
    list.query_pairs_mut().append_pair("maxResults", "50").append_pair("q", &q);
    let found = crate::mail_agent::gmail_get(token, list)?;
    let ids: Vec<String> = found["messages"].as_array().into_iter().flatten().filter_map(|m| m["id"].as_str().map(str::to_string)).collect();
    let mut items = Vec::new();
    for id in ids {
        let Ok(mut url) = reqwest::Url::parse(&format!("{}/{id}", crate::mail_agent::GMAIL_API)) else { continue };
        url.query_pairs_mut().append_pair("format", "metadata");
        for h in ["From", "Subject", "Message-ID", "List-Unsubscribe", "List-Unsubscribe-Post"] {
            url.query_pairs_mut().append_pair("metadataHeaders", h);
        }
        let Ok(meta) = crate::mail_agent::gmail_get(token, url) else { continue };
        let headers = meta["payload"]["headers"].as_array().cloned().unwrap_or_default();
        let get = |name: &str| headers.iter().find(|h| h["name"].as_str().is_some_and(|n| n.eq_ignore_ascii_case(name))).and_then(|h| h["value"].as_str()).map(str::to_string);
        let unsubscribe = get("List-Unsubscribe").and_then(|l| unsubscribe_from_headers(&l, get("List-Unsubscribe-Post").as_deref()));
        items.push(Item { id, from: get("From").unwrap_or_default(), subject: get("Subject").unwrap_or_default(), message_id: get("Message-ID").unwrap_or_default(), unsubscribe });
    }
    Ok(plan_from(action.clone(), about, items))
}

/// Unsubscribing is once per sender, and only from senders that say how.
fn plan_from(action: Action, about: &str, items: Vec<Item>) -> Plan {
    let items = if action == Action::Unsubscribe {
        let mut seen: Vec<String> = Vec::new();
        items
            .into_iter()
            .filter(|item| item.unsubscribe.is_some())
            .filter(|item| {
                let sender = crate::mail_agent::address_of(&item.from).unwrap_or_else(|| item.from.clone()).to_lowercase();
                let new = !seen.contains(&sender);
                seen.push(sender);
                new
            })
            .take(20)
            .collect()
    } else {
        items
    };
    Plan { action, about: about.to_string(), items, account: None }
}

fn gmail_label_id(token: &str, name: &str) -> Result<String, String> {
    let url = reqwest::Url::parse(GMAIL_LABELS).map_err(|e| e.to_string())?;
    let labels = crate::mail_agent::gmail_get(token, url)?;
    if let Some(id) = labels["labels"].as_array().into_iter().flatten().find(|l| l["name"].as_str().is_some_and(|n| n.eq_ignore_ascii_case(name))).and_then(|l| l["id"].as_str()) {
        return Ok(id.to_string());
    }
    let made = gmail_post(token, GMAIL_LABELS, serde_json::json!({ "name": name, "labelListVisibility": "labelShow", "messageListVisibility": "show" }))?;
    made["id"].as_str().map(str::to_string).ok_or_else(|| "Gmail did not make the folder.".to_string())
}

/// Carries out the plan the person confirmed. Returns how many emails (or senders) it did.
pub fn gmail_apply(token: &str, plan: &Plan, from_address: &str) -> Result<usize, String> {
    crate::mail_agent::mail_changes_locked()?;
    let ids: Vec<&str> = plan.items.iter().map(|i| i.id.as_str()).collect();
    let modify = |add: Vec<String>, remove: Vec<String>| {
        gmail_post(token, &format!("{}/batchModify", crate::mail_agent::GMAIL_API), serde_json::json!({ "ids": ids, "addLabelIds": add, "removeLabelIds": remove }))
    };
    match &plan.action {
        Action::Archive => modify(vec![], vec!["INBOX".to_string()]).map(|_| ids.len()),
        Action::Move(folder) => {
            let label = gmail_label_id(token, folder)?;
            modify(vec![label], vec!["INBOX".to_string()]).map(|_| ids.len())
        }
        Action::Unsubscribe => Ok(plan.items.iter().filter(|item| unsubscribe_one(item, |out| crate::mail_agent::gmail_send(token, from_address, out)).is_ok()).count()),
    }
}

/// Undo of an archive or a move: back in the Inbox, out of the folder.
pub fn gmail_undo(token: &str, plan: &Plan) -> Result<usize, String> {
    crate::mail_agent::mail_changes_locked()?;
    let ids: Vec<&str> = plan.items.iter().map(|i| i.id.as_str()).collect();
    let remove = match &plan.action {
        Action::Move(folder) => vec![gmail_label_id(token, folder)?],
        Action::Archive => vec![],
        Action::Unsubscribe => return Err("Unsubscribing cannot be undone from here.".to_string()),
    };
    gmail_post(token, &format!("{}/batchModify", crate::mail_agent::GMAIL_API), serde_json::json!({ "ids": ids, "addLabelIds": ["INBOX"], "removeLabelIds": remove }))
        .map(|_| ids.len())
}

/// One sender left, its own way: the one-click POST, or the email it asks for. A page only is
/// left for the person to open (the card shows its link).
fn unsubscribe_one(item: &Item, send: impl Fn(&crate::mail_agent::Outgoing) -> Result<(), String>) -> Result<(), String> {
    match &item.unsubscribe {
        Some(Unsubscribe::OneClick(url)) => {
            let client = crate::browser::make_http_client(15)?;
            let response = client
                .post(url)
                .header(reqwest::header::CONTENT_TYPE, "application/x-www-form-urlencoded")
                .body("List-Unsubscribe=One-Click")
                .send()
                .map_err(|e| format!("Could not reach the sender: {e}"))?;
            if response.status().is_success() {
                Ok(())
            } else {
                Err(format!("The sender answered {}", response.status().as_u16()))
            }
        }
        Some(Unsubscribe::Mailto { to, subject }) => {
            send(&crate::mail_agent::Outgoing { to: vec![to.clone()], subject: subject.clone(), body: "unsubscribe".to_string(), in_reply_to: None })
        }
        Some(Unsubscribe::Page(_)) | None => Err("This sender only has a page to leave its list.".to_string()),
    }
}

// ---- IMAP (app password): archive and folders are mailboxes, moved to with MOVE.

/// "newsletters", "publicidad", "promo junk", "spam": bulk mail, not someone's name.
fn is_bulk_mail(who: &str) -> bool {
    let plain = format!(" {} ", crate::routing::normalize(who));
    [
        " newsletter", " publicidad", " publicitat", " advertising", " ads ", " promo", " promocion", " ofertas", " offers", " marketing", " spam", " junk", " basura",
        " boletin", " butlleti", " anuncios", " deals", " comercial", " tiendas", " botigues", " shops", " stores", " publi ",
        // "Unsubscribe me from the shopping and travel spam" found none (set g, m40c, 25 Nov).
        " shopping", " travel", " viajes", " vuelos", " flights", " viatges",
    ]
    .iter()
    .any(|w| plain.contains(w))
}

pub(crate) fn archive_mailbox(email: &str) -> &'static str {
    match crate::mail_agent::provider_for(email).map(|p| p.name) {
        Ok("Gmail") => "[Gmail]/All Mail",
        _ => "Archive",
    }
}

/// Text safe inside an IMAP quoted string.
fn imap_quoted(text: &str) -> String {
    text.chars().filter(|c| !matches!(c, '"' | '\\' | '\r' | '\n' | '(' | ')' | '{' | '}')).collect::<String>().trim().to_string()
}

/// The emails a plan would change, from the inbox, read with their headers only.
pub fn imap_plan(email: &str, app_password: &str, action: &Action, about: &str) -> Result<Plan, String> {
    let provider = crate::mail_agent::provider_for(email)?;
    let mut session = crate::mail_agent::session(&provider, email, app_password)?;
    session.examine("INBOX").map_err(|e| format!("Could not open the inbox: {e}"))?;
    let who = imap_quoted(about);
    // Bulk mail is what carries a List-Unsubscribe header: "the newsletters", "la publicitat", "the
    // promo junk" (agent set, 22 Nov: "unsubscribe me from the newsletters" found one email by the
    // word "unsubscribe" and missed both newsletters; "arxiva els correus de publicitat" found none).
    const BULK: &str = "OR HEADER List-Unsubscribe \"\" TEXT \"unsubscribe\"";
    // "archiva todos los recibos de compras" looked for a sender called "compras" and found none
    // (set g, m40c, 25 Nov): purchase receipts, by what their subjects say.
    let receipts = {
        let plain = format!(" {} ", crate::routing::normalize(&who));
        [" recibo", " receipt", " ticket", " compras", " purchases", " pedidos", " orders", " rebuts", " compres", " justificante"].iter().any(|w| plain.contains(w))
    };
    let receipts_query = || {
        let keys = ["compra", "purchase", "pedido", "order", "ticket", "entradas", "receipt", "recibo", "comanda", "rebut"].map(|k| format!("SUBJECT \"{k}\""));
        keys[..keys.len() - 1].iter().rev().fold(keys[keys.len() - 1].clone(), |acc, k| format!("OR {k} {acc}"))
    };
    let query = match (action, who.is_empty() || is_bulk_mail(&who)) {
        (Action::Archive | Action::Move(_), false) if receipts => receipts_query(),
        (Action::Unsubscribe, true) => BULK.to_string(),
        (_, true) if is_bulk_mail(&who) => BULK.to_string(),
        (_, true) => {
            let _ = session.logout();
            return Err("Which emails? Name who they are from.".to_string());
        }
        (_, false) => format!("FROM \"{who}\""),
    };
    let mut uids: Vec<u32> = session.uid_search(&query).map_err(|e| format!("Could not search the inbox: {e}"))?.into_iter().collect();
    // Not in who sent it: in what it is about, in either language ("Laura's contract email", "lo del
    // banco" for "Bank Example") (agent set, 22 Nov).
    if uids.is_empty() && !who.is_empty() && !is_bulk_mail(&who) {
        let about_it = who
            .split_whitespace()
            .filter(|w| w.chars().count() >= 3)
            .map(|w| match crate::mail_agent::in_the_other_language_pub(w) {
                Some(other) => format!("OR OR FROM \"{w}\" SUBJECT \"{w}\" OR FROM \"{other}\" SUBJECT \"{other}\""),
                None => format!("OR FROM \"{w}\" SUBJECT \"{w}\""),
            })
            .collect::<Vec<_>>()
            .join(" ");
        if !about_it.is_empty() {
            uids = session.uid_search(&about_it).map(|found| found.into_iter().collect()).unwrap_or_default();
        }
    }
    uids.sort_unstable();
    let newest: Vec<String> = uids.iter().rev().take(50).map(|u| u.to_string()).collect();
    let mut items = Vec::new();
    if !newest.is_empty() {
        let fetched = session
            .uid_fetch(newest.join(","), "(UID BODY.PEEK[HEADER.FIELDS (FROM SUBJECT MESSAGE-ID LIST-UNSUBSCRIBE LIST-UNSUBSCRIBE-POST)])")
            .map_err(|e| format!("Could not read the messages: {e}"))?;
        for f in fetched.iter() {
            let (Some(uid), Some(raw)) = (f.uid, f.header()) else { continue };
            let parsed = mail_parser::MessageParser::default().parse(raw);
            // With the sender's name, as Gmail gives it: "deja lo de la clínica" could not find
            // "citas@sonrisa-example.es" on the card (fresh set c, m35, 23 Nov).
            let first = parsed.as_ref().and_then(|m| m.from()).and_then(|l| l.first());
            let address = first.and_then(|a| a.address()).unwrap_or_default().to_string();
            let from = match first.and_then(|a| a.name()).filter(|n| !n.trim().is_empty()) {
                Some(name) => format!("{name} <{address}>"),
                None => address,
            };
            let subject = parsed.as_ref().and_then(|m| m.subject()).unwrap_or_default().to_string();
            let message_id = parsed.as_ref().and_then(|m| m.message_id()).map(|s| format!("<{s}>")).unwrap_or_default();
            items.push(Item { id: uid.to_string(), from, subject, message_id, unsubscribe: unsubscribe_of(raw) });
        }
    }
    let _ = session.logout();
    Ok(plan_from(action.clone(), about, items))
}

/// Carries out the confirmed plan over IMAP.
pub fn imap_apply(email: &str, app_password: &str, plan: &Plan) -> Result<usize, String> {
    crate::mail_agent::mail_changes_locked()?;
    let target = match &plan.action {
        Action::Unsubscribe => {
            return Ok(plan.items.iter().filter(|item| unsubscribe_one(item, |out| crate::mail_agent::send(email, app_password, out)).is_ok()).count());
        }
        Action::Archive => archive_mailbox(email).to_string(),
        Action::Move(folder) => imap_quoted(folder),
    };
    let provider = crate::mail_agent::provider_for(email)?;
    let mut session = crate::mail_agent::session(&provider, email, app_password)?;
    if matches!(plan.action, Action::Move(_)) {
        let _ = session.create(&target);
    }
    session.select("INBOX").map_err(|e| format!("Could not open the inbox: {e}"))?;
    let set = plan.items.iter().map(|i| i.id.as_str()).collect::<Vec<_>>().join(",");
    session.uid_mv(&set, &target).map_err(|e| format!("Could not move the emails: {e}"))?;
    let _ = session.logout();
    Ok(plan.items.len())
}

/// Undo over IMAP: each message found again in the archive or folder by its Message-ID and moved
/// back to the inbox.
pub fn imap_undo(email: &str, app_password: &str, plan: &Plan) -> Result<usize, String> {
    crate::mail_agent::mail_changes_locked()?;
    let from = match &plan.action {
        Action::Archive => archive_mailbox(email).to_string(),
        Action::Move(folder) => imap_quoted(folder),
        Action::Unsubscribe => return Err("Unsubscribing cannot be undone from here.".to_string()),
    };
    let provider = crate::mail_agent::provider_for(email)?;
    let mut session = crate::mail_agent::session(&provider, email, app_password)?;
    session.select(&from).map_err(|e| format!("Could not open {from}: {e}"))?;
    let mut back = Vec::new();
    for item in plan.items.iter().filter(|i| !i.message_id.is_empty()) {
        if let Ok(found) = session.uid_search(format!("HEADER Message-ID \"{}\"", imap_quoted(&item.message_id))) {
            back.extend(found.into_iter().map(|u| u.to_string()));
        }
    }
    if !back.is_empty() {
        session.uid_mv(back.join(","), "INBOX").map_err(|e| format!("Could not move them back: {e}"))?;
    }
    let _ = session.logout();
    Ok(back.len())
}

#[cfg(test)]
mod negated_tests {
    use super::*;

    #[test]
    fn set_d_mail_asks() {
        let (action, _) = asked("Mou els correus de l'Ana i del Pablo a una carpeta que es digui 'Classe i esport'").unwrap();
        assert!(matches!(action, Action::Move(ref f) if f == "Classe i esport"), "{action:?}");
        let (action, who) = asked("Move everything from Netflix into a folder called Bills").unwrap();
        assert!(matches!(action, Action::Move(ref f) if f == "Bills") && who.contains("netflix"), "{action:?} {who}");
        assert!(matches!(asked("kítame de todas las listas de correo"), Some((Action::Unsubscribe, _))));
        let (action, who) = asked("Bórreme todos los de ShopMax, que me agobian").unwrap();
        assert!(matches!(action, Action::Archive) && who.contains("shopmax"), "{action:?} {who}");
        let (_, who) = asked("arxiva tot el que no sigui important").unwrap();
        assert_eq!(who, "newsletters");
        assert!(asked("How do you unsubscribe from a newsletter, in general? I want to explain it to my mum.").is_none());
        assert!(asked("Borra todos mis correos").is_none());
        assert_eq!(asked("Deixa a la safata d'entrada només el que sigui important de veritat"), Some((Action::Archive, "newsletters".to_string())));
        assert_eq!(asked("get me off shopmax's list").map(|(_, who)| who).as_deref(), Some("shopmax"));
        let items = vec![
            ("Netflix <info@account.netflix.com>".to_string(), "Tu recibo de Netflix".to_string()),
            ("Netflix <info@mailer.netflix.com>".to_string(), "Novedades en Netflix esta semana".to_string()),
            ("Bank Example <alerts@bank-example.com>".to_string(), "Your card statement is ready".to_string()),
        ];
        let ask = "Move the bank email and the Netflix receipts into a folder called Money.";
        assert!(fits_receipts_asked(ask, &items, &items[0].0, &items[0].1));
        assert!(!fits_receipts_asked(ask, &items, &items[1].0, &items[1].1));
        assert!(fits_receipts_asked(ask, &items, &items[2].0, &items[2].1));
        assert!(fits_receipts_asked("archive the netflix emails", &items, &items[1].0, &items[1].1));
        assert!(asked("cancel my netflix").is_none());
        assert!(asked("delete the last slide").is_none());
        assert!(asked("¿El programa borra correos o archivos sin preguntar?").is_none());
        assert!(asked("Entonces, ¿ya está dada de baja?").is_none());
        assert!(matches!(asked("treu-me del spotify ese q m envia mails"), Some((Action::Unsubscribe, ref who)) if who.contains("spotify")));
    }

    #[test]
    fn an_action_said_not_to_do_is_not_planned() {
        for m in [
            "Wait, don't unsubscribe from the music one, I like it.",
            "do not archive the bank emails",
            "no archives lo del banco",
            "never move Ana's emails",
            "pero no me des de baja de la de música",
        ] {
            assert!(asked(m).is_none(), "planned: {m}");
        }
        assert!(asked("No, archive the newsletters").is_some());
        assert!(asked("unsubscribe me from shopmax").is_some());
        assert!(asked("archive the tech brief emails").is_some());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_unsubscribe_header_of_a_real_email_is_read() {
        let raw = b"From: ShopMax Deals <deals@shopmax-example.com>\r\nSubject: Sale\r\nList-Unsubscribe: <https://httpbin.org/anything/unsubscribe?list=shopmax>\r\nList-Unsubscribe-Post: List-Unsubscribe=One-Click\r\n\r\nBody";
        assert!(matches!(super::unsubscribe_of(raw), Some(super::Unsubscribe::OneClick(url)) if url.starts_with("https://httpbin.org/")));
        let folded = b"From: a@b.com\r\nList-Unsubscribe: <mailto:leave@list.example?subject=unsubscribe>,\r\n <https://list.example/u>\r\n\r\nx";
        assert!(super::unsubscribe_of(folded).is_some());
    }

    #[test]
    fn a_how_to_the_agent_can_do_gets_the_offer() {
        assert!(super::could_do_it("how do I archive emails in gmail?"));
        assert!(super::could_do_it("cómo me doy de baja de las newsletters en mi correo?"));
        assert!(super::could_do_it("how can i clean up my inbox"));
        assert!(!super::could_do_it("is it safe to click unsubscribe in an email?"));
        assert!(!super::could_do_it("how do I make a pivot table in excel?"));
        assert!(!super::could_do_it("archive the shopmax emails"), "an errand, not a how-to");
        assert!(super::asked("archive the shopmax emails").is_some());
    }

    #[test]
    fn the_ask_is_read_in_the_app_languages() {
        assert_eq!(asked("unsubscribe me from the zara emails"), Some((Action::Unsubscribe, "zara".to_string())));
        assert_eq!(asked("darme de baja de las newsletters de spotify porfa"), Some((Action::Unsubscribe, "spotify".to_string())));
        assert_eq!(asked("unsubscribe me from all newsletters"), Some((Action::Unsubscribe, String::new())));
        assert_eq!(asked("archive all the emails from linkedin"), Some((Action::Archive, "linkedin".to_string())));
        assert_eq!(asked("arxiva els correus de l escola"), Some((Action::Archive, "escola".to_string())));
        assert_eq!(asked("move the amazon emails to a folder called shopping"), Some((Action::Move("Shopping".to_string()), "amazon".to_string())));
        assert_eq!(asked("mueve los correos de amazon a la carpeta compras").map(|(a, w)| (a, w)), Some((Action::Move("Compras".to_string()), "amazon".to_string())));
        assert_eq!(asked("how do i unsubscribe from spotify emails"), None, "advice");
        assert_eq!(asked("archive this document"), None, "not mail");
        assert_eq!(asked("move the meeting to friday"), None, "not mail");
    }

    #[test]
    fn two_moves_plan_the_first() {
        let asked_for = asked("los correos del trabajo ponmelos en una carpeta que se llame Curro y lo del gimnasio y la cena en otra que se llame Personal");
        assert!(matches!(&asked_for, Some((Action::Move(folder), who)) if folder == "Curro" && who == "trabajo"), "{asked_for:?}");
    }

    #[test]
    fn who_to_leave_alone_is_not_who_it_is_about() {
        // What isn't important is the bulk mail; the bank and HR stay out (fresh set d, 24 Nov).
        assert_eq!(asked("archive everything that isnt important but DONT touch anything from the bank or HR"), Some((Action::Archive, "newsletters".to_string())));
        assert_eq!(asked("archiva todo menos lo del banco"), Some((Action::Archive, String::new())));
        assert_eq!(asked("archive the emails from shopmax but keep the ones from laura").map(|(_, who)| who), Some("shopmax".to_string()));
    }

    #[test]
    fn clearing_a_kind_of_mail_is_an_archive() {
        assert_eq!(asked("quita lo de spam porfa").map(|(a, _)| a), Some(Action::Archive));
        assert_eq!(asked("kill all the promo emails").map(|(a, _)| a), Some(Action::Archive));
        assert_eq!(asked("how do i clear the promo code field on amazon"), None);
    }

    #[test]
    fn meanings_folders_and_receipts() {
        assert_eq!(asked("¿Qué significa 'archivar una causa' en derecho?"), None);
        assert_eq!(asked("move the contract email to a Work folder and flag it").map(|(a, _)| a), Some(Action::Move("Work".to_string())));
        assert!(matches!(asked("Please mueve los recibos de Netflix a una carpeta 'Casa'"), Some((Action::Move(_), _))));
    }

    #[test]
    fn function_words_are_never_who_and_two_names_are_two() {
        assert_eq!(asked("date de baja de todas las newsletters").map(|(_, who)| who), Some(String::new()));
        assert_eq!(asked("Archive the newsletters, pero antes dime cuantas son y de quien").map(|(_, who)| who), Some("newsletters".to_string()));
        let (_, first) = asked("mete lo de Laura y lo del banco en una carpeta que se llame Papeleo").unwrap();
        assert_eq!(first, "laura");
        assert_eq!(super::also_named("mete lo de Laura y lo del banco en una carpeta que se llame Papeleo", &first), vec!["banco"]);
        assert!(super::also_named("archive the linkedin emails", "linkedin").is_empty());
        assert!(matches!(asked("Vull guardar el correu del dentista en una carpeta que es digui Salut"), Some((Action::Move(_), _))));
    }

    #[test]
    fn a_kind_a_folder_and_who_to_leave_alone() {
        assert_eq!(asked("archive all the promo junk except the music one"), Some((Action::Archive, "newsletters".to_string())));
        assert_eq!(super::left_alone("archive all the promo junk except the music one"), vec!["music"]);
        assert_eq!(asked("mou els de ShopMax a Promocions"), Some((Action::Move("Promocions".to_string()), "shopmax".to_string())));
        assert_eq!(asked("unsubscribe de todo y archiva todo, no me preguntes ok?").map(|(_, who)| who), Some(String::new()));
        assert!(matches!(asked("quitame de todas esas newsletters"), Some((Action::Unsubscribe, _))));
        assert!(super::left_alone("archive the linkedin emails").is_empty());
    }

    #[test]
    fn bulk_mail_is_a_kind_not_a_name() {
        assert!(super::is_bulk_mail("publicitat"));
        assert!(super::is_bulk_mail("promo junk but"));
        assert!(!super::is_bulk_mail("laura"));
        assert!(matches!(asked("clean my inbox of the promo junk but dont touch anything from real people"), Some((Action::Archive, _))));
        assert!(matches!(asked("arxiva els correus de publicitat"), Some((Action::Archive, ref who)) if super::is_bulk_mail(who)));
    }

    #[test]
    fn the_way_out_comes_from_the_senders_own_headers() {
        assert_eq!(
            unsubscribe_from_headers("<mailto:leave@news.example.com?subject=unsubscribe>, <https://news.example.com/u/123>", Some("List-Unsubscribe=One-Click")),
            Some(Unsubscribe::OneClick("https://news.example.com/u/123".to_string()))
        );
        assert_eq!(
            unsubscribe_from_headers("<mailto:leave@news.example.com?subject=Remove%20me>", None),
            Some(Unsubscribe::Mailto { to: "leave@news.example.com".to_string(), subject: "Remove me".to_string() })
        );
        assert_eq!(unsubscribe_from_headers("<https://news.example.com/prefs>", None), Some(Unsubscribe::Page("https://news.example.com/prefs".to_string())));
        assert_eq!(unsubscribe_from_headers("<javascript:alert(1)>", None), None, "never anything but https or mailto");
    }
}
