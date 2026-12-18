//! "Clean up my Downloads": the app tidies a folder itself, step by step, and the
//! engine never touches a file. A plan first (what goes where, which files are copies,
//! which installers are old); nothing moves until the person clicks; nothing is ever
//! deleted (copies and old installers go to their own folders to look at); no file is
//! overwritten; only the folder's own files are touched, never what is inside its
//! folders; every move is written down so one click puts everything back.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// The note the app keeps in the tidied folder, to put everything back.
pub const UNDO_FILE: &str = ".greencube-tidy-undo.json";

/// Where a file goes, by its kind.
fn kind_folder(ext: &str) -> &'static str {
    match ext {
        "jpg" | "jpeg" | "png" | "gif" | "webp" | "heic" | "bmp" | "svg" | "tif" | "tiff" | "avif" => "Images",
        "pdf" | "doc" | "docx" | "odt" | "rtf" | "txt" | "md" | "pages" | "epub" => "Documents",
        "xls" | "xlsx" | "ods" | "csv" | "numbers" => "Spreadsheets",
        "ppt" | "pptx" | "odp" | "key" => "Presentations",
        "mp4" | "mov" | "mkv" | "avi" | "webm" | "wmv" | "m4v" => "Videos",
        "mp3" | "wav" | "flac" | "m4a" | "ogg" | "aac" | "wma" => "Music",
        "zip" | "rar" | "7z" | "tar" | "gz" | "tgz" | "bz2" | "xz" => "Archives",
        "exe" | "msi" | "msix" | "appx" | "dmg" | "pkg" => "Installers",
        "iso" | "img" => "Disk images",
        "html" | "css" | "js" | "ts" | "py" | "json" | "xml" | "rs" | "java" | "c" | "cpp" | "h" | "ipynb" => "Code",
        "ttf" | "otf" | "woff" | "woff2" => "Fonts",
        _ => "Other",
    }
}

/// Files a tidy never moves: half-finished downloads, shortcuts, the folder's own settings.
fn left_alone(name: &str) -> bool {
    let lower = name.to_lowercase();
    lower.starts_with('.')
        || lower == "desktop.ini"
        || lower == "thumbs.db"
        || lower == UNDO_FILE
        || [".crdownload", ".part", ".partial", ".download", ".tmp", ".lnk", ".url"].iter().any(|e| lower.ends_with(e))
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Move {
    pub from: PathBuf,
    pub to: PathBuf,
    /// Why: "Images", "a copy of report.pdf", "an installer older than 30 days".
    pub why: String,
}

#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Plan {
    pub folder: PathBuf,
    pub moves: Vec<Move>,
    /// How many files of each kind move, for the summary ("Images: 41").
    pub by_kind: Vec<(String, usize)>,
    pub copies: usize,
    pub old_installers: usize,
    /// Files left where they are, and why (in use, left alone on purpose).
    pub left: Vec<(String, String)>,
    /// Where the copies and the old installers go, as named on disk.
    pub copies_folder: String,
    pub old_installers_folder: String,
}

struct Found {
    path: PathBuf,
    name: String,
    ext: String,
    size: u64,
    age_days: u64,
    month: String,
}

fn found_in(folder: &Path) -> std::io::Result<(Vec<Found>, Vec<(String, String)>)> {
    let mut files = Vec::new();
    let mut left = Vec::new();
    let now = std::time::SystemTime::now();
    for entry in std::fs::read_dir(folder)? {
        let Ok(entry) = entry else { continue };
        let name = entry.file_name().to_string_lossy().to_string();
        let Ok(meta) = entry.metadata() else { continue };
        if !meta.is_file() {
            continue;
        }
        if left_alone(&name) {
            left.push((name, "left alone on purpose".to_string()));
            continue;
        }
        let ext = Path::new(&name).extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        let age_days = meta.modified().ok().and_then(|m| now.duration_since(m).ok()).map_or(0, |d| d.as_secs() / 86_400);
        let month = meta.modified().map(month_of).unwrap_or_default();
        files.push(Found { path: entry.path(), name, ext, size: meta.len(), age_days, month });
    }
    files.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    Ok((files, left))
}

/// The same bytes: same size first (cheap), then the whole file compared.
fn same_bytes(a: &Path, b: &Path) -> bool {
    match (std::fs::read(a), std::fs::read(b)) {
        (Ok(x), Ok(y)) => x == y,
        _ => false,
    }
}

/// "report (1).pdf", "report - Copy.pdf", "report copy.pdf": named like a copy of another.
fn named_like_a_copy(name: &str) -> bool {
    let stem = Path::new(name).file_stem().map(|s| s.to_string_lossy().to_lowercase()).unwrap_or_default();
    let trimmed = stem.trim_end();
    trimmed.ends_with(')') && trimmed.rfind(" (").is_some_and(|at| trimmed[at + 2..trimmed.len() - 1].chars().all(|c| c.is_ascii_digit()))
        || trimmed.ends_with(" - copy")
        || trimmed.ends_with(" copy")
        || trimmed.ends_with(" - copia")
        || trimmed.ends_with(" copia")
}

/// A name in `dir` that nothing has yet: "photo.jpg", else "photo (2).jpg", "photo (3).jpg"...
fn free_name(dir: &Path, name: &str, taken: &mut Vec<PathBuf>) -> PathBuf {
    let first = dir.join(name);
    if !first.exists() && !taken.contains(&first) {
        taken.push(first.clone());
        return first;
    }
    let path = Path::new(name);
    let stem = path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let ext = path.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    for n in 2.. {
        let candidate = dir.join(format!("{stem} ({n}){ext}"));
        if !candidate.exists() && !taken.contains(&candidate) {
            taken.push(candidate.clone());
            return candidate;
        }
    }
    unreachable!()
}

