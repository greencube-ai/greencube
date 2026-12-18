//! Which agent a message asks for, when the word rules cannot tell: a small classifier on
//! the embedding model's vector (weights in agent_intent_weights.rs, written by
//! examples/agent_intent_eval). Word lists never keep up with how people ask ("my desktop is
//! full of crap again, fix it", "did Laura from HR ever send me that contract?"); trained on
//! 170 helper-written messages and tested on 100 it never saw, rules alone got 76/100 and
//! rules then this classifier 92/100 at 0.7, with one start that should not have happened
//! ("can you read emails?") (15 Nov). The rules always decide first; this only speaks when
//! they say nothing, when it is sure, and never for a long brief or pasted text.

use crate::agent_intent_weights::{BIAS, DIM, WEIGHTS};

const LABELS: [&str; 5] = ["none", "tidy", "files", "mail_read", "mail_reply"];
/// How sure it must be to start an agent the rules did not.
const FLOOR: f32 = 0.7;

/// "tidy", "files", "mail_read" or "mail_reply" when the classifier is sure; None otherwise,
/// for long material, or without the embedding model.
pub fn classified(message: &str) -> Option<&'static str> {
    // Writing a new email is a document, whatever the classifier thinks of the words.
    // General-knowledge/explain questions never launch a personal agent when rules said no.
    if crate::mail_agent::is_material(message)
        || crate::mail_agent::writes_one(message)
        || crate::mail_agent::about_the_world(message)
        || message.trim().is_empty()
        || !touches_an_agent(message)
    {
        return None;
    }
    let vector = crate::embed_router::for_classifier(message)?;
    label_for(&vector)
}

/// A word from the agents' world (mail, files, folders, the PC): without one, everyday chat is
/// never sent to the classifier, so a maths question cannot open the email card.
pub fn touches_an_agent(message: &str) -> bool {
    const HINTS: &[&str] = &[
        " mail ", " mails ", " email", " e mail", " inbox", " correo", " correu", " courriel", " posta ", " postfach", " posteingang", " gmail", " outlook",
        " sent me ", " send me ", " mandado ", " mando ", " escrito ", " wrote me ", " reply ", " respond ", " contesta ", " responde ",
        " file ", " files ", " fichero", " archivo", " fitxer", " fichier", " datei", " bestand", " document ", " documents ", " documento",
        " folder", " carpeta", " cartella", " dossier", " ordner", " map ", " desktop", " escritorio", " escriptori", " bureau",
        " download", " descarga", " baixad", " telecharg", " pc ", " laptop", " ordenador", " ordinador", " computer ", " portatil",
        " saved ", " guarde ", " guardado", " notes ", " apuntes", " apunts", " cv ", " contract ", " contrato", " contracte",
        " spreadsheet", " excel", " word doc", " pdf ", " lease ", " clutter", " mess ", " lio ", " desorden", " tidy ", " ordena ", " endreca",
        " sort my ", " sort the ", " scriptie", " scanned ", " digitaliz",
    ];
    let plain = format!(" {} ", crate::routing::normalize(message));
    HINTS.iter().any(|h| plain.contains(h))
}

/// The label for one embedding vector (separate from the model, so it can be tested).
pub fn label_for(vector: &[f32]) -> Option<&'static str> {
    if vector.len() != DIM {
        return None;
    }
    let scores: Vec<f32> = (0..LABELS.len()).map(|c| BIAS[c] + WEIGHTS[c].iter().zip(vector).map(|(w, x)| w * x).sum::<f32>()).collect();
    let top = scores.iter().cloned().fold(f32::MIN, f32::max);
    let exp: Vec<f32> = scores.iter().map(|s| (s - top).exp()).collect();
    let total: f32 = exp.iter().sum();
    let (best, p) = exp.iter().enumerate().fold((0, 0f32), |acc, (i, e)| if e / total > acc.1 { (i, e / total) } else { acc });
    (best != 0 && p >= FLOOR).then_some(LABELS[best])
}

#[cfg(test)]
mod tests {
    #[test]
    fn everyday_chat_never_reaches_the_classifier() {
        assert!(!super::touches_an_agent("what is the derivative of x squared"));
        assert!(!super::touches_an_agent("explicame la fotosintesis"));
        assert!(!super::touches_an_agent("explain bubble sort in 100 words"));
        assert!(!super::touches_an_agent("how do I make a strong password and avoid blackmail"));
        assert!(!super::touches_an_agent("best popcorn recipe for movie night"));
        assert!(super::touches_an_agent("did Laura from HR ever send me that contract?"));
        assert!(super::touches_an_agent("tinc correus nous?"));
    }

    #[test]
    fn a_vector_of_the_wrong_size_says_nothing() {
        assert_eq!(super::label_for(&[0.0; 3]), None);
        // A zero vector leaves only the biases, which favour "none".
        assert_eq!(super::label_for(&vec![0.0; super::DIM]), None);
    }
}
