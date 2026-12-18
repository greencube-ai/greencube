//! School processes drawn by code: the water cycle, mitosis, photosynthesis. Their steps
//! are textbook facts, fixed, so the app owns them like its drawings (`templates`): shown
//! beside the answer to a learning question about one, at no cost to the engine, and the
//! same on every engine (Hector, 2026-11-04: help students with drawings unasked).

use serde_json::{json, Value};

struct Process {
    id: &'static str,
    title_en: &'static str,
    title_es: &'static str,
    cycle: bool,
    /// Whole phrases, normalized, any of which names it.
    names: &'static [&'static str],
    steps_en: &'static [&'static str],
    steps_es: &'static [&'static str],
}

const PROCESSES: &[Process] = &[
    Process {
        id: "water-cycle",
        title_en: "The water cycle",
        title_es: "El ciclo del agua",
        cycle: true,
        names: &["water cycle", "hydrologic cycle", "hydrological cycle", "ciclo del agua", "ciclo hidrologico"],
        steps_en: &["Evaporation and transpiration", "Condensation: clouds form", "Precipitation: rain, snow, hail", "Collection: runoff and infiltration"],
        steps_es: &["Evaporación y transpiración", "Condensación: se forman nubes", "Precipitación: lluvia, nieve, granizo", "Recogida: escorrentía e infiltración"],
    },
    Process {
        id: "carbon-cycle",
        title_en: "The carbon cycle",
        title_es: "El ciclo del carbono",
        cycle: true,
        names: &["carbon cycle", "ciclo del carbono"],
        steps_en: &["CO₂ in the atmosphere", "Photosynthesis: plants fix CO₂", "Feeding: carbon passes to animals", "Death and decay; some becomes fossil fuel", "Respiration and combustion release CO₂"],
        steps_es: &["CO₂ en la atmósfera", "Fotosíntesis: las plantas fijan CO₂", "Alimentación: el carbono pasa a los animales", "Muerte y descomposición; parte forma combustibles fósiles", "Respiración y combustión liberan CO₂"],
    },
    Process {
        id: "nitrogen-cycle",
        title_en: "The nitrogen cycle",
        title_es: "El ciclo del nitrógeno",
        cycle: true,
        names: &["nitrogen cycle", "ciclo del nitrogeno"],
        steps_en: &[
            "N₂ in the air",
            "Fixation: bacteria and lightning make ammonium",
            "Nitrification: ammonium to nitrates",
            "Plants take up nitrates; animals eat plants",
            "Decay (ammonification) returns ammonium",
            "Denitrification: nitrates back to N₂",
        ],
        steps_es: &[
            "N₂ en el aire",
            "Fijación: bacterias y rayos forman amonio",
            "Nitrificación: amonio a nitratos",
            "Las plantas absorben nitratos; los animales comen plantas",
            "Descomposición (amonificación) devuelve amonio",
            "Desnitrificación: los nitratos vuelven a N₂",
        ],
    },
    Process {
        id: "mitosis",
        title_en: "Mitosis",
        title_es: "La mitosis",
        cycle: false,
        names: &["mitosis"],
        steps_en: &["Prophase: chromosomes condense", "Metaphase: chromosomes line up in the middle", "Anaphase: sister chromatids are pulled apart", "Telophase: two nuclei form", "Cytokinesis: the cell splits in two"],
        steps_es: &["Profase: los cromosomas se condensan", "Metafase: los cromosomas se alinean en el centro", "Anafase: las cromátidas hermanas se separan", "Telofase: se forman dos núcleos", "Citocinesis: la célula se divide en dos"],
    },
    Process {
        id: "meiosis",
        title_en: "Meiosis",
        title_es: "La meiosis",
        cycle: false,
        names: &["meiosis"],
        steps_en: &[
            "Prophase I: homologous chromosomes pair up and cross over",
            "Metaphase I: the pairs line up in the middle",
            "Anaphase I: homologous chromosomes are pulled apart",
            "Telophase I: two haploid cells form",
            "Meiosis II: sister chromatids separate, as in mitosis",
            "Result: four haploid cells, all genetically different",
        ],
        steps_es: &[
            "Profase I: los cromosomas homólogos se emparejan y se entrecruzan",
            "Metafase I: las parejas se alinean en el centro",
            "Anafase I: los cromosomas homólogos se separan",
            "Telofase I: se forman dos células haploides",
            "Meiosis II: las cromátidas hermanas se separan, como en la mitosis",
            "Resultado: cuatro células haploides, todas genéticamente distintas",
        ],
    },
    Process {
        id: "cell-cycle",
        title_en: "The cell cycle",
        title_es: "El ciclo celular",
        cycle: true,
        names: &["cell cycle", "ciclo celular"],
        steps_en: &["G1: the cell grows", "S: the DNA is copied", "G2: it grows and gets ready to divide", "M: mitosis and cytokinesis"],
        steps_es: &["G1: la célula crece", "S: se copia el ADN", "G2: crece y se prepara para dividirse", "M: mitosis y citocinesis"],
    },
    Process {
        id: "photosynthesis",
        title_en: "Photosynthesis",
        title_es: "La fotosíntesis",
        cycle: false,
        names: &["photosynthesis", "fotosintesis"],
        steps_en: &["In: light, water (H₂O) and CO₂", "Light reactions: water is split, O₂ released", "Calvin cycle: CO₂ is fixed into glucose", "Out: glucose (C₆H₁₂O₆) and oxygen (O₂)"],
        steps_es: &["Entra: luz, agua (H₂O) y CO₂", "Fase luminosa: se rompe el agua y sale O₂", "Ciclo de Calvin: el CO₂ se fija en glucosa", "Sale: glucosa (C₆H₁₂O₆) y oxígeno (O₂)"],
    },
    Process {
        id: "scientific-method",
        title_en: "The scientific method",
        title_es: "El método científico",
        cycle: false,
        names: &["scientific method", "metodo cientifico"],
        steps_en: &["Observe and ask a question", "Make a hypothesis", "Plan and do an experiment", "Record and analyse the results", "Draw a conclusion and share it"],
        steps_es: &["Observar y hacerse una pregunta", "Formular una hipótesis", "Diseñar y hacer un experimento", "Registrar y analizar los resultados", "Sacar una conclusión y comunicarla"],
    },
    Process {
        id: "butterfly-life-cycle",
        title_en: "The life cycle of a butterfly",
        title_es: "El ciclo de vida de la mariposa",
        cycle: true,
        names: &["life cycle of a butterfly", "life cycle of the butterfly", "butterfly life cycle", "life cycle of butterflies", "ciclo de vida de la mariposa", "ciclo de vida de una mariposa", "ciclo de vida de las mariposas", "metamorfosis de la mariposa", "metamorphosis of a butterfly"],
        steps_en: &["Egg", "Caterpillar (larva)", "Chrysalis (pupa)", "Adult butterfly"],
        steps_es: &["Huevo", "Oruga (larva)", "Crisálida (pupa)", "Mariposa adulta"],
    },
    Process {
        id: "frog-life-cycle",
        title_en: "The life cycle of a frog",
        title_es: "El ciclo de vida de la rana",
        cycle: true,
        names: &["life cycle of a frog", "life cycle of the frog", "frog life cycle", "life cycle of frogs", "ciclo de vida de la rana", "ciclo de vida de una rana", "ciclo de vida de las ranas", "metamorfosis de la rana", "metamorphosis of a frog"],
        steps_en: &["Eggs (frogspawn)", "Tadpole", "Tadpole with legs", "Froglet", "Adult frog"],
        steps_es: &["Huevos (puesta)", "Renacuajo", "Renacuajo con patas", "Ranita", "Rana adulta"],
    },
    // More processes students ask about, 2026-11-07: school questions a teacher answers
    // with a diagram drew nothing when no drawing was named in them.
    Process {
        id: "digestion",
        title_en: "Digestion, step by step",
        title_es: "La digestión, paso a paso",
        cycle: false,
        names: &["digestion", "digestive process", "how food is digested", "digestion process", "proceso digestivo", "proceso de la digestion", "como se digiere"],
        steps_en: &[
            "Mouth: chewing; saliva starts digesting starch",
            "Oesophagus: food pushed down by peristalsis",
            "Stomach: acid and pepsin digest proteins",
            "Small intestine: enzymes and bile finish digestion; food absorbed",
            "Large intestine: water absorbed",
            "Rectum and anus: waste leaves the body",
        ],
        steps_es: &[
            "Boca: masticación; la saliva empieza a digerir el almidón",
            "Esófago: el alimento baja por peristaltismo",
            "Estómago: el ácido y la pepsina digieren proteínas",
            "Intestino delgado: enzimas y bilis acaban la digestión; se absorbe",
            "Intestino grueso: se absorbe el agua",
            "Recto y ano: se expulsan los desechos",
        ],
    },
    Process {
        id: "double-circulation",
        title_en: "Double circulation of the blood",
        title_es: "La circulación doble de la sangre",
        cycle: true,
        names: &[
            "double circulation", "blood circulation", "circulation of blood", "circulation of the blood", "pulmonary and systemic circulation", "systemic and pulmonary circulation", "circulatory system works",
            "circulacion doble", "doble circulacion", "circulacion sanguinea", "circulacion de la sangre", "circulacion pulmonar y sistemica", "circulacion mayor y menor", "circulacion menor y mayor",
        ],
        steps_en: &[
            "Right atrium: blood from the body",
            "Right ventricle pumps it to the lungs",
            "Lungs: blood takes in oxygen, gives off CO₂",
            "Left atrium: oxygen-rich blood returns",
            "Left ventricle pumps it into the aorta",
            "Body: cells take the oxygen; veins bring blood back",
        ],
        steps_es: &[
            "Aurícula derecha: sangre que vuelve del cuerpo",
            "El ventrículo derecho la bombea a los pulmones",
            "Pulmones: la sangre toma oxígeno y suelta CO₂",
            "Aurícula izquierda: vuelve la sangre oxigenada",
            "El ventrículo izquierdo la bombea a la aorta",
            "Cuerpo: las células toman el oxígeno; las venas la devuelven",
        ],
    },
    Process {
        id: "food-chain",
        title_en: "A food chain",
        title_es: "Una cadena alimentaria",
        cycle: false,
        names: &["food chain", "food chains", "cadena alimentaria", "cadena alimenticia", "cadenas alimentarias", "cadenas alimenticias", "cadena trofica", "chaine alimentaire", "nahrungskette"],
        steps_en: &[
            "Sun: the energy source",
            "Producers: plants make food by photosynthesis",
            "Primary consumers: herbivores eat the plants",
            "Secondary consumers: carnivores eat herbivores",
            "Tertiary consumers: top predators",
            "Decomposers recycle the remains",
        ],
        steps_es: &[
            "Sol: la fuente de energía",
            "Productores: las plantas fabrican alimento por fotosíntesis",
            "Consumidores primarios: los herbívoros comen plantas",
            "Consumidores secundarios: los carnívoros comen herbívoros",
            "Consumidores terciarios: los superdepredadores",
            "Los descomponedores reciclan los restos",
        ],
    },
    Process {
        id: "protein-synthesis",
        title_en: "Protein synthesis",
        title_es: "La síntesis de proteínas",
        cycle: false,
        names: &["protein synthesis", "transcription and translation", "sintesis de proteinas", "sintesis proteica", "transcripcion y traduccion"],
        steps_en: &[
            "DNA in the nucleus holds the gene",
            "Transcription: the gene is copied into mRNA",
            "mRNA leaves the nucleus",
            "Translation at a ribosome: tRNA brings amino acids",
            "Amino acids join into a chain",
            "The chain folds into a protein",
        ],
        steps_es: &[
            "El ADN del núcleo contiene el gen",
            "Transcripción: el gen se copia en ARNm",
            "El ARNm sale del núcleo",
            "Traducción en un ribosoma: el ARNt trae aminoácidos",
            "Los aminoácidos se unen en una cadena",
            "La cadena se pliega y forma la proteína",
        ],
    },
    Process {
        id: "plant-life-cycle",
        title_en: "The life cycle of a flowering plant",
        title_es: "El ciclo de vida de una planta con flor",
        cycle: true,
        names: &["life cycle of a plant", "plant life cycle", "life cycle of plants", "life cycle of a flowering plant", "ciclo de vida de una planta", "ciclo de vida de las plantas", "ciclo vital de una planta", "ciclo de vida de la planta"],
        steps_en: &["Seed", "Germination", "Seedling", "Adult plant", "Flowering and pollination", "Fruit with seeds"],
        steps_es: &["Semilla", "Germinación", "Plántula", "Planta adulta", "Floración y polinización", "Fruto con semillas"],
    },
];

