//! Facts about this PC the app reads itself: free disk space and memory. "tell me how much
//! space does my lapotp hav available" got "I do not have access to your device's storage"
//! (Hector, 29 Nov): the app has it, so the app answers, with no engine.

use crate::app_lang::Lang;

fn plain(message: &str) -> String {
    format!(" {} ", crate::routing::normalize(message))
}

/// A word for this computer, typos too ("lapotp", "labtop", "ordenador", "portatil").
fn names_the_pc(plain: &str) -> bool {
    const DEVICE: &[&str] = &[
        " pc ", " computer ", " computador ", " computadora ", " compu ", " ordenador ", " ordinador ", " portatil ", " portatil ", " machine ", " this device ",
        " disk ", " disco ", " disc ", " ssd ", " hard drive ", " harddrive ", " hdd ", " disco duro ", " disc dur ", " c drive ", " drive c ", " unidad c ", " storage ",
        " almacenamiento ", " emmagatzematge ",
    ];
    DEVICE.iter().any(|w| plain.contains(w))
        || plain.split_whitespace().any(|w| (w.starts_with("lap") && (5..=8).contains(&w.chars().count())) || matches!(w, "labtop" | "latop" | "lapto" | "notebook"))
}

/// "how much space is left on my laptop", "cuánto espacio libre tiene mi portátil", "is my disk
/// full?", "how much RAM do I have": a question this PC answers. Not advice ("how do I free up
/// space"), not a phone or a cloud drive, not outer space.
pub fn asked(message: &str) -> bool {
    if message.split_whitespace().count() > 30 || crate::mail_agent::is_material(message) {
        return false;
    }
    let plain = plain(message);
    const NOT: &[&str] = &[
        " phone ", " movil ", " mobil ", " iphone ", " android ", " ipad ", " tablet ", " google drive ", " drive de google ", " icloud ", " onedrive ", " dropbox ", " gmail ",
        " email ", " correo ", " correu ", " inbox ", " outer space ", " espacio exterior ", " in space ", " en el espacio ", " parking ", " how do i ", " how can i ", " how to ",
        " como puedo ", " como libero ", " como hago ", " com puc ", " tips ", " consejos ", " should i buy ", " need for ", " necesito para ", " to install ", " para instalar ",
        " server ", " servidor ", " website ", " web ",
        // "recomiéndame un portátil... y que vaya bien con GreenCube, ¿cuánta RAM?" got this PC's RAM (hater set, m53, 30 Nov).
        " recomiend", " recommend", " comprar", " buy ", " should i get", " que vaya bien", " para greencube", " for greencube", " con greencube", " with greencube",
        " requisitos", " requirements", " necesita greencube", " does greencube need",
    ];
    if NOT.iter().any(|w| plain.contains(w)) {
        return false;
    }
    const SPACE: &[&str] = &[" space ", " storage ", " espacio ", " almacenamiento ", " espai ", " emmagatzematge ", " gb ", " gigas ", " gigs ", " sitio ", " lloc "];
    const FREE: &[&str] = &[
        " free ", " left ", " available ", " availabe ", " avaliable ", " remaining ", " libre ", " libres ", " queda ", " quedan ", " disponible ", " lliure ", " lliures ",
        " how much ", " cuanto ", " cuanta ", " quant ", " quanta ", " full ", " lleno ", " llena ", " ple ", " plena ", " hav ", " have ", " tengo ", " tinc ", " tiene ", " te ",
    ];
    // "is my laptop full or am i fine" went to a file search for "full" (set j, m51, 30 Nov).
    let full = [" full ", " lleno ", " llena ", " ple ", " plena ", " out of space ", " sin espacio ", " sense espai "].iter().any(|w| plain.contains(w));
    // "límpiame el ordenador que va fatal" got a generic cleaning guide (set j, m51, 30 Nov): its real numbers first.
    let slow = [" va fatal", " va lento", " va lenta", " va muy lento", " is slow", " so slow", " running slow", " va lent", " va molt lent", " lagging", " laggy", " limpiame el ordenador", " limpia el ordenador", " clean my pc", " clean my laptop", " clean up my pc", " clean up my laptop", " neteja l ordinador", " neteja m l ordinador"]
        .iter()
        .any(|w| plain.contains(w));
    let space = SPACE.iter().any(|w| plain.contains(w)) || full || [" disk ", " disco ", " ssd ", " hard drive ", " disco duro "].iter().any(|w| plain.contains(w));
    let ram = ram_asked(&plain);
    slow && names_the_pc(&plain) || (space || ram) && names_the_pc(&plain) && FREE.iter().any(|w| plain.contains(w))
        || ram && plain.contains(" ram ") && [" how much ", " cuanta ", " cuanto ", " quanta ", " quant "].iter().any(|w| plain.contains(w))
}

