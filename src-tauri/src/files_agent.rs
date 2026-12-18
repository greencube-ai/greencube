//! "Find my notes about photosynthesis", "¿dónde tengo el CV?": the app looks through the
//! person's own Documents, Desktop and Downloads by file name, reads the best few, and hands
//! them to the engine the way it hands over any attached document. Read only: nothing is
//! moved, changed or sent, and a turn with the person's files never goes online.

use std::path::{Path, PathBuf};

const MAX_FILES_SEEN: usize = 6_000;
const MAX_DEPTH: usize = 3;
const READ_CHARS: usize = 24_000;

/// The words a message asks to find files about; None when it is not a file search.
pub fn asked(message: &str) -> Option<String> {
    // A long brief or pasted text is material to work on, not a file search.
    if crate::mail_agent::is_material(message) {
        return None;
    }
    let plain = format!(" {} ", crate::routing::normalize(message));
    const FIND: &[&str] = &[
        " find ", " look for ", " search my ", " where is my ", " where are my ", " wheres my ", " busca ", " buscame ", " encuentra ", " encuentrame ", " donde esta ",
        " donde tengo ", " donde estan ", " troba ", " cherche ", " trouve ", " cerca ", " trova ", " suche ", " such ", " finde ", " zoek ", " do i have any ",
        " have i got any ", " ou est ", " ou sont ", " lee mi ", " leeme ", " read my ", " open my ", " abre mi ", " tengo algun ", " onde esta ", " dov e ",
        // Typos and other ways: "fnd the powerpoint", "where did i save", "encuentralo", "open the contract i downloaded".
        " fnd ", " fid ", " serch ", " where did i save ", " where did i put ", " donde guarde ", " donde puse ", " encuentralo ", " encuentrala ", " buscalo ",
        " busqueme ", " busquenme ", " buscadme ", " cerca m ", " troba m ", " trobam ",
        " open the ", " abre el ", " abre la ", " busca al meu ", " troba el ", " cerca il ", " zoek mijn ",
        // What a document of theirs says: "what does my lease say about pets", "que pone en mi contrato".
        " what does my ", " what do my ", " what did my ", " que dice mi ", " que pone en mi ", " que pone mi ", " was steht in meinem ",
        // Their own notes summarised: "resumeme mis apuntes de bio" (agent set, 22 Nov).
        " resumeme mis ", " resume mis ", " resumir mis ", " summarise my ", " summarize my ", " resumeix els meus ", " lee mis ", " repasa mis ",
        " summarise the ", " summarize the ", " resume la ", " resume el ", " resumeme la ", " resumeme el ", " resumeix la ", " resumeix el ", " resumeix m ",
        " which file ", " what file ", " que archivo ", " quin fitxer ", " en que archivo ", " in which file ",
    ];
    const FILES: &[&str] = &[
        " file", " files ", " document", " notes ", " my notes", " apuntes", " archivo", " fichero", " documento", " my cv ", " mi cv ", " curriculum", " resume ",
        " pdf", " word doc", " presentation i made", " fitxer", " apunts", " fichier", " notes de ", " appunti", " datei", " bestand",
        // Said where it is rather than what it is: "lee mi contrato que lo tengo en el pc".
        " on my pc", " on my computer", " on the pc", " en el pc", " en mi pc", " en el ordenador", " auf dem pc", " auf meinem pc", " op mijn pc", " sur mon pc", " no pc",
        " contrato", " contract", " bewerbung", " facturas", " factures", " invoices",
        " on my laptop", " en mi portatil", " en el portatil", " al meu ordinador", " a l ordinador", " op mijn laptop", " auf meinem laptop", " sur mon ordi", " sul mio pc",
        " powerpoint", " presentation", " presentacion", " treball", " i downloaded", " que descargue", " i saved", " que guarde", " notes from ", " tfg", " tfm",
        " huurcontract", " trabajo de ",
        // What people keep: "busca el ensayo final", "tengo una cancion por ahi guardada" (agent set, 22 Nov).
        " ensayo", " essay", " assaig", " redaccion", " cancion", " song", " mp3", " foto", " photo", " imagen", " video", " vídeo", " cv ",
        " bill ", " factura ", " rebut ", " receipt ", " ticket ", " acta ", " minutes ", " packing list", " receta", " recepta", " recipe",
    ];
    const NOT: &[&str] = &[" email", " correo", " mail ", " on the web", " online", " internet", " in this ", " en este ", " en esta ", " information about ", " informacion sobre ", " info about "];
    if !FIND.iter().any(|w| plain.contains(w)) || !FILES.iter().any(|w| plain.contains(w)) || NOT.iter().any(|w| plain.contains(w)) {
        return None;
    }
    const ABOUT: &[&str] = &[" about ", " on ", " called ", " named ", " for ", " sobre ", " de ", " del ", " llamado ", " que se llama ", " sur ", " su ", " uber ", " over "];
    const SKIP: &[&str] = &["the", "my", "a", "an", "el", "la", "los", "las", "mi", "mis", "un", "una", "le", "les", "please", "pls", "porfa", "file", "files", "notes", "document", "documents", "apuntes", "archivo", "archivos", "documento", "documentos", "pdf", "where", "is", "are", "de", "del", "of", "and", "y", "the", "to", "en", "in", "et", "di", "von", "van"];
    let start = ABOUT.iter().filter_map(|m| plain.find(m).map(|i| i + m.len())).min();
    let tail = match start {
        Some(at) => &plain[at..],
        None => &plain[FIND.iter().filter_map(|w| plain.find(w).map(|i| i + w.len())).min()?..],
    };
    let words: Vec<&str> = tail.split_whitespace().filter(|w| !SKIP.contains(w) && w.chars().count() >= 2).take(5).collect();
    // Nothing after the asking words ("tengo una cancion guardada, donde esta"): the message's own words.
    if words.is_empty() {
        return loose_words(message);
    }
    Some(words.join(" "))
}

/// The same thing in the other languages people name files in: "apuntes de fotosintesis" is
/// "photosynthesis notes.txt", "el ensayo" is "essay final.docx" (agent set, 22 Nov).
fn in_other_languages(word: &str) -> &'static [&'static str] {
    const SAME: &[&[&str]] = &[
        &["fotosintesis", "photosynthesis", "fotosintesi"],
        &["apuntes", "apunts", "notes", "notas", "notas"],
        &["ensayo", "assaig", "essay", "redaccion", "esay", "essai"],
        // "cuánto me he gastado en comida", "con lo que gano y lo que gasto" never found the budget
        // (set g, m40c, 25 Nov).
        &["presupuesto", "pressupost", "budget", "gastos", "gasto", "gastado", "gastat", "despeses", "spent", "spending", "expenses", "gano", "ingresos", "gaste", "gastando", "gastar", "spend", "money", "dinero", "diners", "excel", "spreadsheet"],
        &["ingles", "angles", "english"],
        // "hazme 15 tarjetas de estudio de la respiración celular" made them from memory, with
        // "cellular respiration.md" on the PC (set g, m40c, 25 Nov).
        &["respiracion", "respiracio", "respiration"],
        &["mitosis", "mitosi"],
        &["meiosis", "meiosi"],
        // "Pull out every action item from the work meeting notes" never found "Feina - acta reunio
        // 23-11-2026.txt" (set g, m40c, 25 Nov).
        &["feina", "curro", "work", "curre", "shift", "shifts"],
        &["reunion", "reunio", "meeting", "acta", "minutes", "reuniones"],
        &["celular", "cellular", "cel lular", "cellulaire"],
        &["fotosintesis", "fotosintesi", "photosynthesis"],
        &["transicion", "transicio", "transition"],
        &["receta", "recepta", "receptes", "recetas", "recipe", "recipes"],
        &["viaje", "viatge", "trip", "travel"],
        &["cancion", "canco", "song", "musica", "music", "tema"],
        &["foto", "fotos", "photo", "photos", "imagen", "imagenes", "image", "images", "picture", "pictures"],
        // A receipt is no bill: "find the receipt where I bought spinach" found the light bill (hater set, m53, 30 Nov).
        &["factura", "facturas", "factures", "invoice", "invoices", "bill", "bills"],
        &["recibo", "receipt", "rebut", "ticket", "tiquet"],
        // "summarise the light bill" never found Factura_LuzLevante_noviembre_2026.pdf (set j, m51, 30 Nov).
        &["luz", "llum", "light", "electricity", "electricidad", "electricitat", "electric"],
        // Life admin asked about in other words than the file uses (set j, m51, 30 Nov).
        &["inventario", "inventari", "inventory", "stocktaking"],
        &["ocio", "oci", "leisure", "fun", "entertainment", "salir", "salidas"],
        &["hucha", "guardiola", "savings", "ahorro", "ahorros", "estalvi", "estalvis"],
        &["dinero", "diners", "money", "saldo", "balance", "ingresos", "income"],
        &["termo", "boiler", "calentador"],
        // "hazme una carta de presentación usando mi CV" never read "CV Hector Ferrer 2026.docx": a two-letter word
        // names no file without its twins (hater set X009, Qwen, m57, 1 Dec).
        &["cv", "curriculum", "curriculo", "resume", "curricula"],
        // "el termo pierde agua, cuánto tiene ella para arreglarlo?" missed clause 7 "Conservación y reparaciones"
        // (hater set X051, m55, 30 Nov).
        &["arreglar", "arreglarlo", "arreglo", "reparar", "repararlo", "reparacion", "reparaciones", "averia", "averias", "repair", "repairs", "fix", "fixed", "leak", "leaks", "fuga", "fugas", "arreglar-ho", "reparacio", "avaria"],
        &["dentista", "dentist"],
        // "tengo que pagarle a la casera los 200 del gato?", "me va a descontar de la fianza la mancha"
        // never read the lease (set g, m40c, 25 Nov).
        &["contrato", "contracte", "contract", "lease", "alquiler", "lloguer", "casera", "casero", "landlord", "landlady", "arrendadora", "arrendador", "fianza", "fianca", "deposit", "inquilino", "tenant", "llogater", "propietaria"],
        &["ejercicio", "ejercicios", "exercise", "exercises", "exercici", "exercicis", "deberes", "homework"],
        &["trabajo", "treball", "assignment", "project", "proyecto", "projecte"],
        &["bio", "biologia", "biology"],
        &["historia", "history", "historia"],
        &["mates", "matematicas", "matematiques", "maths", "math"],
        &["fisica", "physics"],
        &["quimica", "chemistry"],
        &["curriculum", "cv", "resume"],
        &["presentacion", "presentacio", "presentation", "diapositivas", "diapositives", "diapos", "slides"],
        &["playa", "platja", "beach"],
        &["examen", "exam", "exams", "examenes"],
        // "a q hora tengo clase los lunes" (E32, m87 Qwen): the hour of a class is in the timetable.
        &["horario", "horari", "timetable", "schedule", "hora", "horas", "hores"],
        // "what was that recipe from my grandma, the rice one" = "Receptes - arros al forn de la iaia" (E34, m87 Qwen).
        &["arroz", "arros", "rice"],
        &["iaia", "abuela", "yaya", "avia", "grandma", "granny", "grandmother", "abuelita"],
        &["juego", "joc", "game", "setup", "instalador", "installer"],
        &["pelicula", "pelicules", "movie", "film", "peli"],
        &["piso", "pis", "flat", "apartment", "apartamento", "casa", "home"],
        // Not "super": "la profe es super estricta" counted the words of the shopping list (set g, m41).
        &["compra", "compras", "comprar", "shopping", "groceries", "supermercado", "supermarket"],
        &["fiesta", "festa", "party"],
    ];
    SAME.iter().find(|group| group.contains(&word)).map(|group| *group).unwrap_or(&[])
}

/// `in_other_languages`, for the tidy agent's "leave that alone".
pub fn same_in_other_languages(word: &str) -> &'static [&'static str] {
    in_other_languages(word)
}

/// The words the person's own file and folder names are made of (Documents, Desktop, Downloads,
/// three levels down), without the ones every file has ("final", "copy", "2026").
pub fn name_words(home: &Path) -> Vec<String> {
    const GENERIC: &[&str] = &[
        "final", "copy", "copia", "file", "files", "document", "documents", "documento", "documentos", "archivo", "archivos", "fichero", "ficheros", "arxiu", "arxius", "fitxer", "fitxers", "doc", "docs", "new", "nuevo", "nueva", "untitled", "image", "img", "photo", "foto", "setup", "old", "the", "and",
        "list", "lista", "version", "draft", "borrador", "desktop", "downloads", "crdownload", "temp", "tmp", "backup", "scan", "screenshot", "captura",
        // "delante de toda la clase" attached "Bioquimica clase grabada 18-11.mp4.crdownload" (set g, m41).
        "clase", "class", "classe", "grabada", "recorded", "video", "audio", "nota", "notas",
        // "the work meeting notes" also read "English essay - part-time work FINAL" (set g, m41, 25 Nov).
        "work", "part", "time", "email", "emails", "mail", "mails", "correo", "correos", "correu", "correus", "inbox",
        // A kind of school task names no one file: "whats important for the exam" listed "history exam monday october
        // 19.zip" and a chemistry exam guide in a philosophy study chat (Hector, 0.1.52, 5 Dec).
        "exam", "exams", "examen", "examenes", "examens", "test", "tests", "quiz", "quizzes", "homework", "deberes", "deures", "tarea", "tareas",
        "assignment", "assignments", "guide", "guia",
    ];
    let roots: Vec<PathBuf> = ["Documents", "Desktop", "Downloads"].iter().flat_map(|n| [home.join(n), home.join("OneDrive").join(n)]).filter(|p| p.is_dir()).collect();
    let mut out: Vec<String> = Vec::new();
    let mut stack: Vec<(PathBuf, usize)> = roots.into_iter().map(|r| (r, 0)).collect();
    let mut seen = 0;
    while let Some((dir, depth)) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for entry in entries.flatten() {
            seen += 1;
            if seen > MAX_FILES_SEEN {
                return out;
            }
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with('.') || ["node_modules", "$RECYCLE.BIN", "AppData", "target"].contains(&name.as_str()) {
                continue;
            }
            let path = entry.path();
            if path.is_dir() {
                if depth < MAX_DEPTH {
                    stack.push((path.clone(), depth + 1));
                }
                // A folder's name is not what a file is about, and the tidy's own folders ("Older than a
                // month") made "until the end of the month" attach an installer (fresh set c, m35, 23 Nov).
                continue;
            }
            let stem = path.file_stem().map(|s| s.to_string_lossy().replace(['_', '-', '.', '(', ')'], " ")).unwrap_or_default();
            // "to do.txt": "to" and "do" are too short to name it, and "read my to do" read three files by their words
            // (E34, m87 Qwen). The list's own name, on both sides (see `files_named`).
            if is_a_to_do_name(&format!(" {} ", crate::routing::normalize(&stem))) && !out.iter().any(|w| w == "todolist") {
                out.push("todolist".to_string());
            }
            // The subject folder a file sits in ("History", "Biology"): "mis apuntes de historia" read the
            // photosynthesis notes (set g, m41, 25 Nov). Not the tidy's own folders, not the roots.
            const NOT_SUBJECTS: &[&str] = &[
                "documents", "documentos", "desktop", "escritorio", "downloads", "descargas", "images", "imagenes", "imatges", "music", "musica", "videos", "installers",
                "instaladores", "older", "month", "copies", "copias", "check", "revisar", "other", "otros", "programs", "onedrive", "users",
            ];
            if depth > 0 {
                if let Some(folder) = path.parent().and_then(|p| p.file_name()) {
                    for w in crate::routing::normalize(&folder.to_string_lossy()).split_whitespace() {
                        if w.chars().count() >= 4 && w.chars().all(char::is_alphabetic) && !NOT_SUBJECTS.contains(&w) && !out.iter().any(|o| o == w) {
                            out.push(w.to_string());
                        }
                    }
                }
            }
            for w in crate::routing::normalize(&stem).split_whitespace() {
                if (w.chars().count() >= 4 || !in_other_languages(w).is_empty()) && w.chars().all(char::is_alphabetic) && !GENERIC.contains(&w) && !is_common_word(w) && !out.iter().any(|o| o == w) {
                    out.push(w.to_string());
                }
            }
        }
    }
    out
}

