//! What the person pays for every month, read from the receipts in their connected email, and
//! the way out of one (Hector, 21 Nov: "stop paying my netflix… cursor etc"). The app finds the
//! receipts, groups them by service and says what each costs and when it charges next; asked to
//! cancel one, it opens that service's own cancel page (or the store it is billed through) and the
//! person presses the last button themselves, as with WhatsApp's Enter: GreenCube never signs in
//! to their accounts or cancels anything for them. Code only: no engine reads or writes a number.

use crate::mail_agent::Mail;

/// What the person asked.
#[derive(Debug, Clone, PartialEq)]
pub enum Ask {
    /// "what subscriptions am I paying for", "cuánto pago al mes en suscripciones".
    List,
    /// "cancel my netflix", "stop paying for cursor". `open`: false for a how-to ("how do I
    /// cancel spotify"), which gets the page as a link without opening it.
    Cancel { name: String, open: bool },
    /// "how much do I pay Adobe a year and when does it renew", "y cursor cuanto me cobra": one
    /// service's price and next charge, from its receipts. Answered "I have no access to your
    /// account" (devil set, m32, 22 Nov).
    One { name: String },
}

/// A service people pay for every month: words that name it, its name, and its own page for
/// ending the plan (checked 21 Nov: each answers, most behind the service's sign-in).
struct Service {
    words: &'static [&'static str],
    name: &'static str,
    page: &'static str,
}

const SERVICES: &[Service] = &[
    Service { words: &["netflix"], name: "Netflix", page: "https://www.netflix.com/cancelplan" },
    Service { words: &["spotify"], name: "Spotify", page: "https://www.spotify.com/account/subscription/" },
    Service { words: &["disney"], name: "Disney+", page: "https://www.disneyplus.com/account/subscription" },
    Service { words: &["hbo", "hbo max", "de max"], name: "HBO Max", page: "https://www.hbomax.com/" },
    Service { words: &["icloud", "apple music", "apple tv", "apple one", "apple arcade"], name: "iCloud / Apple", page: "https://apps.apple.com/account/subscriptions" },
    Service { words: &["babbel"], name: "Babbel", page: "https://www.babbel.com/" },
    Service { words: &["discord nitro", "nitro"], name: "Discord Nitro", page: "https://discord.com/app" },
    Service { words: &["movistar plus"], name: "Movistar Plus+", page: "https://www.movistarplus.es/" },
    Service { words: &["ps plus", "playstation plus"], name: "PlayStation Plus", page: "https://www.playstation.com/" },
    Service { words: &["kindle unlimited"], name: "Kindle Unlimited", page: "https://www.amazon.com/kindle-dbs/ku/ku-central" },
    Service { words: &["nintendo switch online", "nintendo online", "switch online"], name: "Nintendo Switch Online", page: "https://accounts.nintendo.com/" },
    Service { words: &["tinder"], name: "Tinder", page: "https://tinder.com/" },
    Service { words: &["uber one"], name: "Uber One", page: "https://www.uber.com/" },
    Service { words: &["headspace"], name: "Headspace", page: "https://www.headspace.com/" },
    Service { words: &["calm app", "el calm", "la app de calm"], name: "Calm", page: "https://www.calm.com/" },
    Service { words: &["wallapop pro"], name: "Wallapop Pro", page: "https://es.wallapop.com/" },
    Service { words: &["glovo prime"], name: "Glovo Prime", page: "https://glovoapp.com/" },
    Service { words: &["coursera"], name: "Coursera", page: "https://www.coursera.org/" },
    Service { words: &["amazon prime", "prime video"], name: "Amazon Prime", page: "https://www.amazon.com/mc" },
    Service { words: &["youtube premium", "youtube music"], name: "YouTube Premium", page: "https://www.youtube.com/paid_memberships" },
    Service { words: &["chatgpt", "openai"], name: "ChatGPT", page: "https://chatgpt.com/#settings/Subscription" },
    Service { words: &["claude ai", "anthropic"], name: "Claude", page: "https://claude.ai/settings/billing" },
    Service { words: &["cursor"], name: "Cursor", page: "https://cursor.com/dashboard" },
    Service { words: &["github", "copilot"], name: "GitHub", page: "https://github.com/settings/billing" },
    Service { words: &["canva"], name: "Canva", page: "https://www.canva.com/settings/billing-and-teams" },
    Service { words: &["adobe", "creative cloud", "photoshop", "lightroom"], name: "Adobe", page: "https://account.adobe.com/plans" },
    Service { words: &["microsoft 365", "office 365", "game pass", "xbox"], name: "Microsoft", page: "https://account.microsoft.com/services" },
    Service { words: &["crunchyroll"], name: "Crunchyroll", page: "https://www.crunchyroll.com/account/membership" },
    Service { words: &["dazn"], name: "DAZN", page: "https://www.dazn.com/myaccount" },
    Service { words: &["google one"], name: "Google One", page: "https://one.google.com/settings" },
    Service { words: &["dropbox"], name: "Dropbox", page: "https://www.dropbox.com/account/plan" },
    Service { words: &["linkedin premium"], name: "LinkedIn Premium", page: "https://www.linkedin.com/premium/manage" },
    Service { words: &["patreon"], name: "Patreon", page: "https://www.patreon.com/settings/memberships" },
    Service { words: &["twitch"], name: "Twitch", page: "https://www.twitch.tv/subscriptions" },
    Service { words: &["deezer"], name: "Deezer", page: "https://www.deezer.com/account/subscription" },
    Service { words: &["nordvpn"], name: "NordVPN", page: "https://my.nordaccount.com/" },
    Service { words: &["grammarly"], name: "Grammarly", page: "https://account.grammarly.com/subscription" },
    Service { words: &["midjourney"], name: "Midjourney", page: "https://www.midjourney.com/account" },
    Service { words: &["audible"], name: "Audible", page: "https://www.audible.com/account/overview" },
    Service { words: &["duolingo"], name: "Duolingo", page: "https://www.duolingo.com/settings/subscription" },
    Service { words: &["strava"], name: "Strava", page: "https://www.strava.com/account" },
    Service { words: &["notion"], name: "Notion", page: "https://www.notion.so/" },
    Service { words: &["filmin"], name: "Filmin", page: "https://www.filmin.es/" },
];

/// Stores that bill for other services: a subscription bought there is ended there.
const STORES: &[(&[&str], &str, &str)] = &[
    (&["apple"], "Apple", "https://apps.apple.com/account/subscriptions"),
    (&["google play", "googleplay"], "Google Play", "https://play.google.com/store/account/subscriptions"),
    (&["paypal"], "PayPal", "https://www.paypal.com/myaccount/autopay/"),
];

fn padded(text: &str) -> String {
    format!(" {} ", crate::routing::normalize(text))
}

fn service_in(plain: &str) -> Option<&'static Service> {
    SERVICES.iter().find(|s| s.words.iter().any(|w| plain.contains(&format!(" {w} ")) || plain.contains(&format!(" {w}s ")) || plain.contains(&format!(" {w}com "))))
}

/// A service people pay for is named, with no word for mail: "date de baja de spotify" is the
/// plan, "date de baja de las newsletters de spotify" its emails (see `mail_actions::asked`).
pub fn names_a_paid_service(message: &str) -> bool {
    service_in(&padded(message)).is_some()
}

/// Words about the mail a service sends (its newsletters, offers): the mail agent's, not the plan.
const NEWSLETTERISH: &[&str] = &[
    " newsletter", " boletin", " butlleti", " mailing", " promo", " ofertas", " offers", " spam", " notificac", " notification", " recomendaciones", " recommendations",
    " emails de", " emails from", " correos de", " mails de", " the emails", " los correos", " those emails", " email from", " correo de", " me llegan", " me mandan",
    " keeps sending", " sends me", " me envian", " dejame de llegar", " dejen de llegar", " em arriben", " correus de", " emails", " email ", " mails", " correos",
    " correus",
];

