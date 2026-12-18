//! Music and media, with nothing to connect: the media keys every player listens to (Spotify,
//! a video in the browser, any app), and "play X" opened in Spotify, the app if it is installed
//! or the web player if not. Starting a song by itself needs a Spotify sign-in (Premium only,
//! Spotify's rule): until then the reply says to press play, never that it is playing.

use crate::agent_core::{ActionSpec, Asks, Connector, Field, FieldKind, Risk};
use serde_json::{json, Value};

pub struct Media;

fn list(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}

const PLAY_VERBS: &[&str] = &["play", "put on", "pon", "ponme", "pongas", "posa", "posam", "posa m", "reproduce", "reprodueix", "toca", "listen to", "escuchar", "escoltar"];
const STYLES: &[&str] = &["reggaeton", "lofi", "lo fi", "rock", "pop", "trap", "jazz", "rap", "techno", "bachata", "salsa", "flamenco", "clasica", "classical", "kpop", "k pop", "phonk", "drill", "indie", "metal", "house", "chill"];
const MUSIC: &[&str] = &["song", "songs", "music", "playlist", "album", "track", "cancion", "canciones", "musica", "canco", "cancons", "disco", "tema", "temazo", "spotify"];

impl Connector for Media {
    fn id(&self) -> &str {
        "media"
    }
    fn name(&self) -> &str {
        "Music & media"
    }
    fn connected(&self) -> bool {
        true
    }
    fn actions(&self) -> Vec<ActionSpec> {
        let spec = |id: &str, title: &str, asks: Asks, fields: Vec<Field>| ActionSpec { id: id.into(), connector: "media".into(), title: title.into(), asks, fields, risk: Risk::Change };
        let what = vec![Field { name: "what".into(), kind: FieldKind::Text, required: false }];
        // Spanish "pon" / Catalan "posa" also put tables, examples and slides in order: they ask for music only with
        // a sign of it ("algo de", "la de", a style); English "play" opening a message is enough
        // unless a game or sport follows (fresh helper set, 18 Nov).
        // "Play devil's advocate against my essay's thesis" opened Spotify (set g, m40c, 25 Nov).
        let games = list(&["devil s advocate", "devils advocate", "abogado del diablo", "advocat del diable", "play along", "the part of", "el papel de", "dumb", "the victim", "hard to get", "fair",
            "football", "futbol", "fortnite", "minecraft", "roblox", "game", "games", "juego", "joc", "chess", "ajedrez", "basketball", "baloncesto", "tennis", "tenis", "cards", "cartas", "partido", "match", "video", "role", "ejemplo", "exemple", "example", "la mesa", "atencion",
            // An order or a place in a card: "pon la de causas primero" with a deck on screen opened
            // Spotify (Breaker R9-04, 20 Nov).
            "primero", "primera", "primer", "al principio", "al final", "first", "diapo", "diapos", "diapositiva", "slide", "pregunta", "tarjeta", "flashcard",
            // "ponme a prueba con lo de mitosis, 10 preguntas tipo test" opened Spotify (set j, m51, 30 Nov).
            "prueba", "a prueba", "preguntas", "test", "quiz", "examen", "examina", "examiname", "repaso", "deberes", "homework",
            // Their folders and files: "posa les fotos i la música de Descàrregues en carpetes" opened
            // Spotify, and "pon el song.mp3 que tengo en descargas" searched Spotify for it (fresh sets,
            // 23 Nov).
            "carpeta", "carpetas", "carpetes", "folder", "folders", "descargas", "descarregues", "downloads", "escritorio", "escriptori", "desktop", "documentos", "documents",
            "archivo", "archivos", "fitxer", "fitxers", "file", "files", "mp3", "fotos", "photos",
            // "play that song I downloaded" searched Spotify for "that downloaded" (fresh set c, m35).
            "downloaded", "i downloaded", "descargue", "descargué", "me baje", "me bajé", "que baje", "vaig baixar", "baixada",
            // Adding a line to a draft: "pon también lo de navidad, llego el 23" under a reply card
            // opened Spotify (set h H111, m43 and m45, 27 Nov).
            "tambien", "tambe", "pon que", "posa que", "ponle", "posa-li", "posali", "añade", "anade", "afegeix", "llego", "arribo", "en el correo", "en el mensaje", "al correo", "al mensaje"]);
        let play = Asks {
            verbs: list(PLAY_VERBS),
            things: list(&[MUSIC, STYLES, &["algo de", "la de", "lo de", "something", "algo", "alguna cosa de", "alguna cosa"][..]].concat()),
            alone: list(&["on spotify", "en spotify", "a spotify", "in spotify", "open spotify", "open spotfy", "abre spotify", "obre spotify", "focus music", "study music", "musica para estudiar", "musica per estudiar"]),
            leading: list(&["play", "paly", "plya", "put on", "put some", "put music", "can u play", "can you play", "could you play", "quiero escuchar", "vull escoltar", "listen to", "escuchar", "ponme algo", "pon algo", "posa algo", "posam algo", "posa m la", "posam la", "pon la de", "ponme la de", "pon lo de", "posa m alguna", "posam alguna", "posa m una", "posa m musica", "fica m", "posa m algo"]),
            short: Vec::new(),
            not_with: games,
            // Only hints: the engine decides ("i wanna hear some drake", "chuck on some bad bunny").
            hints: list(&["hear", "wanna hear", "chuck on", "hype", "tunes", "beats", "bangers", "temazos", "bops", "vibes", "rola"]),
        };
        let not_time = list(&["next week", "next month", "next year", "next time", "next class", "next step", "next question", "next exam", "next chapter", "la semana que viene", "proxima semana", "previous question", "previous answer", "skip class", "skip school", "skip the intro", "skip intro", "skip breakfast", "pause his", "pause her", "pause my game", "pause the game", "turn up to", "turning up", "turn down for what", "volume of", "volumen de", "volum de", "a notch", "make it sound", "sound smarter", "sound more", "sound better", "sound like"]);
        let mut actions = vec![
            spec("media.play", "Play music", play, what),
            spec("media.pause", "Pause", Asks { verbs: list(&["pause", "pausa", "stop", "atura", "quita", "calla"]), things: list(MUSIC), alone: list(&["pause it", "pausalo", "pausala", "para la musica", "para la cancion"]), short: list(&["pause", "pausa", "pausalo", "pausala", "stop", "atura"]), not_with: not_time.clone(), hints: list(&["mute", "silencio", "silence", "shh", "puase", "pasue", "hold on"]), ..Default::default() }, vec![]),
            // Jumping inside a song, which a media key can't do: said so, nothing pressed. "skip to the
            // guitar solo" pressed Next and said "Next song." (fresh set d, m36, 24 Nov).
            spec("media.seek", "Jump inside a song", Asks {
                alone: list(&[
                    "skip to the", "jump to the", "go to the solo", "go to the chorus", "fast forward", "skip ahead", "rewind", "salta al", "salta a la", "ves al", "ve al", "adelanta la",
                    "avanza la", "rebobina", "pasa al estribillo", "pasa al solo", "vés al", "salta fins",
                ]),
                not_with: list(&["next song", "next track", "next one", "siguiente cancion", "seguent canco", "skip to the next", "salta a la siguiente", "skip to the next song"]),
                ..Default::default()
            }, vec![]),
            spec("media.next", "Next song", Asks { verbs: list(&["skip", "siguiente", "salta", "seguent", "cambia", "change"]), things: list(MUSIC), alone: list(&["next song", "next track", "skip this", "salta esta", "this song is boring", "this song is mid", "this song sucks", "this song is trash", "i hate this song", "odio esta cancion", "esta cancion es aburrida", "cambia de cancion"]), short: list(&["next", "skip", "siguiente", "seguent", "salta"]), not_with: not_time.clone(), hints: list(&["nxt", "nexttt", "nextt", "canvia", "no me mola"]), ..Default::default() }, vec![]),
            spec("media.previous", "Previous song", Asks { verbs: list(&["previous", "back", "anterior", "torna", "abans"]), things: list(MUSIC), alone: list(&["last song", "previous song", "previous track", "la cancion anterior", "la canço d abans"]), short: list(&["previous", "anterior"]), not_with: not_time.clone(), hints: list(&["previus", "prev"]), ..Default::default() }, vec![]),
            spec(
                "media.volume",
                "Volume",
                Asks {
                    // "turn it up" alone is any effort ("turn it up a notch w the essay", blind
                    // set, 18 Nov): it asks for volume only beside music or sound.
                    verbs: list(&["louder", "quieter", "turn up", "turn down", "turn it up", "turn it down", "sube", "baja", "apuja", "abaixa", "lower", "raise"]),
                    things: list(&["volume", "volumen", "volum", "music", "musica", "sound", "sonido", "so", "song", "cancion", "loud"]),
                    alone: list(&["louder", "mas alto", "mas bajo", "mes fort", "mes baix", "too loud", "muy alto", "massa fort", "too quiet", "cant hear it", "no lo oigo", "music up", "music down", "sube el volumen", "baja el volumen"]),
                    short: list(&["louder", "quieter"]),
                    not_with: not_time,
                    hints: list(&["crank", "blast", "reventar", "oidos", "cant hear", "no se oye"]),
                    ..Default::default()
                },
                vec![Field { name: "direction".into(), kind: FieldKind::Choice(list(&["up", "down"])), required: true }],
            ),
        ];
        // The account or the inbox, not the player: "stop paying for spotify" and "wait keep the
        // music one" (a newsletter on an unsubscribe card) paused the music (devil set, m32, 22 Nov).
        let about_the_account = list(&[
            "paying", "pay", "pagar", "pagando", "pago", "cobrar", "cobrando", "cobra", "cobrarme", "charge", "charging", "subscription", "suscripcion", "subscripcio", "cancel",
            "cancela", "cancelar", "baja", "baixa", "unsubscribe", "unsub", "newsletter", "newsletters", "email", "emails", "correo", "correos", "correu", "keep", "mantener", "manten",
            "deja", "dejala", "the music one", "la de musica", "la musical", "account", "cuenta", "compte", "receipt", "recibo", "factura", "invoice",
        ]);
        for action in actions.iter_mut() {
            action.asks.not_with.extend(about_the_account.iter().cloned());
        }
        actions
    }