fn ram_asked(plain: &str) -> bool {
    [" ram ", " memoria ram ", " memory ", " memoria "].iter().any(|w| plain.contains(w))
}

fn gb(bytes: u64) -> String {
    // Windows shows sizes in units of 1024³ and calls them GB; the same numbers as File Explorer.
    let value = bytes as f64 / 1_073_741_824.0;
    if value >= 10.0 {
        format!("{value:.0} GB")
    } else {
        format!("{value:.1} GB")
    }
}

/// The answer, in the person's language (English for languages the app has no words for here).
pub fn reply(message: &str, lang: Lang) -> String {
    let asked_plain = plain(message);
    // "how much ram does this thing have" got the disk first (set j, m51, 30 Nov): RAM alone when
    // only RAM is asked.
    let disk_asked = [" space ", " storage ", " espacio ", " almacenamiento ", " espai ", " disk ", " disco ", " disc ", " ssd ", " hard drive ", " gb libres ", " full ", " lleno ", " llena ", " ple "]
        .iter()
        .any(|w| asked_plain.contains(w));
    if ram_asked(&asked_plain) && !disk_asked {
        return ram_line(lang).unwrap_or_default();
    }
    let disks = sysinfo::Disks::new_with_refreshed_list();
    let mut seen: Vec<String> = Vec::new();
    let mut rows: Vec<(String, u64, u64)> = Vec::new();
    for disk in disks.list() {
        let mount = disk.mount_point().to_string_lossy().trim_end_matches('\\').to_string();
        if disk.total_space() == 0 || seen.contains(&mount) {
            continue;
        }
        seen.push(mount.clone());
        rows.push((mount, disk.available_space(), disk.total_space()));
    }
    rows.sort_by(|a, b| a.0.cmp(&b.0));
    let (es, ca) = (lang == Lang::Es, lang == Lang::Ca);
    let mut out = Vec::new();
    match rows.as_slice() {
        [] => out.push(if es { "No he podido leer los discos de este PC." } else if ca { "No he pogut llegir els discos d'aquest PC." } else { "I couldn't read this PC's disks." }.to_string()),
        [(mount, free, total)] => out.push(if es {
            format!("Tu PC tiene **{} libres** de {} ({mount}).", gb(*free), gb(*total))
        } else if ca {
            format!("El teu PC té **{} lliures** de {} ({mount}).", gb(*free), gb(*total))
        } else {
            format!("Your PC has **{} free** of {} ({mount}).", gb(*free), gb(*total))
        }),
        many => {
            out.push(if es { "Espacio libre en este PC:" } else if ca { "Espai lliure en aquest PC:" } else { "Free space on this PC:" }.to_string());
            for (mount, free, total) in many {
                out.push(if es {
                    format!("- **{mount}** {} libres de {}", gb(*free), gb(*total))
                } else if ca {
                    format!("- **{mount}** {} lliures de {}", gb(*free), gb(*total))
                } else {
                    format!("- **{mount}** {} free of {}", gb(*free), gb(*total))
                });
            }
        }
    }
    if rows.iter().any(|(_, free, total)| *free * 10 < *total) {
        out.push(
            if es {
                "Está casi lleno. Si quieres, pídeme que ordene tus Descargas para ver qué sobra."
            } else if ca {
                "És gairebé ple. Si vols, demana'm que endreci les Baixades per veure què sobra."
            } else {
                "It's nearly full. Ask me to tidy your Downloads to see what can go."
            }
            .to_string(),
        );
    }
    let slow = [" fatal", " lento", " lenta", " slow", " lent ", " lagging", " laggy", " limpia", " clean", " neteja"].iter().any(|w| asked_plain.contains(w));
    if ram_asked(&asked_plain) || slow {
        out.extend(ram_line(lang));
    }
    if slow {
        out.push(match lang {
            Lang::Es => "Lo que más ayuda: cerrar programas que no usas (sobre todo el navegador con muchas pestañas) y dejar al menos un 15 % del disco libre. Si quieres, ordeno tus Descargas con un plan que tú confirmas.".to_string(),
            Lang::Ca => "El que més ajuda: tancar programes que no fas servir (sobretot el navegador amb moltes pestanyes) i deixar com a mínim un 15 % del disc lliure. Si vols, endreço les Baixades amb un pla que tu confirmes.".to_string(),
            _ => "What helps most: close programs you aren't using (especially a browser with many tabs) and keep at least 15% of the disk free. I can tidy your Downloads with a plan you confirm.".to_string(),
        });
    }
    out.join("\n\n")
}

