//! Labelled school diagrams drawn from the app's own templates: a cell has a fixed set of parts, so code draws it and
//! spells every label from its own words in the person's language, and no engine draws anything. Image generators get
//! anatomy labels wrong and small engines cannot draw (research: ~/reports/AI diagrams for students.md); every engine
//! answered "make me a diagram of an animal cell with the parts labelled" with a page with no drawing, code to run, or
//! nothing.

use serde_json::{json, Value};

/// The templates and their parts, in the order the labels are listed.
const TEMPLATES: &[(&str, &[(&str, &str, &str)])] = &[
    (
        "animal-cell",
        &[
            ("membrane", "Cell membrane", "Membrana celular"),
            ("cytoplasm", "Cytoplasm", "Citoplasma"),
            ("nucleus", "Nucleus", "Núcleo"),
            ("nucleolus", "Nucleolus", "Nucléolo"),
            ("mitochondrion", "Mitochondrion", "Mitocondria"),
            ("rough-er", "Rough endoplasmic reticulum", "Retículo endoplasmático rugoso"),
            ("smooth-er", "Smooth endoplasmic reticulum", "Retículo endoplasmático liso"),
            ("golgi", "Golgi apparatus", "Aparato de Golgi"),
            ("ribosome", "Ribosomes", "Ribosomas"),
            ("lysosome", "Lysosome", "Lisosoma"),
            ("centrosome", "Centrosome", "Centrosoma"),
            ("vacuole", "Vacuole", "Vacuola"),
        ],
    ),
    (
        "plant-cell",
        &[
            ("wall", "Cell wall", "Pared celular"),
            ("membrane", "Cell membrane", "Membrana celular"),
            ("cytoplasm", "Cytoplasm", "Citoplasma"),
            ("nucleus", "Nucleus", "Núcleo"),
            ("nucleolus", "Nucleolus", "Nucléolo"),
            ("vacuole", "Central vacuole", "Vacuola central"),
            ("chloroplast", "Chloroplast", "Cloroplasto"),
            ("mitochondrion", "Mitochondrion", "Mitocondria"),
            ("rough-er", "Rough endoplasmic reticulum", "Retículo endoplasmático rugoso"),
            ("golgi", "Golgi apparatus", "Aparato de Golgi"),
            ("ribosome", "Ribosomes", "Ribosomas"),
        ],
    ),
];

const BACTERIAL_CELL: (&str, &[(&str, &str, &str)]) = (
    "bacterial-cell",
    &[
        ("capsule", "Capsule", "Cápsula"),
        ("wall", "Cell wall", "Pared celular"),
        ("membrane", "Cell membrane", "Membrana celular"),
        ("cytoplasm", "Cytoplasm", "Citoplasma"),
        ("nucleoid", "Nucleoid (DNA)", "Nucleoide (ADN)"),
        ("plasmid", "Plasmid", "Plásmido"),
        ("ribosome", "Ribosomes", "Ribosomas"),
        ("pilus", "Pili", "Pili"),
        ("flagellum", "Flagellum", "Flagelo"),
    ],
);

/// More school diagrams, each with the words people call it by. Drawn in
/// src/components/SchoolDrawings.tsx, whose anchors use these part ids.
const SCHOOL: &[(&str, &str, &str, &[&str], &[(&str, &str, &str)])] = &[
    ("heart", "The human heart", "El corazón humano", &["heart", "corazon", "cor"], &[
        ("superior-vena-cava", "Superior vena cava", "Vena cava superior"),
        ("aorta", "Aorta", "Aorta"),
        ("pulmonary-artery", "Pulmonary artery", "Arteria pulmonar"),
        ("pulmonary-veins", "Pulmonary veins", "Venas pulmonares"),
        ("left-atrium", "Left atrium", "Aurícula izquierda"),
        ("right-atrium", "Right atrium", "Aurícula derecha"),
        ("mitral", "Mitral valve", "Válvula mitral"),
        ("tricuspid", "Tricuspid valve", "Válvula tricúspide"),
        ("left-ventricle", "Left ventricle", "Ventrículo izquierdo"),
        ("right-ventricle", "Right ventricle", "Ventrículo derecho"),
        ("septum", "Septum", "Tabique"),
        ("inferior-vena-cava", "Inferior vena cava", "Vena cava inferior"),
    ]),
    ("brain", "The human brain", "El cerebro humano", &["brain", "cerebro", "cerebelo", "cerebellum", "cervell", "cerebel"], &[
        ("parietal", "Parietal lobe", "Lóbulo parietal"),
        ("frontal", "Frontal lobe", "Lóbulo frontal"),
        ("occipital", "Occipital lobe", "Lóbulo occipital"),
        ("temporal", "Temporal lobe", "Lóbulo temporal"),
        ("cerebellum", "Cerebellum", "Cerebelo"),
        ("brainstem", "Brainstem", "Tronco del encéfalo"),
        ("spinal-cord", "Spinal cord", "Médula espinal"),
    ]),
    ("skeleton", "The human skeleton", "El esqueleto humano", &["skeleton", "esqueleto", "huesos", "bones", "esquelet", "ossos"], &[
        ("skull", "Skull", "Cráneo"),
        ("clavicle", "Clavicle", "Clavícula"),
        ("sternum", "Sternum", "Esternón"),
        ("ribs", "Ribs", "Costillas"),
        ("humerus", "Humerus", "Húmero"),
        ("spine", "Spine", "Columna vertebral"),
        ("radius", "Radius", "Radio"),
        ("ulna", "Ulna", "Cúbito"),
        ("pelvis", "Pelvis", "Pelvis"),
        ("femur", "Femur", "Fémur"),
        ("patella", "Patella", "Rótula"),
        ("tibia", "Tibia", "Tibia"),
        ("fibula", "Fibula", "Peroné"),
    ]),
    ("eye", "The human eye", "El ojo humano", &["eye", "eyeball", "ojo", "retina", "cornea", "ull", "ulls"], &[
        ("sclera", "Sclera", "Esclerótica"),
        ("choroid", "Choroid", "Coroides"),
        ("retina", "Retina", "Retina"),
        ("ciliary", "Ciliary muscle", "Músculo ciliar"),
        ("iris", "Iris", "Iris"),
        ("vitreous", "Vitreous humour", "Humor vítreo"),
        ("lens", "Lens", "Cristalino"),
        ("pupil", "Pupil", "Pupila"),
        ("fovea", "Fovea", "Fóvea"),
        ("aqueous", "Aqueous humour", "Humor acuoso"),
        ("cornea", "Cornea", "Córnea"),
        ("optic-nerve", "Optic nerve", "Nervio óptico"),
    ]),
    ("ear", "The human ear", "El oído humano", &["ear", "ears", "oido", "oidos", "oreja", "orejas", "cochlea", "coclea", "orella", "orelles", "oida"], &[
        ("semicircular-canals", "Semicircular canals", "Canales semicirculares"),
        ("auditory-nerve", "Auditory nerve", "Nervio auditivo"),
        ("ossicles", "Hammer, anvil and stirrup", "Martillo, yunque y estribo"),
        ("eardrum", "Eardrum", "Tímpano"),
        ("cochlea", "Cochlea", "Cóclea"),
        ("canal", "Ear canal", "Conducto auditivo"),
        ("pinna", "Outer ear", "Oreja"),
        ("eustachian-tube", "Eustachian tube", "Trompa de Eustaquio"),
    ]),
    ("digestive", "The digestive system", "El aparato digestivo", &["digestive", "digestivo", "digestion", "intestines", "intestino", "intestinos", "digestiu", "digestiva", "aparell digestiu"], &[
        ("mouth", "Mouth", "Boca"),
        ("esophagus", "Oesophagus", "Esófago"),
        ("stomach", "Stomach", "Estómago"),
        ("liver", "Liver", "Hígado"),
        ("gallbladder", "Gallbladder", "Vesícula biliar"),
        ("pancreas", "Pancreas", "Páncreas"),
        ("large-intestine", "Large intestine", "Intestino grueso"),
        ("small-intestine", "Small intestine", "Intestino delgado"),
        ("rectum", "Rectum", "Recto"),
        ("anus", "Anus", "Ano"),
    ]),
    ("lungs", "The lungs and airways", "Los pulmones y las vías respiratorias", &["lung", "lungs", "pulmon", "pulmones", "respiratory", "respiratorio", "traquea", "trachea", "pulmons", "pulmo", "respiratori"], &[
        ("larynx", "Larynx", "Laringe"),
        ("trachea", "Trachea", "Tráquea"),
        ("bronchus", "Bronchus", "Bronquio"),
        ("left-lung", "Left lung", "Pulmón izquierdo"),
        ("bronchiole", "Bronchioles", "Bronquiolos"),
        ("right-lung", "Right lung", "Pulmón derecho"),
        ("alveoli", "Alveoli", "Alvéolos"),
        ("diaphragm", "Diaphragm", "Diafragma"),
    ]),
    ("kidney", "The kidney", "El riñón", &["kidney", "kidneys", "rinon", "rinones", "nephron", "nefrona", "ronyo", "ronyons"], &[
        ("cortex", "Cortex", "Corteza"),
        ("nephron", "Nephron (enlarged)", "Nefrona (ampliada)"),
        ("medulla", "Medulla", "Médula"),
        ("renal-artery", "Renal artery", "Arteria renal"),
        ("renal-pelvis", "Renal pelvis", "Pelvis renal"),
        ("renal-vein", "Renal vein", "Vena renal"),
        ("ureter", "Ureter", "Uréter"),
    ]),
    ("arm", "The muscles of the arm", "Los músculos del brazo", &["biceps", "triceps", "deltoid", "deltoides"], &[
        ("deltoid", "Deltoid", "Deltoides"),
        ("humerus", "Humerus", "Húmero"),
        ("biceps", "Biceps", "Bíceps"),
        ("triceps", "Triceps", "Tríceps"),
        ("brachialis", "Brachialis", "Braquial"),
        ("flexors", "Forearm flexors", "Flexores del antebrazo"),
        ("tendon", "Tendons", "Tendones"),
        ("extensors", "Forearm extensors", "Extensores del antebrazo"),
    ]),
    ("neuron", "A neuron", "Una neurona", &["neuron", "neurons", "neurone", "neurona", "neuronas"], &[
        ("dendrites", "Dendrites", "Dendritas"),
        ("axon-terminals", "Axon terminals", "Terminales del axón"),
        ("cell-body", "Cell body", "Cuerpo celular"),
        ("myelin", "Myelin sheath", "Vaina de mielina"),
        ("nucleus", "Nucleus", "Núcleo"),
        ("node", "Node of Ranvier", "Nódulo de Ranvier"),
        ("axon", "Axon", "Axón"),
        ("synapse", "Synaptic knobs", "Botones sinápticos"),
    ]),
    ("mitochondrion", "A mitochondrion", "Una mitocondria", &["mitochondria", "mitochondrion", "mitocondria", "mitocondrias", "mitocondri", "mitocondris"], &[
        ("outer", "Outer membrane", "Membrana externa"),
        ("intermembrane-space", "Intermembrane space", "Espacio intermembrana"),
        ("inner", "Inner membrane", "Membrana interna"),
        ("ribosomes", "Ribosomes", "Ribosomas"),
        ("matrix", "Matrix", "Matriz"),
        ("cristae", "Cristae", "Crestas"),
        ("dna", "Mitochondrial DNA", "ADN mitocondrial"),
    ]),
    ("flower", "The parts of a flower", "Las partes de una flor", &["stamen", "estambre", "pistil", "pistilo", "flower", "flor"], &[
        ("stigma", "Stigma", "Estigma"),
        ("anther", "Anther", "Antera"),
        ("petal", "Petal", "Pétalo"),
        ("style", "Style", "Estilo"),
        ("filament", "Filament", "Filamento"),
        ("ovary", "Ovary", "Ovario"),
        ("ovule", "Ovules", "Óvulos"),
        ("sepal", "Sepal", "Sépalo"),
        ("receptacle", "Receptacle", "Receptáculo"),
        ("stem", "Stem", "Tallo"),
    ]),
    ("tooth", "A tooth", "Un diente", &["tooth", "teeth", "molar", "diente", "dientes", "muela", "dent", "dents", "queixal", "queixals"], &[
        ("enamel", "Enamel", "Esmalte"),
        ("crown", "Crown", "Corona"),
        ("dentine", "Dentine", "Dentina"),
        ("pulp", "Pulp", "Pulpa"),
        ("gum", "Gum", "Encía"),
        ("bone", "Jawbone", "Hueso"),
        ("root", "Root", "Raíz"),
        ("vessels", "Nerves and blood vessels", "Nervios y vasos sanguíneos"),
    ]),
];