    fn fill_in_code(&self, action: &str, message: &str) -> Option<Value> {
        match action {
            "media.play" if !what_to_play(message).is_empty() || !{
                let plain = format!(" {} ", crate::routing::normalize(message));
                [" it ", " that ", " this ", " lo ", " la ", " eso ", " esto ", " aixo "].iter().any(|w| plain.contains(w))
                    && ![" music", " musica", " song", " cancion", " canco", " spotify", " spoti"].iter().any(|w| plain.contains(w))
            } => Some(json!({ "what": what_to_play(message) })),
            "media.volume" => {
                let plain = crate::routing::normalize(message);
                let down = ["quieter", "turn down", "baja", "abaixa", "lower", "mas bajo", "mes baix", "less", "too loud", "muy alto", "massa fort", "music down", "it down"].iter().any(|w| plain.contains(w));
                Some(json!({ "direction": if down { "down" } else { "up" } }))
            }
            "media.pause" | "media.next" | "media.previous" | "media.seek" => Some(json!({})),
            _ => None,
        }
    }

    fn run(&self, action: &str, form: &Value) -> Result<String, String> {
        match action {
            "media.play" => {
                let what = form["what"].as_str().unwrap_or("").trim().to_string();
                if what.is_empty() {
                    media_key(Key::PlayPause)?;
                    return Ok(crate::agent_core::say("Pressed play.", "Le he dado a reproducir.", "He donat a reproduir."));
                }
                let encoded: String = url_encode(&what);
                if spotify_installed() {
                    open(&format!("spotify:search:{encoded}"))?;
                    Ok(crate::agent_core::say(&format!("Opened \"{what}\" in Spotify: press play on the one you want."), &format!("He abierto \"{what}\" en Spotify: dale a reproducir en la que quieras."), &format!("He obert \"{what}\" a Spotify: dona-li a reproduir a la que vulguis.")))
                } else {
                    open(&format!("https://open.spotify.com/search/{encoded}"))?;
                    Ok(crate::agent_core::say(&format!("Opened \"{what}\" in Spotify on the web: press play on the one you want."), &format!("He abierto \"{what}\" en Spotify web: dale a reproducir en la que quieras."), &format!("He obert \"{what}\" a Spotify web: dona-li a reproduir a la que vulguis.")))
                }
            }
            "media.pause" => media_key(Key::PlayPause).map(|_| crate::agent_core::say("Paused.", "En pausa.", "En pausa.")),
            "media.next" => media_key(Key::Next).map(|_| crate::agent_core::say("Next song.", "Siguiente canción.", "Cançó següent.")),
            "media.previous" => media_key(Key::Previous).map(|_| crate::agent_core::say("Previous song.", "Canción anterior.", "Cançó anterior.")),
            "media.seek" => Ok(crate::agent_core::say(
                "I can't jump to a part of a song: I can play, pause, skip to the next song or go back one. In Spotify, drag the bar under the song.",
                "No puedo saltar a una parte de la canción: puedo reproducir, pausar, pasar a la siguiente o volver a la anterior. En Spotify, arrastra la barra de debajo de la canción.",
                "No puc saltar a una part de la cançó: puc reproduir, pausar, passar a la següent o tornar a l'anterior. A Spotify, arrossega la barra de sota la cançó.",
            )),
            "media.volume" => {
                let up = form["direction"].as_str() != Some("down");
                for _ in 0..5 {
                    media_key(if up { Key::VolumeUp } else { Key::VolumeDown })?;
                }
                Ok(if up { crate::agent_core::say("Louder.", "Más alto.", "Més fort.") } else { crate::agent_core::say("Quieter.", "Más bajo.", "Més baix.") })
            }
            other => Err(format!("unknown action {other}")),
        }
    }
}