/// Not about a plan they pay for: a show, a price, advice, code, writing, a device.
const NOT: &[&str] = &[
    " show ", " shows ", " serie ", " series ", " season ", " temporada", " pelicula", " movie", " film ", " should i ", " worth ", " vale la pena", " merece la pena",
    " deberia ", " val la pena", " cuanto cuesta", " how much is ", " how much does ", " price of ", " precio de ", " preu de ", " quant costa", " why ", " por que ",
    " per que ", " cancelled ", " cancelaron ", " cancelo la ", " slides", " presentation", " ppt", " essay", " redaccion", " business", " startup", " stripe", " api ",
    " code ", " codigo", " database", " schema", " columns", " supabase", " sql", " prisma", " react", " component", " implement", " website", " pagina web", " my app ",
    " mi app ", " la meva app ", " escribe", " write ", " write me", " redacta", " draft", " directo", " stream ", " live ", " en vivo", " en directe", " excel", " formula", " spreadsheet", " hoja de calculo", " asignatura", " assignatura",
    " modelo de suscripcion", " subscription model", " trabajo de", " treball de", " economia", " subtitul", " de la tele", " de la tv", " del movil", " del portatil", " perfil", " profile",
    " anuncios", " tiene el ", " has the ", " diferencia", " difference", " vs ", " volumen", " volume", " autoplay", " brillo",
    // A lesson, not their receipts: "explain the subscription economy for my econ homework" listed their
    // subscriptions (fresh set d, m36, 24 Nov).
    " economy", " economic", " explain", " explica", " homework", " deberes", " deures", " tarea ", " palabras", " paraules", " 150 words", " words ", " essay", " concept",
    " concepto", " theory", " teoria", " class ", " clase ", " classe ", " econ ",
];

/// Ending it, said outright: the page opens.
const CANCEL: &[&str] = &[
    " cancel", " quita", " quite ", " quitar", " fuera", " kill ", " drop ", " get rid", " de baja", " baja de", " de baixa", " baixa de", " unsub", " stop ", " deja de cobrar", " para de cobrar", " deixa de cobrar", " deixeu de cobrar",
    " dejar de pagar", " deja de pagar", " dejo de pagar", " no quiero pagar", " no quiero seguir pagando", " desuscrib", " end my ", " terminate", " annul", " kundig",
    " disdire", " kansel", " canselar", " kancelar", " stop paying", " want out", " close my", " treu", " treure", " renovacion automatica", " renovacio automatica", " auto renew", " autorenew", " no quiero seguir",
];

/// Ending it, only implied ("ya no uso cursor"): the page is offered, not opened.
const IMPLIED: &[&str] = &[" ya no uso", " ya no lo uso", " ya no la uso", " no lo quiero", " ya no lo quiero", " no lo vemos", " no la uso", " i dont use", " i don t use", " never use"];

/// Stopping a payment, whatever it is for: "deja de pagar el babbel", "date de baja del gimnasio".
const PAY_STOP: &[&str] = &[
    " dejar de pagar ", " deja de pagar ", " dejo de pagar ", " stop paying for ", " stop paying ", " dar de baja ", " darme de baja ", " dame de baja ", " date de baja ",
    " doy de baja ", " deja de cobrarme ", " donar de baixa ", " donar me de baixa ", " deixa de cobrar me ", " deixa de cobrarme ", " deixeu de cobrar me ", " deixar de pagar ", " no quiero seguir pagando ", " no quiero pagar mas ",
    " want out of ", " i want out of ", " dona m de baixa ", " donam de baixa ",
];

const SUBSCRIPTION: &[&str] = &[" subscription", " suscripcion", " subscripcio", " suscripcio", " abonnement", " abbonament", " membership", " membresia", " gimnasio", " gimnas", " gym ", " cuota", " que pago cada mes", " que pago al mes", " i pay for monthly"];

pub fn asked(message: &str) -> Option<Ask> {
    if message.contains("<file name=\"") {
        return None;
    }
    let plain = padded(message);
    // Their own one, pointed at: "El Cursor ese, how much is it en euros?" is the plan they pay, not a
    // shop price; it got an invented €1,099 iPad (Qwen, fresh set d, m36, 24 Nov).
    let theirs = service_in(&plain).is_some()
        && [" ese ", " esa ", " my ", " mi ", " that ", " aquest ", " aquell ", " en euros", " in euros", " el meu ", " la meva "].iter().any(|w| plain.contains(w));
    if (NOT.iter().any(|n| plain.contains(n)) || crate::app_howto::in_general(message)) && !theirs {
        return None;
    }
    let how = [" how do i ", " how can i ", " how to ", " como ", " com puc ", " com es ", " comment ", " come "].iter().any(|h| plain.contains(h));
    let about_its_mail = NEWSLETTERISH.iter().any(|m| plain.contains(m));
    let said = CANCEL.iter().any(|c| plain.contains(c))
        || [" baja ", " baixa "].iter().any(|b| plain.starts_with(b) || plain.ends_with(b));
    let implied = IMPLIED.iter().any(|c| plain.contains(c));
    if let Some(service) = service_in(&plain) {
        // A question about it, not an order: "sigo pagando disney o ya lo cancelé?", "spotify me ha
        // cobrado dos veces?" opened the cancel page (fresh set, m33, 23 Nov). Its receipts answer.
        const STATUS: &[&str] = &[
            " sigo pagando", " sigo pagandolo", " todavia pago", " aun pago", " ya lo cancele", " ya la cancele", " lo cancele", " la cancele", " lo he cancelado", " ya cancele",
            " still paying", " still pay ", " am i paying", " did i cancel", " have i cancelled", " have i canceled", " already cancel", " still subscribed", " segueixo pagant",
            // "Encara estic pagant el Disney+?" got "a language I do not recognize" (fresh set f, m38, 24 Nov).
            " estic pagant", " encara pago", " encara pagues", " encara pagam", " pago encara", " encara el pago", " encara la pago",
            " encara pago", " ja el vaig cancel", " ja la vaig cancel", " ja ho vaig cancel", " cobrado dos veces", " cobrado doble", " charged twice", " charged me twice",
            " double charge", " cobrat dues vegades", " me cobra dos", " me ha cobrado", " charged me", " cobrado de mas",
        ];
        if !about_its_mail && STATUS.iter().any(|w| plain.contains(w)) {
            return Some(Ask::One { name: service.name.to_string() });
        }
        if (said || implied) && !about_its_mail {
            return Some(Ask::Cancel { name: service.name.to_string(), open: said && !how });
        }
        const WHAT_IT_COSTS: &[&str] = &[
            " how much", " cuanto", " quant ", " price", " precio", " preu ", " cobra", " charge", " pay ", " pago ", " pagas ", " renew", " renueva", " renova", " proximo cobro",
            " next charge", " next payment", " seguent cobrament", " cuesta", " costs", " cost me", " em costa", " me cuesta",
        ];
        if !about_its_mail && !how && WHAT_IT_COSTS.iter().any(|w| plain.contains(w)) {
            return Some(Ask::One { name: service.name.to_string() });
        }
    } else if !about_its_mail {
        if let Some(stop) = PAY_STOP.iter().find(|p| plain.contains(*p)) {
            return Some(match name_after(&plain, stop) {
                Some(name) => Ask::Cancel { name, open: !how },
                None => Ask::List,
            });
        }
        if said {
            if let Some(word) = SUBSCRIPTION.iter().find(|s| plain.contains(*s)) {
                return Some(match name_after(&plain, word) {
                    Some(name) => Ask::Cancel { name, open: !how },
                    None => Ask::List,
                });
            }
        }
    }
    lists(&plain).then_some(Ask::List)
}

/// "cancel the second one", "la última fuera": a row of the list the app showed just before (its
/// first column is the service). Cube said "I have opened the cancellation page for Gymbox" with
/// nothing opened (fresh set, m33, 23 Nov). None when it is not that, or there is no such row.
/// The rows of the list the app wrote (a markdown table, "| Netflix | €12.99/month | ... | Apple |"),
/// each as its cells. Tab-separated lines are read too. Empty when the answer has no such list.
/// The first parsers read tabs only, so "cancel the second one" and "which is the most expensive"
/// never found the list on screen (fresh set c, m35, 23 Nov).
pub fn table_rows(last_answer: &str) -> Vec<Vec<String>> {
    let cells = |line: &str| -> Vec<String> {
        if line.contains('|') {
            line.trim().trim_matches('|').split('|').map(|c| c.trim().trim_matches('*').trim().to_string()).collect()
        } else {
            line.split('\t').map(|c| c.trim().to_string()).collect()
        }
    };
    let mut rows = Vec::new();
    let mut in_table = false;
    for line in last_answer.lines() {
        let row = cells(line);
        let first = row.first().map(String::as_str).unwrap_or("");
        if !in_table {
            in_table = ["Service", "Servicio", "Servei"].contains(&first) && row.len() >= 3;
            continue;
        }
        if line.trim().is_empty() || !(line.contains('|') || line.contains('\t')) {
            break;
        }
        if first.chars().all(|c| c == '-' || c == ':') {
            continue;
        }
        rows.push(row);
    }
    rows
}