/// Words every message is made of, in the languages people mix: never a file's name. "what are ur thoughts on all of
/// this" attached "pawel-paste-this.txt" and rewrote the essay on screen with it (Hector, 0.1.52, 3 Dec).
pub fn is_common_word(w: &str) -> bool {
    const COMMON: &[&str] = &[
        "this", "that", "these", "those", "what", "whats", "with", "from", "have", "like", "just", "about", "there", "their", "then", "them", "they", "your",
        "yours", "mine", "some", "more", "also", "here", "when", "which", "will", "would", "could", "should", "been", "were", "into", "over", "only", "very",
        "much", "many", "each", "every", "other", "after", "before", "again", "still", "even", "most", "make", "made", "good", "best", "need", "want", "know",
        "think", "thoughts", "tell", "give", "help", "please", "thanks", "really", "thing", "things", "stuff", "something", "everything", "nothing", "anything",
        "today", "tomorrow", "yesterday", "week", "does", "doing", "done", "going", "dont", "cant", "lets", "okay", "same", "than", "well", "back", "first",
        "last", "next", "both", "because", "where", "while",
        "esto", "esta", "este", "estos", "estas", "eso", "esos", "esas", "para", "como", "pero", "todo", "toda", "todos", "todas", "sobre", "desde", "entre",
        "cuando", "donde", "porque", "aqui", "tambien", "algo", "nada", "cosa", "cosas", "bien", "hola", "gracias", "quiero", "puedes", "hacer", "dame", "otra",
        "otro", "ahora", "luego", "despues", "antes", "hoy", "manana", "ayer", "semana", "mucho", "muchos", "poco", "pocos", "solo", "igual", "vale",
        "aixo", "aquest", "aquesta", "aquests", "aquestes", "tots", "totes", "quan", "perque", "tambe", "molt", "molts", "pots", "vull", "fer", "ara", "despres",
        "avui", "dema", "ahir", "setmana",
    ];
    COMMON.contains(&w)
}

/// A file of theirs asked for in so many words: "my", a file or folder word, or a verb to find or open one. In a chat
/// already about a pasted or attached document, a word that happens to be in a file's name is not enough: "whats
/// important for the exam" in a philosophy study chat listed the Downloads folder (Hector, 0.1.52, 5 Dec).
///
/// The app reads their disk only then (Hector, 6 Dec: "it should really only do stuff if explicitly told"): "how does
/// photosynthesis work? explain it simply" showed his English essay and his notes under the answer, "it is on" listed
/// spreadsheets, "whats important for the exam" listed a history zip.
/// A file, and a photo, by name.
pub const FILE_WORDS: &[&str] = &[" file", " archivo", " fichero", " fitxer", " arxiu", " pdf"];
pub const PHOTO_WORDS: &[&str] = &[" pic ", " pics ", " photo ", " photos ", " foto ", " fotos ", " picture", " screenshot", " captura"];

pub fn asks_for_a_file(message: &str) -> bool {
    let plain = format!(" {} ", crate::routing::normalize(&outside_quotes(message)));
    let has = |list: &[&str]| list.iter().any(|w| plain.contains(w));
    // Their own things: what they own, what they did or have to do.
    // "my"/"mi" counts when a paper of theirs follows ("my maths notes", "mi contrato"), never any other noun: a person,
    // a school subject or a day after "my" opened files nobody asked for.
    const POSSESSIVE: &[&str] = &["my", "mi", "mis", "meu", "meva", "meus", "meves"];
    const PAPERS: &[&str] = &[
        "notes", "notas", "apuntes", "apunts", "essay", "ensayo", "assaig", "guide", "guia", "file", "files", "archivo", "archivos",
        "fichero", "fitxer", "arxiu", "document", "documento", "pdf", "doc", "docx", "txt", "csv", "xlsx", "pptx", "slides",
        "diapositivas", "presentation", "presentacion", "presentacio", "summary", "resumen", "resum", "draft", "borrador",
        "lab", "report", "informe", "sheet", "hoja", "list", "lista", "llista", "folder", "carpeta", "cv", "curriculum", "resume", "contract", "contrato",
        "contracte", "lease", "budget", "presupuesto", "bill", "factura", "receipt", "recibo", "timetable", "schedule", "horario",
        "horari", "recipe", "receta", "recepta", "handout", "worksheet",
        // What a lease or a policy answers: "can i have a cat in my flat".
        "flat", "piso", "pis", "apartment", "rent", "alquiler", "lloguer", "insurance", "seguro", "asseguranca",
    ];
    let words: Vec<&str> = plain.split_whitespace().collect();
    let owned = words
        .iter()
        .enumerate()
        .any(|(i, w)| POSSESSIVE.contains(w) && words.iter().skip(i + 1).take(3).any(|next| PAPERS.contains(next)));
    let theirs = owned || has(&[" tengo que hacer"," tengo que entregar"," tengo algo"," tengo algun"," tinc que fer"," tinc res"," tinc algun"," i saved "," guarde "," vaig guardar "," do i have "," have i got "," me gaste"," he gastado"," he gastat"," i spent"," did i spend"," me cobran "," cobro "]);
    let computer_field = has(&[
        " computer engineering", " computer science", " computer vision", " computer graphics",
        " computer architecture", " computer network", " computer networks", " computer programming",
    ]);
    // Asking GreenCube to CREATE something "as a document" / "como documento" is an output format
    // request, never a request to search existing files on disk (11 Dec cards-2b finding).
    let make_doc_format = has(&[
        " as a document", " into a document", " make a document", " create a document", " write a document",
        " como documento", " como un documento", " haz un documento", " crea un documento", " escribe un documento",
        " com a document", " fes un document", " crea un document",
    ]);
    let general_document_talk = crate::mail_agent::about_the_world(message) || crate::mail_agent::is_advice(message);
    let file_words = has(&[
        " file", " archivo", " fichero", " fitxer", " arxiu", " carpeta", " folder", " downloads", " descargas", " baixades", " desktop", " escritorio",
        " pc ", " ordenador", " laptop", " portatil", ".pdf", ".docx", ".txt", ".pptx", ".xlsx", ".csv", ".zip",
    ]) || (!computer_field && has(&[" computer"])) || (!make_doc_format && !general_document_talk && has(&[" document"]));
    // Looking, opening, reading: of something of theirs, never of the web ("busca en internet", "search online")
    // and never math/physics problem-solving ("find the acceleration of a 5kg block", "read this carefully").
    let web = has(&[" internet", " online", " on line", " en linea", " the web", " la web", " google", " googlea"]);
    let math_or_physics_find = has(&[
        " find the value", " find the force", " find the velocity", " find the speed", " find the acceleration",
        " find the mass", " find the energy", " find the work", " find the power", " find the current",
        " find the voltage", " find the resistance", " find the derivative", " find the integral", " find the area",
        " find the volume", " find the root", " find the limit", " find the probability", " find the angle",
        " find the distance", " find the time", " find the slope", " find the equation", " find x ", " find y ",
    ]);
    let look = !web && !math_or_physics_find && has(&[
        " busca mi", " busca mis", " busca el ", " busca la ", " buscame ", " find my ", " find the ", " search my ",
        " look for my ", " look for the ", " encuentra mi", " encuentra el ", " encuentra la ", " troba el ", " troba la ",
        " troba els ", " troba les ", " abre mi", " abre el ", " abre la ", " abreme ", " open my ", " open the ",
        " obre el ", " obre la ", " obre m ", " lee mi", " lee mis", " lee el ", " lee la ", " leeme ", " llegeix el ",
        " llegeix la ", " llegeix els ", " llegeix les ", " read my ",
    ]);
    // A photo is a file of theirs when they look for it, not when they write about one.
    let photo = has(PHOTO_WORDS) && where_asked(message);
    // Their mail is not a file: "explain mitosis quick and also do i have emails" read his essay (email run, m72, 6 Dec).
    let about_mail = has(&[" email", " e mail", " mail ", " mails", " inbox", " correo", " correu", " gmail", " bandeja"]);
    (theirs && !about_mail) || file_words || photo || look
}

/// When they have something, what was said at a meeting, "what was that recipe": a question about their own life
/// that names no "my" thing or file. "cuando tengo el examen de bio", "a q hora tengo clase los lunes", "y lo de la
/// reunion de la feina q se dijo" got "No tengo información" with the exam calendar, the timetable and the meeting
/// notes on the PC (enemy set E32, m87 Qwen). It only opens the lookup: a file is still picked by its name.
pub fn asks_after_their_own(message: &str) -> bool {
    let plain = format!(" {} ", crate::routing::normalize(&outside_quotes(message)));
    if plain.split_whitespace().count() > 20 {
        return false;
    }
    const WHEN: &[&str] = &[
        " cuando tengo ", " cuando es mi ", " a que hora tengo ", " a q hora tengo ", " a k hora tengo ", " que hora tengo ", " q hora tengo ", " que dia tengo ", " q dia tengo ",
        " quan tinc ", " a quina hora tinc ", " quina hora tinc ", " quin dia tinc ", " when do i have ", " what time do i have ", " what day do i have ", " when have i got ",
        " when s my ", " whens my ",
    ];
    const SAID: &[&str] = &[
        " que se dijo", " q se dijo", " que se hablo", " q se hablo", " que se acordo", " q se acordo", " que se decidio", " q se decidio", " que dijimos", " q dijimos",
        " que quedamos", " q quedamos", " que es va dir", " q es va dir", " que vam dir", " que es va decidir", " que vam decidir", " que es va acordar", " what was said",
        " what did we decide", " what did we agree", " what we agreed", " what we decided",
    ];
    const RECALL: &[&str] = &[" what was that ", " whats that ", " what s that ", " que era eso ", " q era eso ", " cual era la ", " cual era el ", " como era la ", " como era el ", " quina era ", " com era la ", " com era el "];
    [WHEN, SAID, RECALL].iter().any(|list| list.iter().any(|w| plain.contains(w)))
}

/// The words of a short message about the person's own things that name one of their files, the
/// other languages included ("¿puedo tener perro en el piso?" is "flat lease 2026.txt", "where did my
/// essay go" is "essay final.docx"). Empty for anything else (a question about the world, something
/// to make, a long brief). "wheres the beach pic", "can i have a cat in my flat" got "I don't have
/// access to your files" (fresh sets, m32 and m33, 23 Nov).
/// The message without what it quotes: "corrígeme esto: 'I am agree that students should to work'"
/// attached his work files, "limpia este texto: '...la playa...'" his beach photos (set j, m51, 30 Nov).
/// Quoted words are material to work on, never what to look for.
#[cfg(test)]
mod p_m98_tests {
    #[test]
    fn a_person_or_an_exam_is_no_file() {
        assert!(!super::asks_for_a_file("help me plan my son's 10th birthday party, saturday 14 march, at home, about 12 kids"));
        assert!(!super::asks_for_a_file("holaa soy marta, tengo examen de mates el jueves (ecuaciones de segundo grado) y voy fatal"));
        assert!(super::asks_for_a_file("where are my maths notes"), "a thing of theirs still asks");
        assert!(super::asks_for_a_file("open my essay"));
        assert!(super::asks_for_a_file("what does my rental contract say about pets") && super::asks_for_a_file("resume mis apuntes de latin"));
        for not in ["hazme una felicitación para mi suegra", "a toast for my neighbour's retirement", "estic fins al capdamunt de la meva feina", "my landlord wants to sell, what are my rights"] {
            assert!(!super::asks_for_a_file(not), "{not}");
        }
        for not in ["a funny line to go under a picture of our cat in the sink", "pon en la lista que lleven dos fotos para el abono", "what should i wear for a passport photo"] {
            assert!(!super::asks_for_a_file(not), "{not}");
        }
        assert!(super::asks_for_a_file("where are the photos from the wedding"));
        // Real user bug (10 Dec): studying for physics silently raided a 2024 physics file from disk.
        for study_prompt in [
            "help me study for my physics exam",
            "im studying for my physics test",
            "can you quiz me for my physics midterm",
            "help me with my physics homework",
            "ayudame a estudiar para mi examen de fisica",
            "estoy estudiando para mi examen de quimica",
            "ajuda'm amb el meu examen de física",
            "explain newton's second law for my physics class",
            "find the acceleration of a 5kg block pushed with 20N",
            "find the derivative of x^2 + 3x",
            "explain what a historical document is",
            "how do i document python functions cleanly",
            "Fill in the blanks: my name is Hector Gras and the degree is Computer Engineering.",
            "Rellena los huecos: me llamo Hector Gras y el grado es Ingeniería Informática.",
            "I am studying computer science at university",
            "Write me a short motivation letter for a university application as a document, with blanks in square brackets for my name and the degree.",
            "Escríbeme una carta de motivación corta para entrar en la universidad, como documento, con huecos entre corchetes para mi nombre y el grado.",
        ] {
            assert!(!super::asks_for_a_file(study_prompt), "study chat must not raid PC files: {study_prompt}");
        }
        // Automatic lookup must skip stale (>180 day old) files unless explicitly asked for old/year.
        let old = super::Found { path: std::path::PathBuf::from("physics_2024.pdf"), score: 5, age_days: 600 };
        let fresh = super::Found { path: std::path::PathBuf::from("physics_2026.pdf"), score: 3, age_days: 10 };
        let filtered = super::filter_stale_auto_files(vec![old, fresh], "check my physics notes");
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered[0].path, std::path::PathBuf::from("physics_2026.pdf"));
        let old2 = super::Found { path: std::path::PathBuf::from("physics_2024.pdf"), score: 5, age_days: 600 };
        let kept_when_year_asked = super::filter_stale_auto_files(vec![old2], "open my physics notes from 2024");
        assert_eq!(kept_when_year_asked.len(), 1);
    }

    #[test]
    fn their_own_life_opens_the_lookup() {
        // E32, E34, m87 Qwen.
        assert!(super::asks_after_their_own("cuando tengo el examen de bio"));
        assert!(super::asks_after_their_own("a q hora tengo clase los lunes"));
        assert!(super::asks_after_their_own("y lo de la reunion de la feina q se dijo"));
        assert!(super::asks_after_their_own("what was that recipe from my grandma, the rice one"));
        assert!(!super::asks_after_their_own("holaa soy marta, tengo examen de mates el jueves y voy fatal"));
        assert!(!super::asks_after_their_own("what should go on a to do list when moving flats"));
        assert!(!super::asks_after_their_own("how do i write a cv with no experience"));
        assert!(!super::asks_for_a_file("can you draw up a study plan for my week, exams on thursday and friday"));
        assert!(super::asks_for_a_file("read my to do"));
        assert!(super::is_a_to_do_name(" read my to do "));
        assert!(!super::is_a_to_do_name(" lee todo el texto "));
        let names: Vec<String> = ["todolist", "shopping", "receptes", "arros", "forn", "iaia", "horario", "biologia"].iter().map(|s| s.to_string()).collect();
        assert_eq!(super::files_named("read my to do", &names), vec!["todolist".to_string()]);
        assert!(super::files_named("what was that recipe from my grandma, the rice one", &names).contains(&"receptes".to_string()));
        assert!(super::files_named("a q hora tengo clase los lunes", &names).contains(&"horario".to_string()));
        assert!(super::files_named("cuando tengo el examen de bio", &names).contains(&"biologia".to_string()));
        assert!(super::files_named("and the shopping one", &names).contains(&"shopping".to_string()));
    }
}