/// A school diagram asked for: the part of the body or the plant, and a drawing
/// wanted. Art is the picture engine's: "un ojo estilo anime", "a heart for my
/// girlfriend", "una flor bonita".
fn school_drawing_asked(words: &[&str], message: &str) -> Option<&'static str> {
    // With a school subject named, the word for a picture is enough: "skeleton drawing
    // with the bones labelled", "neuron pic w labels". A question stays a question.
    const PICTURE: &[&str] = &[
        "diagram", "diagrams", "diagrama", "diagramas", "esquema", "esquemas", "grafico", "graficos", "drawing", "dibujo", "dibujos", "pic", "picture", "image", "imagen", "sketch", "illustration",
        "ilustracion", "labelled", "labeled", "labels", "etiquetas", "etiquetado", "etiquetada", "corte", "section", "seccion",
        "visual", "visuals", "visualmente", "schema", "schemas", "dessin", "croquis", "diagramme", "dibuix", "desenho", "disegno", "schizzo",
    ];
    // How to draw it is a question about drawing, wherever it sits in the message: "me gusta dibujar pero los ojos me
    // salen fatal, ¿cómo dibujo un ojo?" drew the eye.
    let spaced_words = format!(" {} ", words.join(" "));
    const HOW_TO_DRAW: &[&str] = &[" how do i draw ", " how to draw ", " how can i draw ", " how should i draw ", " como dibujo ", " como se dibuja ", " como dibujar ", " como puedo dibujar ", " como dibujas "];
    if HOW_TO_DRAW.iter().any(|how| spaced_words.contains(how)) {
        return None;
    }
    // "Show me" with a subject named is asking to see it: "show me where the notes go on
    // the treble clef", "montre-moi l'échelle de pH" (blind set, 11-12).
    let shown_with_parts = words.iter().any(|w| matches!(*w, "show" | "muestrame" | "ensename" | "montre" | "montrez" | "mostra" | "mostram" | "ensenya" | "ensenyam" | "illustrate"));
    let picture_named = (shown_with_parts || words.iter().any(|w| PICTURE.contains(w))) && !crate::routing::opens_as_a_question(message);
    if !crate::routing::asks_for_a_drawing(message) && !picture_named {
        return None;
    }
    const ART: &[&str] = &[
        "anime", "manga", "cartoon", "caricatura", "dibujito", "cute", "bonita", "bonito", "linda", "lindo", "realistic", "realista", "style", "estilo", "logo", "tattoo", "tatuaje", "love",
        "amor", "valentine", "girlfriend", "boyfriend", "novia", "novio", "wearing", "fire", "fuego", "emoji",
        // A thing of the same name that is no school subject.
        "computer", "ordenador", "pc", "minecraft", "square", "cuadrada", "coche", "car", "game", "juego", "mascot", "mascota", "sexy", "nude", "naked", "desnudo", "desnuda", "hentai",
        // A still drawing cannot be what these ask for: a page can.
        "interactive", "interactivo", "interactiva", "animated", "animado", "animada", "clickable",
        // A scene or a painting is art: "a sea arch at sunset", "an oil painting of boats at low
        // tide", "a vintage bicycle against a flower wall" (blind set, 11-12).
        "sunset", "sunrise", "atardecer", "amanecer", "painting", "paintings", "watercolor", "watercolour", "acuarela", "vintage", "aesthetic", "dramatic", "photo",
        "photorealistic", "foto", "landscape", "paisaje", "scene", "escena", "beautiful", "hermoso", "hermosa", "precioso", "preciosa", "wallpaper", "poster",
        // Painting is art: "paint a lighthouse on a cliff with a sea stack behind it".
        "paint", "pinta", "pintame", "peins", "peindre", "dipingi", "dipingere", "pintar",
    ];
    // A word that is part of a subject's own name is that subject, not art: "the parts of a
    // computer", "forces on a car" (blind set, 11-12).
    let in_names = words_in_subject_names(&spaced_words);
    if words.iter().any(|w| ART.contains(w) && !in_names.contains(*w)) {
        return None;
    }
    let spaced = format!(" {} ", words.join(" "));
    if [" musculos del brazo ", " arm muscles ", " muscles of the arm "].iter().any(|p| spaced.contains(p)) {
        return Some("arm");
    }
    // Catalan "el cor" is the heart: "em pots fer un dibuix del cor huma amb les parts" was taken for a web page and
    // answered nothing. With a Catalan drawing word only: "cor" is also Portuguese "colour".
    if words.iter().any(|w| w.starts_with("dibuix")) && [" el cor ", " del cor ", " un cor ", " cor huma "].iter().any(|p| spaced.contains(p)) {
        return Some("heart");
    }
    const FOR_SCHOOL: &[&str] = &[
        "diagram", "diagrams", "diagrama", "diagramas", "esquema", "esquemas", "grafico", "label", "labels", "labelled", "labeled", "etiqueta", "etiquetas", "etiquetado", "etiquetada", "parts", "partes", "part",
        "anatomy", "anatomia", "structure", "estructura", "section", "seccion", "cross", "corte", "inside", "dentro", "interior", "biology", "biologia", "class", "clase", "test", "exam", "examen", "homework",
        "deberes", "tarea", "science", "ciencias", "school", "cole", "colegio", "instituto", "physics", "fisica", "maths", "math", "matematicas", "geometry", "geometria", "senaladas", "senalados", "nombres",
    ];
    subject_named(words, &spaced, words.iter().any(|w| FOR_SCHOOL.contains(w)))
}