/// A price cell ("€143.88/year", "39,90 €/mes", "$20.00/month") as (amount, currency, yearly).
fn price_of(cell: &str) -> Option<(f64, &'static str, bool)> {
    let digits: String = cell.chars().filter(|c| c.is_ascii_digit() || *c == ',' || *c == '.').collect::<String>().replace(',', ".");
    let amount = digits.trim_matches('.').parse::<f64>().ok()?;
    let currency = if cell.contains('$') { "$" } else if cell.contains('£') { "£" } else { "€" };
    let yearly = ["year", "año", "any"].iter().any(|y| cell.contains(y));
    Some((amount, currency, yearly))
}

/// "how much do I spend a year on all this", "i a l'any?": the yearly total of the list on screen,
/// per currency (a monthly price counted twelve times). Asked after the list, it got "what does 'all
/// this' refer to?" (fresh set c, m35, 23 Nov).
pub fn yearly_total_from(message: &str, last_answer: &str, lang: &str) -> Option<String> {
    let plain = padded(message);
    let year = [" a year", " per year", " al ano", " al año", " a l any", " l any", " anual", " yearly", " in a year", " en un ano", " cada ano", " cada any"].iter().any(|w| plain.contains(w));
    if !year || plain.split_whitespace().count() > 14 {
        return None;
    }
    let rows = table_rows(last_answer);
    if rows.len() < 2 {
        return None;
    }
    let mut sums: Vec<(&'static str, f64)> = Vec::new();
    for row in &rows {
        let Some((amount, currency, yearly)) = row.get(1).and_then(|c| price_of(c)) else { continue };
        let per_year = if yearly { amount } else { amount * 12.0 };
        match sums.iter_mut().find(|(c, _)| *c == currency) {
            Some((_, sum)) => *sum += per_year,
            None => sums.push((currency, per_year)),
        }
    }
    if sums.is_empty() {
        return None;
    }
    let total = sums
        .iter()
        .map(|(c, sum)| if lang == "en" { format!("{c}{sum:.2}") } else { format!("{} {c}", format!("{sum:.2}").replace('.', ",")) })
        .collect::<Vec<_>>()
        .join(" + ");
    Some(pick(
        lang,
        format!("About {total} a year for these {} subscriptions (each monthly price counted twelve times, the yearly one once).", rows.len()),
        format!("Unos {total} al año por estas {} suscripciones (cada precio mensual contado doce veces, el anual una vez).", rows.len()),
        format!("Uns {total} l'any per aquestes {} subscripcions (cada preu mensual comptat dotze vegades, l'anual una vegada).", rows.len()),
    ))
}

pub fn ordinal_cancel(message: &str, last_answer: &str) -> Option<Ask> {
    let plain = padded(message);
    if plain.split_whitespace().count() > 8 {
        return None;
    }
    let said = CANCEL.iter().any(|c| plain.contains(c)) || PAY_STOP.iter().any(|c| plain.contains(c));
    if !said {
        return None;
    }
    let table = table_rows(last_answer);
    let rows: Vec<String> = table.iter().filter_map(|row| row.first().cloned()).filter(|s| !s.is_empty()).collect();
    // "cancel the one billed through Apple": the row whose last cell is that store.
    if let Some(row) = table.iter().find(|row| row.last().is_some_and(|via| {
        let via = crate::routing::normalize(via);
        via.len() >= 3 && plain.contains(&format!(" {via}")) && row.first().is_some_and(|name| crate::routing::normalize(name) != via)
    })) {
        return Some(Ask::Cancel { name: row[0].clone(), open: true });
    }
    if rows.is_empty() {
        return None;
    }
    const AT: &[(&[&str], usize)] = &[
        (&[" first ", " 1st ", " primera ", " primer ", " primero ", " primeres "], 0),
        (&[" second ", " 2nd ", " segunda ", " segundo ", " segon ", " segona "], 1),
        (&[" third ", " 3rd ", " tercera ", " tercer ", " tercero "], 2),
        (&[" fourth ", " 4th ", " cuarta ", " cuarto ", " quarta ", " quart "], 3),
        (&[" fifth ", " 5th ", " quinta ", " quinto ", " cinquena ", " cinque "], 4),
    ];
    let index = if [" last ", " ultima ", " ultimo ", " darrera ", " darrer "].iter().any(|w| plain.contains(w)) {
        Some(rows.len() - 1)
    } else {
        AT.iter().find(|(words, _)| words.iter().any(|w| plain.contains(w))).map(|(_, i)| *i)
    }?;
    let name = rows.get(index)?.clone();
    Some(Ask::Cancel { name, open: true })
}

/// "y netflix?", "and spotify?" right after an answer about receipts: that service's own line. None
/// when the answer before was not about subscriptions or no service is named.
/// "Then kindly open the page to cancel it" after "What is this Gymbox charge?" and its table: the
/// service the question before named. The engine promised to open a page it does not know (fresh set
/// e, m37, 24 Nov); the cancel path says honestly when no page is known.
pub fn pronoun_cancel(message: &str, last_question: &str, last_answer: &str) -> Option<Ask> {
    let plain = padded(message);
    if plain.split_whitespace().count() > 10 || service_in(&plain).is_some() {
        return None;
    }
    let said = CANCEL.iter().any(|c| plain.contains(c)) || PAY_STOP.iter().any(|c| plain.contains(c));
    let pointed = [" it ", " it.", " this one", " that one", " lo ", " la ", " cancelalo", " cancelala", " cancelarlo", " cancelarla", " ese ", " esa ", " aquest ", " aquesta ", " aixo "]
        .iter()
        .any(|w| plain.contains(w) || format!("{plain} ").contains(w));
    if !said || !pointed {
        return None;
    }
    // The row of the table the question before named, by its first word ("Gymbox" of "Gymbox Alicante").
    let before = padded(last_question);
    table_rows(last_answer)
        .iter()
        .filter_map(|row| row.first().cloned())
        .find(|name| {
            let first = crate::routing::normalize(name).split_whitespace().next().unwrap_or("").to_string();
            first.chars().count() >= 4 && before.contains(&format!(" {first}"))
        })
        .map(|name| Ask::Cancel { name, open: true })
}

pub fn one_more(message: &str, last_answer: &str) -> Option<Ask> {
    let plain = padded(message);
    if plain.split_whitespace().count() > 6 {
        return None;
    }
    let after_receipts = ["receipt", "recibo", "rebut", "charge", "cobro", "cobrament"].iter().any(|w| last_answer.to_lowercase().contains(w));
    if !after_receipts {
        return None;
    }
    let service = service_in(&plain)?;
    Some(Ask::One { name: service.name.to_string() })
}

/// "which of those could I ditch and save the most?" under the list: the one that costs most a
/// month, worked out from the list itself (a yearly price counted a twelfth a month). Cube said
/// "ditch Adobe, €143.88 a year" over Gymbox at €39.90 a month (fresh set b, m34, 23 Nov).
pub fn costliest_from(message: &str, last_answer: &str, lang: &str) -> Option<String> {
    let plain = padded(message);
    let asks = [
        " save the most", " most expensive", " costs the most", " cost the most", " biggest", " mas cara", " mas caro", " ahorrar mas", " ahorro mas", " estalviar mes",
        " mes cara", " mes car", " la que mas", " which should i cancel", " cual quito", " cual cancelo", " quina trec", " ditch",
    ]
    .iter()
    .any(|w| plain.contains(w));
    if !asks {
        return None;
    }
    let mut rows: Vec<(String, f64, String)> = Vec::new();
    for row in table_rows(last_answer) {
        let (Some(name), Some(price)) = (row.first(), row.get(1)) else { continue };
        let Some((amount, _, yearly)) = price_of(price) else { continue };
        rows.push((name.clone(), if yearly { amount / 12.0 } else { amount }, price.clone()));
    }
    if rows.len() < 2 {
        return None;
    }
    rows.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    let (top, second) = (&rows[0], &rows[1]);
    Some(pick(
        lang,
        format!("{} costs you the most each month ({}), so it saves the most. Next is {} ({}). Say \"cancel {}\" and I'll open its page; you press the last button.", top.0, top.2, second.0, second.2, top.0),
        format!("{} es lo que más te cuesta al mes ({}), así que es lo que más ahorra. Después va {} ({}). Di «cancela {}» y abro su página; el último botón lo pulsas tú.", top.0, top.2, second.0, second.2, top.0),
        format!("{} és el que més et costa al mes ({}), així que és el que més estalvia. Després va {} ({}). Digues «cancel·la {}» i n'obro la pàgina; l'últim botó el prems tu.", top.0, top.2, second.0, second.2, top.0),
    ))
}

/// "q me cobran cada mes", "list my subs", "tengo algo de pago que no use?", "quantes subscripcions tinc".
fn lists(plain: &str) -> bool {
    // "did I buy anything lately that ISN'T a subscription" listed the subscriptions (fresh set c, m35).
    if [" isn t a subscription", " isnt a subscription", " not a subscription", " not subscriptions", " no es una suscripcion", " que no sea suscripcion", " no son suscripciones", " apart from subscriptions", " aparte de las suscripciones", " que no sigui"].iter().any(|n| plain.contains(n)) {
        return false;
    }
    // Bills are not subscriptions: "cuánto pago al mes de luz".
    if [" luz ", " agua ", " alquiler", " rent ", " hipoteca", " mortgage", " seguro", " insurance", " gas ", " factura de la", " colegio", " school fees"].iter().any(|b| plain.contains(b)) {
        return false;
    }
    let noun = plain.split_whitespace().any(|w| {
        (w.starts_with("suscr") || w.starts_with("subscr") || w == "subs" || w.starts_with("membership") || w.starts_with("abonnement") || w.starts_with("membresia"))
            && !w.starts_with("suscriptor")
            && !w.starts_with("subscriber")
            && !w.starts_with("subscriptor")
    });
    let mine = [" my ", " i ", " im ", " am i ", " do i ", " mis ", " tengo ", " tinc ", " les meves ", " meus ", " q ", " que ", " which ", " what ", " list ", " show ", " ensename ", " dime ", " quantes ", " cuantas ", " quines "]
        .iter()
        .any(|m| plain.contains(m));
    let every = [" cada mes", " cada any", " cada ano", " al mes", " todos los meses", " monthly", " every month", " each month", " a month", " mensual", " recurrent", " recurring", " tots els mesos", " per month", " cada any", " every year"]
        .iter()
        .any(|e| plain.contains(e));
    let paying = [" pago", " pagando", " pagant", " pay ", " paying", " me cobran", " me cobra", " charge me", " charging me", " charges", " gasto", " spend", " pagat", " pagado", " em cobren", " em cobrin", " cobrando", " keep charging", " i pay ", " se me va la pasta", " se me va el dinero", " pagando"]
        .iter()
        .any(|p| plain.contains(p));
    const OUTRIGHT: &[&str] = &[
        " tengo contratado", " tengo pagado", " pagos recurrentes", " cobros recurrentes", " still pay for", " pay for anything", " que mas pago", " q mas pago", " que mas me cobran",
        " q mas me cobran", " what am i paying for", " what do i pay for", " what i pay for", " am i paying for", " que estoy pagando", " q estoy pagando", " que estic pagant", " tengo pagando", " everything i pay", " apps pago", " plataformas y apps", " que plataformas", " en que se me va", " cobro recurrente", " cobros recurrentes", " lo que pago", " lo q pago", " dejando la pasta",
    ];
    let de_pago = [" de pago", " de pagament"].iter().any(|d| plain.contains(d)) && [" tengo", " tinc", " activo", " actius", " pilladas", " pillado", " contratado"].iter().any(|t| plain.contains(t));
    // Paying for things, asked about: "what am i even paying for", "q servicios me cobran".
    let pays_for = [" paying for", " pay for", " me cobran", " em cobren", " charging my", " charging me", " me cobra ", " estoy pagando", " estic pagant", " keep charging", " tengo pagando", " me cobran", " em cobrin"].iter().any(|p| plain.contains(p));
    let asks = [" what ", " which ", " que ", " q ", " quins ", " quines ", " cuales ", " show ", " check ", " mira ", " list ", " tell me", " dime ", " ensename ", " lista", " sacame", " revisa", " mira el", " check "].iter().any(|a| plain.contains(a));
    (noun && mine) || (every && paying) || de_pago || (pays_for && asks) || OUTRIGHT.iter().any(|o| plain.contains(o))
}

/// The name after `marker` ("deja de pagar el babbel q no aprendo nada" → "Babbel"), up to three
/// words, stopping at "que", "por", a comma's place; None when nothing names it.
fn name_after(plain: &str, marker: &str) -> Option<String> {
    const SKIP: &[&str] = &["my", "mi", "la", "el", "lo", "los", "las", "the", "a", "an", "de", "del", "al", "to", "for", "of", "meva", "meu", "ma", "mon", "subscription", "suscripcion", "subscripcio", "suscripcio", "membership", "membresia", "abonnement", "en", "con", "amb", "from", "with", "on", "at", "en", "dels", "els"];
    // "vull donar-me de baixa del gimnàs, fes-ho tu" named "Gimnas fes ho" (devil set, m32, 22 Nov).
    const END: &[&str] = &[
        "q", "que", "por", "porque", "because", "pls", "please", "porfa", "ya", "now", "ahora", "y", "and", "i", "pq", "xq", "plis", "mi", "me", "it", "lo", "fes", "hazlo", "haz",
        "do", "tu", "tú", "you", "for", "per", "para", "pa",
    ];
    let at = plain.find(marker)? + marker.len();
    let mut words: Vec<&str> = Vec::new();
    for w in plain[at..].split_whitespace() {
        if END.contains(&w) && !words.is_empty() {
            break;
        }
        if SKIP.contains(&w) || END.contains(&w) {
            continue;
        }
        words.push(w);
        if words.len() == 3 {
            break;
        }
    }
    // The gym, said as what it is, wherever it is in the message: "quiero quitarme el gimnasio,
    // ábreme donde se hace" named "Abreme donde se" (fresh set b, m34, 23 Nov).
    let gym = [" gym", " gimnas", " gimnasio", " fitness"].iter().any(|g| plain.contains(g));
    let name = if gym && !words.iter().any(|w| w.starts_with("gym") || w.starts_with("gimnas") || w.starts_with("fitness")) { "gym".to_string() } else { words.join(" ") };
    let mut chars = name.chars();
    chars.next().map(|first| first.to_uppercase().collect::<String>() + chars.as_str())
}

/// One charge read from one receipt.
#[derive(Debug, Clone, PartialEq)]
pub struct Charge {
    pub service: String,
    pub cents: i64,
    pub currency: &'static str,
    pub day: time::Date,
    /// The store it was billed through (Apple, Google Play, PayPal), when not the service.
    pub store: Option<&'static str>,
    /// Said it renews or is a plan, not a one-off purchase.
    pub recurring_words: bool,
    /// What the receipt says about how often: monthly, yearly, or nothing.
    pub every: Every,
    /// The sender's domain ("amazon.es"), for the service's page in the right country.
    pub domain: String,
}

/// A money amount in a receipt: cents, currency and where it is in the text.
fn amounts(text: &str) -> Vec<(i64, &'static str, usize)> {
    let bytes = text.as_bytes();
    let mut found = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if !bytes[i].is_ascii_digit() || (i > 0 && (bytes[i - 1].is_ascii_digit() || bytes[i - 1] == b'.' || bytes[i - 1] == b',')) {
            i += 1;
            continue;
        }
        let start = i;
        while i < bytes.len() && (bytes[i].is_ascii_digit() || bytes[i] == b'.' || bytes[i] == b',') {
            i += 1;
        }
        let raw = text[start..i].trim_end_matches(['.', ',']);
        let Some(cents) = cents_of(raw) else { continue };
        let before = text[..start].trim_end();
        let after = text[start + raw.len()..].trim_start();
        let tail: String = before.chars().rev().take(4).collect::<Vec<_>>().into_iter().rev().collect::<String>().to_ascii_uppercase();
        let head: String = after.chars().take(5).collect::<String>().to_ascii_uppercase();
        let currency = if tail.ends_with('€') || head.starts_with('€') || tail.ends_with("EUR") || head.starts_with("EUR") || head.starts_with("EURO") {
            "EUR"
        } else if tail.ends_with('£') || head.starts_with('£') || tail.ends_with("GBP") || head.starts_with("GBP") {
            "GBP"
        } else if tail.ends_with('$') || head.starts_with('$') || tail.ends_with("USD") || head.starts_with("USD") {
            "USD"
        } else {
            continue;
        };
        if cents > 0 && cents <= 500_000 {
            found.push((cents, currency, start));
        }
    }
    found
}