/// Which process a message names, if any. Two named, or one beside another it is
/// being compared with ("mitosis vs meiosis", "photosynthesis and respiration"), draw
/// nothing: one of the two alone would tell half the answer.
fn process_named(message: &str) -> Option<&'static Process> {
    let plain = crate::routing::normalize(message);
    let spaced = format!(" {} ", plain.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" "));
    let named: Vec<&Process> = PROCESSES.iter().filter(|p| p.names.iter().any(|n| spaced.contains(&format!(" {n} ")))).collect();
    const COMPARED: &[&str] = &[" respiration ", " respiracion ", " binary fission ", " fision binaria "];
    // The same words in another sense: "the biggest fast food chain" is a business.
    const OTHER_SENSE: &[&str] = &[" fast food ", " comida rapida ", " restaurant", " restaurante", " supermarket", " supermercado", " franchise", " franquicia"];
    if named.len() != 1 || COMPARED.iter().chain(OTHER_SENSE).any(|c| spaced.contains(c)) {
        return None;
    }
    named.first().copied()
}

/// Two processes a student mixes up, side by side: "difference between mitosis and
/// meiosis" drew nothing, since one of the two alone tells half the answer (robot,
/// 2026-11-05). A table of textbook facts, the same on every engine.
pub fn comparison_to_show(message: &str, spanish: bool) -> Option<(&'static str, Value)> {
    let plain = crate::routing::normalize(message);
    let words: Vec<&str> = plain.split_whitespace().collect();
    let has = |w: &str| words.contains(&w);
    if !(has("mitosis") && has("meiosis")) {
        return None;
    }
    let compared = words.iter().any(|w| ["vs", "versus", "compare", "comparison", "compara", "comparacion", "comparar"].contains(w) || w.starts_with("differ") || w.starts_with("diferenc"));
    if !(compared || crate::templates::learning_question(message)) {
        return None;
    }
    let rows: &[[&str; 3]] = if spanish {
        &[
            ["Divisiones", "1", "2"],
            ["Células hijas", "2", "4"],
            ["Cromosomas", "Los mismos que la célula madre (diploide, 2n)", "La mitad (haploide, n)"],
            ["Genéticamente", "Idénticas a la célula madre", "Todas distintas"],
            ["Sobrecruzamiento", "No", "Sí, en la profase I"],
            ["Para qué", "Crecimiento, reparación, reproducción asexual", "Gametos para la reproducción sexual"],
            ["Dónde", "Células del cuerpo (somáticas)", "Órganos sexuales (testículos, ovarios; anteras y óvulos)"],
        ]
    } else {
        &[
            ["Divisions", "1", "2"],
            ["Daughter cells", "2", "4"],
            ["Chromosomes", "Same as the parent cell (diploid, 2n)", "Half (haploid, n)"],
            ["Genetically", "Identical to the parent cell", "All different"],
            ["Crossing over", "No", "Yes, in prophase I"],
            ["What for", "Growth, repair, asexual reproduction", "Gametes for sexual reproduction"],
            ["Where", "Body (somatic) cells", "Sex organs (testes, ovaries; anthers, ovules)"],
        ]
    };
    let title = if spanish { "Mitosis y meiosis" } else { "Mitosis vs meiosis" };
    Some(("mitosis-vs-meiosis", json!({ "type": "table", "title": title, "columns": ["", "Mitosis", "Meiosis"], "rows": rows })))
}