/// The school subject a message names, from both tables, if any.
/// The words of every subject name said in the message ("food web", "parts of a computer").
fn words_in_subject_names(spaced: &str) -> std::collections::HashSet<String> {
    SCHOOL
        .iter()
        .chain(crate::school_catalog::CATALOG)
        .flat_map(|(_, _, _, names, _)| names.iter())
        .filter(|name| name.contains(' ') && [format!(" {name} "), format!(" {name}s ")].iter().any(|said| spaced.contains(said.as_str())))
        .flat_map(|name| name.split(' ').map(str::to_string).collect::<Vec<_>>())
        .collect()
}

fn subject_named(words: &[&str], spaced: &str, for_school: bool) -> Option<&'static str> {
    // Parts of a cell are named in requests for the cell, which has its own drawing.
    let about_a_cell = words.iter().any(|w| matches!(*w, "cell" | "cells" | "celula" | "celulas"));
    const CELLS: &[&str] = &["sperm-cell", "egg-cell", "blood-cells"];
    // Also a subject for a picture: "a bird over a lake" is art, unless it is for school.
    const ALSO_ART: &[&str] = &[
        "fish", "insect", "frog", "bird", "spider", "earthworm", "mushroom", "volcano", "leaf-section", "root", "stem-section", "seed", "tree-rings-trunk", "wave", "cube-3d-parts", "triangle-parts",
        "circle-parts", "bar-magnet-field", "atmosphere-layers", "seasons", "skin", "female-reproductive", "male-reproductive",
        "bicycle",
    ];
    // Stages a thing goes through are steps to draw (`flow`), not the thing: "the life cycle of a frog as a cycle
    // diagram" drew a frog's body and no answer. A subject that is itself the stages stays: "the rock cycle".
    const STAGES: &[&str] = &["cycle", "cycles", "ciclo", "ciclos", "stages", "etapas", "fases", "phases", "metamorphosis", "metamorfosis"];
    let stages: Vec<&str> = words.iter().copied().filter(|w| STAGES.contains(w)).collect();
    SCHOOL
        .iter()
        .chain(crate::school_catalog::CATALOG)
        .filter(|(_, _, _, names, _)| stages.is_empty() || names.iter().any(|name| name.split(' ').any(|n| stages.iter().any(|s| *s == n))))
        .filter(|(id, ..)| !about_a_cell || CELLS.contains(id))
        .filter(|(id, ..)| for_school || !ALSO_ART.contains(id))
        // A name shared with another subject needs its own subject said too: a prism in
        // maths is a solid, not light through glass.
        .filter(|(id, ..)| SAME_NAME.iter().find(|(same, _)| same == id).map_or(true, |(_, subject)| words.iter().any(|w| subject.contains(w))))
        // A name or its plural: "insects", "levers", "volcanes" matched nothing. Of several subjects named, the most
        // specific name wins: "how do tectonic plates cause earthquakes and volcanoes?" drew a volcano, first in the
        // table, not the plate boundaries asked about (graders, 2026-11-04).
        .filter_map(|(id, _, _, names, _)| {
            names
                .iter()
                .filter(|name| [format!(" {name} "), format!(" {name}s "), format!(" {name}es ")].iter().any(|said| spaced.contains(said.as_str())))
                .map(|name| name.chars().count())
                .max()
                .map(|longest| (*id, longest))
        })
        .fold(None, |best: Option<(&'static str, usize)>, (id, len)| if best.is_none_or(|(_, b)| len > b) { Some((id, len)) } else { best })
        .map(|(id, _)| id)
        // The right-triangle figure is trigonometry (angle θ); an ask that names Pythagoras
        // wants the squares on the sides (in-app blind run, 13 Nov).
        .map(|id| if id == "right-triangle" && words.iter().any(|w| ["pythagoras", "pitagoras", "pitagora", "pythagore", "pitagores", "pythagorean"].contains(w)) { "pythagoras" } else { id })
}

/// A school subject a learning question is about, when its drawing helps the answer: "explain how the heart works",
/// "tengo examen del ciclo de las rocas". Asked or not: the drawing is the app's own, so it costs the engine nothing.
/// Not for someone's own body or feelings ("my heart is broken", "me duele la rodilla"), nor for a word that names
/// another thing ("cube root", "heat wave"). Every subject the app can draw, by its titles in English and Spanish, for
/// matching a question to a drawing by meaning (see `subject_by_meaning`).
pub fn drawable_subjects() -> Vec<(&'static str, String)> {
    let mut out: Vec<(&'static str, String)> = vec![
        ("animal-cell", "An animal cell".into()),
        ("animal-cell", "La célula animal".into()),
        ("plant-cell", "A plant cell".into()),
        ("plant-cell", "La célula vegetal".into()),
    ];
    for (id, en, es, _, _) in SCHOOL.iter().chain(crate::school_catalog::CATALOG) {
        out.push((id, en.to_string()));
        out.push((id, es.to_string()));
    }
    out
}

/// How close in meaning a question must be to a drawing's title, and how much
/// closer than to any other, for the drawing to come unasked. Set on one set
/// of messages and checked on two blind ones (examples/drawing_intent_eval.rs,
/// SUBJECTS=1, 2026-11-07).
pub const SUBJECT_FLOOR: f32 = 0.65;
pub const SUBJECT_MARGIN: f32 = 0.05;

/// A school drawing for a learning question that names its subject in other
/// words or another language: "Erklär mir die Teile einer Pflanzenzelle" is the
/// plant cell, though no list has "Pflanzenzelle". None without the embedding
/// router, or when no drawing is clearly the one.
pub fn subject_by_meaning(message: &str) -> Option<&'static str> {
    crate::embed_router::prepare_subjects();
    if !learning_question(message) {
        return None;
    }
    let (id, score, second) = crate::embed_router::nearest_subject(message)?;
    (score >= SUBJECT_FLOOR && score - second >= SUBJECT_MARGIN).then_some(id)
}

pub fn subject_to_show(message: &str) -> Option<&'static str> {
    if !learning_question(message) {
        return None;
    }
    let plain = crate::routing::normalize(message);
    let words: Vec<&str> = plain.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    // "how does orwell create an atmosphere of fear in 1984", "the first wave of feminism vs
    // the second wave" drew the atmosphere and a wave (fresh helper set, 17 Nov).
    let spaced = without_figurative(&format!(" {} ", words.join(" ")));
    let words: Vec<&str> = spaced.split_whitespace().collect();
    subject_named(&words, &spaced, true).filter(|subject| !compares_another(subject, &words))
}

/// The subject the engine's answer names, for a lesson asked in other words: "why do
/// raisins swell up in water" is answered "...because of osmosis", "what eats what in a
/// woodland" with "a food web"; the question names neither (drawing sets b-d, 13 Nov).
/// Only in the answer's first 60 words, where the engine names what it explains, and only
/// for a question asked to learn.
pub fn subject_in_answer(question: &str, answer: &str) -> Option<&'static str> {
    if !learning_question(question) {
        return None;
    }
    // Its opening two sentences: "why does FADH2 give less ATP than NADH" drew how an enzyme works, from "the enzyme
    // succinate dehydrogenase" further on.
    let opening: String = answer.split_inclusive(['.', '!', '?', '\n']).filter(|s| !s.trim().is_empty()).take(2).collect();
    let plain = crate::routing::normalize(&opening);
    let words: Vec<&str> = plain.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).take(60).collect();
    let spaced = without_figurative(&format!(" {} ", words.join(" ")));
    let words: Vec<&str> = spaced.split_whitespace().collect();
    subject_named(&words, &spaced, true).filter(|subject| !compares_another(subject, &words))
}