/// A folder's name in the person's language: a Spanish Downloads gets "Imágenes", not
/// "Images". The app's own eight languages; any other keeps the English name.
pub fn folder_name(kind: &str, lang: crate::app_lang::Lang) -> String {
    use crate::app_lang::Lang;
    let names: [&str; 7] = match kind {
        "Images" => ["Imágenes", "Imatges", "Images", "Imagens", "Immagini", "Bilder", "Afbeeldingen"],
        "Documents" => ["Documentos", "Documents", "Documents", "Documentos", "Documenti", "Dokumente", "Documenten"],
        "Spreadsheets" => ["Hojas de cálculo", "Fulls de càlcul", "Tableurs", "Planilhas", "Fogli di calcolo", "Tabellen", "Spreadsheets"],
        "Presentations" => ["Presentaciones", "Presentacions", "Présentations", "Apresentações", "Presentazioni", "Präsentationen", "Presentaties"],
        "Videos" => ["Vídeos", "Vídeos", "Vidéos", "Vídeos", "Video", "Videos", "Video's"],
        "Music" => ["Música", "Música", "Musique", "Música", "Musica", "Musik", "Muziek"],
        "Archives" => ["Comprimidos", "Comprimits", "Archives", "Compactados", "Archivi", "Archive", "Archieven"],
        "Installers" => ["Instaladores", "Instal·ladors", "Installateurs", "Instaladores", "Programmi di installazione", "Installationsprogramme", "Installatiebestanden"],
        "Disk images" => ["Imágenes de disco", "Imatges de disc", "Images disque", "Imagens de disco", "Immagini disco", "Datenträgerabbilder", "Schijfkopieën"],
        "Code" => ["Código", "Codi", "Code", "Código", "Codice", "Code", "Code"],
        "Fonts" => ["Fuentes", "Fonts", "Polices", "Fontes", "Caratteri", "Schriftarten", "Lettertypen"],
        "Copies to check" => ["Copias para revisar", "Còpies per revisar", "Copies à vérifier", "Cópias para verificar", "Copie da controllare", "Kopien zum Prüfen", "Kopieën om te controleren"],
        "Older than a month" => ["De hace más de un mes", "De fa més d'un mes", "De plus d'un mois", "Com mais de um mês", "Più vecchi di un mese", "Älter als ein Monat", "Ouder dan een maand"],
        "Other" => ["Otros", "Altres", "Autres", "Outros", "Altro", "Sonstiges", "Overig"],
        _ => return kind.to_string(),
    };
    match lang {
        Lang::Es => names[0],
        Lang::Ca => names[1],
        Lang::Fr => names[2],
        Lang::Pt => names[3],
        Lang::It => names[4],
        Lang::De => names[5],
        Lang::Nl => names[6],
        Lang::En => kind,
    }
    .to_string()
}

/// What a tidy of `folder` would do, folders named in English. Nothing on disk changes.
pub fn plan(folder: &Path) -> std::io::Result<Plan> {
    plan_in(folder, crate::app_lang::Lang::En)
}

/// What a tidy of `folder` would do, folders named in `lang`. Nothing on disk changes.
pub fn plan_in(folder: &Path, lang: crate::app_lang::Lang) -> std::io::Result<Plan> {
    let (files, left) = found_in(folder)?;
    let mut taken: Vec<PathBuf> = Vec::new();
    let mut moves = Vec::new();
    let mut counts: HashMap<&'static str, usize> = HashMap::new();
    let mut months: HashMap<String, usize> = HashMap::new();
    let by_month = is_picture_folder(folder);
    let (mut copies, mut old_installers) = (0, 0);
    // Copies: the same bytes as a file already kept. The original is the one not named like
    // a copy, else the older name in order.
    let mut kept_by_size: HashMap<u64, Vec<usize>> = HashMap::new();
    let mut copy_of: HashMap<usize, usize> = HashMap::new();
    let mut order: Vec<usize> = (0..files.len()).collect();
    order.sort_by_key(|&i| (named_like_a_copy(&files[i].name), files[i].name.to_lowercase()));
    for &i in &order {
        if files[i].size == 0 {
            continue;
        }
        let same_size = kept_by_size.entry(files[i].size).or_default();
        if let Some(&original) = same_size.iter().find(|&&j| same_bytes(&files[i].path, &files[j].path)) {
            copy_of.insert(i, original);
        } else {
            same_size.push(i);
        }
    }
    for (i, file) in files.iter().enumerate() {
        let (dir, why) = if let Some(&original) = copy_of.get(&i) {
            copies += 1;
            (folder.join(folder_name("Copies to check", lang)), format!("a copy of {}", files[original].name))
        } else if kind_folder(&file.ext) == "Installers" && file.age_days > 30 {
            old_installers += 1;
            (folder.join(folder_name("Installers", lang)).join(folder_name("Older than a month", lang)), "an installer older than a month".to_string())
        } else if by_month && kind_folder(&file.ext) == "Images" && !file.month.is_empty() {
            *months.entry(file.month.clone()).or_default() += 1;
            (folder.join(&file.month), file.month.clone())
        } else if same_name(&folder_name(kind_folder(&file.ext), lang), folder) || same_name(kind_folder(&file.ext), folder) {
            // "organiza mis documentos" planned a Documents folder inside Documents (set j, m51, 30 Nov):
            // a file already in the folder for its kind stays.
            continue;
        } else {
            let kind = kind_folder(&file.ext);
            *counts.entry(kind).or_default() += 1;
            (folder.join(folder_name(kind, lang)), folder_name(kind, lang))
        };
        let to = free_name(&dir, &file.name, &mut taken);
        moves.push(Move { from: file.path.clone(), to, why });
    }
    let mut by_kind: Vec<(String, usize)> = counts.into_iter().map(|(k, n)| (folder_name(k, lang), n)).chain(months).collect();
    by_kind.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    let copies_folder = folder_name("Copies to check", lang);
    let old_installers_folder = format!("{}/{}", folder_name("Installers", lang), folder_name("Older than a month", lang));
    Ok(Plan { folder: folder.to_path_buf(), moves, by_kind, copies, old_installers, left, copies_folder, old_installers_folder })
}

