//! One message as the app sees it before any engine: what was typed, the chat it is in, and the person's own places.

use super::*;

pub(super) struct Turn<'a> {
    pub(super) state: &'a State<'a, AppState>,
    pub(super) app: &'a AppHandle,
    pub(super) conversation_id: Option<&'a str>,
    /// What the engine would read.
    pub(super) prompt: &'a str,
    /// What the person typed.
    pub(super) typed: &'a str,
    pub(super) has_file: bool,
    pub(super) home: PathBuf,
    pub(super) stored: Option<Vec<db::StoredMessage>>,
}

impl<'a> Turn<'a> {
    pub(super) fn new(state: &'a State<'a, AppState>, app: &'a AppHandle, conversation_id: Option<&'a str>, prompt: &'a str, typed: &'a str) -> Self {
        let stored = conversation_id.and_then(|conv| state.db.lock().ok()?.load_messages(conv).ok());
        Self { state, app, conversation_id, prompt, typed, has_file: prompt.contains("<file name=\""), home: agent_home(), stored }
    }

    /// The newest messages of one side first.
    pub(super) fn said_by(&self, role: &'static str) -> impl Iterator<Item = &str> {
        self.stored.iter().flatten().rev().filter(move |m| m.role == role).map(|m| m.content.as_str())
    }

    pub(super) fn last_answer(&self) -> Option<&str> {
        self.said_by("assistant").next()
    }

    pub(super) fn question_before(&self, this: &str) -> Option<&str> {
        self.said_by("user").find(|asked| asked.trim() != this.trim())
    }

    pub(super) fn last_questions(&self) -> String {
        self.said_by("user").take(3).collect::<Vec<_>>().join(" ")
    }

    pub(super) fn cards(&self) -> Option<Vec<db::Artifact>> {
        self.state.db.lock().ok()?.list_artifacts_for_conversation(self.conversation_id?).ok()
    }

    /// Their newest emails, from every inbox connected.
    pub(super) fn recent_mail(&self) -> Vec<crate::mail_agent::Mail> {
        match gmail_token(self.state) {
            Some(token) => crate::mail_agent::gmail_recent(&token, 60).unwrap_or_default(),
            None => mail_accounts_for_turn(self.state).into_iter().flat_map(|(_, email, password)| crate::mail_agent::recent(&email, &password, 60).unwrap_or_default()).collect(),
        }
    }

    /// The files under the answer, with "Show in folder".
    pub(super) fn show_files(&self, found: &[crate::files_agent::Found]) {
        self.app.emit("files-found", found.iter().map(|f| f.path.to_string_lossy().to_string()).collect::<Vec<_>>()).ok();
    }
}