fn ram_line(lang: Lang) -> Option<String> {
    let mut system = sysinfo::System::new();
    system.refresh_memory();
    let (total, free) = (system.total_memory(), system.available_memory());
    (total > 0).then(|| match lang {
        Lang::Es => format!("Memoria (RAM): {}, {} libres ahora mismo.", gb(total), gb(free)),
        Lang::Ca => format!("Memòria (RAM): {}, {} lliures ara mateix.", gb(total), gb(free)),
        _ => format!("Memory (RAM): {}, {} free right now.", gb(total), gb(free)),
    })
}

/// "q es lo q mas ocupa en mi ordenador", "what's taking up all my space": got "I can search your
/// files, tell me what it's about" (set j, m51, 30 Nov). The app measures their folders.
pub fn biggest_asked(message: &str) -> bool {
    let plain = plain(message);
    [
        " mas ocupa", " ocupa mas", " ocupan mas", " mas ocupan", " ocupando ", " me ocupa", " taking up", " takes up", " take up space", " using up", " using my space",
        " eating my space", " eating up", " biggest files", " largest files", " biggest file", " largest file", " big files", " heavy files", " archivos grandes",
        " archivos mas grandes", " fitxers grans", " fitxers mes grans", " mes ocupa", " ocupa mes", " pesa mas", " pesan mas", " mas pesa", " mas pesan", " lo que mas pesa",
        " hogging", " what s using", " whats using", " what is using",
    ]
    .iter()
    .any(|w| plain.contains(w))
        && ![" how do i ", " how to ", " como puedo ", " app ", " programa ", " ram ", " memoria "].iter().any(|w| plain.contains(w))
        // "qué pesa más, a kilo of feathers o un kilo de hierro?" got the biggest files (hater set, m53, 30 Nov): weighing and
        // taking room are about the PC only with a word for it.
        && (names_the_pc(&plain) || [" file", " archivo", " fitxer", " carpeta", " folder", " descargas", " downloads", " space", " espacio", " espai", " disco", " storage", " gb"].iter().any(|w| plain.contains(w)))
}