/// The plan without the files the person said to leave alone: "tidy my escritorio pero no toques
/// la shopping list" planned to move the shopping list (fresh set, m32 and m33, 23 Nov). The
/// words after "don't touch / except / pero no toques / menys" that are in a file's name keep
/// that file where it is, listed as left alone.
pub fn leaving_out(mut plan: Plan, message: &str) -> Plan {
    let plain = format!(" {} ", crate::routing::normalize(message));
    const KEEP: &[&str] = &[
        " dont touch ", " don t touch ", " do not touch ", " leave ", " except ", " but not ", " apart from ", " pero no toques ", " no toques ", " sin tocar ", " menos ",
        " excepto ", " salvo ", " deja ", " pero deja ", " no toquis ", " menys ", " excepte ", " tret de ", " deixa ",
        // "no muevas el ensayo, déjalo donde está" (fresh set e, m37, 24 Nov).
        " no muevas ", " no lo muevas ", " no la muevas ", " dont move ", " don t move ", " do not move ", " no moguis ",
        // "tidy my descargas pls, but keep las fotos where they are" moved the photos (set g, m41, 25 Nov).
        " keep ", " but keep ", " manten ", " mantén ", " conserva ", " mantingues ",
    ];
    // Said after: "pero no toques la shopping list". Said before: "pero el juego viejo ese ni lo
    // toques", "but the movie, leave it alone" (fresh set b, m34, 23 Nov).
    const AFTER_IT: &[&str] = &[" ni lo toques", " ni la toques", " ni los toques", " no lo toques", " no la toques", " no los toques", " leave it alone", " leave them alone", " ni el toquis", " no el toquis", " no la toquis", " deixa l", " dejalo", " dejala", " no lo muevas"];
    let before_marker = AFTER_IT.iter().filter_map(|k| plain.find(k)).min();
    let (from, to) = match before_marker {
        Some(end) => {
            let start = [" pero ", " but ", " pero el ", " però ", " y ", " and "].iter().filter_map(|b| plain[..end].rfind(b).map(|i| i + b.len())).max().unwrap_or(0);
            (start, end)
        }
        None => match KEEP.iter().filter_map(|k| plain.find(k).map(|i| i + k.len())).min() {
            Some(at) => (at, plain.len()),
            None => return plan,
        },
    };
    const SKIP: &[&str] = &["the", "my", "la", "el", "los", "las", "les", "mi", "mis", "meu", "meva", "file", "archivo", "fitxer", "that", "this", "ese", "esa", "aquest", "aquesta", "alone", "en", "paz", "quieta", "quieto", "viejo", "vieja", "old", "vell", "vella",
        // A second "leave" said later rides on the first ("leave the pdfs where they are ... actually also don't touch
        // the game installer"): only the first four words were read, so the installer moved (set j, m52, 30 Nov).
        "where", "they", "are", "actually", "also", "too", "pls", "porfa", "please", "donde", "estan", "esta", "tambien", "tampoco", "touch", "dont", "don", "move", "leave", "toques", "muevas", "deja", "where", "its", "it's", "is"];
    let mut words: Vec<String> = plain[from..to].split_whitespace().filter(|w| w.chars().count() >= 3 && !SKIP.contains(w)).take(10).map(str::to_string).collect();
    // The same thing in the other language its file may be named in: "el juego" is "setup_old_game".
    let others: Vec<String> = words.iter().flat_map(|w| crate::files_agent::same_in_other_languages(w).iter().map(|o| o.to_string())).collect();
    words.extend(others);
    if words.is_empty() {
        return plan;
    }
    // "no toques los pdf", "leave the photos": a kind of file, by its extension. The PDFs were moved
    // (set g, m40c, 25 Nov): only the name without its extension was compared.
    const KINDS: &[(&[&str], &[&str])] = &[
        (&["pdf", "pdfs"], &["pdf"]),
        (&["fotos", "foto", "imagenes", "imagen", "photos", "photo", "pictures", "images", "imatges", "imatge", "pics"], &["jpg", "jpeg", "png", "gif", "webp", "heic", "bmp"]),
        (&["videos", "video", "pelis", "peli", "movies", "movie"], &["mp4", "mov", "mkv", "avi", "webm"]),
        (&["canciones", "musica", "music", "songs", "cancons", "audio"], &["mp3", "wav", "flac", "m4a", "ogg"]),
        (&["word", "docx", "documentos", "documents", "docs"], &["docx", "doc", "odt", "pdf", "txt"]),
        (&["instaladores", "installers", "exe", "programas", "programs"], &["exe", "msi"]),
    ];
    let kept_exts: Vec<&str> = KINDS.iter().filter(|(said, _)| said.iter().any(|s| words.iter().any(|w| w == s))).flat_map(|(_, exts)| exts.iter().copied()).collect();
    let (kept, moves): (Vec<Move>, Vec<Move>) = plan.moves.into_iter().partition(|m| {
        let name = crate::routing::normalize(&m.from.file_stem().map(|s| s.to_string_lossy().replace(['_', '-', '.'], " ")).unwrap_or_default());
        let ext = m.from.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        words.iter().any(|w| name.split_whitespace().any(|n| n == w)) || (!ext.is_empty() && kept_exts.contains(&ext.as_str()))
    });
    plan.moves = moves;
    for m in kept {
        if m.why.starts_with("a copy of") {
            plan.copies = plan.copies.saturating_sub(1);
        } else if m.why.starts_with("an installer") {
            plan.old_installers = plan.old_installers.saturating_sub(1);
        } else if let Some(entry) = plan.by_kind.iter_mut().find(|(kind, _)| *kind == m.why) {
            entry.1 = entry.1.saturating_sub(1);
        }
        let name = m.from.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        plan.left.push((name, "you asked to leave it alone".to_string()));
    }
    plan.by_kind.retain(|(_, n)| *n > 0);
    plan
}