/// The song or artist in "pon algo de bad bunny en spotify": the message without the asking
/// words. Empty when nothing is named ("play some music"): play then just presses play.
pub fn what_to_play(message: &str) -> String {
    const DROP: &[&str] = &[
        "play", "put", "on", "pon", "ponme", "pongas", "posa", "posam", "reproduce", "reprodueix", "toca", "listen", "to", "escuchar", "escoltar", "some", "something", "algo", "alguna", "una", "un", "a", "the",
        "la", "el", "de", "del", "en", "in", "by", "song", "songs", "music", "track", "cancion", "canciones", "musica", "canco", "tema", "spotify", "please", "pls", "porfa", "can", "you", "could", "me", "my",
        "i", "want", "quiero", "vull", "puedes", "pots", "now", "ahora", "ara", "please", "bro", "tio", "plis", "m", "paly", "plya", "u", "need", "open", "spotfy", "and", "pa", "motivarme", "lo", "los", "las", "gang",
        "spoti", "it", "this", "that", "eso", "esto",
        // "posa'm alguna cosa de Txarango" searched for "cosa Txarango" (set j, m52, 30 Nov).
        "cosa", "fica", "algun", "algo", "something", "anything", "res",
    ];
    let mut words: Vec<String> = crate::routing::normalize(message).split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_string).collect();
    // "play it for me": who it is for is not part of the search ("focus music for studying" is).
    if let Some(at) = words.windows(2).position(|w| w[0] == "for" && matches!(w[1].as_str(), "me" | "us")) {
        words.remove(at);
    }
    let kept: Vec<&String> = words.iter().filter(|w| !DROP.contains(&w.as_str())).collect();
    // With something else named, "music" stays part of the search: "focus music for studying",
    // "musica per estudiar", not "focus for studying" (helper set, 18 Nov).
    if !kept.is_empty() && kept.iter().all(|w| w.chars().all(|c| c.is_ascii_digit())) && kept.len() == 1 {
        // "algo de los 80": a decade alone finds anything; "80s" finds the decade.
        return format!("{}s", kept[0]);
    }
    let kept: Vec<&String> = if kept.is_empty() { kept } else { words.iter().filter(|w| !DROP.contains(&w.as_str()) || matches!(w.as_str(), "music" | "musica")).collect() };
    // Words kept as the person typed them where possible ("Bad Bunny", "Rosalía").
    let typed: Vec<&str> = message.split(|c: char| c.is_whitespace() || matches!(c, ',' | '.' | '!' | '?')).filter(|w| !w.is_empty()).collect();
    let mut out: Vec<String> = kept
        .iter()
        .map(|plain| typed.iter().find(|t| crate::routing::normalize(t).trim() == plain.as_str()).map(|t| t.to_string()).unwrap_or_else(|| plain.to_string()))
        .collect();
    // A mood asked for, not a name: "pon algo tranqui en spotify pa estudiar" searched "tranqui
    // estudiar" (devil set, Hector, 22 Nov). Its purpose stays ("para estudiar"), slang is said
    // plainly, and it is searched as music.
    let after = |word: &str| words.iter().position(|w| w == word).and_then(|i| words.get(i + 1)).map(String::as_str);
    if let Some(at) = words.iter().position(|w| w == "pa") {
        if let Some(next) = words.get(at + 1).filter(|n| out.iter().any(|o| crate::routing::normalize(o).trim() == n.as_str())) {
            if let Some(i) = out.iter().position(|o| crate::routing::normalize(o).trim() == next.as_str()) {
                out.insert(i, "para".to_string());
            }
        }
    }
    for word in out.iter_mut() {
        let plain = crate::routing::normalize(word).trim().to_string();
        let said = match plain.as_str() {
            "tranqui" => "tranquila",
            "chilling" => "chill",
            _ => continue,
        };
        *word = said.to_string();
    }
    let has_music = out.iter().any(|w| matches!(crate::routing::normalize(w).trim(), "music" | "musica"));
    if !out.is_empty() && !has_music {
        if words.iter().any(|w| w == "algo") && !matches!(after("algo"), Some("de" | "del")) {
            out.insert(0, "música".to_string());
        } else if words.iter().any(|w| w == "something") && !matches!(after("something"), Some("by" | "from" | "of")) {
            out.push("music".to_string());
        }
    }
    out.join(" ")
}