/// An answer's words that name a drawing only as a figure of speech: "militarism created an
/// atmosphere where war seemed viable" drew the layers of the atmosphere beside a WW1 answer
/// (slang set, 17 Nov). History and essay answers say "root cause", "at the heart of",
/// "the seeds of war", "a wave of strikes" too.
fn without_figurative(spaced: &str) -> String {
    const FIGURES: &[&str] = &[
        " an atmosphere ", " a tense atmosphere ", " a political atmosphere ", " atmosphere where ", " atmosphere in which ", " atmosphere of tension ", " atmosphere of fear ",
        " atmosphere of mistrust ", " atmosphere of distrust ", " atmosphere of suspicion ", " atmosphere of hostility ", " political atmosphere ", " tense atmosphere ", " charged atmosphere ",
        " una atmosfera ", " atmosfera de tension ", " atmosfera de miedo ", " atmosfera de desconfianza ", " atmosfera tensa ", " atmosfera politica ",
        " root cause ", " root causes ", " at the root of ", " the roots of the conflict ", " the roots of the war ", " la raiz del problema ", " la raiz del conflicto ", " de raiz ",
        " at the heart of ", " in the heart of ", " the heart of the matter ", " en el corazon de ", " en pleno corazon ",
        // "this question strikes at the very heart of the philosophical tension" drew the human heart beside an opinion
        // on a philosophy essay (replay of Hector's chat, m70 Cube 4B, 6 Dec).
        " the very heart of ", " very heart of ", " heart of this ", " heart of the debate ", " heart of the question ", " heart of the issue ", " heart of the problem ",
        " heart of the argument ", " heart of the tension ", " heart of the philosophical ", " heart of the conflict ", " heart of modern ", " al cor de ", " el corazon del asunto ",
        " el corazon del problema ", " el corazon del debate ",
        " sowed the seeds ", " sow the seeds ", " sowing the seeds ", " planted the seeds ", " the seeds of war ", " the seeds of conflict ", " the seeds of discontent ", " the seeds of revolution ",
        " sembro la semilla ", " sembraron la semilla ", " sembrar la semilla ", " las semillas de la guerra ", " las semillas del conflicto ",
        " first wave ", " second wave ", " third wave ", " fourth wave ", " wave of feminism ", " waves of feminism ", " primera ola ", " segunda ola ",
        " a wave of nationalism ", " a wave of strikes ", " a wave of protests ", " a wave of revolutions ", " a wave of immigration ", " new wave ", " crime wave ",
        " terrorist cell ", " terrorist cells ", " prison cell ", " cell phone ", " celula terrorista ",
        // "a sugar crash, which can lead to brain fog" drew the brain beside a breakfast answer.
        " brain fog ", " brain freeze ", " brain drain ", " niebla mental ", " boira mental ",
    ];
    let mut out = spaced.to_string();
    for figure in FIGURES {
        while let Some(at) = out.find(figure) {
            out.replace_range(at..at + figure.len(), " ");
        }
    }
    // A worksheet, not a leaf: "los ejercicios 11 al 15 de la hoja 4" and "el ejercicio 1 de la hoja"
    // drew a leaf cross-section beside maths answers (set h H072/H074, m43 and m45).
    const WORKSHEET: &[&str] = &[
        " ejercicio ", " ejercicios ", " exercici ", " exercicis ", " exercise ", " exercises ", " problemas ", " deberes ", " tutoria ",
        " hoja de ", " fotocopia ", " worksheet ",
    ];
    if WORKSHEET.iter().any(|cue| out.contains(cue)) || (1..=30).any(|n| out.contains(&format!(" hoja {n} ")) || out.contains(&format!(" full {n} "))) {
        for leaf in [" hoja ", " hojas ", " fulla ", " fulles "] {
            while let Some(at) = out.find(leaf) {
                out.replace_range(at..at + leaf.len(), " ");
            }
        }
    }
    out
}

/// The mitosis drawing is one process; "compare mitosis and meiosis", "mitosis vs
/// meiosis in a table" want the comparison the app also draws (`processes`).
fn compares_another(subject: &str, words: &[&str]) -> bool {
    let other: &[&str] = match subject {
        "mitosis" => &["meiosis", "meiosi"],
        "meiosis" => &["mitosis", "mitosi"],
        _ => return false,
    };
    words.iter().any(|w| other.contains(w))
        || words.iter().any(|w| {
            ["compare", "comparar", "compara", "comparison", "comparacion", "difference", "differences", "diferencia", "diferencias", "vs", "versus", "table", "tabla"].contains(w)
        })
}

/// A question asked to learn something: a school word ("exam", "tarea", "biología") or
/// asking to explain ("how does", "qué es"), not about someone's own body or feelings
/// ("my heart is broken", "me duele la rodilla"), nor a word naming another thing
/// ("cube root", "heat wave"). The drawings the app adds unasked are for these.
pub fn learning_question(message: &str) -> bool {
    let plain = crate::routing::normalize(message);
    let words: Vec<&str> = plain.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    let spaced = format!(" {} ", words.join(" "));
    let has = |list: &[&str]| words.iter().any(|w| list.contains(w));
    const SCHOOL_WORDS: &[&str] = &[
        "exam", "exams", "examen", "examenes", "test", "quiz", "study", "studying", "estudiar", "estudiando", "estudio", "repasar", "repaso", "revise", "revising", "review", "lesson", "leccion", "tema",
        "homework", "deberes", "tarea", "class", "clase", "biology", "biologia", "science", "ciencias", "physics", "fisica", "geography", "geografia", "geology", "geologia", "school", "cole", "colegio",
        "instituto", "insti", "teacher", "profe", "profesor", "profesora", "learn", "learning", "aprender", "understand", "entender", "entiendo",
        // More subjects and exams (in-app blind set, 13 Nov: "es para química" drew nothing).
        "chemistry", "quimica", "chimie", "chimica", "economics", "econ", "economia", "economie", "music", "musica", "musique", "maths", "math", "mathematics",
        "matematicas", "mates", "technology", "tecnologia", "computing", "informatica", "svt", "gcse", "gcses", "alevel", "selectividad", "ebau", "bac", "quiz",
        "naturals", "ciencies", "fisica", "fisiques", "quimica", "revision", "revising", "cramming",
        // Tests and subjects said other ways, and starting to learn something (in-app run, 13 Nov).
        "controle", "interro", "geo", "histoire", "prueba", "verifica", "verificacao", "teste", "esame", "interrogazione", "parcial", "examenes",
        "teaching", "beginner", "beginners", "principiante", "principiantes", "empezando", "aprendiendo", "comencando", "aprendendo", "debutant", "debutante", "practising", "practicing",
    ];
    const EXPLAIN: &[&str] = &[" explain ", " explica ", " explicame ", " explicar ", " what is ", " what are ", " que es ", " que son ", " q es ", " q son ", " k es ", " ke es ", " how does ", " how do ", " como funciona ", " como funcionan ", " parts of ", " partes de ", " partes del ", " structure of ", " estructura de ", " estructura del ", " what does ", " que hace ", " para que sirve ", " para que sirven ", " how is ", " como es ", " difference between ", " differences between ", " diferencia entre ", " diferencias entre ",
        // Catalan, French, Portuguese (blind set, 11-12).
        " com funciona ", " com funcionen ", " que es ", " qu es ", " que son ", " explica m ", " c est quoi ", " qu est ce que ", " comment fonctionne ", " comment ca marche ", " explique ", " expliquez ",
        " o que e ", " o que sao ", " como funcionam ", " explica me ",
        // Italian (blind set, 11-12).
        " come funziona ", " come funzionano ", " spiega ", " spiegami ", " cos e ", " che cos e ", " cosa succede ", " perche ",
        // A plain why about a named subject (in-app blind set, 13 Nov).
        " why ", " why does ", " why do ", " por que ", " porque ", " pourquoi ", " perque ", " per que ", " warum ", " por q ",
        // How something forms, in each language (in-app run, 13 Nov).
        " how do they form ", " how does it form ", " how is it formed ", " how are they formed ", " how are ", " how is ", " como se forma ", " como se forman ", " comment se forme ",
        " comment se forment ", " com es forma ", " com es formen ", " como se formam ", " come si forma ", " come si formano ", " wie entsteht ", " wie entstehen ",
        " teaching myself ", " just started ", " starting out ", " estoy empezando ", " acabo de empezar ",
        // Which ones, and what goes on (fresh helper set, 17 Nov: "cuales son las capas de la
        // atmosfera", "what happens inside a mountain before lava comes out" drew nothing).
        " cuales son ", " cual es ", " quines son ", " quins son ", " quines parts ", " what happens ", " what happened inside ", " que pasa ", " que ocurre ", " que passa "];
    const NOT: &[&str] = &[
        "duele", "dolor", "pain", "hurts", "hurt", "ache", "sick", "enfermo", "enferma", "doctor", "medico", "sintomas", "symptoms", "injury", "lesion", "broken", "roto", "rota", "love", "amor", "girlfriend",
        "boyfriend", "novia", "novio", "feel", "siento", "rate", "ritmo", "pulso", "pressure", "presion", "care", "cuidar", "cuido", "acne", "cream", "crema", "whiten", "blanquear", "web",
        "webpage", "website", "html", "app", "pagina", "codigo", "code", "python", "javascript", "anime", "cartoon", "logo", "tattoo", "tatuaje", "cute", "bonito", "bonita", "style", "estilo",
        "night", "noche", "dragon",
    ];
    const OTHER_THING: &[&str] = &[
        " cube root ", " raiz cubica ", " ice cube ", " rubik ", " rubiks ", " rubik s ", " heat wave ", " ola de calor ", " circle of ", " circulo de amigos ", " brain rot ", " solar panel ",
        // Idioms that name a subject ("why is the tide turning against them?").
        " tide is turning ", " tide turning ", " tide turned ", " turn the tide ", " turning the tide ", " tide of ", " rising tide ", " cambio de marea ", " a contracorriente ",
        " food chain of command ", " pecking order ", " the engine of ", " motor de la economia ", " supply chain ", " cadena de suministro ", " greenhouse gas emissions targets ",
    ];
    // A school year: "para 1 eso", "2o de bachillerato" ("y eso" alone is filler).
    let school_year = words.windows(2).any(|w| w[1] == "eso" && (w[0].chars().all(|c| c.is_ascii_digit()) || ["1o", "2o", "3o", "4o", "primero", "segundo", "tercero", "cuarto"].contains(&w[0])))
        || has(&["bachillerato", "bachiller", "batxillerat", "selectivitat", "primaria", "secundaria"]);
    let school = has(SCHOOL_WORDS) || school_year;
    // Someone's own body is not a lesson, unless the lesson is said: "my exam on the heart".
    // Only "my" with a body or a feeling: "my daughter asked me how the greenhouse effect
    // works" and "how do i check a cube's net" are lessons (in-app run, 13 Nov).
    // "My" with a person or a school thing is not about oneself.
    const OTHERS: &[&str] = &[
        "son", "daughter", "kid", "kids", "child", "children", "teacher", "friend", "friends", "brother", "sister", "mum", "mom", "dad", "class", "classmate", "homework", "exam", "test",
        "hijo", "hija", "hijos", "hijas", "profe", "profesor", "profesora", "amigo", "amiga", "hermano", "hermana", "madre", "padre", "clase", "examen", "deberes", "tarea", "fils", "fille", "prof",
        "filho", "filha", "figlio", "figlia", "fill", "filla", "student", "students", "alumnos", "pupils", "grandson", "granddaughter", "nieto", "nieta",
    ];
    let personal = words.windows(2).any(|w| ["my", "mi", "mis", "mon", "ma", "mes", "meu", "minha", "mio", "mia", "meva", "el meu"].contains(&w[0]) && !OTHERS.contains(&w[1]));
    // Not getting it, or asking to see it, is studying too: "no pillo lo de las mareas",
    // "how does a motor spin? visual pls", "m'ho pots mostrar?" (blind set, 11-12).
    const CONFUSED: &[&str] = &[
        " mixing up ", " mix up ", " keep confusing ", " me confundo ", " me lio ", " me hago un lio ", " je confonds ",
        " dont get ", " don t get ", " dont understand ", " don t understand ", " confuses me ", " confused ", " no entiendo ", " no lo entiendo ", " no pillo ", " no me entero ",
        " no entenc ", " no ho entenc ", " nao percebo ", " nao entendo ", " je comprends pas ", " je ne comprends pas ", " j arrive pas ", " confundido ", " confundida ", " non capisco ", " non ho capito ", " nao consigo entender ", " no acabo d entendre ", " no acabo de entender ",
    ];
    const SEE_IT: &[&str] = &[
        "visual", "visually", "visualise", "visualize", "visualiza", "visualizar", "visualiser", "visualmente", "ensename", "ensenamelo", "ensenya", "ensenyam", "mostra", "mostram",
        "mostrar", "mostrarme", "mostrame", "montre", "montrer", "illustrate", "show",
    ];
    // "which way does each force point", "hacia dónde va": where things go is seen.
    const WHERE_TO: &[&str] = &[" which way ", " which direction ", " what direction ", " en que direccion ", " hacia donde ", " dans quel sens ", " in che direzione ", " em que direcao "];
    let wants_to_learn = CONFUSED.iter().any(|c| spaced.contains(c)) || has(SEE_IT) || WHERE_TO.iter().any(|c| spaced.contains(c));
    // "how a rainbow forms", "cómo se forman las nubes": a form word soon after how.
    const HOW: &[&str] = &["how", "como", "comment", "com", "come", "wie"];
    const FORMS: &[&str] = &["form", "forms", "formed", "forming", "forma", "forman", "formam", "forme", "forment", "formen", "formano", "entsteht", "entstehen", "made", "happen", "happens"];
    let how_it_forms = words.iter().enumerate().any(|(i, w)| HOW.contains(w) && words[i + 1..(i + 5).min(words.len())].iter().any(|n| FORMS.contains(n)));
    let explain = EXPLAIN.iter().any(|e| spaced.contains(e)) || how_it_forms;
    // A diagram asked for of a school subject is the lesson's drawing, said plainly: "ponme la oferta y la demanda en
    // un grafico" and "supply and demand graph pls" got no graph, because nothing in them sounded like studying.
    let diagram = matches!(crate::visual_intent::asked(message), crate::visual_intent::Visual::Diagram);
    // "web" in "food web" is the subject, not a web page (blind set, 11-12).
    let in_names = words_in_subject_names(&spaced);
    let not = words.iter().any(|w| NOT.contains(w) && !in_names.contains(*w));
    !(not || OTHER_THING.iter().any(|o| spaced.contains(o)) || !(school || diagram || wants_to_learn || (explain && !personal)))
}