/// The moves made, written down before and after each one so nothing is lost if the app
/// stops half way.
#[derive(Debug, Default, serde::Serialize, serde::Deserialize)]
struct UndoNote {
    moves: Vec<Move>,
}

/// Carries out `plan`: each file moved only if it is still there and its new place is still
/// free (a rename, so nothing is copied or lost). Returns (moved, skipped with why).
pub fn apply(plan: &Plan) -> std::io::Result<(usize, Vec<(String, String)>)> {
    let note_path = plan.folder.join(UNDO_FILE);
    let mut note = UndoNote::default();
    let mut skipped = Vec::new();
    for m in &plan.moves {
        let name = m.from.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        if !m.from.is_file() {
            skipped.push((name, "it is no longer there".to_string()));
            continue;
        }
        if m.to.exists() {
            skipped.push((name, "something already has that name there".to_string()));
            continue;
        }
        if let Some(dir) = m.to.parent() {
            std::fs::create_dir_all(dir)?;
        }
        match std::fs::rename(&m.from, &m.to) {
            Ok(()) => {
                note.moves.push(m.clone());
                std::fs::write(&note_path, serde_json::to_string_pretty(&note).unwrap_or_default())?;
            }
            Err(error) => skipped.push((name, format!("it could not be moved ({error}); it may be open"))),
        }
    }
    Ok((note.moves.len(), skipped))
}

/// Puts back every file the last tidy of `folder` moved, newest first, and removes the
/// folders it made if they are left empty. Returns (put back, not put back with why).
pub fn undo(folder: &Path) -> std::io::Result<(usize, Vec<(String, String)>)> {
    let note_path = folder.join(UNDO_FILE);
    // Nothing tidied here yet: nothing to undo. "deshaz" after "ya está ordenada" showed "The system
    // cannot find the file specified. (os error 2)" (fresh set e, m37, 24 Nov).
    if !note_path.exists() {
        return Ok((0, Vec::new()));
    }
    let note: UndoNote = serde_json::from_str(&std::fs::read_to_string(&note_path)?).unwrap_or_default();
    let mut back = 0;
    let mut kept = Vec::new();
    let mut made_dirs: Vec<PathBuf> = Vec::new();
    for m in note.moves.iter().rev() {
        let name = m.to.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        if m.from.exists() {
            kept.push((name, "a new file has its old name".to_string()));
            continue;
        }
        match std::fs::rename(&m.to, &m.from) {
            Ok(()) => {
                back += 1;
                if let Some(dir) = m.to.parent() {
                    made_dirs.push(dir.to_path_buf());
                }
            }
            Err(error) => kept.push((name, format!("it could not be moved back ({error})"))),
        }
    }
    // Deepest first, and only the empty ones.
    made_dirs.sort_by_key(|d| std::cmp::Reverse(d.components().count()));
    made_dirs.dedup();
    for dir in made_dirs {
        let _ = std::fs::remove_dir(&dir);
        if let Some(parent) = dir.parent().filter(|p| *p != folder) {
            let _ = std::fs::remove_dir(parent);
        }
    }
    if kept.is_empty() {
        let _ = std::fs::remove_file(&note_path);
    }
    Ok((back, kept))
}

/// The folder a message names (Downloads, Desktop, Documents), with no tidy word needed: for
/// when the classifier, not the rules, heard the ask ("my desktop is full of crap again,
/// fix it").
pub fn folder_named(message: &str, home: &Path) -> Option<PathBuf> {
    let plain = format!(" {} ", crate::routing::normalize(message));
    const FOLDERS: &[(&str, &[&str])] = &[
        ("Downloads", &[" downloads ", " download ", " descargas ", " baixades ", " descarregues ", " telechargements ", " transferencias ", " scaricati ", " downloads folder "]),
        ("Desktop", &[" desktop ", " escritorio ", " escriptori ", " bureau ", " ambiente de trabalho ", " area de trabalho ", " scrivania ", " schreibtisch ", " bureaublad "]),
        ("Documents", &[" documents ", " documentos ", " documenti ", " dokumente ", " documenten "]),
        ("Screenshots", SCREENSHOT_WORDS),
        ("Pictures", PICTURE_WORDS),
    ];
    let name = FOLDERS.iter().find(|(_, words)| words.iter().any(|w| has_word(&plain, w)))?.0;
    places(home, name).into_iter().find(|p| p.is_dir())
}

/// "qué tengo en Downloads? list it", "what's on my desktop": the folder to list. It got the canned
/// "I can search your files" line (fresh set f, m39, 24 Nov). None for a tidy, a search or advice.
pub fn listing_asked(message: &str, home: &Path) -> Option<PathBuf> {
    if is_pasted_block(message) {
        return None;
    }
    let plain = format!(" {} ", crate::routing::normalize(message));
    let asks = [" list ", " lista ", " llista ", " what s in ", " whats in ", " what is in ", " what s on ", " whats on ", " que tengo en ", " que hay en ", " que tinc a ", " que hi ha a ",
        " show me my ", " ensename ", " muestrame ", " ensenya m "]
        .iter()
        .any(|w| plain.contains(w));
    let other_job = [" ordena", " organiza", " tidy", " clean", " limpia", " endreca", " sort ", " busca", " find ", " how ", " como ", " com ", " where", " donde", " on es ", " dnd ", " shopping list", " lista de la compra", " llista de la compra",
        // One file in it, not the list: "el video de la clase q tengo en descargas, me lo resumes?" got the listing (set i, m53, 30 Nov).
        " resum", " summar", " el video", " la foto", " el pdf", " the video", " the photo", " the pdf", " what s in it", " explica", " es seguro", " is it safe", " safe to"].iter().any(|w| plain.contains(w));
    if !asks || other_job {
        return None;
    }
    folder_named(message, home)
}