fn url_encode(text: &str) -> String {
    text.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            b' ' => "%20".to_string(),
            other => format!("%{other:02X}"),
        })
        .collect()
}

fn spotify_installed() -> bool {
    #[cfg(target_os = "windows")]
    {
        let hkcu = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER);
        let hkcr = winreg::RegKey::predef(winreg::enums::HKEY_CLASSES_ROOT);
        hkcu.open_subkey("Software\\Classes\\spotify").is_ok() || hkcr.open_subkey("spotify").is_ok()
    }
    #[cfg(not(target_os = "windows"))]
    {
        false
    }
}

fn open(target: &str) -> Result<(), String> {
    if target.contains(['\n', '\r', '"']) {
        return Err("bad link".into());
    }
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("rundll32.exe").args(["url.dll,FileProtocolHandler", target]).spawn().map(|_| ()).map_err(|e| e.to_string())
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open").arg(target).spawn().map(|_| ()).map_err(|e| e.to_string())
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        std::process::Command::new("xdg-open").arg(target).spawn().map(|_| ()).map_err(|e| e.to_string())
    }
}

enum Key {
    PlayPause,
    Next,
    Previous,
    VolumeUp,
    VolumeDown,
}

fn media_key(key: Key) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        use windows::Win32::UI::Input::KeyboardAndMouse::{keybd_event, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP};
        let code: u8 = match key {
            Key::PlayPause => 0xB3,
            Key::Next => 0xB0,
            Key::Previous => 0xB1,
            Key::VolumeUp => 0xAF,
            Key::VolumeDown => 0xAE,
        };
        unsafe {
            keybd_event(code, 0, KEYEVENTF_EXTENDEDKEY, 0);
            keybd_event(code, 0, KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP, 0);
        }
        Ok(())
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = key;
        Err("media keys are Windows-only for now".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent_core::pick_actions;

    #[test]
    fn music_asks_pick_the_right_action_and_lookalikes_none() {
        let actions = Media.actions();
        let first = |m: &str| pick_actions(m, &actions, 1).first().map(|a| a.id.clone());
        assert_ne!(first("Play devil's advocate against my essay's thesis.").as_deref(), Some("media.play"));
        assert_eq!(first("pon algo de bad bunny en spotify").as_deref(), Some("media.play"));
        assert_eq!(first("play blinding lights on spotify").as_deref(), Some("media.play"));
        assert_eq!(first("ponme musica para estudiar").as_deref(), Some("media.play"), "para = for, not stop");
        assert_ne!(first("pon también lo del cumple, que llego el viernes por la noche").as_deref(), Some("media.play"));
        assert_ne!(first("añade lo de la cena y pon que voy").as_deref(), Some("media.play"));
        assert_eq!(first("pon lo de rosalía").as_deref(), Some("media.play"));
        assert_eq!(first("para la musica").as_deref(), Some("media.pause"));
        assert_eq!(first("skip this song").as_deref(), Some("media.next"));
        assert_eq!(first("skip to the guitar solo").as_deref(), Some("media.seek"));
        assert_eq!(first("skip to the next song").as_deref(), Some("media.next"));
        assert!(Media.fill_in_code("media.play", "Can you play it for me?").is_none());
        assert!(Media.fill_in_code("media.play", "play it on spotify").is_some());
        assert!(Media.fill_in_code("media.play", "play bohemian rhapsody").is_some());
        assert_eq!(first("pausa la musica").as_deref(), Some("media.pause"));
        assert_eq!(first("sube el volumen").as_deref(), Some("media.volume"));
        assert_eq!(first("i want to play football"), None);
        assert_eq!(first("who sang this song in the 80s"), None, "a question about a song");
        assert_eq!(first("pon la mesa"), None);
        assert_eq!(first("stop procrastinating, help me"), None);
        assert_eq!(first("no the one before that one"), None, "the mayor before, not a song");
        assert_eq!(first("no, la anterior"), None, "the answer before");
        assert_eq!(first("y la siguiente?"), None, "the next question");
        assert!(crate::agent_core::maybe_asks("no the one before that one").is_empty());
        assert_eq!(first("previous song").as_deref(), Some("media.previous"));
    }

    #[test]
    fn the_song_is_read_from_the_message() {
        assert_eq!(what_to_play("pon algo de Bad Bunny en spotify"), "Bad Bunny");
        assert_eq!(what_to_play("play blinding lights on spotify pls"), "blinding lights");
        assert_eq!(what_to_play("play some music"), "");
        assert_eq!(what_to_play("i need some focus music for studying"), "focus music for studying");
        assert_eq!(what_to_play("posa musica per estudiar"), "musica per estudiar");
        assert_eq!(what_to_play("quiero escuchar algo de los 80"), "80s");
        assert_eq!(what_to_play("paly bad bunny bro"), "bad bunny");
        assert_eq!(what_to_play("pon algo tranqui en spotify pa estudiar"), "música tranquila para estudiar");
        assert_eq!(what_to_play("play something chill on spotify"), "chill music");
        assert_eq!(what_to_play("pon algo pa motivarme"), "");
    }

    #[test]
    fn the_account_is_not_the_player() {
        let actions = Media.actions();
        for message in ["stop paying for spotify", "wait keep the music one", "cancela spotify que no lo uso", "unsub me from the spotify emails"] {
            assert!(actions.iter().all(|a| crate::agent_core::asks_for(message, a) == 0), "{message}");
        }
        let pause = actions.iter().find(|a| a.id == "media.pause").unwrap();
        assert!(crate::agent_core::asks_for("stop the music", pause) > 0);
        assert_eq!(Media.fill_in_code("media.volume", "baja el volumen").unwrap()["direction"], json!("down"));
        assert_eq!(url_encode("Bad Bunny & co"), "Bad%20Bunny%20%26%20co");
    }
}