const SAME_NAME: &[(&str, &[&str])] = &[
    (
        "prism-dispersion",
        &["light", "luz", "colours", "colors", "colores", "spectrum", "espectro", "rainbow", "arcoiris", "dispersion", "refraction", "refraccion", "ray", "rays", "rayo", "rayos"],
    ),
    // "find the roots and the vertex" of a quadratic drew a plant's root tip.
    (
        "root",
        &["plant", "plants", "planta", "plantas", "tree", "trees", "arbol", "arboles", "soil", "suelo", "tierra", "botany", "botanica", "biology", "biologia", "hair", "pelos", "absorb", "absorbe", "absorcion", "water", "agua", "carrot", "zanahoria"],
    ),
];

/// Which template a message asks to see drawn, if any: "make me a diagram
/// of an animal cell", "dibuja una célula vegetal con sus partes". A cell
/// with no kind named is an animal cell, the one school asks for first. A
/// question about a cell is not a drawing ("what does the nucleus do?").
pub fn template_asked(message: &str) -> Option<&'static str> {
    // Catalan "cel·lula" is the cell: "fes m un dibuix de la cel·lula vegetal" went to the Images tab.
    let message = &message.replace("l·l", "l").replace("L·L", "L").replace("l.l", "l");
    let plain = crate::routing::normalize(message);
    let words: Vec<&str> = plain.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    let has = |list: &[&str]| words.iter().any(|w| list.contains(w));
    const MADE: &[&str] = &["web", "webpage", "website", "html", "app", "pagina", "codigo", "code", "python", "javascript", "3d"];
    // Drawing as a skill, not a school drawing: "how do i draw a realistic eye? im learning to draw" got the labelled
    // eye. "How to draw a plant cell for my exam" is still the cell.
    let spaced = format!(" {plain} ");
    const HOW_TO_DRAW: &[&str] = &[
        " how do i draw ", " how to draw ", " how can i draw ", " how should i draw ", " como dibujo ", " como dibujar ",
        " como se dibuja ", " como puedo dibujar ",
    ];
    const LEARNING_TO_DRAW: &[&str] = &[
        " learning to draw ", " learn to draw ", " drawing practice ", " my drawings ", " aprendiendo a dibujar ",
        " aprender a dibujar ", " mis dibujos ", " practicar dibujo ",
    ];
    if (HOW_TO_DRAW.iter().any(|p| spaced.contains(p)) && crate::visual_intent::asks_for_art(message))
        || LEARNING_TO_DRAW.iter().any(|p| spaced.contains(p))
    {
        return None;
    }
    // "food web" names a school subject; "web" alone is a web page (blind set, 11-12).
    let in_names = words_in_subject_names(&format!(" {} ", words.join(" ")));
    if !words.iter().any(|w| MADE.contains(w) && !in_names.contains(*w)) {
        if let Some(school) = school_drawing_asked(&words, message).filter(|subject| !compares_another(subject, &words)) {
            return Some(school);
        }
    }
    // A bacterium is one cell, and asked for by that name: "what does a bacteria look like".
    const BACTERIUM: &[&str] = &["bacteria", "bacterias", "bacterium", "bacterial", "bacteriana", "bacterianas"];
    if has(MADE) || !(has(&["cell", "cells", "celula", "celulas", "celules"]) || has(BACTERIUM)) {
        return None;
    }
    if has(BACTERIUM) && has(&["growth", "crecimiento", "curve", "curva", "culture", "cultivo"]) {
        return None;
    }
    // Cells that are not biology: "a solar cell", "a cell phone", "a cell in
    // Excel" drew an animal cell under the answer (review, 2026-10-29).
    const NOT_BIOLOGY: &[&str] = &[
        "phone", "phones", "solar", "fuel", "battery", "batteries", "photovoltaic", "fotovoltaica", "prison", "jail",
        // "hoja" alone is a leaf ("las células de la hoja"): only "hoja de cálculo".
        "excel", "spreadsheet", "spreadsheets", "sheet", "sheets", "celda", "celdas", "calculo", "movil", "telefono",
    ];
    if has(NOT_BIOLOGY) {
        return None;
    }
    // A kind of cell with no drawing of its own: an animal cell is not what a sperm
    // cell looks like, and a wrong drawing with right-looking labels is the worst answer.
    const OTHER_CELLS: &[&str] = &[
        "sperm", "egg", "nerve", "blood", "muscle", "skin", "stem", "cancer", "fat", "bone", "liver", "espermatozoide", "ovulo", "sangre", "sanguinea", "sanguineas", "nerviosa", "nerviosas", "muscular",
        "musculares", "musculo", "piel", "madre", "madres", "cancerosa", "cancerosas", "osea", "oseas", "hueso", "grasa", "higado", "epitelial", "epithelial",
    ];
    if has(OTHER_CELLS) {
        return None;
    }
    // Stages of something a cell does are steps to draw (`flow`), not the cell.
    const SEQUENCE: &[&str] = &[
        "division", "mitosis", "meiosis", "cycle", "ciclo", "stages", "etapas", "fases", "phases", "process", "proceso", "steps", "pasos",
    ];
    if has(SEQUENCE) {
        return None;
    }
    const DRAW: &[&str] = &[
        "diagram", "diagrams", "diagrama", "diagramas", "draw", "dibuja", "dibujame", "dibujalo", "dibujala", "dibujalos", "dibujalas", "dibujamelo", "dibujamela", "esquema", "sketch", "label", "labelled",
        "labeled", "label", "partes", "parts", "illustrate", "ilustra", "picture", "imagen", "dibujo", "show", "muestrame",
        // Catalan and the other languages' drawing words: "fes m un dibuix de la cel·lula vegetal" went to the Images tab.
        "dibuix", "dibuixa", "dibuixam", "dibuixar", "dibuixos", "desenho", "desenha", "dessin", "dessine", "disegno", "disegna", "zeichne", "zeichnung",
    ];
    // "the parts of a cell" alone is a question; parts with a drawing word,
    // or a drawing word alone, is a drawing.
    let drawing = words.iter().any(|w| DRAW.contains(w) && !matches!(*w, "parts" | "partes" | "show" | "muestrame"))
        || (has(&["show", "muestrame", "ensename"]) && has(&["parts", "partes"]));
    // "pinta una célula", and how it looks: "muéstrame cómo es por dentro",
    // "cómo se ve", "what does it look like".
    let painted = words.iter().any(|w| crate::routing::draw_word(w));
    let its_look = (has(&["look", "looks"]) && has(&["what", "how"]))
        || (has(&["como"]) && has(&["ve"]))
        || (has(&["show", "muestra", "muestrame", "ensena", "ensename"]) && has(&["inside", "dentro"]));
    if !(drawing || painted || its_look) {
        return None;
    }
    if has(&["plant", "plants", "vegetal", "vegetales", "planta", "plantas"]) {
        Some("plant-cell")
    } else if has(BACTERIUM) || has(&["prokaryotic", "procariota", "procariotica"]) {
        Some("bacterial-cell")
    } else if has(&["neuron", "neurona", "blood", "sangre", "sanguinea"]) {
        None
    } else {
        Some("animal-cell")
    }
}