/// "12.99", "12,99", "1.234,56", "1,234.56", "20": cents.
fn cents_of(raw: &str) -> Option<i64> {
    if raw.is_empty() || raw.len() > 10 {
        return None;
    }
    let last_sep = raw.rfind(['.', ',']);
    let (whole, part) = match last_sep {
        Some(at) if raw.len() - at - 1 == 2 => (&raw[..at], &raw[at + 1..]),
        Some(at) if raw.len() - at - 1 == 3 => (raw, ""),
        Some(_) => return None,
        None => (raw, ""),
    };
    let whole: String = whole.chars().filter(|c| c.is_ascii_digit()).collect();
    let units: i64 = if whole.is_empty() { 0 } else { whole.parse().ok()? };
    let part: i64 = if part.is_empty() { 0 } else { part.parse().ok()? };
    Some(units * 100 + part)
}

/// The receipt's date: "2026-11-03T…" (as `mail_agent` keeps it).
fn day_of(date: &str) -> Option<time::Date> {
    let y: i32 = date.get(0..4)?.parse().ok()?;
    let m: u8 = date.get(5..7)?.parse().ok()?;
    let d: u8 = date.get(8..10)?.parse().ok()?;
    time::Date::from_calendar_date(y, time::Month::try_from(m).ok()?, d).ok()
}