/// The files and folders right inside `folder`, folders first, at most 40 names.
pub fn listing(folder: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(folder) else { return Vec::new() };
    let mut dirs: Vec<String> = Vec::new();
    let mut files: Vec<String> = Vec::new();
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if name.starts_with('.') || name.eq_ignore_ascii_case("desktop.ini") || name.starts_with('~') {
            continue;
        }
        if e.path().is_dir() {
            dirs.push(format!("{name}/"));
        } else {
            files.push(name);
        }
    }
    dirs.sort_by_key(|n| n.to_lowercase());
    files.sort_by_key(|n| n.to_lowercase());
    dirs.into_iter().chain(files).take(40).collect()
}

/// "Tinc fitxers repetits a Baixades?", "any duplicates in my downloads?": the folder whose exact
/// copies are asked about. It got the canned "I can search your files" line (fresh set f, m38, 24 Nov).
/// None when no copies are asked about or no folder is named.
/// Notes or a handout pasted in: a question about their folders is a line, not 60 words. Pasted bio notes
/// ("copied from the board") got "Sí, copias exactas en Downloads" (enemy set, m70, 6 Dec).
pub fn is_pasted_block(message: &str) -> bool {
    message.split_whitespace().count() > 60
}

/// What the person typed around notes they pasted: the first and the last line. "draw them for NaCl" inside
/// chemistry notes is the notes talking, not an ask (enemy set, m73, 6 Dec: an unasked forces diagram).
pub fn own_words(message: &str) -> String {
    let lines: Vec<&str> = message.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    if !is_pasted_block(message) || lines.len() <= 2 {
        return message.to_string();
    }
    // An exam question asks in the sentence before its options; the story it tells first is no ask. One that quoted a
    // customer's letter was answered with a document (14 Dec).
    let first = if has_options(message) && is_pasted_block(lines[0]) {
        lines[0].split_inclusive(['.', '?', '!']).filter(|s| !s.trim().is_empty()).next_back().unwrap_or(lines[0]).trim()
    } else {
        lines[0]
    };
    format!("{first}\n{}", lines[lines.len() - 1])
}

/// A question with the options to choose from: three lines in a row that open with A, B and C.
pub fn has_options(message: &str) -> bool {
    let mut seen = 0;
    message.lines().map(str::trim).filter(|l| !l.is_empty()).any(|line| {
        let mut chars = line.trim_start_matches('(').chars();
        let letter = chars.next().map(|c| c.to_ascii_uppercase());
        let marked = matches!(chars.next(), Some(')' | '.'));
        seen = match letter {
            Some(c) if marked && c == ['A', 'B', 'C'][seen] => seen + 1,
            Some('A') if marked => 1,
            _ => 0,
        };
        seen == 3
    })
}

pub fn duplicates_asked(message: &str, home: &Path) -> Option<PathBuf> {
    if is_pasted_block(message) {
        return None;
    }
    let plain = format!(" {} ", crate::routing::normalize(message));
    let asks = [" repetid", " repetit", " duplicad", " duplicat", " duplicate", " copies", " copias", " copia ", " dobles", " repeated", " same file", " mismo archivo", " mateix fitxer",
        // "are the two beach pictures the same?" (set g, m40c, 25 Nov).
        " the same", " identical", " iguales", " son igual", " iguals", " identiques", " identicas"]
        .iter()
        .any(|w| plain.contains(w));
    let deletes = [" borra", " elimina", " delete", " esborra", " remove", " quita"].iter().any(|w| plain.contains(w));
    let of_files = crate::files_agent::FILE_WORDS.iter().chain(crate::files_agent::PHOTO_WORDS).any(|w| plain.contains(w)) || folder_named(message, home).is_some();
    if !asks || deletes || !of_files {
        return None;
    }
    // No folder named: the one where their copies usually are, when a file there has a word of the message.
    folder_named(message, home).or_else(|| {
        let downloads = [home.join("Downloads"), home.join("OneDrive").join("Downloads")].into_iter().find(|p| p.is_dir())?;
        let names: Vec<String> = std::fs::read_dir(&downloads).ok()?.flatten().map(|e| crate::routing::normalize(&e.file_name().to_string_lossy().replace(['_', '-', '.', '(', ')'], " "))).collect();
        plain.split_whitespace().filter(|w| w.chars().count() >= 4).any(|w| names.iter().any(|n| n.split_whitespace().any(|x| x == w))).then_some(downloads)
    })
    .or_else(|| {
        // "do i have any duplicate files": no folder named. The first of their folders that has
        // exact copies, else Downloads, where copies usually are (set j, m51, 30 Nov: "found none").
        let folders: Vec<PathBuf> = ["Downloads", "Desktop", "Documents", "Pictures"].iter().filter_map(|n| places(home, n).into_iter().find(|p| p.is_dir())).collect();
        folders.iter().find(|f| plan(f).is_ok_and(|p| p.copies > 0)).or(folders.first()).cloned()
    })
}

/// "abreme la carpeta de descargsa", "OPEN MY SCREENSHOTS FOLDER": one of their folders to open.
/// It was taken for a file named "carpeta descargsa" and they were asked to drop it in the chat
/// (set j, m51, 30 Nov). None without an open word, or with a file asked for inside it.
pub fn open_folder_asked(message: &str, home: &Path) -> Option<PathBuf> {
    let plain = format!(" {} ", crate::routing::normalize(message));
    const OPEN: &[&str] = &[" open ", " abre ", " abreme ", " abrir ", " obre ", " obre m ", " obrir ", " show me the folder", " take me to ", " go to ", " llevame a ", " ves a ", " ensename la carpeta", " muestrame la carpeta"];
    const FOLDER: &[&str] = &[" folder", " carpeta", " directorio", " directory", " dossier"];
    const A_FILE: &[&str] = &[" pdf", " file ", " archivo", " fitxer", " fichero", " foto ", " photo ", " the latest ", " el ultimo ", " la ultima ", " document "];
    if !OPEN.iter().any(|w| plain.contains(w)) || A_FILE.iter().any(|w| plain.contains(w)) {
        return None;
    }
    let short = plain.split_whitespace().count() <= 5;
    if !short && !FOLDER.iter().any(|w| plain.contains(w)) {
        return None;
    }
    folder_named(message, home).or_else(|| {
        const MORE: &[(&str, &[&str])] = &[
            ("Music", &[" music ", " musica ", " musica folder "]),
            ("Videos", &[" videos ", " videos folder ", " mis videos ", " els meus videos "]),
        ];
        let name = MORE.iter().find(|(_, words)| words.iter().any(|w| plain.contains(w)))?.0;
        places(home, name).into_iter().find(|p| p.is_dir())
    })
}