/// The biggest files in their folders (or in one folder), largest first, with each folder's total.
pub fn biggest_reply(home: &std::path::Path, only: Option<&std::path::Path>, lang: Lang) -> String {
    let folders: Vec<std::path::PathBuf> = match only {
        Some(folder) => vec![folder.to_path_buf()],
        None => ["Downloads", "Desktop", "Documents", "Pictures", "Videos", "Music"]
            .iter()
            .filter_map(|n| crate::folder_tidy::places(home, n).into_iter().find(|p| p.is_dir()))
            .collect(),
    };
    let mut files: Vec<(u64, std::path::PathBuf)> = Vec::new();
    let mut totals: Vec<(String, u64)> = Vec::new();
    let mut seen = 0usize;
    for folder in &folders {
        let mut total = 0u64;
        let mut stack = vec![(folder.clone(), 0usize)];
        while let Some((dir, depth)) = stack.pop() {
            let Ok(entries) = std::fs::read_dir(&dir) else { continue };
            for entry in entries.flatten() {
                seen += 1;
                if seen > 40_000 {
                    break;
                }
                let Ok(meta) = entry.metadata() else { continue };
                if meta.is_dir() {
                    if depth < 6 {
                        stack.push((entry.path(), depth + 1));
                    }
                } else {
                    total += meta.len();
                    files.push((meta.len(), entry.path()));
                }
            }
        }
        totals.push((folder.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default(), total));
    }
    files.sort_by(|a, b| b.0.cmp(&a.0));
    totals.sort_by(|a, b| b.1.cmp(&a.1));
    let size = |bytes: u64| if bytes >= 1_073_741_824 { gb(bytes) } else if bytes >= 1_048_576 { format!("{} MB", bytes / 1_048_576) } else { format!("{} KB", (bytes / 1024).max(1)) };
    let (es, ca) = (lang == Lang::Es, lang == Lang::Ca);
    if files.is_empty() {
        return if es { "No he encontrado archivos ahí." } else if ca { "No hi he trobat fitxers." } else { "I found no files there." }.to_string();
    }
    let mut out = vec![if es { "Lo que más ocupa:" } else if ca { "El que més ocupa:" } else { "What takes the most space:" }.to_string()];
    for (bytes, path) in files.iter().take(8) {
        let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let place = path.strip_prefix(home).ok().and_then(|p| p.parent()).map(|p| p.display().to_string()).unwrap_or_default();
        out.push(format!("- **{name}**: {}{}", size(*bytes), if place.is_empty() { String::new() } else { format!(" ({place})") }));
    }
    if only.is_none() && totals.len() > 1 {
        let line = totals.iter().filter(|(_, t)| *t > 0).map(|(n, t)| format!("{n} {}", size(*t))).collect::<Vec<_>>().join(", ");
        out.push(format!("{} {line}.", if es { "Por carpetas:" } else if ca { "Per carpetes:" } else { "By folder:" }));
    }
    out.push(
        if es {
            "No borro nada; si quieres, ordeno una carpeta con un plan que tú confirmas."
        } else if ca {
            "No esborro res; si vols, endreço una carpeta amb un pla que tu confirmes."
        } else {
            "I don't delete anything; I can tidy a folder with a plan you confirm."
        }
        .to_string(),
    );
    out.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn storage_questions_typed_any_way_are_asked() {
        for ask in [
            "tell me how much space does my lapotp hav available",
            "how much free space is on my laptop",
            "is my disk full?",
            "cuanto espacio libre tiene mi portatil",
            "cuánto me queda de almacenamiento en el ordenador",
            "quant espai lliure té el meu ordinador?",
            "how much storage is left on my pc",
            "how much RAM do I have",
            "how much space my labtop got left",
        ] {
            assert!(asked(ask), "{ask}");
        }
    }

    #[test]
    fn lookalikes_are_not_storage_questions() {
        for ask in [
            "how much space is there in the solar system",
            "how do I free up space on my laptop?",
            "how much storage does my phone have",
            "how much space is left in my google drive",
            "how much space do I need to install GreenCube",
            "explain how memory works in the brain",
            "how much space is in my email inbox",
        ] {
            assert!(!asked(ask), "{ask}");
        }
    }

    #[test]
    fn full_and_biggest_and_ram_only() {
        assert!(asked("is my laptop full or am i fine"));
        assert!(asked("límpiame el ordenador que va fatal"));
        assert!(asked("my laptop is slow, what should I do"), "its real numbers and two tips beat a generic guide");
        assert!(!asked("my code is slow, how do I speed up this loop"));
        assert!(!reply("how much ram does this thing have", Lang::En).contains("(C:)"));
        assert!(biggest_asked("q es lo q mas ocupa en mi ordenador"));
        assert!(biggest_asked("what's taking up all my space"));
        assert!(!biggest_asked("which app uses the most RAM"));
        assert!(!biggest_asked("quick: qué pesa más, a kilo of feathers o un kilo de hierro?"));
        let home = std::env::temp_dir().join("gc-biggest");
        std::fs::create_dir_all(home.join("Downloads")).unwrap();
        std::fs::write(home.join("Downloads").join("big.mp4"), vec![0u8; 3_000_000]).unwrap();
        std::fs::write(home.join("Downloads").join("small.txt"), b"x").unwrap();
        let said = biggest_reply(&home, None, Lang::En);
        assert!(said.contains("- **big.mp4**: 2 MB (Downloads)"), "{said}");
    }

    #[test]
    fn the_reply_names_the_free_space() {
        let said = reply("how much space is left on my laptop", Lang::En);
        assert!(said.contains("free") || said.contains("couldn't"), "{said}");
        assert!(!reply("cuanto espacio libre tiene mi portatil", Lang::Es).contains("free "));
    }
}