fn sender_domain(from: &str) -> String {
    let address = from.rsplit('<').next().unwrap_or(from).trim_end_matches('>').trim();
    address.rsplit('@').next().unwrap_or("").to_ascii_lowercase()
}

/// The sender's own name ("Gymbox <billing@gymbox.com>" → "Gymbox").
fn sender_name(from: &str) -> Option<String> {
    let name = from.split('<').next().unwrap_or("").trim().trim_matches('"').trim();
    let name = name.split([',', '|', '-']).next().unwrap_or("").trim();
    (!name.is_empty() && !name.contains('@') && name.chars().count() <= 30).then(|| name.to_string())
}

/// One receipt as a charge, or None when it is not a receipt with a price.
pub fn charge_of(mail: &Mail) -> Option<Charge> {
    let head = padded(&format!("{} {}", mail.from, mail.subject));
    let all = padded(&format!("{} {} {}", mail.from, mail.subject, mail.text));
    const RECEIPT: &[&str] = &[
        " receipt", " recibo", " rebut", " invoice", " factura", " payment", " pago ", " pagament", " charged", " cobro", " cargo ", " renew", " renova", " subscription",
        " suscripcion", " subscripcio", " membership", " membresia", " billing", " facturacion", " your plan", " tu plan", " el teu pla", " abonnement", " quittung", " rechnung",
    ];
    let receipt = RECEIPT.iter().any(|r| head.contains(r));
    if !receipt && service_in(&head).is_none() {
        return None;
    }
    // An order sent to a home is shopping, not a plan.
    const SHOPPING: &[&str] = &[" shipped", " enviado", " envio ", " delivery", " entrega", " tracking", " seguimiento", " your order", " tu pedido", " el teu comanda"];
    if SHOPPING.iter().any(|s| head.contains(s)) {
        return None;
    }
    let lower = mail.text.to_ascii_lowercase();
    let found = amounts(&mail.text);
    let total_at: Vec<usize> = lower.match_indices("total").map(|(at, _)| at).collect();
    // The amount right after each "total" ("Subtotal", "Total"), the largest of those: the total
    // paid, not the tax line after it; with no "total", the largest amount.
    let (cents, currency, _) = total_at
        .iter()
        .filter_map(|t| found.iter().copied().find(|(_, _, at)| *at > *t && *at - *t <= 60))
        .max_by_key(|(c, _, _)| *c)
        .or_else(|| found.iter().copied().max_by_key(|(c, _, _)| *c))?;
    let store = STORES.iter().find(|(words, _, _)| words.iter().any(|w| padded(&mail.from).contains(&format!(" {w} ")) || sender_domain(&mail.from).contains(&w.replace(' ', "")))).map(|(_, name, _)| *name);
    let service = service_in(&head)
        .or_else(|| store.and_then(|_| service_in(&all)))
        .map(|s| s.name.to_string())
        .or_else(|| if store.is_some() { None } else { sender_name(&mail.from) })
        .or_else(|| store.map(str::to_string))?;
    let recurring_words = PLAN.iter().any(|p| all.contains(p));
    // A known service's mail with a price but no word of a receipt: only when it reads as a plan.
    if !receipt && !recurring_words {
        return None;
    }
    Some(Charge {
        service,
        cents,
        currency,
        day: day_of(&mail.date)?,
        store,
        recurring_words,
        every: period_of(&all),
        domain: sender_domain(&mail.from),
    })
}

const PLAN: &[&str] = &[
        " subscription", " suscripcion", " subscripcio", " membership", " membresia", " renew", " renova", " monthly", " mensual", " annual", " anual", " per month", " al mes",
        " a month", " each month", " cada mes", " plan ", " premium ", " pro ", " plus ", " next billing", " proximo cobro", " proxima factura", " abonnement",
    ];

/// What a receipt says about how often it charges.
fn period_of(all: &str) -> Every {
    if [" annual", " anual", " yearly", " per year", " al ano", " a year", " 12 months", " 12 meses", " per any ", " a l any "].iter().any(|w| all.contains(w)) {
        Every::Year
    } else if [" monthly", " mensual", " per month", " al mes", " a month", " each month", " cada mes", " 1 month", " 1 mes"].iter().any(|w| all.contains(w)) {
        Every::Month
    } else {
        Every::Unsure
    }
}

/// How often it charges.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Every {
    Month,
    Year,
    Unsure,
}

/// One subscription: its latest charge and how often it comes.
#[derive(Debug, Clone, PartialEq)]
pub struct Subscription {
    pub service: String,
    pub cents: i64,
    pub currency: &'static str,
    pub last: time::Date,
    pub every: Every,
    pub next: Option<time::Date>,
    pub store: Option<&'static str>,
    pub domain: String,
}

/// The receipts grouped by service: what each charges, how often, when next. A one-off
/// purchase (one receipt, no word of a plan) is left out.
pub fn found(mails: &[Mail], today: time::Date) -> Vec<Subscription> {
    let mut charges: Vec<Charge> = mails.iter().filter_map(charge_of).collect();
    charges.sort_by(|a, b| a.service.to_lowercase().cmp(&b.service.to_lowercase()).then(a.day.cmp(&b.day)));
    let mut out: Vec<Subscription> = Vec::new();
    let mut at = 0;
    while at < charges.len() {
        let key = charges[at].service.to_lowercase();
        let group: Vec<&Charge> = charges[at..].iter().take_while(|c| c.service.to_lowercase() == key).collect();
        at += group.len();
        let mut days: Vec<time::Date> = group.iter().map(|c| c.day).collect();
        days.dedup();
        // A receipt and its "payment confirmed" a day apart are one charge.
        let gaps: Vec<i32> = days.windows(2).map(|w| w[1].to_julian_day() - w[0].to_julian_day()).filter(|g| *g >= 5).collect();
        let latest = group.last().copied().expect("a group has a charge");
        let every = if !gaps.is_empty() && gaps.iter().all(|g| (25..=36).contains(g)) {
            Every::Month
        } else if !gaps.is_empty() && gaps.iter().all(|g| (350..=380).contains(g)) {
            Every::Year
        } else if group.iter().any(|c| c.recurring_words) {
            latest.every
        } else {
            continue;
        };
        // A monthly one not charged for over six weeks, or a yearly one for over 13 months, ended.
        let since = today.to_julian_day() - latest.day.to_julian_day();
        if since > 400 || (every == Every::Month && since > 45) {
            continue;
        }
        let next = match every {
            Every::Month => add_months(latest.day, 1, today),
            Every::Year => add_months(latest.day, 12, today),
            Every::Unsure => None,
        };
        out.push(Subscription {
            service: latest.service.clone(),
            cents: latest.cents,
            currency: latest.currency,
            last: latest.day,
            every,
            next,
            store: latest.store,
            domain: latest.domain.clone(),
        });
    }
    out.sort_by(|a, b| b.cents.cmp(&a.cents));
    out
}

/// The day `months` after `from`, moved on until it is not before today.
fn add_months(from: time::Date, months: u8, today: time::Date) -> Option<time::Date> {
    let mut day = from;
    for _ in 0..24 {
        let total = u8::from(day.month()) as i32 - 1 + months as i32;
        let year = day.year() + total / 12;
        let month = time::Month::try_from((total % 12 + 1) as u8).ok()?;
        let last_day = time::util::days_in_year_month(year, month);
        day = time::Date::from_calendar_date(year, month, from.day().min(last_day)).ok()?;
        if day >= today {
            return Some(day);
        }
    }
    None
}

/// The page that ends it: the store's when it is billed through one, else the service's own
/// (Amazon's in the receipt's country).
pub fn cancel_page(name: &str, subscription: Option<&Subscription>) -> Option<String> {
    if let Some(store) = subscription.and_then(|s| s.store) {
        return STORES.iter().find(|(_, n, _)| *n == store).map(|(_, _, page)| page.to_string());
    }
    let service = service_in(&padded(name))?;
    if service.name == "Amazon Prime" {
        if let Some(domain) = subscription.map(|s| s.domain.as_str()).filter(|d| d.starts_with("amazon.")) {
            return Some(format!("https://www.{domain}/mc"));
        }
    }
    Some(service.page.to_string())
}