/// A kind's folder name is the folder itself: "Documents" (or "Documentos") inside Documents.
fn same_name(kind: &str, folder: &Path) -> bool {
    folder.file_name().is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case(kind))
}

/// Words that look like a folder's name with a typo but are other words: "descargar" is to
/// download, not Downloads.
const NOT_A_TYPO: &[&str] = &["descargar", "descargo", "descargue", "descarga", "capturar", "documentar", "document", "documento", "escritor", "descriptor"];

/// The word (or words) in the message, or a single long word typed one or two letters off:
/// "captruas" is "capturas", "descargsa" is "descargas" (set j, m51, 30 Nov).
pub fn has_word(plain: &str, word: &str) -> bool {
    if plain.contains(word) {
        return true;
    }
    let target: Vec<char> = word.trim().chars().collect();
    if word.trim().contains(' ') || target.len() < 6 {
        return false;
    }
    let most = if target.len() >= 9 { 2 } else { 1 };
    plain.split_whitespace().any(|token| {
        let typed: Vec<char> = token.chars().collect();
        typed.len().abs_diff(target.len()) <= most && !NOT_A_TYPO.contains(&token) && typos_apart(&typed, &target) <= most
    })
}

/// Letters to change, add, drop or swap with the next one to turn `a` into `b` (optimal string
/// alignment distance).
fn typos_apart(a: &[char], b: &[char]) -> usize {
    let (n, m) = (a.len(), b.len());
    let mut d = vec![vec![0usize; m + 1]; n + 1];
    for (i, row) in d.iter_mut().enumerate() {
        row[0] = i;
    }
    for j in 0..=m {
        d[0][j] = j;
    }
    for i in 1..=n {
        for j in 1..=m {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            d[i][j] = (d[i - 1][j] + 1).min(d[i][j - 1] + 1).min(d[i - 1][j - 1] + cost);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                d[i][j] = d[i][j].min(d[i - 2][j - 2] + 1);
            }
        }
    }
    d[n][m]
}

/// The folder a message asks to tidy: "clean up my Downloads", "ordena mi escritorio",
/// "range mes téléchargements". None for advice ("how do I organise my downloads?"), for
/// anything without a folder named ("clean up this essay"), and for a folder not found.
pub fn folder_asked(message: &str, home: &Path) -> Option<PathBuf> {
    // A long brief or pasted text is material to work on, not a tidy.
    if crate::mail_agent::is_material(message) {
        return None;
    }
    let plain = format!(" {} ", crate::routing::normalize(message));
    const TIDY: &[&str] = &[
        " clean up ", " clean out ", " cleanup ", " tidy ", " tidy up ", " organize ", " organise ", " sort out ", " sort my ", " declutter ",
        " ordena ", " ordename ", " organiza ", " organizame ", " limpia ", " limpiame ", " arregla ", " poner orden ", " pon orden ",
        " endreca ", " endrecar ", " endrecam ", " neteja ", " netejar ", " organitza ", " organitzar ", " range ", " ranger ", " nettoie ", " organise ", " trie ", " arruma ", " organiza ", " limpa ",
        " riordina ", " pulisci ", " sistema la ", " sistemare ", " sort it", " sort ", " raum ", " aufraumen ", " sortiere ", " ruim ", " opruimen ", " organizar ", " ordenar ", " limpiar ",
        " arreglar", " arreglamelo", " me lo puedes arreglar", " fix it up", " fix up ", " posar ordre", " endreca m ", " endrecam ",
        // "ordena las fotos por meses", "pots posar les captures en carpetes per mesos" got no plan (set j, m51, 30 Nov).
        " en carpetes", " en carpetas", " in folders", " into folders", " per mesos", " por meses", " by month", " por mes ", " per mes ",
    ];
    const ADVICE: &[&str] = &[" how do i ", " how to ", " how can i ", " should i ", " como ", " comment ", " come si ", " wie ", " hoe ", " tips ", " consejos "];
    if !TIDY.iter().any(|w| plain.contains(w)) || ADVICE.iter().any(|w| plain.contains(w)) {
        return None;
    }
    const FOLDERS: &[(&str, &[&str])] = &[
        // Said without the folder's name: "lo que me bajo de internet" (devil set, m32, 22 Nov).
        ("Downloads", &[" downloads ", " download folder ", " descargas ", " baixades ", " descarregues ", " telechargements ", " transferencias ", " downloads folder ", " scaricati ", " download ",
            " lo que me bajo", " lo que bajo", " lo que descargo", " lo que me descargo", " me bajo de internet", " bajo de internet", " what i download", " stuff i download",
            " things i download", " el que em baixo", " el que baixo", " em baixo d internet"]),
        ("Desktop", &[" desktop ", " escritorio ", " escriptori ", " bureau ", " ambiente de trabalho ", " area de trabalho ", " scrivania ", " schreibtisch ", " bureaublad "]),
        ("Documents", &[" documents ", " documentos ", " documents folder ", " documenti ", " dokumente ", " documenten "]),
        ("Screenshots", SCREENSHOT_WORDS),
        ("Pictures", PICTURE_WORDS),
    ];
    let name = FOLDERS.iter().find(|(_, words)| words.iter().any(|w| has_word(&plain, w)))?.0;
    // The folder where Windows keeps it, or inside OneDrive when it is moved there.
    places(home, name).into_iter().find(|p| p.is_dir())
}

