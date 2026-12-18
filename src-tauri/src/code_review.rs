//! How much the coding AI may do on its own: Manual, Auto or Plan.
//!
//! - **Manual** (the default): the AI prepares every file, and nothing is
//!   written until the person accepts it. Prepared changes wait here.
//! - **Auto**: the AI writes as it goes and keeps working until the task is done.
//! - **Plan**: the AI only lists the files it would create or change and why.
//!   Nothing is prepared or written.
//!
//! Accepting writes through the same transactional, checked writer the AI
//! uses, so a file that changed on disk after the AI read it is refused
//! rather than overwritten.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BuildMode {
    Manual,
    Auto,
    Plan,
}

impl BuildMode {
    /// Anything unrecognised is Manual: the cautious reading of a mistake.
    pub fn parse(value: Option<&str>) -> Self {
        match value.map(str::trim).unwrap_or_default() {
            "auto" => Self::Auto,
            "plan" => Self::Plan,
            _ => Self::Manual,
        }
    }
}

/// Reviews nobody acted on are dropped oldest-first past this many.
const MAX_PENDING_REVIEWS: usize = 24;

struct PendingReview {
    project_folder: String,
    created_order: u64,
    /// (file name, proposed content)
    files: Vec<(String, String)>,
    /// (file name, content the AI read, or None for a new file)
    originals: Vec<(String, Option<String>)>,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ReviewFile {
    pub file_name: String,
    pub is_new: bool,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PendingReviewSummary {
    pub id: String,
    pub files: Vec<ReviewFile>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingChange {
    pub file_name: String,
    pub original: Option<String>,
    pub proposed: String,
}

fn reviews() -> &'static Mutex<(u64, HashMap<String, PendingReview>)> {
    static REVIEWS: OnceLock<Mutex<(u64, HashMap<String, PendingReview>)>> = OnceLock::new();
    REVIEWS.get_or_init(|| Mutex::new((0, HashMap::new())))
}

/// Keeps prepared files for review instead of writing them.
pub fn stage(
    project_folder: &str,
    files: &[(String, String)],
    originals: &[(String, Option<String>)],
) -> Result<PendingReviewSummary, String> {
    if files.is_empty() {
        return Err("The AI did not prepare any file changes.".to_string());
    }
    let summary = PendingReviewSummary {
        id: uuid::Uuid::new_v4().to_string(),
        files: files
            .iter()
            .map(|(name, _)| ReviewFile {
                file_name: name.clone(),
                is_new: originals
                    .iter()
                    .find(|(original_name, _)| original_name == name)
                    .map_or(true, |(_, content)| content.is_none()),
            })
            .collect(),
    };
    let mut guard = reviews().lock().map_err(|_| "Review state is unavailable.".to_string())?;
    let (counter, map) = &mut *guard;
    *counter += 1;
    map.insert(
        summary.id.clone(),
        PendingReview {
            project_folder: project_folder.to_string(),
            created_order: *counter,
            files: files.to_vec(),
            originals: originals.to_vec(),
        },
    );
    while map.len() > MAX_PENDING_REVIEWS {
        let oldest = map
            .iter()
            .min_by_key(|(_, review)| review.created_order)
            .map(|(id, _)| id.clone());
        match oldest {
            Some(id) => {
                map.remove(&id);
            }
            None => break,
        }
    }
    Ok(summary)
}

/// The accepted subset, in the order the AI prepared it. Unknown names are ignored.
fn accepted_subset(
    review: &PendingReview,
    accepted: &[String],
) -> (Vec<(String, String)>, Vec<(String, Option<String>)>) {
    let files = review
        .files
        .iter()
        .filter(|(name, _)| accepted.iter().any(|choice| choice == name))
        .cloned()
        .collect::<Vec<_>>();
    let originals = review
        .originals
        .iter()
        .filter(|(name, _)| files.iter().any(|(file, _)| file == name))
        .cloned()
        .collect::<Vec<_>>();
    (files, originals)
}

#[tauri::command]
pub fn get_pending_review(id: String) -> Result<Vec<PendingChange>, String> {
    let guard = reviews().lock().map_err(|_| "Review state is unavailable.".to_string())?;
    let review = guard
        .1
        .get(&id)
        .ok_or_else(|| "These changes are no longer waiting for review.".to_string())?;
    Ok(review
        .files
        .iter()
        .map(|(name, proposed)| PendingChange {
            file_name: name.clone(),
            original: review
                .originals
                .iter()
                .find(|(original_name, _)| original_name == name)
                .and_then(|(_, content)| content.clone()),
            proposed: proposed.clone(),
        })
        .collect())
}

/// Writes the accepted files and forgets the review. Returns what was written.
#[tauri::command]
pub fn apply_pending_review(id: String, accepted: Vec<String>) -> Result<Vec<String>, String> {
    let review = reviews()
        .lock()
        .map_err(|_| "Review state is unavailable.".to_string())?
        .1
        .remove(&id)
        .ok_or_else(|| "These changes are no longer waiting for review.".to_string())?;
    let (files, originals) = accepted_subset(&review, &accepted);
    if files.is_empty() {
        return Ok(Vec::new());
    }
    if let Err(error) = crate::code_project::write_code_project_files_transactional_checked(
        &review.project_folder,
        &files,
        &originals,
    ) {
        // Nothing was written; keep the review so the person can decide again.
        if let Ok(mut guard) = reviews().lock() {
            guard.1.insert(id, review);
        }
        return Err(error);
    }
    Ok(files.into_iter().map(|(name, _)| name).collect())
}

#[tauri::command]
pub fn discard_pending_review(id: String) -> Result<(), String> {
    if let Ok(mut guard) = reviews().lock() {
        guard.1.remove(&id);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manual_is_the_default_and_the_fallback() {
        assert_eq!(BuildMode::parse(None), BuildMode::Manual);
        assert_eq!(BuildMode::parse(Some("")), BuildMode::Manual);
        assert_eq!(BuildMode::parse(Some("whatever")), BuildMode::Manual);
        assert_eq!(BuildMode::parse(Some("auto")), BuildMode::Auto);
        assert_eq!(BuildMode::parse(Some("plan")), BuildMode::Plan);
    }

    #[test]
    fn a_review_knows_which_files_are_new() {
        let summary = stage(
            "C:/tmp/project",
            &[("index.html".into(), "<h1>new</h1>".into()), ("app.js".into(), "run()".into())],
            &[("index.html".into(), Some("<h1>old</h1>".into())), ("app.js".into(), None)],
        )
        .expect("staged");
        assert_eq!(
            summary.files,
            vec![
                ReviewFile { file_name: "index.html".into(), is_new: false },
                ReviewFile { file_name: "app.js".into(), is_new: true },
            ]
        );
        let changes = get_pending_review(summary.id.clone()).expect("still waiting");
        assert_eq!(changes[0].original.as_deref(), Some("<h1>old</h1>"));
        assert_eq!(changes[1].original, None);
        discard_pending_review(summary.id.clone()).unwrap();
        assert!(get_pending_review(summary.id).is_err());
    }

    #[test]
    fn only_the_accepted_files_are_written() {
        let review = PendingReview {
            project_folder: "C:/tmp/project".into(),
            created_order: 1,
            files: vec![("a.txt".into(), "A".into()), ("b.txt".into(), "B".into())],
            originals: vec![("a.txt".into(), None), ("b.txt".into(), Some("old".into()))],
        };
        let (files, originals) = accepted_subset(&review, &["b.txt".to_string(), "nope".to_string()]);
        assert_eq!(files, vec![("b.txt".to_string(), "B".to_string())]);
        assert_eq!(originals, vec![("b.txt".to_string(), Some("old".to_string()))]);
    }

    #[test]
    fn nothing_to_review_is_not_staged() {
        assert!(stage("C:/tmp/project", &[], &[]).is_err());
    }
}