fn money(cents: i64, currency: &str, lang: &str) -> String {
    let (units, part) = (cents / 100, cents % 100);
    let symbol = match currency {
        "EUR" => "€",
        "GBP" => "£",
        _ => "$",
    };
    if lang == "en" {
        format!("{symbol}{units}.{part:02}")
    } else {
        format!("{units},{part:02} {symbol}")
    }
}

fn day_text(day: time::Date, lang: &str) -> String {
    const EN: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    const ES: [&str; 12] = ["ene", "feb", "mar", "abr", "may", "jun", "jul", "ago", "sept", "oct", "nov", "dic"];
    const CA: [&str; 12] = ["gen", "febr", "març", "abr", "maig", "juny", "jul", "ag", "set", "oct", "nov", "des"];
    let at = u8::from(day.month()) as usize - 1;
    let month = match lang {
        "es" => ES[at],
        "ca" => CA[at],
        _ => EN[at],
    };
    format!("{} {month}", day.day())
}

/// What `say` picks from: the three app languages.
pub fn pick(lang: &str, en: String, es: String, ca: String) -> String {
    match lang {
        "es" => es,
        "ca" => ca,
        _ => en,
    }
}

/// The list, as the app's own reply.
pub fn list_reply(subs: &[Subscription], lang: &str) -> String {
    if subs.is_empty() {
        return pick(
            lang,
            "I didn't find any subscription receipts in your connected email from the last year. I only see what has a receipt in that inbox: a card charge with no email, or receipts that go to another inbox, don't show up here.".to_string(),
            "No he encontrado recibos de suscripciones en tu correo conectado del último año. Solo veo lo que tiene un recibo en ese buzón: un cargo en la tarjeta sin correo, o recibos que van a otro buzón, no aparecen aquí.".to_string(),
            "No he trobat rebuts de subscripcions al teu correu connectat de l'últim any. Només veig el que té un rebut en aquesta bústia: un càrrec a la targeta sense correu, o rebuts que van a una altra bústia, no surten aquí.".to_string(),
        );
    }
    let (h_service, h_price, h_last, h_next, h_via) = match lang {
        "es" => ("Servicio", "Precio", "Último cobro", "Próximo", "Se paga en"),
        "ca" => ("Servei", "Preu", "Últim cobrament", "Següent", "Es paga a"),
        _ => ("Service", "Price", "Last charge", "Next", "Billed by"),
    };
    let mut rows = vec![format!("| {h_service} | {h_price} | {h_last} | {h_next} | {h_via} |"), "|---|---|---|---|---|".to_string()];
    let mut monthly: Vec<(&str, i64)> = Vec::new();
    for s in subs {
        let per = match (s.every, lang) {
            (Every::Month, "es") => "/mes",
            (Every::Month, "ca") => "/mes",
            (Every::Month, _) => "/month",
            (Every::Year, "es") => "/año",
            (Every::Year, "ca") => "/any",
            (Every::Year, _) => "/year",
            (Every::Unsure, _) => "",
        };
        let next = s.next.map(|d| format!("~{}", day_text(d, lang))).unwrap_or_else(|| "?".to_string());
        rows.push(format!("| {} | {}{per} | {} | {next} | {} |", s.service, money(s.cents, s.currency, lang), day_text(s.last, lang), s.store.unwrap_or(&s.service)));
        let per_month = match s.every {
            Every::Month | Every::Unsure => s.cents,
            Every::Year => s.cents / 12,
        };
        match monthly.iter_mut().find(|(c, _)| *c == s.currency) {
            Some((_, sum)) => *sum += per_month,
            None => monthly.push((s.currency, per_month)),
        }
    }
    let total = monthly.iter().map(|(c, sum)| money(*sum, c, lang)).collect::<Vec<_>>().join(" + ");
    let unsure = subs.iter().any(|s| s.every == Every::Unsure);
    let first = &subs[0].service;
    let n = subs.len();
    pick(
        lang,
        format!(
            "I found {n} subscription{} in your email receipts:\n\n{}\n\nAbout **{total} a month** in total{}.\n\nTo stop one, say \"cancel {first}\" (or any of them) and I'll open its cancel page: you press the last button there. I only see what has a receipt in your connected email.",
            if n == 1 { "" } else { "s" },
            rows.join("\n"),
            if unsure { " (one receipt each for some, counted as monthly)" } else { "" }
        ),
        format!(
            "He encontrado {n} suscripci{} en los recibos de tu correo:\n\n{}\n\nEn total, unos **{total} al mes**{}.\n\nPara dejar una, di «cancela {first}» (o la que sea) y abro su página para darte de baja: el último botón lo pulsas tú. Solo veo lo que tiene un recibo en tu correo conectado.",
            if n == 1 { "ón" } else { "ones" },
            rows.join("\n"),
            if unsure { " (de alguna solo hay un recibo: la cuento como mensual)" } else { "" }
        ),
        format!(
            "He trobat {n} subscripci{} als rebuts del teu correu:\n\n{}\n\nEn total, uns **{total} al mes**{}.\n\nPer deixar-ne una, digues «cancel·la {first}» (o la que sigui) i obro la seva pàgina de baixa: l'últim botó el prems tu. Només veig el que té un rebut al teu correu connectat.",
            if n == 1 { "ó" } else { "ons" },
            rows.join("\n"),
            if unsure { " (d'alguna només hi ha un rebut: la compto com a mensual)" } else { "" }
        ),
    )
}

/// The reply to "cancel X", after the page was opened (`opened`) or not.
pub fn cancel_reply(name: &str, subscription: Option<&Subscription>, page: Option<&str>, opened: bool, read_mail: bool, lang: &str) -> String {
    let service = subscription.map(|s| s.service.as_str()).unwrap_or(name);
    let charged = subscription.map(|s| {
        let m = money(s.cents, s.currency, lang);
        let d = day_text(s.last, lang);
        pick(lang, format!("Your last {service} charge was {m} on {d}. "), format!("Tu último cobro de {service} fue de {m} el {d}. "), format!("El teu últim cobrament de {service} va ser de {m} el {d}. "))
    });
    let store = subscription.and_then(|s| s.store).filter(|s| *s != service);
    let via = store.map(|st| {
        pick(lang, format!("It's billed through {st}, so it's cancelled in {st}'s subscriptions page. "), format!("Se paga a través de {st}, así que se cancela en la página de suscripciones de {st}. "), format!("Es paga a través de {st}, així que es cancel·la a la pàgina de subscripcions de {st}. "))
    });
    let body = match (page, opened) {
        (Some(page), true) if page.trim_end_matches('/').matches('/').count() <= 2 => pick(
            lang,
            format!("I've opened {service}'s website. Sign in and look under Account → Subscription or Billing to end it: GreenCube doesn't sign in or cancel for you."),
            format!("He abierto la web de {service}. Inicia sesión y busca en Cuenta → Suscripción o Facturación para darte de baja: GreenCube no entra en tu cuenta ni cancela por ti."),
            format!("He obert el web de {service}. Inicia sessió i busca a Compte → Subscripció o Facturació per donar-te de baixa: GreenCube no entra al teu compte ni cancel·la per tu."),
        ),
        // Billed by a store: its page is what opened. "It's billed through Apple... I've opened
        // Spotify's cancel page" contradicted itself (fresh set, m33, 23 Nov).
        (Some(_), true) if store.is_some() => {
            let st = store.unwrap_or_default();
            pick(
                lang,
                format!("I've opened {st}'s subscriptions page in your browser. Sign in if it asks, find {service} there and press cancel yourself: GreenCube doesn't sign in or cancel for you."),
                format!("He abierto la página de suscripciones de {st} en tu navegador. Inicia sesión si te lo pide, busca {service} y pulsa tú cancelar: GreenCube no entra en tu cuenta ni cancela por ti."),
                format!("He obert la pàgina de subscripcions de {st} al navegador. Inicia sessió si t'ho demana, busca {service} i prem tu cancel·lar: GreenCube no entra al teu compte ni cancel·la per tu."),
            )
        }
        (Some(_), true) => pick(
            lang,
            format!("I've opened {service}'s cancel page in your browser. Sign in if it asks, then press the cancel button there yourself: GreenCube doesn't sign in or cancel for you."),
            format!("He abierto la página para cancelar {service} en tu navegador. Inicia sesión si te lo pide y pulsa tú el botón de cancelar: GreenCube no entra en tu cuenta ni cancela por ti."),
            format!("He obert la pàgina per cancel·lar {service} al navegador. Inicia sessió si t'ho demana i prem tu el botó de cancel·lar: GreenCube no entra al teu compte ni cancel·la per tu."),
        ),
        (Some(page), false) if store.is_some() => pick(
            lang,
            format!("Open it here: {page} (sign in, then the cancel button). Say \"cancel {service}\" and I'll open it for you."),
            format!("Ábrela aquí: {page} (inicias sesión y pulsas cancelar). Di «cancela {service}» y te la abro."),
            format!("Obre-la aquí: {page} (inicies sessió i prems cancel·lar). Digues «cancel·la {service}» i te l'obro."),
        ),
        (Some(page), false) => pick(
            lang,
            format!("{service} is cancelled from its own page: {page} (sign in, then the cancel button). Say \"cancel {service}\" and I'll open it for you."),
            format!("{service} se cancela desde su propia página: {page} (inicias sesión y pulsas cancelar). Di «cancela {service}» y te la abro."),
            format!("{service} es cancel·la des de la seva pròpia pàgina: {page} (inicies sessió i prems cancel·lar). Digues «cancel·la {service}» i te l'obro."),
        ),
        (None, _) => pick(
            lang,
            format!("I don't know {service}'s cancel page{}. It's usually under Account → Subscription or Billing on their site, or in the app store you subscribed through.", if read_mail && subscription.is_none() { " and found no receipt from it in your email" } else { "" }),
            format!("No conozco la página para cancelar {service}{}. Suele estar en Cuenta → Suscripción o Facturación en su web, o en la tienda de apps donde te suscribiste.", if read_mail && subscription.is_none() { " y no he encontrado ningún recibo suyo en tu correo" } else { "" }),
            format!("No conec la pàgina per cancel·lar {service}{}. Sol ser a Compte → Subscripció o Facturació al seu web, o a la botiga d'apps on et vas subscriure.", if read_mail && subscription.is_none() { " i no he trobat cap rebut seu al teu correu" } else { "" }),
        ),
    };
    format!("{}{}{body}", charged.unwrap_or_default(), via.unwrap_or_default())
}