/// "organise my screenshots" got "please upload them" (Hector, 29 Nov): Windows keeps them in
/// Pictures/Screenshots, which the app can tidy by month.
const SCREENSHOT_WORDS: &[&str] = &[
    " screenshots ", " screenshot ", " screen shots ", " screenshts ", " sreenshots ", " screenshoots ", " capturas ", " capturas de pantalla ", " captures ", " captures de pantalla ",
    " pantallazos ", " screenies ",
];
const PICTURE_WORDS: &[&str] = &[" pictures ", " my photos ", " mis fotos ", " les meves fotos ", " imagenes ", " my images ", " imatges ", " pictures folder ", " carpeta de imagenes ", " fotos ", " photos ", " les fotos ", " las fotos ", " my pictures "];

/// Where Windows keeps a folder: in the home folder, or moved into OneDrive (whose folders are
/// named in the PC's language).
pub fn places(home: &Path, name: &str) -> Vec<PathBuf> {
    match name {
        "Screenshots" => vec![
            home.join("Pictures").join("Screenshots"),
            home.join("OneDrive").join("Pictures").join("Screenshots"),
            home.join("OneDrive").join("Imágenes").join("Capturas de pantalla"),
            home.join("OneDrive").join("Imatges").join("Captures de pantalla"),
            home.join("Pictures").join("Capturas de pantalla"),
        ],
        "Pictures" => vec![home.join("Pictures"), home.join("OneDrive").join("Pictures"), home.join("OneDrive").join("Imágenes"), home.join("OneDrive").join("Imatges")],
        other => vec![home.join(other), home.join("OneDrive").join(other)],
    }
}

/// A folder of pictures: its pictures go into one folder per month, not all into "Images".
fn is_picture_folder(folder: &Path) -> bool {
    let name = folder.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    ["screenshots", "pictures", "capturas de pantalla", "captures de pantalla", "imágenes", "imagenes", "imatges"].contains(&name.as_str())
}