/// Whether an answer works with a triangle, in the languages the app speaks. A sine alone is no triangle: the derivative of
/// x² · sin(x) was offered one.
pub fn works_with_a_triangle(answer: &str) -> bool {
    let plain = crate::routing::normalize(answer);
    ["triang", "dreieck", "driehoek", "potenus"].iter().any(|word| plain.contains(word))
}

/// A right-triangle problem or lesson: an angle in degrees with a length and a thing measured ("a ladder 5 m long leans
/// on a wall making 70 degrees, how high?"), or a lesson on the trig ratios. The ladder question drew nothing on E2B
/// and Qwen. The drawing names the sides from the angle, which is the step students get wrong.
pub fn right_triangle_asked(message: &str) -> bool {
    let plain = crate::routing::normalize(message);
    let words: Vec<&str> = plain.split_whitespace().collect();
    let has = |list: &[&str]| words.iter().any(|w| list.contains(w));
    const NOT: &[&str] = &[
        "celsius", "fahrenheit", "temperature", "temperatura", "oven", "horno", "weather", "fever", "fiebre", "rotate", "rotar", "gira", "girar", "turn", "flip",
        "circle", "circulo", "circunferencia", "derivative", "derivada", "derive", "derivar", "integral", "integrate", "integrar", "limit", "limite", "graph", "grafica", "plot",
        "code", "codigo", "python", "javascript", "excel", "calculator", "calculadora",
    ];
    if has(NOT) {
        return false;
    }
    // "sin" and "tan" are Spanish words ("sin azúcar", "tan fácil"): short names count with an angle after them.
    let lower = crate::text_safe::lower(&message);
    let short_ratio = ["sin", "cos", "tan", "sen", "tg"].iter().any(|name| {
        lower.match_indices(name).any(|(at, _)| {
            let before = lower[..at].chars().next_back().is_none_or(|c| !c.is_alphabetic());
            let after = lower[at + name.len()..].trim_start().trim_start_matches('(').trim_start();
            before && after.starts_with(|c: char| c.is_ascii_digit() || "θαβx".contains(c) || after.starts_with("theta") || after.starts_with("alpha"))
        })
    });
    let ratio = short_ratio
        || words.iter().any(|w| w.starts_with("trigonometr"))
        || has(&["sine", "cosine", "seno", "coseno", "sohcahtoa", "hypotenuse", "hipotenusa", "cateto", "catetos"]);
    if ratio && learning_question(message) {
        return true;
    }
    // An angle in degrees, a length with its unit, and a thing measured.
    let degrees = words.windows(2).any(|pair| pair[0].parse::<f64>().is_ok() && ["degrees", "degree", "deg", "grados", "grado"].contains(&pair[1]))
        || lower.char_indices().any(|(at, c)| c == '°' && lower[..at].trim_end().ends_with(|d: char| d.is_ascii_digit()));
    const UNITS: &[&str] = &["m", "cm", "mm", "km", "metre", "metres", "meter", "meters", "metro", "metros", "ft", "feet", "foot", "pies", "inches", "pulgadas", "miles", "millas", "yards"];
    let length = words.windows(2).any(|pair| pair[0].parse::<f64>().is_ok() && UNITS.contains(&pair[1]))
        || words.iter().any(|w| UNITS.iter().any(|unit| w.strip_suffix(unit).is_some_and(|n| !n.is_empty() && n.parse::<f64>().is_ok())));
    const MEASURED: &[&str] = &[
        "height", "high", "tall", "alto", "alta", "altura", "distance", "distancia", "far", "lejos", "ladder", "escalera", "ramp", "rampa", "shadow", "sombra",
        "elevation", "elevacion", "depression", "depresion", "wall", "pared", "tree", "arbol", "building", "edificio", "tower", "torre", "kite", "cometa",
        "slope", "pendiente", "hill", "colina", "triangle", "triangulo", "side", "lado", "hypotenuse", "hipotenusa", "cateto",
    ];
    degrees && (length || ratio) && has(MEASURED)
}

/// The card: the template and every part's label in the person's language.
pub fn card(template: &str, spanish: bool) -> Option<Value> {
    if let Some((id, en_title, es_title, _, parts)) = SCHOOL.iter().chain(crate::school_catalog::CATALOG).find(|(id, ..)| *id == template) {
        return Some(json!({
            "type": "labelled",
            "template": id,
            "title": if spanish { es_title } else { en_title },
            "labels": parts.iter().map(|(part, en, es)| json!({ "part": part, "label": if spanish { es } else { en } })).collect::<Vec<_>>(),
        }));
    }
    let (_, parts) = TEMPLATES.iter().chain(std::iter::once(&BACTERIAL_CELL)).find(|(id, _)| *id == template)?;
    let title = match (template, spanish) {
        ("animal-cell", false) => "Animal cell",
        ("animal-cell", true) => "Célula animal",
        ("plant-cell", false) => "Plant cell",
        ("bacterial-cell", false) => "Bacterial cell",
        ("bacterial-cell", true) => "Célula bacteriana",
        _ => "Célula vegetal",
    };
    Some(json!({
        "type": "labelled",
        "template": template,
        "title": title,
        "labels": parts.iter().map(|(id, en, es)| json!({ "part": id, "label": if spanish { es } else { en } })).collect::<Vec<_>>(),
    }))
}

/// The ready-made card in a language: English and Spanish from the tables above, Catalan from templates_ca.rs (every name,
/// or None). Other languages have no names of their own yet: None.
pub fn card_in(template: &str, lang: crate::app_lang::Lang) -> Option<Value> {
    use crate::app_lang::Lang;
    match lang {
        Lang::En => card(template, false),
        Lang::Es => card(template, true),
        Lang::Ca => {
            let en = card(template, false)?;
            let lines: Option<Vec<String>> = card_lines(&en).iter().map(|line| crate::templates_ca::catalan(line).map(str::to_string)).collect();
            with_lines(&en, &lines?)
        }
        _ => None,
    }
}

/// A ready-made card's words in order: its title, then every label (see `with_lines`).
pub fn card_lines(card: &Value) -> Vec<String> {
    let mut lines = vec![card["title"].as_str().unwrap_or_default().to_string()];
    lines.extend(card["labels"].as_array().into_iter().flatten().map(|label| label["label"].as_str().unwrap_or_default().to_string()));
    lines
}

/// The same card with its title and labels replaced, in order; None unless every one is given.
pub fn with_lines(card: &Value, lines: &[String]) -> Option<Value> {
    if lines.len() != card_lines(card).len() || lines.iter().any(|line| line.trim().is_empty()) {
        return None;
    }
    let mut out = card.clone();
    out["title"] = json!(lines[0]);
    if let Some(labels) = out["labels"].as_array_mut() {
        for (label, text) in labels.iter_mut().zip(&lines[1..]) {
            label["label"] = json!(text);
        }
    }
    Some(out)
}