fn imap_date(day: time::Date) -> String {
    const M: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    format!("{}-{}-{}", day.day(), M[u8::from(day.month()) as usize - 1], day.year())
}

/// An IMAP OR over every term ("OR OR a b c").
fn any_of(terms: &[String]) -> String {
    terms.iter().skip(1).fold(terms[0].clone(), |acc, t| format!("OR {acc} {t}"))
}

/// The receipts in an inbox (and its archive) from the last 13 months: first subjects that read
/// as a receipt or a plan (at most 60), then mail from a known service (20 more). Each once.
pub fn imap_receipts(email: &str, app_password: &str, today: time::Date) -> Result<Vec<Mail>, String> {
    let provider = crate::mail_agent::provider_for(email)?;
    let mut session = crate::mail_agent::session(&provider, email, app_password)?;
    let since = imap_date(today.checked_sub(time::Duration::days(400)).unwrap_or(today));
    let subjects: Vec<String> = ["receipt", "recibo", "rebut", "invoice", "factura", "payment", "pago", "subscription", "suscripci", "membership", "renew", "renova", "billing", "abonnement"]
        .iter()
        .map(|w| format!("SUBJECT \"{w}\""))
        .collect();
    let mut senders: Vec<String> = SERVICES.iter().map(|s| format!("FROM \"{}\"", s.words[0].split(' ').next().unwrap_or(s.words[0]))).collect();
    senders.extend(["apple", "paypal", "googleplay"].iter().map(|w| format!("FROM \"{w}\"")));
    let mut mails: Vec<Mail> = Vec::new();
    for (query, room) in [(format!("SINCE {since} {}", any_of(&subjects)), 60usize), (format!("SINCE {since} {}", any_of(&senders)), 80)] {
        for mailbox in ["INBOX", crate::mail_actions::archive_mailbox(email)] {
            if mails.len() >= room || session.examine(mailbox).is_err() {
                continue;
            }
            let Ok(found) = session.uid_search(&query) else { continue };
            let mut uids: Vec<u32> = found.into_iter().collect();
            uids.sort_unstable();
            let newest: Vec<u32> = uids.iter().rev().take(room - mails.len()).copied().collect();
            if let Ok(read) = crate::mail_agent::fetch_full(&mut session, &newest) {
                for mail in read {
                    // The archive of a Gmail inbox holds the inbox too.
                    if !mails.iter().any(|m| m.from == mail.from && m.subject == mail.subject && m.date == mail.date) {
                        mails.push(mail);
                    }
                }
            }
        }
    }
    let _ = session.logout();
    Ok(mails)
}

/// The same over Gmail's API (20 messages: what one listing returns).
pub fn gmail_receipts(token: &str) -> Result<Vec<Mail>, String> {
    let q = "newer_than:400d (subject:(receipt OR recibo OR rebut OR invoice OR factura OR payment OR pago OR subscription OR suscripción OR membership OR renew OR billing) OR from:(netflix OR spotify OR apple OR paypal OR googleplay OR disney OR openai OR cursor OR adobe OR microsoft))";
    crate::mail_agent::gmail_find_mails(token, q, 20)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mail(from: &str, subject: &str, date: &str, text: &str) -> Mail {
        Mail { uid: 1, from: from.to_string(), subject: subject.to_string(), date: date.to_string(), text: text.to_string() }
    }

    #[test]
    fn asks_are_read_and_lookalikes_left_alone() {
        assert_eq!(asked("cancel my netflix"), Some(Ask::Cancel { name: "Netflix".into(), open: true }));
        assert_eq!(asked("stop paying for cursor pls"), Some(Ask::Cancel { name: "Cursor".into(), open: true }));
        assert_eq!(asked("quiero dejar de pagar spotify"), Some(Ask::Cancel { name: "Spotify".into(), open: true }));
        assert_eq!(asked("date de baja de spotify"), Some(Ask::Cancel { name: "Spotify".into(), open: true }));
        assert_eq!(asked("how do i cancel disney plus"), Some(Ask::Cancel { name: "Disney+".into(), open: false }));
        // Catalan, agent set m32 (22 Nov): answered in Portuguese, nothing cancelled.
        assert!(matches!(asked("deixa de cobrar-me Amazon Prime"), Some(Ask::Cancel { name, .. }) if name.contains("Amazon")));
        assert_eq!(asked("how much do i pay adobe a year and when does it renew"), Some(Ask::One { name: "Adobe".into() }));
        assert_eq!(asked("vull donar-me de baixa del gimnàs, fes-ho tu"), Some(Ask::Cancel { name: "Gimnas".into(), open: true }));
        assert_eq!(asked("y cursor cuanto me cobra y cuando es el proximo cobro?"), Some(Ask::One { name: "Cursor".into() }));
        assert!(matches!(asked("cancela mi suscripción del gimnasio gymbox"), Some(Ask::Cancel { name, open: true }) if name.to_lowercase().contains("gymbox")));
        assert_eq!(asked("cancel my plan for tonight"), None, "a plan is not a subscription");
        assert_eq!(asked("quitale los subtitulos a netflix"), None);
        assert_eq!(asked("what subscriptions am i paying for"), Some(Ask::List));
        assert_eq!(asked("cuanto pago al mes en suscripciones?"), Some(Ask::List));
        assert_eq!(asked("cancel my subscription"), Some(Ask::List), "which one: the list");
        // Lookalikes.
        assert_eq!(asked("unsubscribe me from the netflix emails"), None, "its emails");
        assert_eq!(asked("darme de baja de las newsletters de spotify"), None, "its newsletters");
        assert_eq!(asked("why did netflix cancel lockwood and co"), None);
        assert_eq!(asked("is netflix worth it"), None);
        assert_eq!(asked("how much does spotify premium cost"), None);
        assert_eq!(asked("cancel the meeting with laura"), None);
        assert_eq!(asked("add subscriptions to my app with stripe"), None);
        assert_eq!(asked("what is a subscription business model"), None);
        assert_eq!(asked("make the cursor bigger"), None);
        assert!(!names_a_paid_service("unsubscribe me from the zara emails"));
        assert!(names_a_paid_service("dame de baja de spotify"));
    }

    /// A set written by a helper that never saw this code (rule 9), read from a file so its
    /// wording never enters the code: GREENCUBE_SUBS_SET=<fresh.json> cargo test fresh_set -- --ignored --nocapture
    #[test]
    #[ignore]
    fn fresh_set() {
        let Ok(path) = std::env::var("GREENCUBE_SUBS_SET") else { return };
        let items: Vec<serde_json::Value> = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        let (mut right, mut wrong) = (0, Vec::new());
        for item in &items {
            let q = item["q"].as_str().unwrap();
            let got = match asked(q) {
                Some(Ask::List) => "list".to_string(),
                Some(Ask::Cancel { name, open }) => format!("cancel:{name}:{}", if open { "open" } else { "link" }),
                Some(Ask::One { name }) => format!("one:{name}"),
                None => "none".to_string(),
            };
            if got.starts_with(item["expected"].as_str().unwrap()) {
                right += 1;
            } else {
                wrong.push(format!("{q} -> {got} (want {})", item["expected"]));
            }
            println!("{got:40} | {q}");
        }
        println!("RIGHT {right}/{}", items.len());
        for w in &wrong {
            println!("WRONG {w}");
        }
    }

    #[test]
    fn amounts_and_receipts_are_read() {
        assert_eq!(amounts("Total: 12,99 €").first().map(|a| (a.0, a.1)), Some((1299, "EUR")));
        assert_eq!(amounts("You paid $20.00 USD").first().map(|a| (a.0, a.1)), Some((2000, "USD")));
        assert_eq!(amounts("EUR 1.234,56").first().map(|a| (a.0, a.1)), Some((123_456, "EUR")));
        assert!(amounts("order 12345 on 2026-11-03").is_empty(), "no currency, no price");
        let netflix = mail("Netflix <info@account.netflix.com>", "Your receipt", "2026-11-03T08:00:00+00:00", "Plan Standard. Subtotal 10,74 € IVA 2,25 € Total 12,99 € Next billing date 3 Dec");
        let charge = charge_of(&netflix).unwrap();
        assert_eq!((charge.service.as_str(), charge.cents, charge.currency), ("Netflix", 1299, "EUR"));
        let apple = mail("Apple <no_reply@email.apple.com>", "Your receipt from Apple", "2026-11-10T08:00:00+00:00", "Spotify Premium (Monthly) Renews 10 Dec 2026 Total €10.99");
        let charge = charge_of(&apple).unwrap();
        assert_eq!((charge.service.as_str(), charge.store), ("Spotify", Some("Apple")));
        let order = mail("Amazon.es <pedidos@amazon.es>", "Tu pedido ha sido enviado", "2026-11-10T08:00:00+00:00", "Total 34,50 €");
        assert!(charge_of(&order).is_none(), "shopping is not a plan");
    }

    #[test]
    fn receipts_become_subscriptions_with_their_next_charge() {
        let today = time::Date::from_calendar_date(2026, time::Month::November, 21).unwrap();
        let mails = vec![
            mail("Netflix <info@account.netflix.com>", "Your receipt", "2026-09-03T08:00:00+00:00", "Total 12,99 €"),
            mail("Netflix <info@account.netflix.com>", "Your receipt", "2026-10-03T08:00:00+00:00", "Total 12,99 €"),
            mail("Netflix <info@account.netflix.com>", "Your receipt", "2026-11-03T08:00:00+00:00", "Total 12,99 €"),
            mail("Cursor <billing@cursor.com>", "Your Cursor Pro receipt", "2026-11-15T08:00:00+00:00", "Cursor Pro monthly subscription. Amount paid $20.00"),
            mail("Zapatos Lola <hola@zapatoslola.es>", "Factura de tu compra", "2026-11-01T08:00:00+00:00", "Total 59,90 €"),
        ];
        let subs = found(&mails, today);
        assert_eq!(subs.len(), 2, "{subs:?}");
        let netflix = subs.iter().find(|s| s.service == "Netflix").unwrap();
        assert_eq!(netflix.every, Every::Month);
        assert_eq!(netflix.next, time::Date::from_calendar_date(2026, time::Month::December, 3).ok());
        let reply = list_reply(&subs, "en");
        assert!(reply.contains("| Netflix | €12.99/month |") && reply.contains("Cursor"), "{reply}");
        assert!(!reply.contains("Zapatos"), "a one-off purchase");
        assert_eq!(cancel_page("Netflix", Some(netflix)).as_deref(), Some("https://www.netflix.com/cancelplan"));
        let es = cancel_reply("Netflix", Some(netflix), Some("https://www.netflix.com/cancelplan"), true, true, "es");
        assert!(es.contains("12,99 €") && es.contains("pulsa tú"), "{es}");
    }
}