/// "to do", "to-do", "todo list", "to do list": a to-do list's name. Spanish "todo" alone ("lee todo") is not.
fn is_a_to_do_name(plain: &str) -> bool {
    [" to do ", " todo list ", " todos list ", " to dos ", " todo txt "].iter().any(|w| plain.contains(w)) || plain.trim() == "todo"
}

pub fn outside_quotes(message: &str) -> String {
    let mut out = String::with_capacity(message.len());
    let mut open: Option<char> = None;
    let chars: Vec<char> = message.chars().collect();
    for (i, &c) in chars.iter().enumerate() {
        let closes = |o: char| matches!((o, c), ('"', '"') | ('\u{201C}', '\u{201D}') | ('\u{AB}', '\u{BB}') | ('\'', '\''));
        match open {
            Some(o) if closes(o) => open = None,
            Some(_) => {}
            None => {
                // An apostrophe inside a word ("l'Aitana", "don't") opens nothing.
                let in_word = c == '\'' && i > 0 && chars[i - 1].is_alphanumeric();
                if matches!(c, '"' | '\u{201C}' | '\u{AB}') || (c == '\'' && !in_word && chars[i + 1..].iter().filter(|&&x| x == '\'').count() >= 1) {
                    open = Some(c);
                } else {
                    out.push(c);
                }
            }
        }
    }
    out
}

pub fn files_named(message: &str, names: &[String]) -> Vec<String> {
    // "i sense comptar el lloguer?" leaves the rent out of the answer before; it names no file to read (A14, m60).
    if leaves_one_out(message) {
        return Vec::new();
    }
    let message = &outside_quotes(message);
    let plain = format!(" {} ", crate::routing::normalize(message));
    if names.is_empty() || crate::mail_agent::is_material(message) || plain.split_whitespace().count() > 45 || (crate::mail_agent::about_the_world(message) && !THEIRS.iter().any(|w| plain.contains(w))) {
        return Vec::new();
    }
    // A WhatsApp message carries no file: "send a message to ilan using whatsaap saying its greencube just
    // testing" listed "ilans greencube logs.zip" and six pitch decks under the answer (Hector, 0.1.52, 29 Nov).
    const WHATSAPP: &[&str] = &[" whatsapp", " wasap", " wassap", " wsp ", " guasap", " watsap", " whatsap", " watsapp", " whatapp", " whatssap", " whatsaap", " wassapp", " wpp "];
    // A conversion with its numbers and units typed: the answer is in the message. "la receta pone 350 °F y 2 cups de
    // harina, pásamelo a lo normal" read the grandmother's rice recipe and said it has no 350 °F (hater X006, m68).
    let words: Vec<&str> = plain.split_whitespace().collect();
    const UNITS: &[&str] = &["f", "fahrenheit", "cup", "cups", "oz", "ounce", "ounces", "lb", "lbs", "pound", "pounds", "taza", "tazas", "tasses", "inch", "inches", "feet", "foot", "miles", "mile", "mph", "gallon", "gallons", "pint", "pints", "quart", "quarts", "stick", "sticks", "tbsp", "tsp"];
    if words.windows(2).any(|p| p[0].chars().all(|c| c.is_ascii_digit()) && !p[0].is_empty() && UNITS.contains(&p[1])) {
        return Vec::new();
    }
    if WHATSAPP.iter().any(|w| plain.contains(w)) {
        return Vec::new();
    }
    // The world, not their files: "busca el horario del TRAM de Alicante line 2 on Sundays" read "horario primer cuatrimestre"
    // (hater set, m53, 30 Nov). Without "my" a public timetable or a web search is no file of theirs.
    const WORLD: &[&str] = &[" tram", " metro", " bus de", " autobus", " renfe", " tren ", " train", " vuelo", " flight", " en internet", " on the web", " en google", " online", " cartelera", " the weather", " el tiempo"];
    if WORLD.iter().any(|w| plain.contains(w)) && ![" my ", " mi ", " mis ", " meu ", " meva "].iter().any(|w| plain.contains(w)) {
        return Vec::new();
    }
    // A song to play carries no file: "pon la canción de cumpleaños feliz para la iaia" listed the recipe and the maths
    // exercises under Spotify (set j, m52, 30 Nov).
    // A new picture attaches no file: "hazme una imagen de un gato... encima de libros de biología" read the Biology notes
    // (hater set, m53, 30 Nov).
    const PICTURE: &[&str] = &[" imagen", " image ", " picture", " pic ", " dibujo de", " drawing of", " ilustracion", " wallpaper", " fondo de pantalla", " imatge", " dibuix"];
    let make_word = plain.split_whitespace().next().is_some_and(|w| ["hazme", "haz", "make", "create", "crea", "creame", "genera", "dibuja", "dibujame", "draw", "fes", "fesme", "pinta", "paint"].contains(&w));
    if make_word && PICTURE.iter().any(|w| plain.contains(w)) && ![" my ", " mi ", " mis ", " de mis ", " from my "].iter().any(|w| plain.contains(w)) {
        return Vec::new();
    }
    const MUSIC: &[&str] = &[" spotify", " cancion", " canco", " song ", " songs ", " playlist", " musica ", " music ", " lofi"];
    if MUSIC.iter().any(|w| plain.contains(w)) && !plain.contains(".mp3") && ![" downloaded", " descargue", " baixada", " guardada", " saved"].iter().any(|w| plain.contains(w)) {
        return Vec::new();
    }
    const MAKES: &[&str] = &["make", "create", "draw", "build", "generate", "haz", "hazme", "crea", "creame", "dibuja", "genera", "fes", "fesme", "dibuixa", "prepara", "preparame", "write", "escribe", "escribeme", "escriu", "escriume", "redacta", "redactame", "give", "dame"];
    // Made FROM their file: "hazme flashcards de mis apuntes de fotosíntesis", "Make flashcards from my
    // essay" made generic cards and an invented one (fresh set d, m36, 24 Nov). "write my essay about
    // X" is still something to make, not a file to read.
    const FROM_MINE: &[&str] = &[
        " from my ", " de mis ", " de mi ", " con mis ", " con mi ", " with my ", " using my ", " based on my ", " amb els meus ", " amb les meves ", " dels meus ",
        " de les meves ", " amb el meu ", " amb la meva ", " a partir de mis ", " a partir de mi ", " on my ", " sobre mis ", " sobre mi ",
        // "hazme una tabla con todas las fechas que salen en mis apuntes de historia" (set g, m40c).
        " en mis ", " en mi ", " in my ", " als meus ", " a les meves ", " al meu ", " a la meva ", " que salen en ", " que pone en ",
        // "usando mi CV", "the way my contract says" made nothing from the file (hater set X009, X010, Qwen, m57, 1 Dec).
        " usando mi ", " usando mis ", " the way my ", " as my ", " like my ", " segun mi ", " segun mis ", " according to my ", " como dice mi ", " como pone mi ",
        " fent servir el meu ", " fent servir la meva ", " segons el meu ", " segons la meva ",
    ];
    // Something to make about a topic: their file only when two words of the topic name it ("de la
    // respiración celular" -> "cellular respiration.md"); a word for a kind of document does not count
    // ("hazme un ensayo sobre la historia" is not their English essay).
    let makes = plain.split_whitespace().next().is_some_and(|w| MAKES.contains(&w)) && !FROM_MINE.iter().any(|w| plain.contains(w));
    const MINE: &[&str] = &[
        " my ", " mi ", " mis ", " i ", " im ", " tengo ", " tinc ", " meu ", " meva ", " meus ", " puedo ", " can i ", " do i ", " am i ", " puc ", " where ", " wheres ",
        " donde ", " on ", " whats in ", " what s in ", " que hay en ", " que pone ", " que dice ", " que tenia ", " me ", " em ", " what does it say", " what do they say",
        " que deien ", " que diuen ", " que diu ", " meus ", " teus ", " els meus ", " mis apuntes ", " necesito lo de ", " q tenia ", " apunte ", " lo apunte",
        " i wrote ", " i saved ", " i was ", " guarde ", " m has ", " me has ",
        // Asked to find or read it: "busca el lease del piso", "llegeix el contracte" (fresh set c, m35).
        " busca ", " buscame ", " find ", " search ", " look for ", " encuentra ", " llegeix ", " lee ", " leeme ", " read ", " abre ", " open ", " obre ", " troba ", " cerca ",
        // "abreme el ensayo final", "flashcards de las notas de bio" (fresh set e, m37, 24 Nov).
        " abreme ", " abrelo ", " abremelo ", " abrela ", " de las notas", " de los apuntes", " de les notes", " dels apunts", " from the notes", " from the lease", " llegeix me ",
        // What they had to do or buy: "q havia de comprar?" got "no access" (fresh set f, m38-m39, 24 Nov).
        " havia de ", " habia de ", " tenia que ", " tenia de ", " had to ", " was i supposed ", " me toca ", " em toca ", " he de ", " tengo que ", " tinc que ",
        // "comprueba si el presupuesto cuadra con los recibos" (set g, m40c, 25 Nov).
        " comprueba ", " revisa ", " repasa ", " compara ", " compare ", " check ", " review ", " cuadra ", " he gastado ", " gasto ", " gano ", " me llega ",
        // Their child's files on this PC: "her notes are really short. Can you go through them" asked
        // for the notes instead of reading them (fresh set f, m39, 24 Nov).
        " her notes", " his notes", " their notes", " sus apuntes", " sus notas", " els seus apunts", " les seves notes", " her essay", " his essay",
        // A document of theirs named with "the": "tradueix la part de les accions acordades de l'acta" asked for the text
        // (hater set, m53, 30 Nov).
        " l acta", " el acta", " del acta", " the minutes", " el contrato", " del contrato", " the contract", " the lease", " la factura", " the bill", " la receta",
        " la recepta", " el horario", " l horari", " the timetable", " el to do", " la lista de la compra", " the shopping list", " la llista",
        // "mejora la conclusión del essay que suena flojita" asked for the text (set i, m53, 30 Nov).
        " del essay", " el essay", " del ensayo", " el ensayo", " the essay", " l assaig", " de l assaig", " el cv", " del cv", " my cv",
    ];
    // Two words of a file's name are that file, with or without "my": "la receta de la iaia es para 4"
    // never read "Receptes - arros al forn de la iaia.txt" (set g, m40c, 25 Nov). Checked below.
    let mine = MINE.iter().any(|w| plain.contains(w)) || MINE.iter().any(|w| plain.starts_with(w));
    let mut hits: Vec<String> = Vec::new();
    // The hits typed as they are, not reached through another language (see the long-word rule below).
    let mut typed_hits: Vec<String> = Vec::new();
    if is_a_to_do_name(&plain) && names.iter().any(|n| n == "todolist") {
        hits.push("todolist".to_string());
        typed_hits.push("todolist".to_string());
    }
    for w in plain.split_whitespace() {
        // "Update my CV" skipped "cv": a two-letter word counts when it has twins ("curriculum").
        if w.chars().count() < 3 && in_other_languages(w).is_empty() {
            continue;
        }
        let mut candidates = vec![w.to_string()];
        candidates.extend(in_other_languages(w).iter().map(|o| o.to_string()));
        if let Some(hit) = candidates.into_iter().find(|c| names.iter().any(|n| n == c)) {
            if !hits.contains(&hit) {
                // Typed as it is, or the same stem ("transicio" for "transicion").
                if hit == w || (w.chars().count() >= 6 && hit.starts_with(&w.chars().take(6).collect::<String>())) {
                    typed_hits.push(hit.clone());
                }
                hits.push(hit);
            }
        }
    }
    const KINDS: &[&str] = &[
        "essay", "ensayo", "assaig", "notes", "notas", "apuntes", "apunts", "presentation", "slides", "diapositivas", "trabajo", "treball", "project", "document", "documento",
        "file", "archivo", "list", "lista", "llista", "final", "draft", "borrador", "full", "resumen", "summary",
        // A language is how to write it, not which file: "clean English revision notes" also read the
        // English essay (set g, m40c, 25 Nov).
        "english", "ingles", "angles", "spanish", "castellano", "catalan", "catala",
        // A month is when, not which file: "del 10 de enero al 15 de febrero" read the January exam calendar.
        "enero", "febrero", "marzo", "abril", "mayo", "junio", "julio", "agosto", "septiembre", "octubre", "noviembre", "diciembre", "gener", "febrer", "novembre",
        "desembre", "january", "february", "november", "december",
    ];
    // One long, specific topic word is enough too: "Fes-me 12 targetes de la Transició" made them from
    // memory with the History notes on the PC (set g, m40c, 25 Nov).
    let topical: Vec<&String> = hits.iter().filter(|h| !KINDS.contains(&h.as_str())).collect();
    // Only a long word typed as it is: "esquema del ciclo celular" read "cellular respiration.md" through the twin
    // "cellular", and "the one Ortuño wants in the exam" the exam calendar through "examenes" (set j, m52, 30 Nov).
    if (makes || !mine) && topical.len() < 2 && !topical.iter().any(|h| h.chars().count() >= 8 && typed_hits.contains(h)) {
        return Vec::new();
    }
    // "un powerpoint de la Transición con mis apuntes" also read "photosynthesis - full notes.md" through
    // "apuntes" = "notes", and the two split the window: 8 thin slides (set g, m40c, 25 Nov). With a word
    // for the topic, a word for a kind of document picks nothing.
    if hits.iter().any(|h| !KINDS.contains(&h.as_str())) {
        hits.retain(|h| !KINDS.contains(&h.as_str()));
    }
    hits
}

/// Two words of one file's name, without "my": "El contrato del piso dice que los gatos no pagan nada",
/// "¿Cuál es la dirección del piso del lease?" are about "flat lease 2026.txt". Both went to the mail
/// or to "I have no access" (fresh set d, m36, 24 Nov). Both words must name the same file: "a shopping
/// list for a party" names two different files and reads neither.
pub fn file_named_twice(message: &str, home: &Path) -> Option<String> {
    let plain = format!(" {} ", crate::routing::normalize(message));
    if crate::mail_agent::is_material(message) || plain.split_whitespace().count() > 45 || (crate::mail_agent::about_the_world(message) && !THEIRS.iter().any(|w| plain.contains(w))) {
        return None;
    }
    let names = name_words(home);
    let mut hits: Vec<String> = Vec::new();
    for w in plain.split_whitespace().filter(|w| w.chars().count() >= 3) {
        let mut candidates = vec![w.to_string()];
        candidates.extend(in_other_languages(w).iter().map(|o| o.to_string()));
        if let Some(hit) = candidates.into_iter().find(|c| names.iter().any(|n| n == c)) {
            if !hits.contains(&hit) {
                hits.push(hit);
            }
        }
    }
    if hits.len() < 2 {
        return None;
    }
    let found = search(home, &hits.join(" "));
    let both = found.iter().any(|f| {
        let stem = crate::routing::normalize(&f.path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default());
        hits.iter().filter(|h| stem.split_whitespace().any(|w| w == h.as_str())).count() >= 2
    });
    both.then(|| hits.join(" "))
}