#[cfg(test)]
mod mitosis_drawing {
    #[test]
    fn the_stages_are_drawn_and_a_comparison_stays_one() {
        assert_eq!(super::template_asked("need smth visual for the stages of mitosis, test tmrw"), Some("mitosis"));
        assert_eq!(super::template_asked("dibujame las fases de la mitosis"), Some("mitosis"));
        assert_eq!(super::template_asked("compare mitosis and meiosis in a table"), None);
        assert_eq!(super::subject_to_show("explain mitosis for my biology exam"), Some("mitosis"));
        assert_eq!(super::subject_to_show("what is the difference between mitosis and meiosis"), None);
        assert_eq!(super::template_asked("draw the stages of meiosis for my exam"), Some("meiosis"));
        assert_eq!(super::template_asked("dibuja la meiosis y la mitosis comparadas"), None);
    }
}

#[cfg(test)]
mod catalan_names {
    #[test]
    fn every_ready_made_drawing_has_its_names_in_catalan() {
        let ids = super::SCHOOL.iter().chain(crate::school_catalog::CATALOG).map(|(id, ..)| *id).chain(super::TEMPLATES.iter().map(|(id, _)| *id)).chain(std::iter::once(super::BACTERIAL_CELL.0));
        let missing: Vec<&str> = ids.filter(|id| super::card_in(id, crate::app_lang::Lang::Ca).is_none()).collect();
        assert!(missing.is_empty(), "no Catalan names for {missing:?}");
        let sorted = crate::templates_ca::CATALAN.windows(2).all(|pair| pair[0].0 < pair[1].0);
        assert!(sorted, "templates_ca::CATALAN must stay sorted");
        let heart = super::card_in("heart", crate::app_lang::Lang::Ca).unwrap();
        assert_eq!(heart["title"], "El cor humà");
        assert!(heart.to_string().contains("Venes pulmonars"));
        assert_eq!(super::template_asked("fes m un dibuix de la cel·lula vegetal"), Some("plant-cell"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Lessons asked without school words: someone else's question, starting to learn,
    /// how something forms, which way things point. Someone's own body is still no lesson.
    #[test]
    fn lessons_without_school_words_are_lessons() {
        assert!(learning_question("my son wants to know how a rainbow forms and I have no idea"));
        assert!(learning_question("im teaching myself guitar, how is a chord built"));
        assert!(learning_question("estoy empezando con química, cómo se forma un enlace iónico"));
        assert!(learning_question("on a lever, which way does the force on the load point"));
        assert!(learning_question("comment se forment les nuages ? j'ai un contrôle demain"));
        assert!(!learning_question("my heart hurts when i run, why"), "their own body");
        assert!(!learning_question("why does my knee click"));
        assert_eq!(subject_in_answer("why does a wet towel dry faster in the wind", "Moving air carries the water vapour away, so evaporation speeds up. This is part of the water cycle."), Some("water-cycle"));
        assert_eq!(subject_in_answer("why does my knee click", "Knee clicking is usually gas in the joint. Unlike osmosis, it is harmless."), None, "not a lesson");
        assert_eq!(subject_to_show("how does orwell create an atmosphere of fear in 1984"), None, "a figure of speech");
        assert_eq!(subject_to_show("explain the first wave of feminism vs the second wave porfa, para filosofia"), None, "a figure of speech");
        assert_eq!(subject_to_show("cuales son las capas de la atmosfera y que pasa en cada una"), Some("atmosphere-layers"));
        assert_eq!(subject_to_show("capas de la tierra para 1 eso, corteza manto y eso"), Some("earth-layers"));
        assert!(!learning_question("vale y eso que mas da"), "filler, not a school year");
        assert_eq!(subject_in_answer("why did ww1 start", "WW1 started from long tensions. Militarism created an atmosphere where war seemed a way to settle disputes."), None, "a figure of speech");
        assert_eq!(subject_to_show("explícame paso a paso el problema 3 de la hoja 2 de derivadas"), None, "a worksheet, not a leaf");
        assert_eq!(subject_in_answer("explica qué tengo que entregar en la tutoría", "Para la tutoría lleva hechos los ejercicios de la hoja 5 de integrales."), None, "a worksheet");
        assert_eq!(subject_to_show("explain the parts of a leaf for my biology exam"), Some("leaf-section"));
        assert_eq!(subject_in_answer("explain the causes of the french revolution for history class", "The root causes were debt and hunger. Ideas sowed the seeds of revolution at the heart of Paris."), None, "figures of speech");
        assert_eq!(subject_in_answer("why is the sky blue, for physics", "Sunlight is scattered by the gases of the atmosphere, more so for blue light."), Some("atmosphere-layers"), "the real atmosphere");
        assert_eq!(subject_to_show("rubiks cube for beginners, what's the first step"), None, "a puzzle, not a cube's parts");
        assert_eq!(subject_in_answer("explain why fadh2 gives less atp than nadh, properly, i have the exam",
            "FADH2 yields less ATP than NADH because it enters the electron transport chain at a different point.
The Mechanism:
NADH gives its electrons to Complex I, while FADH2 (via the enzyme succinate dehydrogenase in Complex II) skips it, like a key in a lock that opens a side door."), None, "an enzyme named in passing (J087)");
        assert_eq!(template_asked("a vintage travel poster with cogs, a lever and a copper airship"), None, "a poster is art");
    }

    /// The school figures of 11-12 (physics, chemistry, cycles, geography, music, computing,
    /// maths, economics): asked in any language, lookalikes left alone, art left to Images.
    #[test]
    fn new_school_figures_are_found_and_lookalikes_are_not() {
        assert_eq!(template_asked("make me a woodland food web diagram with arrows"), Some("food-web"), "web in food web is the subject");
        assert_eq!(template_asked("dessine un moteur électrique à courant continu"), Some("electric-motor"));
        assert_eq!(template_asked("dibuixa'm la trajectòria d'un projectil"), Some("projectile"));
        assert_eq!(template_asked("draw a diagram of the parts of a computer"), Some("computer-parts"), "computer is part of the name");
        assert_eq!(template_asked("show the 4 stroke engine cycle as a diagram"), Some("four-stroke-engine"));
        assert_eq!(template_asked("illustrate how the moon causes tides"), Some("tides"));
        assert_eq!(template_asked("draw fractional distillation of crude oil, the column thing"), Some("fractional-distillation"));
        assert_eq!(template_asked("make a picture of a sea arch at sunset, dramatic sky"), None, "a scene is art");
        assert_eq!(template_asked("paint a vintage bicycle leaning against a wall"), None);
        assert_eq!(template_asked("draw me a bicycle"), None, "a bicycle alone is a picture");
        assert_eq!(subject_to_show("no pillo lo de las mareas, por que hay dos al dia"), Some("tides"));
        assert_eq!(subject_to_show("com funciona un motor de quatre temps?"), Some("four-stroke-engine"));
        assert_eq!(subject_to_show("my bike got stolen from school what do i do"), None);
        assert_eq!(subject_to_show("explain transformers architecture in NLP"), None, "AI transformers are not the electrical one");
        assert_eq!(subject_to_show("what is the price of crude oil today"), None);
        assert_eq!(subject_to_show("why does a straw look bent when its in a glass of water"), Some("refraction"));
        assert_eq!(template_asked("Draw a right angled triangle showing pythagoras with the squares on each side"), Some("pythagoras"));
        // A problem's own numbers are not the 3-4-5 squares: the plain right triangle (convo c36).
        assert_eq!(template_asked("y si la hipotenusa es 13 y un cateto 5 cuanto mide el otro? dibujalo tb"), Some("right-triangle"));
        assert_eq!(subject_to_show("why is my bicycle making a clicking noise"), None, "a personal why is no lesson");
        assert_eq!(subject_to_show("why is the tide turning against the government in the polls"), None, "an idiom");
        assert_eq!(subject_to_show("como se separa el petroleo en gasolina y diesel? es para quimica"), Some("fractional-distillation"));
        assert_eq!(subject_to_show("i keep mixing up conduction convection and radiation"), Some("heat-transfer"));
    }

    /// Drawing as a skill is answered; a school drawing asked "how to" is drawn.
    #[test]
    fn drawing_as_a_skill_is_not_a_school_drawing() {
        assert_eq!(template_asked("how do I draw a realistic heart for a tattoo design"), None);
        assert!(template_asked("draw the heart with its parts labelled").is_some());
        assert_eq!(template_asked("estoy aprendiendo a dibujar, cómo dibujo un ojo que parezca real"), None);
        assert!(template_asked("how to draw a plant cell for my biology exam").is_some());
    }

    #[test]
    fn an_answer_about_a_triangle_says_so() {
        assert!(works_with_a_triangle("La escalera, la pared y el suelo forman un triángulo rectángulo."));
        assert!(works_with_a_triangle("Der Sinus ist im rechtwinkligen Dreieck Gegenkathete durch Hypotenuse."));
        assert!(!works_with_a_triangle("La derivada de x² · sin(x) es 2x · sin(x) + x² · cos(x)."));
    }

    #[test]
    fn a_right_triangle_problem_or_lesson_gets_the_triangle() {
        for asked in [
            "a ladder 5 m long leans on a wall making 70 degrees with the ground, how high up the wall does it reach",
            "Una escalera de 4 metros forma un ángulo de 60° con el suelo. ¿A qué altura llega?",
            "explain sohcahtoa for my maths exam",
            "explícame el seno y el coseno, tengo examen",
            "a kite string is 30m long at an angle of elevation of 40°, find the height",
            "what is sin 30 and why? I have a trig test tomorrow",
        ] {
            assert!(right_triangle_asked(asked), "{asked}");
        }
        for not in [
            "it is 30 degrees outside, what should I wear for a 5 km run",
            "rotate the triangle 90 degrees",
            "bake it at 180 degrees for 20 minutes",
            "lo quiero sin azúcar, es tan rico",
            "what is the derivative of sin x for my exam",
            "the angles of a triangle add up to 180 degrees, why?",
            "draw the graph of sin x from 0 to 360",
            "explain the unit circle and sine for my exam",
        ] {
            assert!(!right_triangle_asked(not), "{not}");
        }
    }

    #[test]
    fn a_cell_of_another_kind_is_not_drawn_as_an_animal_cell() {
        for other in ["draw a nerve cell", "dibuja una celula de la piel", "dibuja una celula madre"] {
            assert_eq!(template_asked(other), None, "{other}");
        }
        assert_eq!(template_asked("draw a cell"), Some("animal-cell"));
        assert_eq!(template_asked("draw a cell and show its mitochondria"), Some("animal-cell"));
    }

    #[test]
    fn the_catalogue_tells_school_from_art() {
        for (asked, id) in [
            ("labelled diagram of a frog for biology", "frog"),
            ("esquema de un volcan", "volcano"),
            ("draw the liver", "liver"),
            ("draw the phases of the moon", "moon-phases"),
            ("dibuja el ciclo de las rocas", "rock-cycle"),
            ("diagram of a red blood cell", "blood-cells"),
            ("draw a right-angled triangle", "right-triangle"),
        ] {
            assert_eq!(template_asked(asked), Some(id), "{asked}");
        }
        for not in [
            "draw a bird flying over a lake",
            "dibuja un volcan de noche con un dragon",
            "paint me a fish",
            "what does the liver do",
            "draw a computer virus as a monster",
            "plot the square root of x",
        ] {
            assert_eq!(template_asked(not), None, "{not}");
        }
    }

    #[test]
    fn every_catalogue_drawing_has_a_card_in_both_languages() {
        for (id, ..) in crate::school_catalog::CATALOG {
            for spanish in [false, true] {
                let card = card(id, spanish).unwrap();
                assert!(!card["labels"].as_array().unwrap().is_empty(), "{id}");
            }
        }
    }

    #[test]
    fn a_cell_to_draw_is_told_from_a_question_about_one() {
        assert_eq!(template_asked("Can you make me a diagram of an animal cell with the parts labelled?"), Some("animal-cell"));
        assert_eq!(template_asked("dibuja una célula vegetal con sus partes"), Some("plant-cell"));
        assert_eq!(template_asked("draw a cell"), Some("animal-cell"));
        assert_eq!(template_asked("pinta una celula bacteriana"), Some("bacterial-cell"));
        assert_eq!(template_asked("what does a bacteria look like, draw it pls"), Some("bacterial-cell"));
        assert_eq!(template_asked("muestrame como es una celula animal por dentro"), Some("animal-cell"));
        assert_eq!(template_asked("what does a plant cell look like"), Some("plant-cell"));
        assert_eq!(template_asked("hazme un esquema de la célula de una planta"), Some("plant-cell"));
        for not in [
            "what does the nucleus of a cell do?",
            "what are the parts of a cell?",
            "explain cell division",
            "what do bacteria eat?",
            "graph the bacteria growth curve",
            "show me why cells divide",
            "make a web page about the animal cell",
            "draw a diagram of the stages of cell division",
            "draw a diagram of a solar cell",
            "draw a cell phone",
            "label the cells in my spreadsheet",
        ] {
            assert_eq!(template_asked(not), None, "{not}");
        }
    }

    #[test]
    fn a_school_diagram_is_told_from_art_and_from_a_question() {
        assert_eq!(template_asked("dibuja un riñón con sus partes"), Some("kidney"));
        assert_eq!(template_asked("a labeled sketch of the lungs"), Some("lungs"));
        assert_eq!(template_asked("hazme un esquema de una neurona"), Some("neuron"));
        assert_eq!(template_asked("draw a molar tooth"), Some("tooth"));
        assert_eq!(template_asked("draw the insects body parts for my science class"), Some("insect"));
        assert_eq!(subject_to_show("explain how the heart works"), Some("heart"));
        assert_eq!(subject_to_show("tengo examen del ciclo de las rocas mañana y no me entero"), Some("rock-cycle"));
        assert_eq!(subject_to_show("what are the layers of the earth?"), Some("earth-layers"));
        assert_eq!(subject_to_show("my heart is broken, what do I do"), None);
        assert_eq!(subject_to_show("me duele la rodilla al correr, que hago"), None);
        assert_eq!(subject_to_show("what is a cube root?"), None);
        assert_eq!(subject_to_show("how do I take care of my skin in winter"), None);
        assert_eq!(subject_to_show("what time is it"), None);
        assert_eq!(subject_to_show("what does the liver do?"), Some("liver"));
        assert_eq!(subject_to_show("draw a volcano and also explain why volcanoes erupt"), Some("volcano"));
        assert_eq!(subject_to_show("how do tectonic plates cause earthquakes and volcanoes? we need to know the margins for geography"), Some("plate-boundaries"));
        // A comparison is a learning question too, and one margin named alone counts.
        assert_eq!(subject_to_show("what is the difference between a conservative and a destructive plate boundary"), Some("plate-boundaries"));
        assert_eq!(subject_to_show("diferencia entre un margen de placa constructivo y uno destructivo"), Some("plate-boundaries"));
        // Teenagers write "q" for "qué" (student set, 2026-11-04).
        assert!(learning_question("q es el ciclo del carbono y q tiene q ver con el cambio climatico"));
        // A diagram asked for plainly is the lesson's drawing too; a chart of one's own life is not.
        assert!(learning_question("ponme la oferta y la demanda en un grafico"));
        assert!(learning_question("supply and demand graph pls"));
        assert!(!learning_question("hazme un grafico de mi ritmo cardiaco"));
        assert!(!learning_question("make me a chart for my website"));
        assert!(crate::econ::diagram_to_show("oferta y demanda en grafico porfa", true).is_some());
        assert_eq!(subject_to_show("I have a test on quadratic functions tomorrow, can you explain how to find the roots and the vertex?"), None);
        assert_eq!(subject_to_show("explain how plant roots absorb water for biology"), Some("root"));
        assert_eq!(template_asked("can you show the life cycle of a frog as a cycle diagram?"), None);
        assert_eq!(template_asked("dibuja las fases de la metamorfosis de la rana"), None);
        assert_eq!(template_asked("draw a diagram of the rock cycle"), Some("rock-cycle"));
        assert_eq!(template_asked("draw a frog with its parts labelled"), Some("frog"));
        assert_eq!(subject_to_show("dibuja un volcan de noche con un dragon y explica por que"), None);
        assert_eq!(template_asked("Esquema de un prisma separando la luz blanca en colores, con los rayos indicados, para clase de fisica"), Some("prism-dispersion"));
        assert_eq!(template_asked("dibuja un prisma rectangular con sus aristas para mates"), None);
        assert_eq!(template_asked("me dibujas una lente concava con los rayos y el foco senalados? tarea de fisica"), Some("concave-lens"));
        assert_eq!(template_asked("esquema del sistema nervioso con etiquetas q es para un mural del insti"), Some("nervous-system"));
        assert_eq!(template_asked("corte transversal de la piel para biologia"), Some("skin"));
        assert_eq!(template_asked("diagram of solids, liquids and gases with the particles"), Some("states-of-matter"));
        assert_eq!(template_asked("I love art but my hearts look flat, how do I draw a human heart with shading?"), None);
        for not in ["how does the heart pump blood", "dibuja un ojo estilo anime", "what does the liver do", "draw a heart for my girlfriend", "que hace el cerebro"] {
            assert_eq!(template_asked(not), None, "{not}");
        }
    }

    #[test]
    fn a_cell_card_is_labelled_in_the_persons_language() {
        let plant = card("plant-cell", true).unwrap();
        assert_eq!(plant["title"], "Célula vegetal");
        assert!(plant["labels"].as_array().unwrap().iter().any(|l| l["label"] == "Cloroplasto"));
        assert_eq!(card("animal-cell", false).unwrap()["labels"][2]["label"], "Nucleus");
        assert!(card("spleen", false).is_none());
        assert_eq!(card("heart", true).unwrap()["title"], "El corazón humano");
    }
}