/// The drawing of a process a learning question is about: "explícame el ciclo del agua
/// para el examen", "how does photosynthesis work?". Learning questions only, as for the
/// school drawings (`templates::learning_question`).
pub fn process_to_show(message: &str, spanish: bool) -> Option<(&'static str, Value)> {
    if !crate::templates::learning_question(message) {
        return None;
    }
    let process = process_named(message)?;
    let (title, steps) = if spanish { (process.title_es, process.steps_es) } else { (process.title_en, process.steps_en) };
    Some((process.id, json!({ "type": "flow", "title": title, "cycle": process.cycle, "steps": steps })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_learning_question_about_a_process_gets_its_steps() {
        let (id, card) = process_to_show("explicame el ciclo del agua para el examen de ciencias", true).unwrap();
        assert_eq!(id, "water-cycle");
        assert_eq!(card["cycle"], json!(true));
        assert_eq!(card["steps"][0], json!("Evaporación y transpiración"));
        assert_eq!(process_to_show("how does photosynthesis work?", false).unwrap().0, "photosynthesis");
        for (asked, id) in [
            ("how does digestion work, i have a bio test", "digestion"),
            ("explicame la circulacion doble para el examen", "double-circulation"),
            ("what is a food chain", "food-chain"),
            ("explain protein synthesis for my exam", "protein-synthesis"),
            ("explica el ciclo de vida de una planta", "plant-life-cycle"),
        ] {
            assert_eq!(process_to_show(asked, false).map(|(found, _)| found), Some(id), "{asked}");
        }
        for other in ["what is the biggest fast food chain in spain", "que es la cadena alimentaria de supermercados mas barata", "i have indigestion what should i eat"] {
            assert!(process_to_show(other, false).is_none(), "{other}");
        }
        assert_eq!(process_to_show("explain the life cycle of a frog for biology", false).unwrap().0, "frog-life-cycle");
        assert_eq!(process_to_show("what are the phases of mitosis? test tomorrow", false).unwrap().1["cycle"], json!(false));
        // Compared with another, or not a learning question: nothing drawn.
        assert!(process_to_show("what is the difference between mitosis and meiosis?", false).is_none());
        // Side by side instead, as a table; meiosis alone gets its own steps.
        let (_, table) = comparison_to_show("what is the difference between mitosis and meiosis?", false).unwrap();
        assert_eq!(table["rows"][1], serde_json::json!(["Daughter cells", "2", "4"]));
        assert_eq!(comparison_to_show("mitosis vs meiosis", true).unwrap().1["title"], "Mitosis y meiosis");
        assert!(comparison_to_show("my notes say mitosis and meiosis", false).is_none());
        assert_eq!(process_to_show("explain meiosis for my biology exam", false).unwrap().0, "meiosis");
        assert!(process_to_show("photosynthesis vs cellular respiration for my exam", false).is_none());
        assert!(process_to_show("my water cycle project got a B, is that good?", false).is_none());
        // Every step fits a box: the form's own limit.
        for p in PROCESSES {
            assert_eq!(p.steps_en.len(), p.steps_es.len(), "{}", p.id);
            for step in p.steps_en.iter().chain(p.steps_es) {
                assert!(step.chars().count() <= 70, "{step}");
            }
        }
    }
}