/// "where is my essay", "on m'has posat la foto de la festa?", "where did the beach pic go": a
/// question about where a file of theirs is. Cube was handed party.png and said "I found nothing"
/// (fresh set c, m35, 23 Nov); where it is, the app says itself.
pub fn where_asked(message: &str) -> bool {
    let plain = format!(" {} ", crate::routing::normalize(message));
    plain.split_whitespace().count() <= 14
        && [
            " where ", " wheres ", " where s ", " donde ", " on es ", " on son ", " on m has ", " on has ", " on esta ", " on estan ", " ou est ", " onde ", " dove ",
            " where did ", " donde esta ", " donde estan ", " donde has ", " donde me has ", " a donde ", " where tf ",
            // "on vaig guardar la recepta de l'arròs de la iaia?" went to the engine, which said "Vaig guardar la recepta
            // dins del fitxer tus archivos" (set j, m51-m52, 30 Nov).
            " on vaig guardar ", " on vaig posar ", " on he guardat ", " on he posat ", " on tinc ", " on estan ", " on vaig deixar ",
            // "tengo algun archivo q hable del dentista" said "no file" and quoted the to-do line (set j, Qwen, m55, 30 Nov).
            " archivo q hable", " archivo que hable", " archivos que hablen", " file that mentions", " file that talks about", " files that mention", " fitxer que parle",
            " fitxer que parli", " archivo donde pone", " archivo donde sale",
        ]
        .iter()
        .any(|w| plain.contains(w))
}

/// The app's own answer to `where_asked`, from what was found (paths shown from the home folder).
pub fn where_reply(home: &Path, found: &[Found], lang: crate::app_lang::Lang) -> String {
    use crate::app_lang::Lang;
    let shown: Vec<String> = found.iter().take(4).map(|f| f.path.strip_prefix(home).unwrap_or(&f.path).to_string_lossy().to_string()).collect();
    let list = shown.iter().map(|p| format!("- {p}")).collect::<Vec<_>>().join("\n");
    match (lang, shown.len()) {
        (Lang::Es, 1) => format!("Está aquí:\n{list}\n\nPulsa Mostrar en la carpeta para abrirla donde está."),
        (Lang::Es, _) => format!("He encontrado estos:\n{list}\n\nPulsa Mostrar en la carpeta en el que quieras."),
        (Lang::Ca, 1) => format!("És aquí:\n{list}\n\nPrem Mostra a la carpeta per obrir-la on és."),
        (Lang::Ca, _) => format!("He trobat aquests:\n{list}\n\nPrem Mostra a la carpeta al que vulguis."),
        (Lang::Fr, 1) => format!("Il est ici :\n{list}\n\nClique sur Afficher dans le dossier pour l'ouvrir."),
        (Lang::Fr, _) => format!("J'ai trouvé ceux-ci :\n{list}\n\nClique sur Afficher dans le dossier sur celui que tu veux."),
        (Lang::Pt, 1) => format!("Está aqui:\n{list}\n\nClica em Mostrar na pasta para abrir onde está."),
        (Lang::Pt, _) => format!("Encontrei estes:\n{list}\n\nClica em Mostrar na pasta no que quiseres."),
        (Lang::It, 1) => format!("È qui:\n{list}\n\nPremi Mostra nella cartella per aprirlo dov'è."),
        (Lang::It, _) => format!("Ho trovato questi:\n{list}\n\nPremi Mostra nella cartella su quello che vuoi."),
        (Lang::De, 1) => format!("Hier ist sie:\n{list}\n\nKlicke auf Im Ordner anzeigen, um sie dort zu öffnen."),
        (Lang::De, _) => format!("Ich habe diese gefunden:\n{list}\n\nKlicke beim gewünschten Ergebnis auf Im Ordner anzeigen."),
        (Lang::Nl, 1) => format!("Het staat hier:\n{list}\n\nKlik op Tonen in map om het daar te openen."),
        (Lang::Nl, _) => format!("Ik heb deze gevonden:\n{list}\n\nKlik bij het gewenste bestand op Tonen in map."),
        (_, 1) => format!("It's here:\n{list}\n\nPress Show in folder to open it where it is."),
        _ => format!("I found these:\n{list}\n\nPress Show in folder on the one you want."),
    }
}

/// The words a file search looks for when the classifier recognised the ask: the message's
/// words of three letters or more, without asking words, at most five.
pub fn loose_words(message: &str) -> Option<String> {
    const SKIP: &[&str] = &[
        "the", "my", "and", "can", "you", "find", "where", "what", "that", "this", "have", "file", "files", "document", "documents", "folder", "computer", "laptop",
        "saved", "save", "somewhere", "open", "read", "think", "please", "pls", "with", "from", "about", "does", "say", "tell", "it", "its", "the", "una", "uno", "los",
        "las", "del", "que", "mis", "tengo", "donde", "esta", "archivo", "archivos", "documento", "carpeta", "ordenador", "abrelo", "abre", "busca", "encuentra",
        "dime", "por", "favor", "para", "con", "sobre", "hazme", "resumen", "algun", "sitio", "deberia", "estar", "version", "vieja", "ese", "mismo",
        "did", "ever", "send", "sent", "got", "get", "any", "has", "was", "yet", "dice", "pone", "say", "says", "said", "documentos", "desktop", "downloads",
    ];
    let words: Vec<String> = crate::routing::normalize(message)
        .split_whitespace()
        .filter(|w| w.chars().count() >= 3 && !SKIP.contains(w))
        .take(5)
        .map(str::to_string)
        .collect();
    (!words.is_empty()).then(|| words.join(" "))
}

#[cfg(test)]
mod other_language_tests {
    #[test]
    fn a_file_named_in_another_language_is_found() {
        let home = std::env::temp_dir().join(format!("gc-files-lang-{}", std::process::id()));
        let docs = home.join("Documents").join("Biology");
        std::fs::create_dir_all(&docs).unwrap();
        std::fs::write(docs.join("photosynthesis notes.txt"), "light reactions").unwrap();
        std::fs::create_dir_all(home.join("Downloads")).unwrap();
        std::fs::write(home.join("Downloads").join("essay final.docx"), "x").unwrap();
        let words = super::asked("donde tengo los apuntes de fotosintesis").unwrap();
        assert!(!super::search(&home, &words).is_empty(), "{words}");
        let words = super::asked("busca el ensayo final").unwrap();
        assert!(super::search(&home, &words).iter().any(|f| f.path.ends_with("essay final.docx")), "{words}");
        assert!(super::asked("resumeme mis apuntes de bio").is_some());
        assert!(super::asked("tengo una cancion por ahi guardada, donde esta").is_some());
        let _ = std::fs::remove_dir_all(&home);
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    pub path: PathBuf,
    pub score: usize,
    pub age_days: u64,
}

fn same(a: &str, b: &str) -> bool {
    a == b || (a.chars().count() >= 5 && b.chars().count() >= 5 && a.chars().take(5).eq(b.chars().take(5)))
}

/// How well a file's name (and its folder's) fits the words.
pub fn score(path: &Path, words: &[String]) -> usize {
    let name = crate::routing::normalize(&path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default());
    let folder = crate::routing::normalize(&path.parent().and_then(|p| p.file_name()).map(|s| s.to_string_lossy().to_string()).unwrap_or_default());
    words
        .iter()
        .map(|w| {
            if name.split_whitespace().any(|n| same(n, w)) || (w == "todolist" && is_a_to_do_name(&format!(" {name} "))) {
                2
            } else if folder.split_whitespace().any(|n| same(n, w)) {
                1
            } else {
                0
            }
        })
        .sum()
}

/// The person's files whose names fit the words, best first (newest among equals), at most 8.
pub fn search(home: &Path, words: &str) -> Vec<Found> {
    let mut words: Vec<String> = crate::routing::normalize(words).split_whitespace().filter(|w| w.chars().count() >= 2).map(str::to_string).collect();
    // "which file has the time we gotta be at the alhambra": "time" matched "part-time work FINAL.docx" and the
    // packing list with the Alhambra slot was never read (set j, m52, 30 Nov). Filler words count only alone.
    let core: Vec<String> = words.iter().filter(|w| !NOT_CONTENT.contains(&w.as_str())).cloned().collect();
    if !core.is_empty() {
        words = core;
    }
    let others: Vec<String> = words.iter().flat_map(|w| in_other_languages(w).iter().map(|o| o.to_string())).filter(|o| !words.contains(o)).collect();
    words.extend(others);
    if words.is_empty() {
        return Vec::new();
    }
    let roots: Vec<PathBuf> = ["Documents", "Desktop", "Downloads"].iter().flat_map(|n| [home.join(n), home.join("OneDrive").join(n)]).filter(|p| p.is_dir()).collect();
    let now = std::time::SystemTime::now();
    let mut seen = 0;
    let mut found = Vec::new();
    let mut stack: Vec<(PathBuf, usize)> = roots.into_iter().map(|r| (r, 0)).collect();
    while let Some((dir, depth)) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for entry in entries.flatten() {
            seen += 1;
            if seen > MAX_FILES_SEEN {
                break;
            }
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with('.') || ["node_modules", "$RECYCLE.BIN", "AppData", "target"].contains(&name.as_str()) {
                continue;
            }
            let path = entry.path();
            let Ok(meta) = entry.metadata() else { continue };
            if meta.is_dir() {
                if depth < MAX_DEPTH {
                    stack.push((path, depth + 1));
                }
                continue;
            }
            let s = score(&path, &words);
            if s > 0 {
                let age_days = meta.modified().ok().and_then(|m| now.duration_since(m).ok()).map_or(0, |d| d.as_secs() / 86_400);
                found.push(Found { path, score: s, age_days });
            }
        }
    }
    found.sort_by(|a, b| b.score.cmp(&a.score).then(a.age_days.cmp(&b.age_days)));
    found.truncate(8);
    if found.is_empty() {
        // No name fits: what is INSIDE their text files. "which file has the time we gotta be at the
        // alhambra", "el archivo donde apunté lo de la raíz de cebolla", "algún archivo que hable del
        // dentista" found nothing by name (set j, m51, 30 Nov).
        return inside(home, &words);
    }
    found
}

/// The words asked about that say nothing about a file: asking, filler and time words.
const NOT_CONTENT: &[&str] = &[
    "which", "what", "that", "this", "have", "gotta", "time", "file", "files", "archivo", "archivos", "fitxer", "fichero", "hable", "habla", "hablen", "parla", "talks", "about",
    "apunte", "apunto", "apunte", "apunt", "guarde", "saved", "wrote", "escribi", "puse", "donde", "where", "tengo", "algun", "alguno", "alguna", "some", "any", "there", "tinc",
    "cosa", "cosas", "thing", "stuff", "lo", "del", "las", "los", "una", "uno", "with", "from", "para", "sobre", "dice", "pone", "says", "diu", "need", "necesito",
    // Everyday words in every file: "when do i have to give back the library book" ranked the essay above the to-do with
    // "biblioteca", "cuándo me cobran la luz" listed the maths exercises (set j, m55, 30 Nov).
    "when", "give", "back", "would", "could", "should", "their", "them", "they", "your", "will", "just", "like", "much", "many", "make", "take", "know", "want", "does",
    "cuando", "cuanto", "cuanta", "cuantos", "cuantas", "como", "porque", "quien", "tiene", "tienes", "hacer", "pero", "esta", "este", "esto", "todo", "toda", "todos",
    "mucho", "puedo", "puede", "tambien", "quant", "quan", "fins", "tots", "molt", "pots", "estic", "cobran", "cobra", "tell", "show", "dime", "digues",
];

/// Their text files (txt, md, csv, docx, pdf in Documents, Desktop and Downloads, at most 200)
/// whose text has the asked words, best first, at most 3. A word found in more than half of them
/// counts for nothing; a file needs two words, or one of five letters or more, or one found in two files at most.
fn inside(home: &Path, words: &[String]) -> Vec<Found> {
    let words: Vec<&String> = words.iter().filter(|w| (w.chars().count() >= 4 || !in_other_languages(w).is_empty()) && !NOT_CONTENT.contains(&w.as_str())).collect();
    if words.is_empty() {
        return Vec::new();
    }
    let roots: Vec<PathBuf> = ["Documents", "Desktop", "Downloads"].iter().flat_map(|n| [home.join(n), home.join("OneDrive").join(n)]).filter(|p| p.is_dir()).collect();
    let now = std::time::SystemTime::now();
    let mut texts: Vec<(PathBuf, String, u64)> = Vec::new();
    let mut stack: Vec<(PathBuf, usize)> = roots.into_iter().map(|r| (r, 0)).collect();
    let mut heavy = 0;
    while let Some((dir, depth)) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for entry in entries.flatten() {
            if texts.len() >= 200 {
                break;
            }
            let path = entry.path();
            let Ok(meta) = entry.metadata() else { continue };
            if meta.is_dir() {
                let name = entry.file_name().to_string_lossy().to_string();
                if depth < MAX_DEPTH && !name.starts_with('.') && !["node_modules", "$RECYCLE.BIN", "AppData", "target"].contains(&name.as_str()) {
                    stack.push((path, depth + 1));
                }
                continue;
            }
            let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
            if !["txt", "md", "csv", "docx", "pdf"].contains(&ext.as_str()) || meta.len() > 2_000_000 {
                continue;
            }
            if ext == "docx" || ext == "pdf" {
                heavy += 1;
                if heavy > 30 {
                    continue;
                }
            }
            if let Some(text) = read(&path) {
                let age_days = meta.modified().ok().and_then(|m| now.duration_since(m).ok()).map_or(0, |d| d.as_secs() / 86_400);
                texts.push((path, format!(" {} ", crate::routing::normalize(&text)), age_days));
            }
        }
    }
    let useful: Vec<&&String> = words.iter().filter(|w| texts.iter().filter(|(_, t, _)| t.contains(&format!(" {w}"))).count() * 2 <= texts.len().max(2)).collect();
    let mut found: Vec<Found> = texts
        .iter()
        .filter_map(|(path, text, age_days)| {
            let hits: Vec<&&&String> = useful.iter().filter(|w| text.contains(&format!(" {w}"))).collect();
            // One word is enough when it is long, or in two files at most ("ocio" in the budget).
            let enough = hits.len() >= 2 || hits.iter().any(|w| w.chars().count() >= 5 || texts.iter().filter(|(_, t, _)| t.contains(&format!(" {w}"))).count() <= 2);
            enough.then(|| Found { path: path.clone(), score: hits.len(), age_days: *age_days })
        })
        .collect();
    found.sort_by(|a, b| b.score.cmp(&a.score).then(a.age_days.cmp(&b.age_days)));
    found.truncate(3);
    found
}

#[cfg(test)]
mod inside_tests {
    #[test]
    fn a_file_is_found_by_what_it_says() {
        let home = std::env::temp_dir().join(format!("gc-files-inside-{}", std::process::id()));
        std::fs::create_dir_all(home.join("Documents")).unwrap();
        std::fs::create_dir_all(home.join("Desktop")).unwrap();
        std::fs::write(home.join("Documents").join("Viaje Granada - packing list.txt"), "Entradas Alhambra: sábado 10:30, llegar 30 min antes").unwrap();
        std::fs::write(home.join("Desktop").join("to do.txt"), "- dentista jueves 26\n- comprar pan").unwrap();
        std::fs::write(home.join("Documents").join("notes.txt"), "nothing here").unwrap();
        assert!(super::search(&home, "time gotta alhambra").iter().any(|f| f.path.ends_with("Viaje Granada - packing list.txt")));
        assert!(super::search(&home, "hable dentista").iter().any(|f| f.path.ends_with("to do.txt")));
        assert!(super::search(&home, "unicornio").is_empty());
        let _ = std::fs::remove_dir_all(&home);
    }
}