/// "2026-11" for a file last changed in November 2026.
fn month_of(modified: std::time::SystemTime) -> String {
    let days = modified.duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() / 86_400) as i64;
    // Days since 1970 to a calendar date (Howard Hinnant's civil_from_days).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folder_names_typed_with_a_typo_still_count() {
        let home = std::env::temp_dir().join("gc-tidy-typos");
        std::fs::create_dir_all(home.join("Downloads")).unwrap();
        std::fs::create_dir_all(home.join("Pictures").join("Screenshots")).unwrap();
        assert_eq!(folder_asked("ordename las captruas de pantalla", &home), Some(home.join("Pictures").join("Screenshots")));
        assert_eq!(open_folder_asked("abreme la carpeta de descargsa", &home), Some(home.join("Downloads")));
        assert_eq!(open_folder_asked("OPEN MY SCREENSHOTS FOLDER", &home), Some(home.join("Pictures").join("Screenshots")));
        assert_eq!(open_folder_asked("abre el pdf de descargas", &home), None, "a file in it");
        assert_eq!(open_folder_asked("como descargar musica gratis", &home), None);
        assert!(!has_word(" como descargar un video ", " descargas "), "the verb is no folder");
        assert_eq!(typos_apart(&"captruas".chars().collect::<Vec<_>>(), &"capturas".chars().collect::<Vec<_>>()), 1);
    }

    #[test]
    fn screenshots_are_tidied_by_month() {
        let home = std::env::temp_dir().join("gc-tidy-screenshots");
        let shots = home.join("Pictures").join("Screenshots");
        std::fs::create_dir_all(&shots).unwrap();
        std::fs::write(shots.join("Screenshot 2026-11-29 101010.png"), b"png").unwrap();
        std::fs::write(shots.join("Screenshot 2026-11-29 101011.png"), b"png2").unwrap();
        assert_eq!(folder_asked("organise my screenshots", &home), Some(shots.clone()));
        assert_eq!(folder_asked("ordena mis capturas de pantalla", &home), Some(shots.clone()));
        assert_eq!(folder_asked("how do I organise my screenshots?", &home), None, "advice");
        let plan = plan(&shots).unwrap();
        assert!(plan.moves.iter().all(|m| m.to.parent().unwrap().file_name().unwrap().to_string_lossy().starts_with("20")), "{:?}", plan.moves);
        assert_eq!(month_of(std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_764_400_000)), "2025-11");
    }

    #[test]
    fn a_folder_described_not_named_is_still_tidied() {
        let home = std::env::temp_dir().join("gc-tidy-described");
        std::fs::create_dir_all(home.join("Downloads")).unwrap();
        assert!(folder_asked("mi nieto dice que tengo el ordenador echo un desastre con lo que me bajo de internet, me lo puedes arreglar un poco? no se donde se guarda", &home).is_some());
    }

    #[test]
    fn a_tidy_is_asked_with_a_folder_and_not_for_advice() {
        let home = scratch("home");
        std::fs::create_dir_all(home.join("Downloads")).unwrap();
        std::fs::create_dir_all(home.join("Desktop")).unwrap();
        assert_eq!(folder_asked("can you clean up my Downloads folder", &home), Some(home.join("Downloads")));
        assert_eq!(folder_asked("ordena mi carpeta de descargas porfa", &home), Some(home.join("Downloads")));
        assert_eq!(folder_asked("tidy my desktop, its a mess", &home), Some(home.join("Desktop")));
        assert_eq!(folder_asked("how do I organise my downloads?", &home), None, "advice");
        assert_eq!(folder_asked("clean up this essay please", &home), None, "no folder");
        assert_eq!(folder_asked("organize my documents", &home), None, "a folder that is not there");
        let _ = std::fs::remove_dir_all(&home);
    }

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("gc-tidy-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_plan_moves_by_kind_finds_copies_and_touches_nothing() {
        let dir = scratch("plan");
        std::fs::write(dir.join("holiday.jpg"), b"jpeg bytes").unwrap();
        std::fs::write(dir.join("holiday (1).jpg"), b"jpeg bytes").unwrap();
        std::fs::write(dir.join("essay.docx"), b"words").unwrap();
        std::fs::write(dir.join("song.mp3"), b"music").unwrap();
        std::fs::write(dir.join("film.mp4.crdownload"), b"half").unwrap();
        std::fs::create_dir_all(dir.join("School")).unwrap();
        std::fs::write(dir.join("School").join("notes.pdf"), b"inside a folder").unwrap();
        let p = plan(&dir).unwrap();
        assert_eq!(p.copies, 1);
        let copy = p.moves.iter().find(|m| m.why.starts_with("a copy of")).unwrap();
        assert!(copy.from.ends_with("holiday (1).jpg") && copy.why == "a copy of holiday.jpg", "{copy:?}");
        assert!(p.moves.iter().any(|m| m.from.ends_with("essay.docx") && m.to.ends_with("Documents/essay.docx")));
        assert!(!p.moves.iter().any(|m| m.from.to_string_lossy().contains("crdownload")), "a half download stays");
        assert!(!p.moves.iter().any(|m| m.from.to_string_lossy().contains("School")), "inside a folder stays");
        assert!(dir.join("holiday.jpg").exists() && !dir.join("Images").exists(), "a plan changes nothing");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn apply_then_undo_puts_everything_back() {
        let dir = scratch("undo");
        std::fs::write(dir.join("a.png"), b"1").unwrap();
        std::fs::write(dir.join("b.pdf"), b"2").unwrap();
        std::fs::create_dir_all(dir.join("Images")).unwrap();
        std::fs::write(dir.join("Images").join("a.png"), b"already there, different").unwrap();
        let p = plan(&dir).unwrap();
        let moved_to = p.moves.iter().find(|m| m.from.ends_with("a.png")).unwrap().to.clone();
        assert!(moved_to.ends_with("Images/a (2).png"), "never overwrites: {moved_to:?}");
        let (moved, skipped) = apply(&p).unwrap();
        assert_eq!((moved, skipped.len()), (2, 0));
        assert!(!dir.join("a.png").exists() && dir.join("Documents").join("b.pdf").exists());
        assert_eq!(std::fs::read(dir.join("Images").join("a.png")).unwrap(), b"already there, different");
        let (back, kept) = undo(&dir).unwrap();
        assert_eq!((back, kept.len()), (2, 0));
        assert_eq!(std::fs::read(dir.join("a.png")).unwrap(), b"1");
        assert!(dir.join("b.pdf").exists() && !dir.join("Documents").exists(), "an emptied folder it made goes");
        assert!(dir.join("Images").exists(), "a folder that was already there stays");
        assert!(!dir.join(UNDO_FILE).exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn folders_are_named_in_the_persons_language() {
        let dir = scratch("lang");
        std::fs::write(dir.join("foto.jpg"), b"1").unwrap();
        std::fs::write(dir.join("foto (1).jpg"), b"1").unwrap();
        let p = plan_in(&dir, crate::app_lang::Lang::Es).unwrap();
        assert!(p.moves.iter().any(|m| m.to.ends_with("Imágenes/foto.jpg")), "{:?}", p.moves);
        assert_eq!(p.copies_folder, "Copias para revisar");
        assert_eq!(folder_name("Images", crate::app_lang::Lang::En), "Images");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn copies_are_named_like_copies() {
        assert!(named_like_a_copy("report (1).pdf"));
        assert!(named_like_a_copy("report - Copy.pdf"));
        assert!(named_like_a_copy("foto copia.jpg"));
        assert!(!named_like_a_copy("chapter (draft).pdf"));
        assert!(!named_like_a_copy("photocopy.pdf"));
    }

    #[test]
    fn what_was_typed_around_a_paste_and_around_options() {
        let story = format!("{} Please send a reply by Monday. Who pays for the broken window?", "The tenant wrote a letter to the owner about the rent of the shop. ".repeat(6));
        let exam = format!("{story}\n\nA) The tenant\nB) The owner\nC) Nobody\nD) The city\n\nPick one.");
        assert!(has_options(&exam));
        assert_eq!(own_words(&exam), "Who pays for the broken window?\nPick one.");
        assert!(has_options("¿Cuál es un mamífero?\na. la trucha\nb. el delfín\nc. el gecko"));
        // A plan of sections, a name with an initial and a list by numbers are no options.
        for plain in ["An essay on bees.\n- their dances\n- their hives\n- their queens", "A. Lovelace wrote it.\nWho was she?", "1. eggs\n2. milk\n3. bread"] {
            assert!(!has_options(plain), "{plain}");
        }
        // No options: the first line stays whole, the ask can be anywhere in it.
        let typed = format!("{story}\nthe shop is in Leeds\nthanks");
        assert_eq!(own_words(&typed), format!("{story}\nthanks"));
    }
}

#[cfg(test)]
mod leaving_out_tests {
    use super::*;

    #[test]
    fn a_file_they_said_not_to_touch_stays() {
        let dir = std::env::temp_dir().join(format!("gc-tidy-keep-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("shopping list.txt"), "eggs").unwrap();
        std::fs::write(dir.join("notes.docx"), "x").unwrap();
        let plan = leaving_out(plan(&dir).unwrap(), "tidy my escritorio pero no toques la shopping list");
        assert!(plan.moves.iter().all(|m| !m.from.ends_with("shopping list.txt")), "{:?}", plan.moves);
        assert!(plan.left.iter().any(|(n, _)| n == "shopping list.txt"));
        std::fs::write(dir.join("setup_old_game.exe"), "MZ").unwrap();
        let plan2 = leaving_out(super::plan(&dir).unwrap(), "ordena Descargas pero el juego viejo ese ni lo toques");
        assert!(plan2.moves.iter().all(|m| !m.from.ends_with("setup_old_game.exe")), "{:?}", plan2.moves);
        std::fs::remove_file(dir.join("setup_old_game.exe")).unwrap();
        let all = leaving_out(super::plan(&dir).unwrap(), "tidy my desktop");
        assert_eq!(all.moves.len(), 2);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