#[cfg(test)]
mod ordinal_tests {
    #[test]
    fn the_second_row_of_the_list_shown() {
        let shown = "I found 5 subscriptions in your email receipts:\n\nService\tPrice\tLast charge\tNext\tBilled by\nAdobe\t€143.88/year\t16 Feb\t~16 Feb\tAdobe\nGymbox Alicante\t€39.90/month\t3 Nov\t~3 Dec\tGymbox Alicante\n\nAbout €75.87 a month.";
        assert_eq!(super::ordinal_cancel("cancel the second one", shown), Some(super::Ask::Cancel { name: "Gymbox Alicante".to_string(), open: true }));
        assert_eq!(super::ordinal_cancel("cancela la primera", shown), Some(super::Ask::Cancel { name: "Adobe".to_string(), open: true }));
        assert_eq!(super::pronoun_cancel("Then kindly open the page to cancel it.", "What is this Gymbox charge? I do not recall subscribing to anything of that name.", shown), Some(super::Ask::Cancel { name: "Gymbox Alicante".to_string(), open: true }));
        assert_eq!(super::pronoun_cancel("cancel it", "list everything I pay for", shown), None);
        assert_eq!(super::ordinal_cancel("what is the second law of motion", shown), None);
        assert_eq!(super::ordinal_cancel("cancel the second one", "no table here"), None);
    }
}

#[cfg(test)]
mod follow_up_tests {
    #[test]
    fn the_list_as_the_app_writes_it() {
        let shown = "I found 3 subscriptions in your email receipts:\n\n| Service | Price | Last charge | Next | Billed by |\n|---|---|---|---|---|\n| Adobe | €143.88/year | 16 Feb | ~16 Feb | Adobe |\n| Gymbox Alicante | €39.90/month | 3 Nov | ~3 Dec | Gymbox Alicante |\n| Spotify | €10.99/month | 12 Nov | ~12 Dec | Apple |\n\nAbout **€54.88 a month** in total.";
        assert_eq!(super::table_rows(shown).len(), 3);
        assert_eq!(super::ordinal_cancel("cancel the second one", shown), Some(super::Ask::Cancel { name: "Gymbox Alicante".to_string(), open: true }));
        assert_eq!(super::ordinal_cancel("cancel the one billed through Apple", shown), Some(super::Ask::Cancel { name: "Spotify".to_string(), open: true }));
        assert!(super::costliest_from("i quina és la més cara?", shown, "ca").unwrap().starts_with("Gymbox Alicante"));
        let year = super::yearly_total_from("how much do i spend a year on all this", shown, "en").unwrap();
        assert!(year.contains("€754.56"), "{year}");
        assert_eq!(super::asked("did I buy anything lately that ISN'T a subscription"), None);
    }

    #[test]
    fn the_costliest_and_one_more() {
        let shown = "I found 5 subscriptions in your email receipts:\n\nService\tPrice\tLast charge\tNext\tBilled by\nAdobe\t€143.88/year\t16 Feb\t~16 Feb\tAdobe\nGymbox Alicante\t€39.90/month\t3 Nov\t~3 Dec\tGymbox Alicante\nCursor\t$20.00/month\t17 Nov\t~17 Dec\tCursor\n\nAbout €75.87 a month.";
        let said = super::costliest_from("which of those could I ditch and save the most?", shown, "en").unwrap();
        assert!(said.starts_with("Gymbox Alicante costs you the most"), "{said}");
        assert_eq!(super::costliest_from("what is the capital of france", shown, "en"), None);
        assert_eq!(super::one_more("y netflix?", "I see no recent Disney+ charge in your connected email"), Some(super::Ask::One { name: "Netflix".to_string() }));
        assert_eq!(super::one_more("y netflix?", "Photosynthesis happens in leaves"), None);
        assert!(matches!(super::asked("quiero quitarme el gimnasio, abreme donde se hace"), Some(super::Ask::Cancel { name, .. }) if name == "Gym"));
    }
}

#[cfg(test)]
mod lesson_tests {
    use super::*;

    #[test]
    fn a_lesson_about_subscriptions_reads_no_receipts() {
        assert!(asked("explain the subscription economy for my econ homework, like 150 words").is_none());
        assert!(matches!(asked("El Cursor ese, how much is it en euros?"), Some(Ask::One { .. })));
        assert!(asked("how much is netflix in spain these days?").is_none());
        assert!(asked("¿Qué suscripciones estoy pagando?").is_some());
        assert!(asked("Encara estic pagant el Disney+?").is_some());
        assert!(asked("How much do I spend a month on subscriptions?").is_some());
    }
}