/// A question about their own life that one of their files answers: "qué tengo que hacer esta
/// semana", "cuánto me gasté en ocio", "cuándo me cobran la luz", "do I have work tomorrow", "si voy
/// al inventario cuánto cobro". Every one got "dame más información" or "no tengo acceso" with the
/// to-do list, the budget, the bill and the work minutes on the PC (set j and the hater set, m51,
/// 30 Nov). The files whose text has the question's words (see `inside`), and for a question about
/// the days ahead, their to-do list and timetable too. At most 4; empty when it is no such question.
pub fn own_life(home: &Path, message: &str) -> Vec<Found> {
    let message = &outside_quotes(message);
    // Something to write is no question about their life: "necesito un email para mi boss diciendo que mañana llego late"
    // attached four files (hater set, m53, 30 Nov).
    if crate::mail_agent::writes_one(message) {
        return Vec::new();
    }
    if crate::mail_agent::is_material(message) || message.split_whitespace().count() > 30 {
        return Vec::new();
    }
    let plain = format!(" {} ", crate::routing::normalize(message));
    // First person said by the verb too: "si voy al inventario hoy cuánto cobro" (set j, m52, 30 Nov).
    const ME: &[&str] = &[" me ", " i ", " my ", " mi ", " mis ", " em ", " tinc ", " tengo ", " do i ", " have i ", " am i ", " i m ", " meu ", " meua ", " meva ", " nos ", " we ",
        " voy ", " cobro ", " cobrare ", " puedo ", " debo ", " vaig ", " puc ", " gano ", " trabajo ", " treballe ", " treballo ", " pago ", " pague ", " he fet ", " no he ", " i haven t ",
        // "quant he gastat aquest mes?" got "no tinc accés" (angles set A14, m59, 1 Dec).
        " he gastat ", " he pagat ", " quant he ", " he cobrat ", " he gastado ", " he pagado ", " i spent ", " did i spend ", " i paid "];
    const LIFE: &[&str] = &[
        " tengo que ", " tinc que ", " have to ", " got to ", " do i have ", " me cobran ", " cobro ", " cobrare ", " get paid ", " me gaste", " he gastado", " gastado", " gaste ",
        " gastat ", " spent ", " spend ", " spending ", " money ", " dinero ", " diners ", " hucha ", " guardiola ", " pagar ", " pay ", " bill ", " factura", " luz ", " llum ",
        " electricity ", " work tomorrow", " trabajo manana", " curro ", " feina ", " inventario", " inventari", " shift", " turno", " torn ", " torns ", " exam", " examen",
        " to do", " todo ", " pendiente", " pendent", " se me han pasado", " se me ha pasado", " choque", " clash", " horario", " schedule", " timetable", " contrato",
        " contract", " lease", " casera", " landlady", " landlord", " termo", " library", " biblioteca", " libro ", " llibre", " dinar ", " cumple", " birthday", " esta semana",
        " this week", " aquesta setmana", " tomorrow", " manana", " dema ", " hoy ", " today", " avui ", " ocio", " oci ", " trip ", " viaje", " viatge",
        // "fes-me una llista de coses per a Granada que encara no he fet" got a tourist list (set j, m52, 30 Nov).
        " encara no he", " que no he fet", " todavia no he", " aun no he", " still need to", " i haven t", " haven t done", " puc anar", " puedo ir", " can i go", " can i make it",
        // "am i in the red this month?" got "no access" (set i, m53, 30 Nov).
        " in the red", " numeros rojos", " en rojo", " saldo", " balance", " ahorr", " my money", " mi dinero", " where my money", " excel", " spreadsheet",
        // "how much do I make tonight at the inventory?", "what time do I need to be at the bus station on saturday?" (set i, m53, 30 Nov).
        " tonight", " esta noche", " aquesta nit", " esta nit", " inventory", " inventari", " inventario", " la botiga", " la tienda", " mi turno", " el meu torn", " my shift", " earn", " make tonight", " on saturday", " on sunday", " on monday", " on friday",
        " el sabado", " el domingo", " el lunes", " el viernes", " dissabte", " diumenge", " this weekend", " el finde", " bus station", " estacion de autobuses",
    ];
    // An event of theirs at a time, with no "my": "Sí o no: l'inventari de la botiga és esta nit?" said "No" without
    // reading the minutes (hater set X092, m56, 1 Dec).
    const WHEN: &[&str] = &[" esta nit", " aquesta nit", " esta noche", " tonight", " hoy ", " today", " avui ", " manana", " tomorrow", " dema ", " esta semana", " this week", " aquesta setmana"];
    const EVENT: &[&str] = &[" inventari", " inventario", " inventory", " turno", " torn ", " shift", " examen", " exam", " cita ", " dentista", " dentist", " reunion", " reunio ", " meeting", " clase ", " classe "];
    let theirs_by_event = WHEN.iter().any(|w| plain.contains(w)) && EVENT.iter().any(|w| plain.contains(w));
    if (!ME.iter().any(|w| plain.contains(w)) && !theirs_by_event) || !LIFE.iter().any(|w| plain.contains(w)) {
        return Vec::new();
    }
    // Advice and the world are no question about their files.
    const NOT: &[&str] = &[" how do i ", " how to ", " como se ", " como puedo ", " should i buy ", " recomiendas", " recommend", " weather", " tiempo hara", " tiempo va a hacer", " lloure", " rain "];
    if NOT.iter().any(|w| plain.contains(w)) {
        return Vec::new();
    }
    let mut words: Vec<String> = plain.split_whitespace().filter(|w| w.chars().count() >= 4 || !in_other_languages(w).is_empty()).map(str::to_string).collect();
    let others: Vec<String> = words.iter().flat_map(|w| in_other_languages(w).iter().map(|o| o.to_string())).filter(|o| !words.contains(o)).collect();
    words.extend(others);
    // A file named by the question (or its twin: "money" is the budget) comes first, then what the text says. "show me where my
    // money went in november" read three other files and not the budget (set i, m53, 30 Nov).
    let core: Vec<String> = words.iter().filter(|w| !NOT_CONTENT.contains(&w.as_str())).cloned().collect();
    let mut found: Vec<Found> = Vec::new();
    for w in &core {
        for f in search(home, w) {
            let stem = crate::routing::normalize(&f.path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default());
            if (stem.contains(w.as_str()) || in_other_languages(w).iter().any(|o| stem.contains(o))) && !found.iter().any(|g| g.path == f.path) {
                found.push(f);
            }
        }
    }
    for f in inside(home, &words) {
        if !found.iter().any(|g| g.path == f.path) {
            found.push(f);
        }
    }
    const DAYS: &[&str] = &[
        " esta semana", " this week", " aquesta setmana", " tomorrow", " manana", " dema ", " hoy ", " today", " avui ", " tengo que hacer", " have to do", " tinc que fer",
        " to do", " pendiente", " pendent", " se me han pasado", " choque", " clash", " work tomorrow", " curro ", " feina ", " shift", " turno",
        " puc anar", " puedo ir", " can i go", " can i make it",
    ];
    if DAYS.iter().any(|w| plain.contains(w)) {
        for name in ["to do", "todo", "pendientes", "tareas", "horario", "timetable", "schedule", "acta"] {
            for f in search(home, name) {
                if crate::routing::normalize(&f.path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default()).contains(name) && !found.iter().any(|g| g.path == f.path) {
                    found.push(f);
                }
            }
        }
    }
    let mut found = filter_stale_auto_files(found, message);
    found.truncate(4);
    found
}

#[cfg(test)]
mod own_life_tests {
    #[test]
    fn a_long_file_keeps_the_part_about_the_question() {
        let mut lease = String::from("CONTRATO DE ARRENDAMIENTO\n\n");
        for n in 1..=14 {
            let body = if n == 10 { "Visitas: el arrendatario puede recibir visitas; los invitados pueden dormir como máximo 10 noches seguidas.".to_string() } else { format!("Cláusula {n}. {}", "texto de relleno ".repeat(40)) };
            lease.push_str(&format!("{body}\n\n"));
        }
        let cut = super::cut_for(&lease, 1500, "en el contrato what does it say about guests sleeping over, invitados dormir");
        assert!(cut.contains("10 noches seguidas"), "{cut}");
        assert!(cut.starts_with("CONTRATO"));
        // The room left goes to the other paragraphs: a timeline of notes whose topic word is only in the
        // intro still gets the dated events between (A07, m63).
        let mut notes = String::from("LA TRANSICION

La Transicion fue el paso a la democracia.

");
        for y in 1976..=1981 {
            notes.push_str(&format!("{y}: suceso importante del ano {y} con detalles.

"));
        }
        notes.push_str("La Transicion termina en 1982.

");
        let cut = super::cut_for(&notes, notes.chars().count() - 20, "linea de tiempo de la Transicion con mis apuntes");
        assert!((1976..=1981).filter(|y| cut.contains(&format!("{y}:"))).count() >= 4, "{cut}");
        // Room shared by need: the small budget goes whole, the long lease takes what is left (A14, m66).
        assert_eq!(super::shared_room(3200, &[1297, 6653, 1453]), vec![1297, 952, 951]);
        assert_eq!(super::shared_room(9000, &[1297, 6653, 1453]), vec![1297, 6250, 1453]);
        assert_eq!(super::shared_room(3200, &[5000, 5000]), vec![1600, 1600]);
        // The steps under a matched heading come along before the rest (A06, m66).
        let mut bio = String::from("TEMA 7\n");
        for n in 0..12 {
            bio.push_str(&format!("Parrafo de relleno numero {n} sobre el ciclo celular y otras cosas largas.\n"));
        }
        bio.push_str("MEIOSIS I (division reduccional)\n- Profase I: sinapsis.\n- Metafase I: bivalentes.\n- Anafase I: homologos.\n- Telofase I: dos celulas.\n");
        for n in 0..6 {
            bio.push_str(&format!("Mas relleno al final numero {n} con texto que no importa nada.\n"));
        }
        let cut = super::cut_for(&bio, 420, "draw meiosis I from my biology notes, step by step");
        assert!(cut.contains("Profase I") && cut.contains("Telofase I"), "{cut}");
    }

    #[test]
    fn quoted_text_is_never_searched_for() {
        assert_eq!(super::outside_quotes("corrígeme esto: 'I am agree that students should to work'"), "corrígeme esto: ");
        assert_eq!(super::outside_quotes("envia-li a l'Aitana que sí"), "envia-li a l'Aitana que sí");
        assert_eq!(super::outside_quotes("limpia este texto de faltas: \"ayer fuimos ha la playa\""), "limpia este texto de faltas: ");
    }

    #[test]
    fn a_question_about_their_life_reads_the_file_that_answers_it() {
        let home = std::env::temp_dir().join(format!("gc-own-life-{}", std::process::id()));
        std::fs::create_dir_all(home.join("Documents")).unwrap();
        std::fs::create_dir_all(home.join("Desktop")).unwrap();
        std::fs::write(home.join("Desktop").join("to do.txt"), "- devolver el Lehninger a la biblioteca\n- inventario lunes").unwrap();
        std::fs::write(home.join("Documents").join("presupuesto noviembre 2026.csv"), "fecha;concepto;categoria;importe\n20/11;Steam;Ocio;14,99").unwrap();
        std::fs::write(home.join("Documents").join("horario primer cuatrimestre.txt"), "Lunes 9:00 Bioquimica").unwrap();
        let names = |found: Vec<super::Found>| found.iter().map(|f| f.path.file_name().unwrap().to_string_lossy().to_string()).collect::<Vec<_>>();
        assert!(names(super::own_life(&home, "cuánto me gasté en ocio")).contains(&"presupuesto noviembre 2026.csv".to_string()));
        let week = names(super::own_life(&home, "qué tengo que hacer esta semana"));
        assert!(week.contains(&"to do.txt".to_string()) && week.contains(&"horario primer cuatrimestre.txt".to_string()), "{week:?}");
        assert!(super::own_life(&home, "explain how photosynthesis works").is_empty());
        assert!(super::own_life(&home, "what's the weather tomorrow").is_empty());
        let _ = std::fs::remove_dir_all(&home);
    }
}

/// "ábrelo", "open it", "obre-ho" right after the app said where a file is: that file. The engine was asked
/// instead and made up what the file says (set j, m52, 30 Nov). None without such a line before.
pub fn open_it_asked(message: &str, last_answer: &str, home: &Path) -> Option<PathBuf> {
    let plain = format!(" {} ", crate::routing::normalize(message));
    const OPEN_IT: &[&str] = &[" abrelo ", " abrela ", " abremelo ", " abremela ", " open it ", " open that ", " open the file ", " obre ho ", " obrel ", " obre l ", " obre la ", " abre eso ", " abre ese ", " abrelo porfa ", " open it pls "];
    if plain.split_whitespace().count() > 5 || !OPEN_IT.iter().any(|w| plain.contains(w)) {
        return None;
    }
    last_answer.lines().filter_map(|l| l.trim().strip_prefix("- ")).map(|p| home.join(p.trim())).find(|p| p.is_file())
}

/// "open my lab report from last week", "ábreme el trabajo de química": a file of theirs asked for by name,
/// none matching. It wrote a whole report from nothing (set g, m40c, 25 Nov). The words to look for.
/// "abre el contrato del piso", "open my lab report", "obre l'acta": a file of theirs named after an open
/// verb at the start, and found. Not a folder, and not an open with a question after it ("abre el
/// contrato y dime cuánto pago" is about what it says).
pub fn open_named_asked(message: &str, home: &Path) -> Option<PathBuf> {
    let plain = crate::routing::normalize(message);
    let words: Vec<&str> = plain.split_whitespace().collect();
    if words.len() > 9 || words.iter().any(|w| ["carpeta", "folder", "carpetes", "y", "and", "i", "dime", "tell", "resume", "summarise", "summarize", "explica"].contains(w)) {
        return None;
    }
    const OPEN: &[&str] = &["open", "abre", "abreme", "obre", "obrem", "abrir", "abrime"];
    let starts = words.iter().take(2).any(|w| OPEN.contains(w));
    if !starts {
        return None;
    }
    let named = files_named(message, &name_words(home));
    if named.is_empty() {
        return None;
    }
    search(home, &named.join(" ")).into_iter().next().map(|f| f.path)
}

pub fn open_asked(message: &str) -> Option<String> {
    let plain = format!(" {} ", crate::routing::normalize(message));
    const OPEN: &[&str] = &[" open my ", " open the file ", " abre mi ", " abreme mi ", " abreme el ", " abreme la ", " abre el archivo ", " obre el meu ", " obre la meva ", " obre m el ", " obre m la ", " find my ", " where s my ", " wheres my ", " donde esta mi ", " busca mi "];
    let at = OPEN.iter().filter_map(|o| plain.find(o).map(|i| i + o.len())).min()?;
    const STOP: &[&str] = &["from", "last", "week", "de", "la", "el", "del", "semana", "pasada", "the", "of", "please", "porfa", "pls", "que", "setmana", "passada"];
    let words: Vec<&str> = plain[at..].split_whitespace().filter(|w| w.chars().count() >= 3 && !STOP.contains(w)).take(4).collect();
    (!words.is_empty()).then(|| words.join(" "))
}

/// A lesson about THEIR things is no lesson: "Explain in detail how photosynthesis and respiration are
/// connected, using my notes", "Explain my flat contract to me" read no file (set g, m40c, 25 Nov).
const THEIRS: &[&str] = &[
    " my ", " mi ", " mis ", " meu ", " meva ", " meus ", " meves ", " meua ", " using ", " usando ", " segun ", " segons ", " according to ", " con mis ", " amb els meus ",
    " me n ", " el meu ", " la meva ", " del meu ", " em ", " me ",
];

/// Automatic background file retrieval must not silently dredge up ancient files
/// (e.g. a 2024 physics document hijacking a 2026 study chat) unless the user
/// explicitly asked to search/open files or mentioned an old date/archive.
pub const AUTO_FILE_MAX_AGE_DAYS: u64 = 180;

pub fn asks_for_old_file(message: &str) -> bool {
    let plain = format!(" {} ", crate::routing::normalize(message));
    if [
        " old ", " older ", " viejo ", " vieja ", " antiguo ", " antigua ", " antic ", " antiga ",
        " last year ", " ano pasado ", " any passat ", " archive ", " archived ", " archivo viejo ",
    ]
    .iter()
    .any(|w| plain.contains(w))
    {
        return true;
    }
    // Any explicit 4-digit year (e.g. 2023, 2024, 2025) opts into older files.
    plain.split_whitespace().any(|w| {
        w.len() == 4
            && w.chars().all(|c| c.is_ascii_digit())
            && (2000..=2035).contains(&w.parse::<u32>().unwrap_or(0))
    })
}

pub fn filter_stale_auto_files(found: Vec<Found>, message: &str) -> Vec<Found> {
    if asked(message).is_some() || asks_for_old_file(message) {
        return found;
    }
    found.into_iter().filter(|f| f.age_days <= AUTO_FILE_MAX_AGE_DAYS).collect()
}

/// A study or explain question whose topic is only INSIDE one of their files: "explícame el 23-F como si
/// tuviera 12 años", "explícame el ejercicio de las bacterias" (set g, m40c, 25 Nov: Cube said the 23-F
/// was "a kind of trial"; the bacteria exercise was asked for). The text files of Documents and
/// Desktop (at most 150, three levels down) are read; a word in half of them or more counts for
/// nothing; a file needs two of the message's words, or a code like "23-F". Best file first, at most 2.
pub fn files_mentioning(home: &Path, message: &str) -> Vec<Found> {
    let message = &outside_quotes(message);
    let plain = format!(" {} ", crate::routing::normalize(message));
    const ASKS: &[&str] = &[
        " explicame", " explica", " explain", " ejercicio", " exercise", " exercici", " no entiendo", " no entenc", " i don t understand", " dont understand",
        " como si tuviera", " com si tingues", " like i m ", " segun ", " segons ", " according to", " que pone", " que diu", " que dice", " repasame", " resumeme",
    ];
    if crate::mail_agent::is_material(message) || !ASKS.iter().any(|w| plain.contains(w)) {
        return Vec::new();
    }
    const STOP: &[&str] = &[
        "explicame", "explica", "explain", "como", "tuviera", "tingues", "anos", "years", "paso", "pasos", "step", "entiendo", "entenc", "understand", "segun", "segons",
        "according", "dime", "digues", "tell", "quiero", "puedes", "favor", "please", "porque", "because", "esto", "este", "esta", "aquest", "this", "that", "what", "para",
        "pero", "sobre", "about", "with", "como", "muy", "mucho", "molt", "bien", "fatal", "otra", "otro", "vez", "again", "ahora", "now", "pone", "dice", "diu", "says",
        "simple", "facil", "easy", "detalle", "detail", "corto", "breve", "short", "largo", "long",
    ];
    let words: Vec<String> = plain.split_whitespace().filter(|w| w.chars().count() >= 4 && !STOP.contains(w)).map(str::to_string).collect();
    // "23-F", "4B", "2^(t/3)": a code is one word on its own.
    let codes: Vec<String> = message
        .split_whitespace()
        .map(|w| w.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase())
        .filter(|w| w.chars().count() >= 3 && w.chars().any(|c| c.is_ascii_digit()) && w.chars().any(char::is_alphabetic) && w.contains('-'))
        .collect();
    if words.is_empty() && codes.is_empty() {
        return Vec::new();
    }
    let roots: Vec<PathBuf> = ["Documents", "Desktop"].iter().flat_map(|n| [home.join(n), home.join("OneDrive").join(n)]).filter(|p| p.is_dir()).collect();
    let now = std::time::SystemTime::now();
    let mut texts: Vec<(PathBuf, String, String, u64)> = Vec::new();
    let mut stack: Vec<(PathBuf, usize)> = roots.into_iter().map(|r| (r, 0)).collect();
    let mut docx_read = 0;
    while let Some((dir, depth)) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for entry in entries.flatten() {
            if texts.len() >= 150 {
                break;
            }
            let path = entry.path();
            let Ok(meta) = entry.metadata() else { continue };
            if meta.is_dir() {
                let name = entry.file_name().to_string_lossy().to_string();
                if depth < 3 && !name.starts_with('.') && !["node_modules", "$RECYCLE.BIN", "AppData", "target"].contains(&name.as_str()) {
                    stack.push((path, depth + 1));
                }
                continue;
            }
            let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
            if !["txt", "md", "csv", "docx"].contains(&ext.as_str()) || meta.len() > 400_000 {
                continue;
            }
            if ext == "docx" {
                docx_read += 1;
                if docx_read > 20 {
                    continue;
                }
            }
            if let Some(text) = read(&path) {
                let age_days = meta.modified().ok().and_then(|m| now.duration_since(m).ok()).map_or(0, |d| d.as_secs() / 86_400);
                texts.push((path, format!(" {} ", crate::routing::normalize(&text)), text.to_lowercase(), age_days));
            }
        }
    }
    if texts.is_empty() {
        return Vec::new();
    }
    let useful: Vec<&String> = words
        .iter()
        .filter(|w| {
            let df = texts.iter().filter(|(_, t, _, _)| t.contains(&format!(" {w}"))).count();
            df < 3 || df * 2 < texts.len()
        })
        .collect();
    let mut found: Vec<Found> = texts
        .iter()
        .filter_map(|(path, normal, lower, age_days)| {
            let score = useful.iter().filter(|w| normal.contains(&format!(" {w}"))).count() + 2 * codes.iter().filter(|c| lower.contains(c.as_str())).count();
            (score >= 2).then(|| Found { path: path.clone(), score, age_days: *age_days })
        })
        .collect();
    found.sort_by(|a, b| b.score.cmp(&a.score).then(a.age_days.cmp(&b.age_days)));
    let mut found = filter_stale_auto_files(found, message);
    found.truncate(2);
    found
}

/// A found file's text, when it is one the app can read (txt, md, csv, docx, pdf), cut short.
/// Something to make from one of their files ("make flashcards from my essay final", "resúmeme el
/// ensayo") where every file it names is a document that cannot be read: what to say instead of a card.
/// The card came out as "Please provide your essay final for me to create flashcards from" (fresh set e,
/// m36, 24 Nov). None when the file reads, is not found, or nothing is to be made from it.
pub fn unreadable_to_make(message: &str, home: &Path) -> Option<(String, String)> {
    let plain = format!(" {} ", crate::routing::normalize(message));
    const MAKE: &[&str] = &[
        " flashcard", " tarjetas", " targetes", " quiz", " test ", " examen", " slides", " diapositiv", " presentacion", " presentacio", " summar", " resum", " esquema",
        " outline", " word count", " palabras tiene", " paraules te", " how many words", " cuantas palabras", " quantes paraules",
        // Reading it: "what did I write in my old essay draft?" built a document about a damaged file (hater set, m55, 30 Nov).
        " what did i write", " what s in", " whats in", " what does it say", " que puse", " que escribi", " que pone", " que dice", " open ", " abre", " compare",
        " compara", " what i changed", " que cambie", " read ", " lee ", " llegeix",
    ];
    if !MAKE.iter().any(|w| plain.contains(w)) {
        return None;
    }
    let named = files_named(message, &name_words(home));
    if named.is_empty() {
        return None;
    }
    // Ranked by every word of the message: "old" and "draft" pick the old draft over the newer FINAL essay.
    let found = search(home, &format!("{} {}", named.join(" "), plain.trim()));
    let docs: Vec<&Found> = found.iter().take(3).collect();
    // The best match is the file asked about: "my old essay draft" is the damaged draft even when the readable FINAL
    // essay also matches (hater set, m55, 30 Nov).
    let unreadable = !docs.is_empty()
        && docs.iter().take(1).all(|f| {
            let ext = f.path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
            ["docx", "pdf", "txt", "md", "csv"].contains(&ext.as_str()) && read(&f.path).is_none()
        });
    if !unreadable {
        return None;
    }
    let name = docs[0].path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let ext = docs[0].path.extension().map(|e| e.to_string_lossy().to_uppercase()).unwrap_or_default();
    Some((name, ext))
}

/// "Prepara un WhatsApp para el 624664115 con la lista de la compra": the WhatsApp ask said again with
/// the file's own words as the message ("... saying eggs, milk"). It went to the engine, which asked for
/// the list (fresh set e, m37, 24 Nov). None when no short readable file of theirs is named after the
/// "with".
pub fn whatsapp_with_file(message: &str, home: &Path) -> Option<String> {
    let lower = message.to_lowercase();
    if !["whatsapp", "wasap", "whats"].iter().any(|w| lower.contains(w)) {
        return None;
    }
    const WITH: &[&str] = &[" con la ", " con el ", " con mi ", " con mis ", " con los ", " con las ", " with my ", " with the ", " amb la ", " amb el ", " amb els ", " amb les "];
    let (at, marker) = WITH.iter().filter_map(|m| lower.find(m).map(|i| (i, *m))).min_by_key(|(i, _)| *i)?;
    let rest = &message[at + marker.len()..];
    let named = files_named(rest, &name_words(home));
    if named.is_empty() {
        return None;
    }
    let found = search(home, &named.join(" "));
    let content = read(&found.first()?.path)?;
    let lines: Vec<&str> = content.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    let text = lines.join(", ");
    if text.is_empty() || text.chars().count() > 600 {
        return None;
    }
    Some(format!("{} saying {}", message[..at].trim_end(), text))
}

/// "can you check si mi essay cumple el word count?": the engine said it needed the file, which was
/// attached and cut short (set g, m40c, 25 Nov). Counted in code, from the whole file.
pub fn word_count_answer(message: &str, home: &Path) -> Option<String> {
    let plain = format!(" {} ", crate::routing::normalize(message));
    const ASKS: &[&str] = &[" word count", " how many words", " cuantas palabras", " quantes paraules", " numero de palabras", " palabras tiene", " limite de palabras", " words is my", " words does"];
    if !ASKS.iter().any(|w| plain.contains(w)) {
        return None;
    }
    let named = files_named(message, &name_words(home));
    if named.is_empty() {
        return None;
    }
    let found = search(home, &named.join(" "));
    let (path, text) = found.iter().find_map(|f| {
        let ext = f.path.extension()?.to_string_lossy().to_lowercase();
        let text = match ext.as_str() {
            "txt" | "md" | "csv" => std::fs::read_to_string(&f.path).ok()?,
            "docx" => crate::commands::docx_text_for_agent(&std::fs::read(&f.path).ok()?)?,
            "pdf" => pdf_extract::extract_text_from_mem(&std::fs::read(&f.path).ok()?).ok()?,
            _ => return None,
        };
        Some((f.path.clone(), text))
    })?;
    let words = text.split_whitespace().filter(|w| w.chars().any(char::is_alphanumeric)).count();
    let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    Some(crate::agent_core::say(
        &format!("{name} has {words} words in total, counting everything in the file (title, headings and references too). If the limit leaves those out, the body is a little shorter."),
        &format!("{name} tiene {words} palabras en total, contando todo el archivo (título, encabezados y referencias también). Si el límite no los cuenta, el cuerpo es algo más corto."),
        &format!("{name} té {words} paraules en total, comptant tot el fitxer (títol, encapçalaments i referències també). Si el límit no els compta, el cos és una mica més curt."),
    ))
}

pub fn read(path: &Path) -> Option<String> {
    let ext = path.extension()?.to_string_lossy().to_lowercase();
    let meta = std::fs::metadata(path).ok()?;
    if meta.len() > 25 * 1024 * 1024 {
        return None;
    }
    let text = match ext.as_str() {
        "txt" | "md" | "csv" => std::fs::read_to_string(path).ok()?,
        "docx" => crate::commands::docx_text_for_agent(&std::fs::read(path).ok()?)?,
        "pdf" => crate::commands::extract_pdf_text_with_pages(&std::fs::read(path).ok()?).ok()?,
        _ => return None,
    };
    // Spaces squeezed inside each line, the lines kept: joined into one line, a 16-clause lease
    // reached the passage picker as 3 blocks, so a question about pets kept the wrong third and
    // the engine said the lease had no pet rules (set g, m44, 26 Nov).
    let text = text
        .lines()
        .map(|line| line.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join("\n");
    (!text.is_empty()).then(|| text.chars().take(READ_CHARS).collect())
}

/// What was found, as an attached file for the engine: the list, then the text of the best
/// three it can read.
/// Found files, without a broken document when a readable one came too: the damaged "old essay
/// draft.docx" took the room the essay needed, and the engine gave up (set g, m41, 25 Nov).
fn readable_first(found: &[Found]) -> Vec<Found> {
    let doc = |f: &Found| f.path.extension().is_some_and(|e| ["docx", "pdf", "txt", "md", "csv"].contains(&e.to_string_lossy().to_lowercase().as_str()));
    let broken: Vec<bool> = found.iter().map(|f| doc(f) && read(&f.path).is_none()).collect();
    if found.len() > 1 && broken.iter().any(|b| !*b) {
        found.iter().zip(broken).filter(|(_, b)| !*b).map(|(f, _)| Found { path: f.path.clone(), score: f.score, age_days: f.age_days }).collect()
    } else {
        found.iter().map(|f| Found { path: f.path.clone(), score: f.score, age_days: f.age_days }).collect()
    }
}

/// A file cut to `room` characters: its start and its end, the gap marked. The start alone lost the
/// lease's Annex I (the rug stain already listed), so the engine said the landlord could charge for
/// it (set g, m43, 26 Nov); annexes, totals and signatures sit at the end of many documents.
fn start_and_end(content: &str, room: usize) -> String {
    let total = content.chars().count();
    if total <= room {
        return content.to_string();
    }
    let tail = room / 4;
    let head: String = content.chars().take(room - tail).collect();
    let end: String = content.chars().skip(total - tail).collect();
    format!("{head}\n[… the middle of the file does not fit here …]\n{end}\n(Only the start and the end of this file fit here: say so if the answer may be in the middle.)")
}

pub fn as_attached_file(home: &Path, found: &[Found], words: &str) -> String {
    as_attached_file_for(home, found, words, words)
}

/// The parts of a long file that answer `question`: its start, then the paragraphs with the most of the
/// question's words, in their order. The lease's guest clause (10 of 14) and its pet deposit were cut by
/// "the start and the end", so "what does it say about guests sleeping over" got "nothing about that"
/// (set j and the hater set, m51-m52, 30 Nov). The start and the end when no paragraph has a word.
fn cut_for(content: &str, room: usize, question: &str) -> String {
    if content.chars().count() <= room {
        return content.to_string();
    }
    let mut words: Vec<String> = crate::routing::normalize(question).split_whitespace().filter(|w| w.chars().count() >= 4 && !NOT_CONTENT.contains(w)).map(str::to_string).collect();
    let others: Vec<String> = words.iter().flat_map(|w| in_other_languages(w).iter().map(|o| o.to_string())).filter(|o| !words.contains(o)).collect();
    words.extend(others);
    // Paragraphs, or lines when the file has few blank lines (a contract typed line by line).
    let paragraphs: Vec<&str> = { let blocks: Vec<&str> = content.split("\n\n").collect(); if blocks.len() < 6 { content.lines().filter(|l| !l.trim().is_empty()).collect() } else { blocks } };
    let score = |p: &str| {
        let plain = format!(" {} ", crate::routing::normalize(p));
        words.iter().filter(|w| plain.contains(&format!(" {}", &w[..w.char_indices().nth(5).map_or(w.len(), |(i, _)| i)]))).count()
    };
    let scores: Vec<usize> = paragraphs.iter().map(|p| score(p)).collect();
    if words.is_empty() || scores.iter().all(|s| *s == 0) {
        return start_and_end(content, room);
    }
    let head_room = room / 5;
    let mut keep = vec![false; paragraphs.len()];
    let mut used = 0;
    for (i, p) in paragraphs.iter().enumerate() {
        if used + p.chars().count() > head_room {
            break;
        }
        keep[i] = true;
        used += p.chars().count() + 2;
    }
    let mut order: Vec<usize> = (0..paragraphs.len()).filter(|i| scores[*i] > 0).collect();
    order.sort_by(|a, b| scores[*b].cmp(&scores[*a]).then(a.cmp(b)));
    for i in order {
        let n = paragraphs[i].chars().count();
        if used + n > room {
            continue;
        }
        keep[i] = true;
        used += n + 2;
    }
    // The room left is filled with the other paragraphs, in their order: "línea de tiempo de la Transición
    // con mis apuntes" kept the start and the two paragraphs that say "Transición", and every dated event
    // between them was cut with 80 % of the file's room unused (angles A07, X038, m63, both engines, 2 Dec).
    // What follows a matched paragraph first: the steps under a matched heading ("MEIOSIS I (…)" then "- Profase I:
    // …") have none of the question's words, and the fill in order ran out of room before them (A06, m66).
    let matched: Vec<usize> = (0..paragraphs.len()).filter(|i| keep[*i] && scores[*i] > 0).collect();
    for i in matched {
        for j in (i + 1)..paragraphs.len().min(i + 7) {
            if keep[j] {
                continue;
            }
            let n = paragraphs[j].chars().count();
            if used + n > room {
                break;
            }
            keep[j] = true;
            used += n + 2;
        }
    }
    for (i, p) in paragraphs.iter().enumerate() {
        let n = p.chars().count();
        if !keep[i] && used + n <= room {
            keep[i] = true;
            used += n + 2;
        }
    }
    let mut out = String::new();
    let mut skipped = false;
    for (i, p) in paragraphs.iter().enumerate() {
        if keep[i] {
            if skipped {
                out.push_str("[…]\n\n");
                skipped = false;
            }
            out.push_str(p);
            out.push_str("\n\n");
        } else {
            skipped = true;
        }
    }
    if skipped {
        out.push_str("[…]\n");
    }
    if !keep.iter().zip(&scores).any(|(k, s)| *k && *s > 0) {
        return start_and_end(content, room);
    }
    out.push_str("(Only the parts of this file about the question fit here, marked […] where text was left out: say so if the answer may be in a part not shown.)");
    out
}

/// The room each file gets: the smallest first take what they need, the rest share what is left evenly, never
/// below 600 characters each.
fn shared_room(total: usize, sizes: &[usize]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..sizes.len()).collect();
    order.sort_by_key(|i| sizes[*i]);
    let mut rooms = vec![0; sizes.len()];
    let mut left = total;
    for (n, i) in order.iter().enumerate() {
        let remaining = sizes.len() - n;
        let room = if sizes[*i] + 600 * (remaining - 1) <= left { sizes[*i] } else { (left / remaining).max(600) };
        rooms[*i] = room;
        left = left.saturating_sub(room);
    }
    rooms
}

/// The one found file whose name holds the searched words that are rarest among the files found, when no
/// other comes close (half its weight or less): a word in every file's text weighs little, one in a single
/// file weighs most. None when the names hold none of the words, or two files share them.
fn named_alone(found: &[Found], words: &str) -> Option<usize> {
    let ws: Vec<String> = crate::routing::normalize(words).split_whitespace().filter(|w| w.chars().count() >= 4).map(str::to_string).collect();
    let name_of = |f: &Found| crate::routing::normalize(&f.path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default());
    let texts: Vec<String> = found.iter().map(|f| format!("{} {}", name_of(f), crate::routing::normalize(&read(&f.path).unwrap_or_default()))).collect();
    let df = |w: &str| texts.iter().filter(|t| t.contains(w)).count().max(1) as f32;
    let score: Vec<f32> = found.iter().map(|f| { let n = name_of(f); ws.iter().filter(|w| n.contains(w.as_str())).map(|w| 1.0 / df(w)).sum() }).collect();
    let best = (0..found.len()).max_by(|a, b| score[*a].total_cmp(&score[*b]))?;
    let second = (0..found.len()).filter(|i| *i != best).map(|i| score[i]).fold(0.0_f32, f32::max);
    (score[best] > 0.0 && score[best] >= 2.0 * second).then_some(best)
}

pub fn as_attached_file_for(home: &Path, found: &[Found], words: &str, question: &str) -> String {
    let mut found = readable_first(found);
    // One file named by a word the others do not share ("meiosis"), the rest found on a broad one ("biology"):
    // only that file is read, with all the room. "draw meiosis I from my biology notes" also read the exam
    // calendar and the respiration notes, and the meiosis notes got 1,469 of 5,552 characters (angles A06, m63).
    if found.len() > 1 && !asks_whats_left(question) {
        if let Some(only) = named_alone(&found, words) {
            found = vec![found.remove(only)];
        }
    }
    // "¿qué tengo que hacer esta semana?": the to-do list is read first. It came fourth, past the three
    // read, and the answer was the lease's clauses (hater set X084, m55, 30 Nov).
    if asks_whats_left(question) {
        // The to-do list itself, even when the search found only the shopping and packing lists ("what's still left on
        // my to do list?", angles set A15, m60, 1 Dec).
        let todo_named = |f: &Found| {
            let name = crate::routing::normalize(&f.path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default());
            [" to do", " todo", " tareas", " pendientes", " tasques"].iter().any(|w| format!(" {name}").contains(w))
        };
        if !found.iter().any(|f| todo_named(f)) {
            if let Some(todo) = search(home, "to do").into_iter().find(|f| todo_named(f)) {
                found.insert(0, todo);
            }
        }
        found.sort_by_key(|f| {
            let name = crate::routing::normalize(&f.path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default());
            ![" to do", " todo", " tareas", " pendientes", " tasques", " agenda", " horario", " checklist"].iter().any(|w| format!(" {name}").contains(w))
        });
    }
    // Two words of the question side by side ("ciclo celular") that none of the files found has, but another of
    // their files does: that file reads first. "las fases del ciclo celular como vienen en mis apuntes" read
    // "cellular respiration.md" on its name and said the notes were about respiration (angles set A05, m59, 1 Dec).
    {
        let qwords: Vec<String> = crate::routing::normalize(question)
            .split_whitespace()
            .filter(|w| w.chars().count() >= 4 && !NOT_CONTENT.contains(w))
            .map(str::to_string)
            .collect();
        let pairs: Vec<String> = qwords.windows(2).map(|p| format!("{} {}", p[0], p[1])).collect();
        let text_of = |f: &Found| crate::routing::normalize(&read(&f.path).unwrap_or_default());
        if !pairs.is_empty() && !found.is_empty() && !found.iter().any(|f| { let t = text_of(f); pairs.iter().any(|p| t.contains(p.as_str())) }) {
            if let Some(better) = inside(home, &qwords).into_iter().find(|f| { let t = text_of(f); pairs.iter().any(|p| t.contains(p.as_str())) }) {
                found.retain(|f| f.path != better.path);
                found.insert(0, better);
            }
        }
    }
    // A name they typed with a capital ("la Alhambra el domingo") that one of the files has reads first: the
    // packing list with the ticket time came fourth, after the timetable, and was not read (hater set X102,
    // m55, 30 Nov).
    let proper: Vec<String> = question
        .split_whitespace()
        .skip(1)
        .map(|w| w.trim_matches(|c: char| !c.is_alphanumeric()))
        .filter(|w| w.chars().count() >= 4 && w.chars().next().is_some_and(char::is_uppercase) && !w.chars().all(|c| c.is_uppercase()))
        .map(crate::routing::normalize)
        .collect();
    if !proper.is_empty() && found.len() > 1 {
        found.sort_by_key(|f| {
            let text = crate::routing::normalize(&format!("{} {}", f.path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default(), read(&f.path).unwrap_or_default()));
            !proper.iter().any(|p| text.contains(p.as_str()))
        });
    }
    let found = found.as_slice();
    let mut text = String::new();
    if found.is_empty() {
        // "Please drop the file into the chat" told a first-time user to upload what is on their own PC
        // (set j, m51, 30 Nov): say where it looked and ask for a word from the file instead.
        text.push_str(&format!("The app looked by name and inside the text of their files in Documents, Desktop and Downloads for \"{words}\" and found none. Say so in one line and ask for another word that is in the file or its name; never ask them to upload it; make nothing from it.\n"));
    }
    for f in found {
        let shown = f.path.strip_prefix(home).unwrap_or(&f.path).to_string_lossy().to_string();
        if f.age_days > 90 {
            text.push_str(&format!("- {shown} (OLD FILE — changed {} days ago; only use if clearly relevant to what the user is asking now)\n", f.age_days));
        } else {
            text.push_str(&format!("- {shown} (changed {} days ago)\n", f.age_days));
        }
    }
    // What each of the first few says, or why it says nothing here. "open my essay and summarise it"
    // on a broken .docx got "I can't read local files", then an invented 2,351-character summary
    // (fresh set c, m35, 23 Nov): the file's own state is now said.
    // The files share the room the engine's window has: one file gets all of it, several split it.
    // At 4,000 characters each, the lease lost its later clauses ("there is no penalty clause"), and
    // three files overflowed a 4,096 window on Qwen (set g, m41-m42, 25 Nov).
    // Shared by need: a small file goes whole and the big ones split what is left. Split evenly, the 1,297-character
    // budget beside two other files got 1,200 and the app's own sums over it stopped (angles A14, m66, 2 Dec).
    let sizes: Vec<usize> = found.iter().take(3).map(|f| read(&f.path).map_or(0, |c| c.chars().count())).collect();
    let rooms = shared_room(crate::inference::attach_room(12_000), &sizes);
    for (k, f) in found.iter().take(3).enumerate() {
        let each = rooms.get(k).copied().unwrap_or(1_200);
        let name = f.path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let ext = f.path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        match read(&f.path) {
            Some(content) => {
                log::info!("Attached file {name}: {} of {} characters (room {each}, window {})", content.chars().count().min(each), content.chars().count(), crate::inference::LAST_WINDOW.load(std::sync::atomic::Ordering::Relaxed));
                // What is still to do: lines ticked as done are no answer (see `without_done_items`).
                let content = if asks_whats_left(question) { without_done_items(&content) } else { content };
                text.push_str(&format!("\n--- {name} ---\n{}\n", cut_for(&content, each, question)))
            }
            None if ["docx", "pdf", "txt", "md", "csv"].contains(&ext.as_str()) => text.push_str(&format!(
                "\n--- {name} ---\n(This file could not be read: it is damaged, empty or not really a {} file. Say so plainly and make up nothing about what it says.)\n",
                ext.to_uppercase()
            )),
            None if ["jpg", "jpeg", "png", "gif", "webp", "heic", "bmp"].contains(&ext.as_str()) => text.push_str(&format!(
                "\n--- {name} ---\n(A picture: its content is not looked at here. Say where it is; to see what is in it, they drop it into the chat. Describe nothing in it.)\n"
            )),
            None => text.push_str(&format!("\n--- {name} ---\n(Not a file the app reads: say where it is and what kind of file it is, nothing more.)\n")),
        }
    }
    // A plain name: the engine reads it out ("Files about did laura ever send contract.txt
    // doesn't say anything about that", robot, 15 Nov).
    format!("<file name=\"Your files.txt\">\n{}</file>", text.replace("</file>", "</ file>"))
}

/// "i sense comptar el lloguer?", "y sin contar lo de la hucha?", "and without the rent?": a short follow-up that
/// leaves one thing out of the answer before.
pub fn leaves_one_out(message: &str) -> bool {
    let p = format!(" {} ", crate::routing::normalize(message));
    p.split_whitespace().count() <= 9
        && [" sense comptar ", " sin contar ", " not counting ", " without the ", " without my ", " sin el ", " sin la ", " sense el ", " sense la ", " excepto ", " except the ", " quitando "]
            .iter()
            .any(|w| p.contains(w))
}

/// "qué cosas del to do se me han pasado", "what's still pending": a question about what is left.
fn asks_whats_left(question: &str) -> bool {
    let p = format!(" {} ", crate::routing::normalize(question));
    [
        " pendiente", " pendientes", " pending", " se me han pasado", " se me ha pasado", " overdue", " still need", " still have to", " left to do", " me falta", " me faltan",
        " me quedan", " me queda", " sin hacer", " not done", " haven t done", " no he hecho", " ja ha passat", " m han passat", " se m ha passat", " em falta", " em queden",
        " missed", " behind on", " todavia tengo", " encara he de", " que tengo que hacer", " what do i have to do", " que he de fer",
        // "what's still left on my to do list?" read the shopping and packing lists (angles set A15, m59, 1 Dec).
        " still left", " whats left", " what s left", " left on my", " me queda por hacer", " que me queda", " que em queda",
    ]
    .iter()
    .any(|w| p.contains(w))
}

/// The lines of a to-do list not ticked as done ("[x] Pagar alquiler"): the ticked ones were listed as
/// overdue (hater set X049, m55, 30 Nov).
fn without_done_items(text: &str) -> String {
    text.lines()
        .filter(|l| {
            let t = l.trim_start().trim_start_matches(['-', '*', '•']).trim_start();
            !(t.starts_with("[x]") || t.starts_with("[X]") || t.starts_with('✓') || t.starts_with('✔') || t.starts_with('☑') || t.starts_with('✅') || t.starts_with("~~"))
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// A word that names what is looked for and is in none of the files found, by name or text: they match
/// the other words only. "find the receipt where I bought spinach" listed the packing list and the rent
/// contract (hater set X050, m55, 30 Nov). A word that looks like a typo of a file's name is left alone.
pub fn word_in_none(found: &[Found], words: &str) -> Option<String> {
    const KIND: &[&str] = &[
        "receipt", "receipts", "recibo", "recibos", "ticket", "tickets", "tiquet", "factura", "facturas", "bill", "bills", "file", "files", "archivo", "archivos", "fitxer",
        "fitxers", "document", "documento", "documents", "documentos", "photo", "photos", "foto", "fotos", "picture", "pictures", "imagen", "imagenes", "image", "images",
        "bought", "compre", "compra", "compras", "where", "donde", "which", "find", "busca", "buscame", "encuentra", "troba", "mine", "pdfs",
    ];
    let names: Vec<String> = found.iter().take(8).map(|f| crate::routing::normalize(&f.path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default())).collect();
    let texts: Vec<String> = found.iter().take(8).zip(&names).map(|(f, n)| format!("{n} {}", crate::routing::normalize(&read(&f.path).unwrap_or_default()))).collect();
    words.split_whitespace().map(crate::routing::normalize).find(|w| {
        w.chars().count() >= 5
            && !KIND.contains(&w.as_str())
            && !NOT_CONTENT.contains(&w.as_str())
            && !texts.iter().any(|t| t.contains(w.as_str()) || in_other_languages(w).iter().any(|o| t.contains(o)))
            && !names.iter().flat_map(|n| n.split_whitespace()).any(|nw| nw.chars().count().abs_diff(w.chars().count()) <= 2 && nw.chars().take(3).eq(w.chars().take(3)))
    })
}

/// A file named in quotes with its extension ("resúmeme mi archivo 'Informe laboratorio química 2.docx'") that
/// is not among their files: it got "I can search your files, tell me what it is about" and a list of others
/// (hater set X025, Qwen, m57, 1 Dec).
pub fn missing_quoted_file(message: &str, home: &Path) -> Option<String> {
    const EXT: &[&str] = &[".docx", ".doc", ".pdf", ".txt", ".md", ".xlsx", ".xls", ".csv", ".pptx", ".odt", ".jpg", ".png"];
    let name = message
        .split(['\'', '"', '\u{2018}', '\u{2019}', '\u{201C}', '\u{201D}', '\u{AB}', '\u{BB}'])
        .map(str::trim)
        .find(|part| EXT.iter().any(|e| part.to_lowercase().ends_with(e)) && part.chars().count() <= 120 && part.split_whitespace().count() <= 8)?
        .to_string();
    let wanted = crate::routing::normalize(&name);
    let roots: Vec<PathBuf> = ["Documents", "Desktop", "Downloads"].iter().flat_map(|n| [home.join(n), home.join("OneDrive").join(n)]).filter(|p| p.is_dir()).collect();
    let mut stack: Vec<(PathBuf, usize)> = roots.into_iter().map(|r| (r, 0)).collect();
    let mut seen = 0;
    while let Some((dir, depth)) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for entry in entries.flatten() {
            seen += 1;
            if seen > MAX_FILES_SEEN {
                return None;
            }
            let path = entry.path();
            if path.is_dir() {
                if depth < MAX_DEPTH {
                    stack.push((path, depth + 1));
                }
                continue;
            }
            if crate::routing::normalize(&entry.file_name().to_string_lossy()) == wanted {
                return None;
            }
        }
    }
    Some(name)
}

/// Said when a file named in quotes is not there.
pub fn missing_file_reply(name: &str, lang: crate::app_lang::Lang) -> String {
    match lang {
        crate::app_lang::Lang::Es => format!("No encuentro **{name}** en Documentos, Escritorio ni Descargas. Si está en otra carpeta o tiene otro nombre, dime cómo se llama o arrástralo al chat."),
        crate::app_lang::Lang::Ca => format!("No trobe **{name}** a Documents, Escriptori ni Baixades. Si és en una altra carpeta o té un altre nom, digues-me com es diu o arrossega'l al xat."),
        _ => format!("I can't find **{name}** in Documents, Desktop or Downloads. If it's in another folder or has another name, tell me what it's called or drag it into the chat."),
    }
}

/// Said when that word is in none of their files: where it looked and that photos are not read.
pub fn not_in_files_reply(word: &str, lang: crate::app_lang::Lang) -> String {
    match lang {
        crate::app_lang::Lang::Es => format!("No encuentro **{word}** en ninguno de tus archivos de Documentos, Escritorio y Descargas. Leo documentos, PDF y archivos de texto, pero no lo que pone dentro de las fotos: si es una foto de un ticket, no me sale."),
        crate::app_lang::Lang::Ca => format!("No trobe **{word}** en cap dels teus fitxers de Documents, Escriptori i Baixades. Llegisc documents, PDF i fitxers de text, però no el que posa dins de les fotos: si és una foto d'un tiquet, no m'ix."),
        _ => format!("I can't find **{word}** in any of your files in Documents, Desktop and Downloads. I read documents, PDFs and text files, not what's written inside photos: if it's a photo of a receipt, it won't show up."),
    }
}

#[cfg(test)]
mod tests {

    /// "draw meiosis I from my biology notes": the meiosis notes alone, not the calendar and the respiration notes too (A06, m63).
    #[test]
    fn a_file_named_alone_is_read_alone() {
        let home = std::env::temp_dir().join(format!("gc-named-alone-{}", std::process::id()));
        let bio = home.join("Documents").join("Biology");
        std::fs::create_dir_all(&bio).unwrap();
        std::fs::write(bio.join("mitosis y meiosis.txt"), "Tema 7 biology: la meiosis tiene dos divisiones.").unwrap();
        std::fs::write(bio.join("Calendario examenes - Biologia.pdf.txt"), "Biology exams in January.").unwrap();
        std::fs::write(bio.join("cellular respiration.md"), "Biology notes: glycolysis, Krebs.").unwrap();
        let f = |n: &str| Found { path: bio.join(n), score: 1, age_days: 1 };
        let found = vec![f("Calendario examenes - Biologia.pdf.txt"), f("mitosis y meiosis.txt"), f("cellular respiration.md")];
        assert_eq!(super::named_alone(&found, "meiosis biology"), Some(1));
        // Two files share the word: both stay.
        std::fs::write(bio.join("meiosis quiz.txt"), "meiosis questions").unwrap();
        let both = vec![f("mitosis y meiosis.txt"), f("meiosis quiz.txt")];
        assert_eq!(super::named_alone(&both, "meiosis"), None);
        // Names that hold none of the words: nothing changes.
        assert_eq!(super::named_alone(&found, "contract"), None);
        std::fs::remove_dir_all(&home).ok();
    }
    #[test]
    fn done_items_and_words_in_no_file() {
        assert!(super::asks_whats_left("¿qué cosas del to do se me han pasado ya?"));
        assert!(!super::asks_whats_left("summarise my to do list"));
        let todo = "TO DO\n[x] Pagar alquiler\n[ ] Dentista jueves 26\n- [x] Vacuna de Miso\n[ ] Llamar a la iaia";
        let left = super::without_done_items(todo);
        assert!(!left.contains("Pagar alquiler") && !left.contains("Vacuna") && left.contains("Dentista") && left.contains("iaia"), "{left}");
        assert!(super::same_in_other_languages("arreglarlo").contains(&"reparacion"));
        assert!(super::asks_whats_left("¿qué tengo que hacer esta semana?"));
    }

    #[test]
    fn a_whatsapp_message_never_picks_files() {
        let names = vec!["ilans".to_string(), "ilan".to_string(), "greencube".to_string(), "pitch".to_string()];
        assert!(super::files_named("can u send a message to ilan using whatsaap sayig that its u greencueb just testing", &names).is_empty());
        // A conversion with its own numbers reads no file (hater X006, m68).
        let recipe_names = vec!["receptes".to_string(), "arros".to_string(), "iaia".to_string()];
        assert!(super::files_named("la receta pone 350 °F y 2 cups de harina, pásamelo a lo normal", &recipe_names).is_empty());
    }

    #[test]
    fn a_word_for_a_document_never_picks_a_file() {
        // "Documento 7.pdf" on a real PC was attached to "Escríbeme una carta... como documento" (core check, m48, 29 Nov).
        let names = vec!["documento".to_string(), "carta".to_string()];
        assert!(super::files_named("Escríbeme una carta de motivación corta para la universidad, como documento, con huecos para mi nombre", &names).is_empty());
    }

    use super::*;

    #[test]
    fn a_long_file_keeps_its_end() {
        let doc = format!("CLAUSE 1 rent\n{}\nANNEX I: small stain on the rug", "x".repeat(9_000));
        let cut = start_and_end(&doc, 4_000);
        assert!(cut.starts_with("CLAUSE 1 rent"));
        assert!(cut.contains("ANNEX I: small stain on the rug"), "the end survives");
        assert!(cut.chars().count() < 4_300);
        assert_eq!(start_and_end("short", 4_000), "short");
    }

    #[test]
    fn a_file_search_is_told_from_others() {
        assert_eq!(asked("find my notes about photosynthesis").as_deref(), Some("photosynthesis"));
        assert_eq!(asked("busca mis apuntes de historia del arte").as_deref(), Some("historia arte"));
        assert_eq!(asked("where is my CV").as_deref(), Some("cv"));
        assert!(asked("do i have any files about the barcelona trip").is_some());
        assert!(asked("lee mi informe de practicas que lo tengo en el pc").is_some());
        assert!(asked("where did i put my notes about the french revolution").is_some());
        assert!(asked("open the invoice i downloaded yesterday").is_some());
        assert_eq!(asked("where is the file menu in word"), None, "a question about Word");
        assert!(asked("what does my lease say about pets? it's somewhere in my documents").is_some());
        assert_eq!(loose_words("what does my lease say about pets? it's somewhere in my documents").as_deref(), Some("lease pets"));
        assert_eq!(asked("what does my teacher say about late homework"), None, "a person, not a document");
        assert_eq!(asked("find information about photosynthesis"), None, "the web, not files");
        assert_eq!(asked("find emails from Ana"), None, "mail");
        assert_eq!(asked("what is photosynthesis"), None);
    }

    #[test]
    fn files_are_found_by_name_and_read() {
        let home = std::env::temp_dir().join(format!("gc-files-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(home.join("Documents").join("Biology")).unwrap();
        std::fs::create_dir_all(home.join("Desktop")).unwrap();
        std::fs::write(home.join("Documents").join("Biology").join("photosynthesis notes.txt"), "Light reactions happen in the thylakoids.").unwrap();
        std::fs::write(home.join("Desktop").join("shopping list.txt"), "eggs").unwrap();
        std::fs::write(home.join("Documents").join("Biology").join("cells.txt"), "Mitochondria.").unwrap();
        let found = search(&home, "photosynthesis");
        assert_eq!(found.len(), 1);
        assert!(found[0].path.ends_with("photosynthesis notes.txt"));
        let block = as_attached_file(&home, &found, "photosynthesis");
        assert!(block.contains("thylakoids") && !block.contains("eggs"), "{block}");
        let by_folder = search(&home, "biology");
        assert_eq!(by_folder.len(), 2, "a folder's name counts too");
        let _ = std::fs::remove_dir_all(&home);
    }
}

#[cfg(test)]
mod named_file_tests {
    #[test]
    fn their_own_file_names_say_what_a_question_is_about() {
        let home = std::env::temp_dir().join(format!("gc-files-named-{}", std::process::id()));
        std::fs::create_dir_all(home.join("Documents")).unwrap();
        std::fs::create_dir_all(home.join("Downloads")).unwrap();
        std::fs::write(home.join("Documents").join("flat lease 2026.txt"), "x").unwrap();
        std::fs::write(home.join("Downloads").join("beach.jpg"), "x").unwrap();
        std::fs::write(home.join("Downloads").join("essay final.docx"), "x").unwrap();
        let names = super::name_words(&home);
        assert!(names.contains(&"lease".to_string()) && names.contains(&"beach".to_string()) && !names.contains(&"final".to_string()));
        std::fs::create_dir_all(home.join("Documents").join("Biology")).unwrap();
        std::fs::write(home.join("Documents").join("Biology").join("photosynthesis notes.txt"), "x").unwrap();
        let names = super::name_words(&home);
        assert!(!super::files_named("què deien els meus apunts sobre on passa el cicle de Calvin?", &names).is_empty());
        assert!(!super::files_named("necesito lo de photosynthesis pa mañana, what does it say about ATP", &names).is_empty());
        assert_eq!(super::files_named("¿puedo tener perro en el piso?", &names), vec!["flat"]);
        assert_eq!(super::files_named("wheres the beach pic", &names), vec!["beach"]);
        assert_eq!(super::files_named("where did my essay go", &names), vec!["essay"]);
        assert!(!super::files_named("hazme flashcards de mis apuntes de fotosíntesis", &names).is_empty());
        assert_eq!(super::files_named("Make flashcards from my essay", &names), vec!["essay"]);
        let study: Vec<String> = ["cellular", "respiration", "english", "essay", "history", "notes"].iter().map(|s| s.to_string()).collect();
        assert_eq!(super::files_named("hazme 15 tarjetas de estudio de la respiración celular, en castellano", &study), vec!["respiration", "cellular"]);
        assert!(super::files_named("hazme un ensayo sobre la historia de España", &study).is_empty());
        let recipe: Vec<String> = ["receptes", "arros", "forn", "iaia"].iter().map(|s| s.to_string()).collect();
        assert_eq!(super::files_named("la receta de la iaia es para 4, pásamela para 10 personas", &recipe), vec!["receptes", "iaia"]);
        assert!(super::files_named("el horno está muy caliente", &recipe).is_empty());
        let notes: Vec<String> = ["transicion", "espanola", "photosynthesis", "notes"].iter().map(|s| s.to_string()).collect();
        assert_eq!(super::files_named("hazme un powerpoint de 8 diapositivas de la Transición con mis apuntes", &notes), vec!["transicion"]);
        let lease: Vec<String> = ["contrato", "alquiler", "piso", "san", "fernando"].iter().map(|s| s.to_string()).collect();
        assert!(!super::files_named("Explain my flat contract to me in English: rent, deposit, bills, and what happens if something breaks.", &lease).is_empty());
        assert!(!super::files_named("tengo que pagarle a la casera los 200 del gato o se lo está inventando?", &lease).is_empty());
        let essay: Vec<String> = ["english", "essay", "shopping"].iter().map(|s| s.to_string()).collect();
        assert_eq!(super::files_named("can you check si mi essay cumple el word count? la profe es super estricta", &essay), vec!["essay"]);
        let bio: Vec<String> = ["photosynthesis", "full", "notes", "cellular", "respiration"].iter().map(|s| s.to_string()).collect();
        assert!(!super::files_named("Explain in detail how photosynthesis and respiration are connected, using my notes.", &bio).is_empty());
        assert_eq!(super::files_named("Fes-me 12 targetes de la Transició en valencià", &notes), vec!["transicion"]);
        assert!(!super::files_named("Explica'm en català què passa amb la fiança quan me'n vaja del pis", &lease).is_empty());
        let mhome = std::env::temp_dir().join(format!("gc-mentions-{}", std::process::id()));
        let docs = mhome.join("Documents").join("History");
        std::fs::create_dir_all(&docs).unwrap();
        std::fs::write(docs.join("transicion.txt"), "El 23-F de 1981 Tejero entró en el Congreso. El rey habló por televisión.").unwrap();
        std::fs::write(mhome.join("Documents").join("mates.md"), "Ejercicio 8: las bacterias se duplican cada 3 horas, N(t)=500·2^(t/3).").unwrap();
        std::fs::write(mhome.join("Documents").join("lista.txt"), "huevos, leche, pan").unwrap();
        let name = |f: &Vec<super::Found>| f.first().and_then(|f| f.path.file_name()).map(|n| n.to_string_lossy().to_string());
        assert_eq!(name(&super::files_mentioning(&mhome, "explícame el 23-F como si tuviera 12 años")).as_deref(), Some("transicion.txt"));
        assert_eq!(name(&super::files_mentioning(&mhome, "explícame paso a paso el ejercicio de las bacterias, no entiendo lo de 2 elevado a t/3")).as_deref(), Some("mates.md"));
        assert!(super::files_mentioning(&mhome, "explícame la segunda guerra mundial").is_empty());
        let _ = std::fs::remove_dir_all(&mhome);
        std::fs::create_dir_all(home.join("Desktop")).unwrap();
        std::fs::write(home.join("Desktop").join("shopping list.txt"), "x").unwrap();
        std::fs::write(home.join("Downloads").join("party.png"), "x").unwrap();
        assert!(super::file_named_twice("El contrato del piso dice que los gatos no pagan nada, ¿verdad?", &home).is_some());
        assert!(super::file_named_twice("¿Cuál es la dirección del piso del lease?", &home).is_some());
        assert!(super::file_named_twice("what's a good shopping list for a party?", &home).is_none());
        assert!(super::files_named("write my essay about the french revolution", &names).is_empty());
        assert_eq!(super::files_named("busca el lease del piso y dime in English the pet rules", &names), vec!["lease", "flat"]);
        assert!(super::where_asked("on m'has posat la foto de la festa?") && super::where_asked("where tf is my essay") && !super::where_asked("what's in my essay"));
        // Lookalikes: the world, something to make.
        assert!(super::files_named("explain how beaches form", &names).is_empty());
        assert!(super::files_named("write an essay about my summer at the beach", &names).is_empty());
        let _ = std::fs::remove_dir_all(&home);
    }
}
