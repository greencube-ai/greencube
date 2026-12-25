use std::{collections::HashSet, path::Path};

use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;

pub struct Db {
    conn: Connection,
}

const ACTIVE_AUTOMATIC_MEMORY_LIMIT: usize = 64;
const ACTIVE_DETAIL_MEMORY_LIMIT: usize = 24;
const ARCHIVE_PROTECT_RECENT_SECONDS: i64 = 60 * 60 * 24 * 21;
const MEMORY_RETRIEVAL_CANDIDATE_LIMIT_MULTIPLIER: usize = 4;

#[derive(Serialize, Clone, Debug)]
pub struct ConversationSummary {
    pub id: String,
    pub title: String,
    pub updated_at: i64,
    pub snippet: String,
    pub folder_path: Option<String>,
}

#[derive(Serialize, Clone, Debug)]
pub struct ConversationSearchResult {
    pub id: String,
    pub title: String,
    pub updated_at: i64,
    pub snippet: String,
}

/// Phrasings that describe what was ASKED FOR rather than what is true about the
/// person. The capture prompt already forbids these; a 3B saved
/// "the user asked for a comparison tracker for money spent vs saved" anyway,
/// then read it back in a later chat as though the user had just typed it.
///
/// Kept narrow on purpose. "…when a study guide is requested" is a real standing
/// preference and must survive, so only the phrasings that REPORT a request are
/// listed, never the bare verbs.
///
/// Lives here rather than beside the capture code because it is used twice: to
/// refuse new memories, and to clear the ones already stored.
pub(crate) const TASK_REPORT_PHRASES: [&str; 10] = [
    "asked for",
    "asked me",
    "asked the assistant",
    "asked about",
    "asked to create",
    "requested a ",
    "requested the ",
    "requested that",
    "wants me to",
    "wanted me to",
];

#[derive(Serialize, Clone, Debug)]
pub struct Memory {
    pub id: i64,
    pub memory_type: String,
    pub topic: String,
    pub content: String,
    pub canonical_key: Option<String>,
    pub source: String,
    pub created_at: i64,
    pub updated_at: i64,
    pub support_count: i64,
    pub last_reinforced_at: i64,
    pub provenance: String,
    pub review_status: String,
    pub previous_content: Option<String>,
    pub previous_updated_at: Option<i64>,
    pub folder_path: Option<String>,
}

/// A finished artifact parsed out of an assistant reply, ready to store.
#[derive(Clone, Debug, PartialEq)]
pub struct StorableArtifact {
    pub kind: String,
    pub title: String,
    pub content: String,
}

/// A web page body has to actually be a page. Mirrors the frontend's
/// looksLikeWebpage so the gallery never fills with scraps of markup.
fn body_looks_like_webpage(html: &str) -> bool {
    let l = html.to_lowercase();
    let has_root = l.contains("<!doctype") || l.contains("<html");
    let has_close = l.contains("</html>") || l.contains("</body>");
    has_root && has_close && html.trim().len() > 200
}

/// Pull every FINISHED artifact out of an assistant reply so it can be stored on
/// its own row. Only CLOSED blocks count — a page the model never finished is not
/// something the user would want kept in a gallery.
pub fn extract_artifacts_for_storage(text: &str) -> Vec<StorableArtifact> {
    let mut found = Vec::new();
    let mut rest = text;

    loop {
        let web = rest.find("<greencube_webpage");
        let art = rest.find("<greencube_artifact");
        let next = match (web, art) {
            (None, None) => break,
            (Some(w), Some(a)) => w.min(a),
            (Some(w), None) => w,
            (None, Some(a)) => a,
        };
        let tail = &rest[next..];

        if tail.starts_with("<greencube_webpage") {
            let (Some(close), Some(gt)) = (tail.find("</greencube_webpage>"), tail.find('>'))
            else {
                break; // unfinished — not a keepable artifact
            };
            let title = tail[..gt]
                .find("title=\"")
                .map(|i| &tail[..gt][i + 7..])
                .and_then(|s| s.find('"').map(|j| &s[..j]))
                .unwrap_or("")
                .trim()
                .to_string();
            let body = tail[gt + 1..close].trim();
            if body_looks_like_webpage(body) {
                found.push(StorableArtifact {
                    kind: "webpage".to_string(),
                    title: if title.is_empty() {
                        "Web page".to_string()
                    } else {
                        title
                    },
                    content: body.to_string(),
                });
            }
            rest = &tail[close + "</greencube_webpage>".len()..];
        } else {
            let (Some(close), Some(gt)) = (tail.find("</greencube_artifact>"), tail.find('>'))
            else {
                break;
            };
            let body = tail[gt + 1..close].trim();
            // Kind and title are the artifact JSON's own fields; a body we cannot
            // parse isn't renderable, so it isn't storable either.
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(body) {
                let kind = v.get("type").and_then(|t| t.as_str()).unwrap_or("").trim();
                let title = v.get("title").and_then(|t| t.as_str()).unwrap_or("").trim();
                // The emails a turn read are the inbox, not something GreenCube built to keep.
                if !kind.is_empty() && kind != "emails" {
                    found.push(StorableArtifact {
                        kind: kind.to_string(),
                        title: if title.is_empty() {
                            kind.to_string()
                        } else {
                            title.to_string()
                        },
                        content: body.to_string(),
                    });
                }
            }
            rest = &tail[close + "</greencube_artifact>".len()..];
        }
    }
    found
}

/// A thing GreenCube built and the user keeps: a web page, a study card set, a
/// quiz, a table, a document. Stored in its own row rather than only inside the
/// message text so it survives a restart, can be browsed on its own, and can be
/// reopened instead of rebuilt from scratch.
#[derive(Serialize, Clone, Debug)]
pub struct Artifact {
    pub id: i64,
    pub conversation_id: String,
    pub message_id: Option<i64>,
    /// "webpage" | "flashcards" | "quiz" | "table" | "document" | "timeline" | "workspace"
    pub kind: String,
    pub title: String,
    /// Raw HTML for a web page; the artifact JSON for every card type.
    pub content: String,
    pub created_at: i64,
    pub updated_at: i64,
    /// What it was before the last change, when there was one.
    pub previous_content: Option<String>,
}

#[derive(Serialize, Clone, Debug)]
pub struct ObsidianVaultConfig {
    pub vault_path: Option<String>,
    pub note_count: usize,
    pub last_synced_at: Option<i64>,
}

#[derive(Serialize, Clone, Debug)]
pub struct StoredMessage {
    pub id: i64,
    pub role: String,
    pub content: String,
}

#[derive(Clone, Debug)]
pub struct ConversationContextSummary {
    pub summary: String,
    pub summarized_through_message_id: i64,
    pub updated_at: i64,
}

#[derive(Clone, Debug)]
struct MemoryRecord {
    memory: Memory,
    keywords: String,
    archived: bool,
}

#[derive(Clone, Debug)]
pub struct ObsidianNoteState {
    pub relative_path: String,
    pub file_updated_at: i64,
    pub content_hash: String,
}

#[derive(Serialize, Clone, Debug)]
pub struct ObsidianNote {
    pub relative_path: String,
    pub title: String,
    pub cleaned_text: String,
    pub file_updated_at: i64,
    pub imported_at: i64,
}

#[derive(Serialize, Clone, Debug)]
pub struct MemoryFolder {
    pub path: String,
    pub title: String,
    pub created_at: i64,
    pub updated_at: i64,
}

/// A shrunk copy of an image the user sent, read back for display.
pub struct StoredImage {
    pub name: String,
    pub mime: String,
    pub bytes: Vec<u8>,
}

impl Db {
    pub fn open(path: &Path) -> anyhow::Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(path)?;
        conn.execute_batch(
            "PRAGMA journal_mode=WAL;
             PRAGMA busy_timeout=5000;
             PRAGMA foreign_keys=ON;
             CREATE TABLE IF NOT EXISTS conversations (
                 id         TEXT    PRIMARY KEY,
                 title      TEXT    NOT NULL,
                 created_at INTEGER NOT NULL,
                 updated_at INTEGER NOT NULL
             );
             CREATE TABLE IF NOT EXISTS messages (
                 id              INTEGER PRIMARY KEY AUTOINCREMENT,
                 conversation_id TEXT    NOT NULL REFERENCES conversations(id) ON DELETE CASCADE,
                 role            TEXT    NOT NULL,
                 content         TEXT    NOT NULL,
                 created_at      INTEGER NOT NULL
             );
             CREATE TABLE IF NOT EXISTS memories (
                 id            INTEGER PRIMARY KEY AUTOINCREMENT,
                 memory_type   TEXT    NOT NULL DEFAULT 'note',
                 topic         TEXT    NOT NULL DEFAULT '',
                 content       TEXT    NOT NULL,
                 canonical_key TEXT,
                 source        TEXT    NOT NULL DEFAULT 'manual',
                 support_count INTEGER NOT NULL DEFAULT 1,
                 last_reinforced_at INTEGER NOT NULL DEFAULT 0,
                 provenance    TEXT    NOT NULL DEFAULT '',
                 review_status TEXT    NOT NULL DEFAULT 'active',
                 previous_content TEXT,
                 previous_updated_at INTEGER,
                 memory_scope TEXT NOT NULL DEFAULT 'online',
                 created_at    INTEGER NOT NULL,
                 updated_at    INTEGER NOT NULL DEFAULT 0
             );
             CREATE TABLE IF NOT EXISTS conversation_summaries (
                 conversation_id               TEXT    PRIMARY KEY REFERENCES conversations(id) ON DELETE CASCADE,
                 summary                       TEXT    NOT NULL,
                 summarized_through_message_id INTEGER NOT NULL,
                 updated_at                    INTEGER NOT NULL
             );
             CREATE TABLE IF NOT EXISTS app_settings (
                 key   TEXT PRIMARY KEY,
                 value TEXT NOT NULL
             );
             CREATE TABLE IF NOT EXISTS obsidian_notes (
                 relative_path   TEXT PRIMARY KEY,
                 absolute_path   TEXT NOT NULL,
                 title           TEXT NOT NULL,
                 raw_markdown    TEXT NOT NULL,
                 cleaned_text    TEXT NOT NULL,
                 content_hash    TEXT NOT NULL DEFAULT '',
                 file_updated_at INTEGER NOT NULL,
                 imported_at     INTEGER NOT NULL
             );
             CREATE TABLE IF NOT EXISTS memory_folders (
                 path       TEXT PRIMARY KEY,
                 title      TEXT NOT NULL,
                 created_at INTEGER NOT NULL,
                 updated_at INTEGER NOT NULL
             );
             -- Artifacts live in their OWN table rather than only inside the message
             -- text. Inline-only storage is what forced collapse_artifact_blocks (one
             -- web page is ~6 KB — half a 4 K context window), which in turn meant the
             -- model could never see a thing it had already built and rebuilt every
             -- BMI calculator from scratch. A row per artifact makes them durable,
             -- browsable, and reusable without spending context.
             -- A shrunk copy of an image the user sent, so the picture is still
             -- there when they reopen the chat. Only the DESCRIPTION used to
             -- survive a restart: the image itself lived in a browser object URL
             -- that was revoked the moment the conversation changed, and the
             -- bytes were never written anywhere.
             --
             -- Stored as a blob rather than a file on disk. At a few hundred KB
             -- these belong with the chat: they are deleted with it by the same
             -- cascade, they cannot be orphaned by a crash between two writes,
             -- and there is no second directory to find, migrate, or back up.
             CREATE TABLE IF NOT EXISTS attachment_images (
                 id              INTEGER PRIMARY KEY AUTOINCREMENT,
                 conversation_id TEXT    NOT NULL REFERENCES conversations(id) ON DELETE CASCADE,
                 name            TEXT    NOT NULL,
                 mime            TEXT    NOT NULL,
                 bytes           BLOB    NOT NULL,
                 created_at      INTEGER NOT NULL
             );
             -- The full text of a document attached in a chat. The chat history
             -- keeps a short excerpt; a later question about page 20 needs the
             -- rest (the Constitution's Title I, 2026-10-23: follow-ups saw the
             -- first 4,000 characters and answered the rest from memory).
             CREATE TABLE IF NOT EXISTS attachment_texts (
                 id              INTEGER PRIMARY KEY AUTOINCREMENT,
                 conversation_id TEXT    NOT NULL REFERENCES conversations(id) ON DELETE CASCADE,
                 name            TEXT    NOT NULL,
                 text            TEXT    NOT NULL,
                 created_at      INTEGER NOT NULL
             );
             CREATE TABLE IF NOT EXISTS artifacts (
                 id              INTEGER PRIMARY KEY AUTOINCREMENT,
                 conversation_id TEXT    NOT NULL REFERENCES conversations(id) ON DELETE CASCADE,
                 message_id      INTEGER,
                 kind            TEXT    NOT NULL,
                 title           TEXT    NOT NULL,
                 content         TEXT    NOT NULL,
                 content_hash    TEXT    NOT NULL DEFAULT '',
                 created_at      INTEGER NOT NULL,
                 updated_at      INTEGER NOT NULL
             );
             CREATE TABLE IF NOT EXISTS reply_drafts (
                 generation      INTEGER PRIMARY KEY,
                 conversation_id TEXT    NOT NULL,
                 content         TEXT    NOT NULL,
                 updated_at      INTEGER NOT NULL
             );
             CREATE TABLE IF NOT EXISTS chat_cards (
                 id              INTEGER PRIMARY KEY AUTOINCREMENT,
                 conversation_id TEXT    NOT NULL REFERENCES conversations(id) ON DELETE CASCADE,
                 position        INTEGER NOT NULL,
                 content         TEXT    NOT NULL,
                 created_at      INTEGER NOT NULL
             );",
        )?;
        let db = Db { conn };
        db.migrate_conversations_table()?;
        db.migrate_memories_table()?;
        db.migrate_obsidian_notes_table()?;
        db.migrate_artifacts_table()?;
        db.ensure_core_indexes()?;
        db.dedupe_memories()?;
        db.refresh_memory_metadata()?;
        db.refresh_memory_archive_state()?;
        db.ensure_memories_search()?;
        db.rebuild_memories_search()?;
        db.ensure_obsidian_notes_search()?;
        // Artifacts built before they had a table still belong in the gallery. A
        // failed sweep must never stop the app from opening — the DB is otherwise
        // fine and new artifacts will store normally.
        if let Err(e) = db.backfill_artifacts() {
            log::warn!("Artifact backfill skipped: {e}");
        }
        if let Err(e) = db.repair_artifact_created_at() {
            log::warn!("Artifact date repair skipped: {e}");
        }
        // `expires_at` is only stamped on write, so any memory that predates the
        // expiry feature — or that simply never got re-saved — carries NULL and is
        // invisible to the purge below forever. That is how an "exam tomorrow" note
        // survived four days and kept being asserted as fact. Stamp them first, then
        // purge. Non-fatal.
        if let Err(e) = db.backfill_memory_expiry() {
            log::warn!("Memory-expiry backfill skipped: {e}");
        }
        // Drop memories whose dated event has already passed (e.g. an "exam
        // tomorrow" from last week). Non-fatal.
        if let Err(e) = db.purge_expired_memories() {
            log::warn!("Expired-memory purge skipped: {e}");
        }
        // Stored tasks written before the capture path refused them. Non-fatal.
        if let Err(e) = db.purge_task_shaped_memories() {
            log::warn!("Stored-task purge skipped: {e}");
        }
        Ok(db)
    }

    fn now() -> i64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0)
    }

    fn ensure_column(&self, sql: &str) -> anyhow::Result<()> {
        match self.conn.execute(sql, []) {
            Ok(_) => Ok(()),
            Err(rusqlite::Error::SqliteFailure(err, Some(message)))
                if err.code == rusqlite::ErrorCode::Unknown
                    && message.contains("duplicate column name") =>
            {
                Ok(())
            }
            Err(rusqlite::Error::SqliteFailure(_, Some(message)))
                if message.contains("duplicate column name") =>
            {
                Ok(())
            }
            Err(e) => Err(e.into()),
        }
    }

    /// One step back: the version an artifact had before its last change, so a
    /// change that made it worse is never a dead end.
    fn migrate_artifacts_table(&self) -> anyhow::Result<()> {
        self.ensure_column("ALTER TABLE artifacts ADD COLUMN previous_content TEXT")?;
        Ok(())
    }

    fn migrate_conversations_table(&self) -> anyhow::Result<()> {
        self.ensure_column("ALTER TABLE conversations ADD COLUMN folder_path TEXT")?;
        // The engine a chat is on. Null means it follows the app-wide choice.
        self.ensure_column("ALTER TABLE conversations ADD COLUMN model_id TEXT")?;
        Ok(())
    }

    fn migrate_memories_table(&self) -> anyhow::Result<()> {
        self.ensure_column(
            "ALTER TABLE memories ADD COLUMN memory_type TEXT NOT NULL DEFAULT 'note'",
        )?;
        self.ensure_column("ALTER TABLE memories ADD COLUMN topic TEXT NOT NULL DEFAULT ''")?;
        self.ensure_column("ALTER TABLE memories ADD COLUMN canonical_key TEXT")?;
        self.ensure_column(
            "ALTER TABLE memories ADD COLUMN source TEXT NOT NULL DEFAULT 'manual'",
        )?;
        self.ensure_column(
            "ALTER TABLE memories ADD COLUMN support_count INTEGER NOT NULL DEFAULT 1",
        )?;
        self.ensure_column(
            "ALTER TABLE memories ADD COLUMN last_reinforced_at INTEGER NOT NULL DEFAULT 0",
        )?;
        self.ensure_column("ALTER TABLE memories ADD COLUMN provenance TEXT NOT NULL DEFAULT ''")?;
        self.ensure_column(
            "ALTER TABLE memories ADD COLUMN review_status TEXT NOT NULL DEFAULT 'active'",
        )?;
        self.ensure_column("ALTER TABLE memories ADD COLUMN previous_content TEXT")?;
        self.ensure_column("ALTER TABLE memories ADD COLUMN previous_updated_at INTEGER")?;
        self.ensure_column("ALTER TABLE memories ADD COLUMN folder_path TEXT")?;
        self.ensure_column("ALTER TABLE memories ADD COLUMN conversation_id TEXT")?;
        self.ensure_column("ALTER TABLE memories ADD COLUMN keywords TEXT NOT NULL DEFAULT ''")?;
        self.ensure_column("ALTER TABLE memories ADD COLUMN archived INTEGER NOT NULL DEFAULT 0")?;
        self.ensure_column(
            "ALTER TABLE memories ADD COLUMN memory_scope TEXT NOT NULL DEFAULT 'online'",
        )?;
        self.ensure_column(
            "ALTER TABLE memories ADD COLUMN updated_at INTEGER NOT NULL DEFAULT 0",
        )?;
        // When a dated one-off event is over, the memory about it is stale ("has a
        // chemistry exam tomorrow" shouldn't greet you a week later). NULL = never
        // expires; a timestamp = delete once now passes it.
        self.ensure_column("ALTER TABLE memories ADD COLUMN expires_at INTEGER")?;

        self.conn.execute(
            "UPDATE memories
             SET updated_at = created_at
             WHERE updated_at IS NULL OR updated_at = 0",
            [],
        )?;
        self.conn.execute(
            "UPDATE memories
             SET support_count = 1
             WHERE support_count IS NULL OR support_count < 1",
            [],
        )?;
        self.conn.execute(
            "UPDATE memories
             SET last_reinforced_at = updated_at
             WHERE last_reinforced_at IS NULL OR last_reinforced_at = 0",
            [],
        )?;
        self.conn.execute(
            "UPDATE memories
             SET topic = CASE
                 WHEN TRIM(IFNULL(topic, '')) = '' AND source = 'manual' THEN 'Manual note'
                 WHEN TRIM(IFNULL(topic, '')) = '' THEN 'Saved memory'
                 ELSE topic
             END",
            [],
        )?;
        self.conn.execute(
            "UPDATE memories
             SET memory_type = CASE
                 WHEN TRIM(IFNULL(memory_type, '')) = '' THEN 'note'
                 ELSE LOWER(TRIM(memory_type))
             END",
            [],
        )?;
        self.conn.execute(
            "UPDATE memories
             SET source = CASE
                 WHEN LOWER(TRIM(IFNULL(source, ''))) IN ('auto', 'automatic') THEN 'automatic'
                 ELSE 'manual'
             END",
            [],
        )?;
        self.conn.execute(
            "UPDATE memories
             SET provenance = CASE
                 WHEN TRIM(IFNULL(provenance, '')) = '' THEN source
                 ELSE LOWER(TRIM(provenance))
             END",
            [],
        )?;
        self.conn.execute(
            "UPDATE memories
             SET review_status = CASE
                 WHEN LOWER(TRIM(IFNULL(review_status, ''))) IN ('updated', 'conflicted') THEN LOWER(TRIM(review_status))
                 ELSE 'active'
             END",
            [],
        )?;
        self.conn.execute(
            "UPDATE memories
             SET previous_content = NULL
             WHERE TRIM(IFNULL(previous_content, '')) = ''",
            [],
        )?;
        self.conn.execute(
            "UPDATE memories
             SET canonical_key = NULL
             WHERE TRIM(IFNULL(canonical_key, '')) = ''",
            [],
        )?;
        self.conn.execute(
            "UPDATE memories
             SET keywords = LOWER(TRIM(IFNULL(keywords, '')))",
            [],
        )?;
        self.conn.execute(
            "UPDATE memories
             SET archived = CASE
                 WHEN archived IS NULL OR archived = 0 THEN 0
                 ELSE 1
             END",
            [],
        )?;
        // Full Local Mode was removed (2026-09-23; the Online switch replaces
        // it). Memories saved while it was on were kept apart as 'local' and no
        // ordinary chat saw them; Hector decided they join the rest. Where both
        // scopes hold the same fact (same canonical key), the newer one wins, as
        // it would have if both had been saved in one scope. Runs every launch;
        // after the first, there is nothing left to move.
        self.conn.execute(
            "DELETE FROM memories
             WHERE memory_scope = 'online'
               AND canonical_key IS NOT NULL AND canonical_key != ''
               AND EXISTS (
                   SELECT 1 FROM memories AS kept
                   WHERE kept.memory_scope != 'online'
                     AND kept.canonical_key = memories.canonical_key
                     AND kept.updated_at >= memories.updated_at
               )",
            [],
        )?;
        self.conn.execute(
            "DELETE FROM memories
             WHERE memory_scope != 'online'
               AND canonical_key IS NOT NULL AND canonical_key != ''
               AND EXISTS (
                   SELECT 1 FROM memories AS kept
                   WHERE kept.memory_scope = 'online'
                     AND kept.canonical_key = memories.canonical_key
               )",
            [],
        )?;
        self.conn.execute(
            "UPDATE memories SET memory_scope = 'online'
             WHERE memory_scope IS NULL OR memory_scope != 'online'",
            [],
        )?;
        Ok(())
    }

    fn migrate_obsidian_notes_table(&self) -> anyhow::Result<()> {
        self.ensure_column(
            "ALTER TABLE obsidian_notes ADD COLUMN content_hash TEXT NOT NULL DEFAULT ''",
        )?;
        self.conn.execute(
            "UPDATE obsidian_notes
             SET content_hash = ''
             WHERE content_hash IS NULL",
            [],
        )?;
        Ok(())
    }

    fn ensure_core_indexes(&self) -> anyhow::Result<()> {
        self.conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_conversations_updated_at
             ON conversations(updated_at DESC)",
            [],
        )?;
        self.conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_messages_conversation_created_at
             ON messages(conversation_id, created_at ASC, id ASC)",
            [],
        )?;
        self.conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_memories_updated_at
             ON memories(updated_at DESC, created_at DESC, id DESC)",
            [],
        )?;
        self.conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_memories_type_updated_at
             ON memories(memory_type, updated_at DESC, id DESC)",
            [],
        )?;
        self.conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_memories_archived_updated_at
             ON memories(archived, updated_at DESC, id DESC)",
            [],
        )?;
        self.conn
            .execute("DROP INDEX IF EXISTS idx_memories_canonical_key", [])?;
        self.conn.execute(
            "CREATE UNIQUE INDEX IF NOT EXISTS idx_memories_canonical_key_scope
             ON memories(canonical_key, memory_scope)
             WHERE canonical_key IS NOT NULL AND canonical_key != ''",
            [],
        )?;
        self.conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_obsidian_notes_updated_at
             ON obsidian_notes(file_updated_at DESC, relative_path ASC)",
            [],
        )?;
        // Gallery order (newest first) and per-conversation lookup.
        self.conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_artifacts_created_at
             ON artifacts(created_at DESC, id DESC)",
            [],
        )?;
        self.conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_artifacts_conversation
             ON artifacts(conversation_id, created_at DESC)",
            [],
        )?;
        // Re-saving the same message (continuation rounds, backfill re-runs) must not
        // duplicate an artifact — identity is its content within a conversation.
        self.conn.execute(
            "CREATE UNIQUE INDEX IF NOT EXISTS idx_artifacts_conversation_hash
             ON artifacts(conversation_id, content_hash)
             WHERE content_hash != ''",
            [],
        )?;
        Ok(())
    }

    fn ensure_memories_search(&self) -> anyhow::Result<()> {
        self.conn.execute_batch(
            "DROP TRIGGER IF EXISTS memories_ai;
             DROP TRIGGER IF EXISTS memories_ad;
             DROP TRIGGER IF EXISTS memories_au;
             DROP TABLE IF EXISTS memories_fts;
             CREATE VIRTUAL TABLE memories_fts USING fts5(
                 memory_id UNINDEXED,
                 topic,
                 content,
                 memory_type,
                 canonical_key,
                 keywords
             );
             CREATE TRIGGER IF NOT EXISTS memories_ai AFTER INSERT ON memories BEGIN
                 INSERT INTO memories_fts (
                     rowid,
                     memory_id,
                     topic,
                     content,
                     memory_type,
                     canonical_key,
                     keywords
                 )
                 VALUES (
                     new.id,
                     new.id,
                     new.topic,
                     new.content,
                     new.memory_type,
                     COALESCE(new.canonical_key, ''),
                     COALESCE(new.keywords, '')
                 );
             END;
             CREATE TRIGGER IF NOT EXISTS memories_ad AFTER DELETE ON memories BEGIN
                 DELETE FROM memories_fts WHERE rowid = old.id;
             END;
             CREATE TRIGGER IF NOT EXISTS memories_au AFTER UPDATE ON memories BEGIN
                 DELETE FROM memories_fts WHERE rowid = old.id;
                 INSERT INTO memories_fts (
                     rowid,
                     memory_id,
                     topic,
                     content,
                     memory_type,
                     canonical_key,
                     keywords
                 )
                 VALUES (
                     new.id,
                     new.id,
                     new.topic,
                     new.content,
                     new.memory_type,
                     COALESCE(new.canonical_key, ''),
                     COALESCE(new.keywords, '')
                 );
             END;",
        )?;
        Ok(())
    }

    fn ensure_obsidian_notes_search(&self) -> anyhow::Result<()> {
        self.conn.execute_batch(
            "DROP TRIGGER IF EXISTS obsidian_notes_ai;
             DROP TRIGGER IF EXISTS obsidian_notes_ad;
             DROP TRIGGER IF EXISTS obsidian_notes_au;
             DROP TABLE IF EXISTS obsidian_notes_fts;
             CREATE VIRTUAL TABLE obsidian_notes_fts USING fts5(
                 note_path UNINDEXED,
                 title,
                 cleaned_text
             );
             INSERT INTO obsidian_notes_fts (rowid, note_path, title, cleaned_text)
                 SELECT rowid, relative_path, title, cleaned_text FROM obsidian_notes;
             CREATE TRIGGER IF NOT EXISTS obsidian_notes_ai AFTER INSERT ON obsidian_notes BEGIN
                 INSERT INTO obsidian_notes_fts (rowid, note_path, title, cleaned_text)
                 VALUES (new.rowid, new.relative_path, new.title, new.cleaned_text);
             END;
             CREATE TRIGGER IF NOT EXISTS obsidian_notes_ad AFTER DELETE ON obsidian_notes BEGIN
                 DELETE FROM obsidian_notes_fts WHERE rowid = old.rowid;
             END;
             CREATE TRIGGER IF NOT EXISTS obsidian_notes_au AFTER UPDATE ON obsidian_notes BEGIN
                 UPDATE obsidian_notes_fts
                 SET title = new.title, cleaned_text = new.cleaned_text
                 WHERE rowid = old.rowid;
             END;",
        )?;
        Ok(())
    }

    pub fn search_obsidian_notes_for_prompt(
        &self,
        query: &str,
        limit: usize,
    ) -> anyhow::Result<Vec<ObsidianNote>> {
        let Some(match_query) = Self::build_memory_match_query(query) else {
            return Ok(Vec::new());
        };
        let mut stmt = self.conn.prepare(
            "SELECT n.relative_path, n.title, n.cleaned_text, n.file_updated_at, n.imported_at
             FROM obsidian_notes_fts
             JOIN obsidian_notes n ON n.rowid = obsidian_notes_fts.rowid
             WHERE obsidian_notes_fts MATCH ?1
             ORDER BY bm25(obsidian_notes_fts), n.file_updated_at DESC
             LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![match_query, limit as i64], |row| {
            Ok(ObsidianNote {
                relative_path: row.get(0)?,
                title: row.get(1)?,
                cleaned_text: row.get(2)?,
                file_updated_at: row.get(3)?,
                imported_at: row.get(4)?,
            })
        })?;
        rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
    }

    fn rebuild_memories_search(&self) -> anyhow::Result<()> {
        self.conn.execute("DELETE FROM memories_fts", [])?;
        self.conn.execute(
            "INSERT INTO memories_fts (
                 rowid,
                 memory_id,
                 topic,
                 content,
                 memory_type,
                 canonical_key,
                 keywords
             )
             SELECT
                 id,
                 id,
                 topic,
                 content,
                 memory_type,
                 COALESCE(canonical_key, ''),
                 COALESCE(keywords, '')
             FROM memories",
            [],
        )?;
        Ok(())
    }

    fn normalize_text(text: &str) -> String {
        text.split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .trim()
            .to_string()
    }

    fn normalize_text_key(text: &str) -> String {
        Self::normalize_text(text).to_lowercase()
    }

    /// A content key for DUPLICATE detection that survives the model rephrasing the
    /// same fact. The capture model freely re-words a fact it already saved — "User
    /// is studying X" vs "User is **currently** studying X" — and the plain
    /// normalize_text_key treats those as different, so the vault ends up holding
    /// the same fact twice. This drops semantically-inert filler (articles, temporal
    /// adverbs, hedges) and collapses whitespace, so two phrasings of one fact key
    /// the same WITHOUT risking a merge of genuinely different facts: the content
    /// words (peanuts vs shellfish, football vs basketball) always remain and always
    /// differ. Deliberately tiny and closed — only words that never carry the fact.
    fn content_dedup_key(text: &str) -> String {
        const FILLER: [&str; 14] = [
            "a",
            "an",
            "the",
            "currently",
            "now",
            "actually",
            "really",
            "just",
            "also",
            "quite",
            "simply",
            "basically",
            "that",
            "very",
        ];
        // The extractor names the same person differently from run to run —
        // "Hector strongly dislikes flashcards" one time, "The user strongly
        // dislikes flashcards" the next — and those landed as two memories. When
        // the sentence names its own subject, that subject is dropped before
        // comparing, so both reduce to the same fact.
        let body = Self::split_subject(text).unwrap_or(text);
        Self::normalize_text_key(body)
            .split(|ch: char| !ch.is_alphanumeric())
            .filter(|w| !w.is_empty() && !FILLER.contains(w))
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// Split "who it is about" from "what is said". Returns None when the
    /// sentence never says who — which is the case the canonical key must keep
    /// separating.
    ///
    /// Name-independent on purpose: an earlier attempt took the owner's name
    /// from the OS account, which on the test machine was "Alex" while every
    /// memory said "Hector", so nothing matched.
    fn split_subject(text: &str) -> Option<&str> {
        let trimmed = text.trim_start();
        let mut words = trimmed.split_whitespace();
        let first = words.next()?;
        const ARTICLES: [&str; 6] = ["the", "a", "an", "it", "this", "that"];

        if ARTICLES.contains(&first.to_lowercase().as_str()) {
            // "The user strongly dislikes…" names its subject.
            // "The name is Luna."          does not.
            let second = words.next()?;
            let second_lower = crate::text_safe::lower(&second);
            if second_lower == "user" || second_lower == "users" || second_lower == "user's" {
                return trimmed
                    .split_once(second)
                    .map(|(_, rest)| rest.trim_start());
            }
            return None;
        }

        // A capitalised opening word is a name: "Hector strongly dislikes…".
        if first.chars().next().is_some_and(|c| c.is_uppercase())
            && first.chars().all(|c| c.is_alphabetic() || c == '\'')
        {
            return trimmed.split_once(first).map(|(_, rest)| rest.trim_start());
        }
        None
    }

    /// True when the text says WHO it is about. "Hector is 42" identifies its own
    /// subject; "The name is Luna" does not — and that difference is the whole
    /// reason the canonical key has to stay a veto for the second kind.
    fn content_names_its_subject(text: &str) -> bool {
        Self::split_subject(text).is_some()
    }

    fn content_looks_like_refinement(left: &str, right: &str) -> bool {
        // Trailing sentence punctuation is trimmed first: "…exam in French." is a
        // refinement of nothing until the period goes, because the full stop sits
        // exactly where the added words begin ("…exam in French next month."). One
        // character was blocking a real merge.
        let trim = |text: &str| {
            Self::normalize_text_key(text)
                .trim_end_matches(['.', '!', '?'])
                .to_string()
        };
        let left_key = trim(left);
        let right_key = trim(right);
        left_key != right_key && (left_key.contains(&right_key) || right_key.contains(&left_key))
    }

    // TRIED AND REJECTED: a "same subject, newer value wins" merge. Text similarity cannot separate "finals in 3 weeks"
    // -> "finals in 2 weeks" (ONE fact, updated) from "pattern number 0" vs "pattern number 1" (TWO facts). After
    // tokenizing they have identical shape, so every threshold either misses the update or silently eats real memories
    // — the version tried here collapsed a whole vault of distinct rows into one. Losing a memory is worse than showing
    // two. Real supersession needs the extractor to say "this replaces X" (a judgement), not a string comparison.

    fn tokenize_query_terms(text: &str) -> Vec<String> {
        let stop_words = HashSet::from([
            "about", "after", "also", "been", "from", "have", "into", "just", "that", "their",
            "them", "then", "there", "they", "this", "want", "with", "your",
        ]);
        let mut seen = HashSet::new();
        let mut tokens = Vec::new();

        for token in text
            .to_lowercase()
            .split(|ch: char| !ch.is_alphanumeric())
            .filter(|token| token.len() >= 2)
        {
            if stop_words.contains(token) || !seen.insert(token.to_string()) {
                continue;
            }
            tokens.push(token.to_string());
            if tokens.len() >= 10 {
                break;
            }
        }

        tokens
    }

    fn build_memory_match_query(text: &str) -> Option<String> {
        let terms = Self::tokenize_query_terms(text);
        if terms.is_empty() {
            return None;
        }

        // Only long tokens get the prefix wildcard. A 2-3 char token like "me"
        // as `"me"*` spuriously matches "meiosis"/"medicine" and floods results
        // with unrelated memories (the "what do you know about ME?" bug), so
        // short tokens are matched EXACTLY (they rarely appear standalone, and
        // when they do the exact match is what we want).
        Some(
            terms
                .into_iter()
                .map(|term| {
                    if term.chars().count() >= 4 {
                        format!("\"{term}\"*")
                    } else {
                        format!("\"{term}\"")
                    }
                })
                .collect::<Vec<_>>()
                .join(" OR "),
        )
    }

    /// The user's hand-added memories (source = 'manual'), newest first. These
    /// are curated personal facts (name, allergies, key dates) — a personal
    /// assistant should ALWAYS have them in context, never gate them behind a
    /// keyword match, so retrieval seeds the candidate pool with them.
    fn manual_memory_records_scoped(
        &self,
        limit: usize,
        include_local: bool,
    ) -> anyhow::Result<Vec<MemoryRecord>> {
        let scope_filter = Self::memory_scope_filter(include_local);
        let mut stmt = self.conn.prepare(&format!(
            "SELECT id, memory_type, topic, content, canonical_key, source, created_at,
                    updated_at, support_count, last_reinforced_at, provenance, review_status,
                    previous_content, previous_updated_at, folder_path, keywords, archived
             FROM memories
             WHERE source = 'manual' AND archived = 0 AND {scope_filter}
             ORDER BY updated_at DESC, id DESC
             LIMIT ?1"
        ))?;
        let rows = stmt.query_map(params![limit as i64], Self::row_to_memory_record)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
    }

    fn tokenize_set(text: &str) -> HashSet<String> {
        Self::tokenize_query_terms(text).into_iter().collect()
    }

    fn keyword_string_from_parts(
        memory_type: &str,
        topic: &str,
        content: &str,
        canonical_key: Option<&str>,
    ) -> String {
        let mut seen = HashSet::new();
        let mut keywords = Vec::new();
        let seed = format!(
            "{memory_type} {topic} {content} {}",
            canonical_key.unwrap_or_default()
        );

        for token in Self::tokenize_query_terms(&seed) {
            if seen.insert(token.clone()) {
                keywords.push(token);
            }
            if keywords.len() >= 16 {
                break;
            }
        }

        keywords.join(" ")
    }

    fn is_detail_callback_query(query_lower: &str) -> bool {
        [
            "color", "name", "called", "date", "day", "time", "when", "where", "who", "which",
            "path", "file", "folder", "city", "location", "number", "option", "setting", "age",
            "old", "birthday",
        ]
        .iter()
        .any(|needle| query_lower.contains(needle))
    }

    fn is_old_memory_query(query_lower: &str) -> bool {
        [
            "remember",
            "last time",
            "last month",
            "last week",
            "earlier",
            "before",
            "previous",
            "ago",
            "discussed",
            "talked about",
            "back then",
        ]
        .iter()
        .any(|needle| query_lower.contains(needle))
    }

    fn token_overlap_count(query_terms: &HashSet<String>, text: &str) -> usize {
        Self::tokenize_set(text)
            .into_iter()
            .filter(|term| query_terms.contains(term))
            .count()
    }

    fn normalize_memory_type(memory_type: &str) -> String {
        match memory_type.trim().to_lowercase().as_str() {
            "project" => "project".to_string(),
            "preference" => "preference".to_string(),
            "workflow" => "workflow".to_string(),
            "constraint" => "constraint".to_string(),
            "profile" => "profile".to_string(),
            "detail" => "detail".to_string(),
            _ => "note".to_string(),
        }
    }

    fn normalize_topic(topic: &str) -> String {
        let normalized = Self::normalize_text(topic);
        if normalized.is_empty() {
            "Saved memory".to_string()
        } else {
            normalized
        }
    }

    fn normalize_source(source: &str) -> String {
        match source.trim().to_lowercase().as_str() {
            "auto" | "automatic" => "automatic".to_string(),
            "obsidian" => "obsidian".to_string(),
            _ => "manual".to_string(),
        }
    }

    fn normalize_memory_scope(memory_scope: &str) -> String {
        match memory_scope.trim().to_lowercase().as_str() {
            "local" | "full_local" | "offline" => "local".to_string(),
            _ => "online".to_string(),
        }
    }

    fn memory_scope_filter(include_local: bool) -> &'static str {
        if include_local {
            "memory_scope IN ('online', 'local')"
        } else {
            "memory_scope = 'online'"
        }
    }

    fn get_setting(&self, key: &str) -> anyhow::Result<Option<String>> {
        self.conn
            .query_row(
                "SELECT value FROM app_settings WHERE key = ?1 LIMIT 1",
                params![key],
                |row| row.get(0),
            )
            .optional()
            .map_err(Into::into)
    }

    fn set_setting(&self, key: &str, value: Option<&str>) -> anyhow::Result<()> {
        match value.map(str::trim).filter(|value| !value.is_empty()) {
            Some(value) => {
                self.conn.execute(
                    "INSERT INTO app_settings (key, value)
                     VALUES (?1, ?2)
                     ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                    params![key, value],
                )?;
            }
            None => {
                self.conn
                    .execute("DELETE FROM app_settings WHERE key = ?1", params![key])?;
            }
        }

        Ok(())
    }

    pub fn get_app_setting_value(&self, key: &str) -> anyhow::Result<Option<String>> {
        self.get_setting(key)
    }

    pub fn set_app_setting_value(&self, key: &str, value: Option<&str>) -> anyhow::Result<()> {
        self.set_setting(key, value)
    }

    /// Lifetime count of prompts answered locally — the basis for the "water
    /// saved" stat on the home screen. Monotonic and independent of chat deletion:
    /// the data-center water a cloud query would have spent stays "saved" even if
    /// you later delete the chat.
    pub fn bump_local_query_count(&self) -> anyhow::Result<i64> {
        let next = self.local_query_count()? + 1;
        self.set_setting("lifetime_local_queries", Some(&next.to_string()))?;
        Ok(next)
    }

    pub fn local_query_count(&self) -> anyhow::Result<i64> {
        Ok(self
            .get_setting("lifetime_local_queries")?
            .and_then(|v| v.parse::<i64>().ok())
            .unwrap_or(0))
    }

    fn merge_provenance(existing: &str, source: &str) -> String {
        let mut seen = HashSet::new();
        let mut parts = Vec::new();

        for part in existing
            .split(',')
            .map(str::trim)
            .filter(|part| !part.is_empty())
            .chain(std::iter::once(source))
        {
            let normalized = part.to_lowercase();
            if seen.insert(normalized.clone()) {
                parts.push(normalized);
            }
        }

        if parts.is_empty() {
            source.to_string()
        } else {
            parts.join(", ")
        }
    }

    fn classify_memory_transition(existing: &str, incoming: &str) -> &'static str {
        let existing_key = Self::normalize_text_key(existing);
        let incoming_key = Self::normalize_text_key(incoming);

        if existing_key == incoming_key {
            "active"
        } else if Self::content_looks_like_refinement(existing, incoming) {
            "updated"
        } else {
            "conflicted"
        }
    }

    fn normalize_canonical_key(canonical_key: Option<&str>) -> Option<String> {
        let value = canonical_key?;
        let cleaned = value
            .trim()
            .to_lowercase()
            .chars()
            .map(|ch| match ch {
                'a'..='z' | '0'..='9' | ':' | '-' => ch,
                _ => '-',
            })
            .collect::<String>();
        let cleaned = cleaned
            .split('-')
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join("-");
        if cleaned.is_empty() {
            None
        } else {
            Some(cleaned)
        }
    }

    fn row_to_memory(row: &rusqlite::Row<'_>) -> rusqlite::Result<Memory> {
        Ok(Memory {
            id: row.get(0)?,
            memory_type: row.get(1)?,
            topic: row.get(2)?,
            content: row.get(3)?,
            // cols 4-13 are canonical_key…previous_updated_at, 14 is folder_path
            canonical_key: row.get(4)?,
            source: row.get(5)?,
            created_at: row.get(6)?,
            updated_at: row.get(7)?,
            support_count: row.get(8)?,
            last_reinforced_at: row.get(9)?,
            provenance: row.get(10)?,
            review_status: row.get(11)?,
            previous_content: row.get(12)?,
            previous_updated_at: row.get(13)?,
            folder_path: row.get(14)?,
        })
    }

    fn row_to_memory_record(row: &rusqlite::Row<'_>) -> rusqlite::Result<MemoryRecord> {
        Ok(MemoryRecord {
            memory: Self::row_to_memory(row)?,
            keywords: row.get(15)?,
            archived: row.get::<_, i64>(16)? != 0,
        })
    }

    pub fn create_conversation(&self, title: &str) -> anyhow::Result<String> {
        let id = uuid::Uuid::new_v4().to_string();
        let now = Self::now();
        self.conn.execute(
            "INSERT INTO conversations (id, title, created_at, updated_at) VALUES (?1, ?2, ?3, ?3)",
            params![id, title, now],
        )?;
        Ok(id)
    }

    /// Keep a shrunk copy of an image sent in this conversation. Sending the
    /// same picture twice stores it twice, deliberately: the two chips are two
    /// separate things the user attached, and each should open its own picture.
    pub fn save_attachment_image(
        &self,
        conversation_id: &str,
        name: &str,
        mime: &str,
        bytes: &[u8],
    ) -> anyhow::Result<i64> {
        self.conn.execute(
            "INSERT INTO attachment_images (conversation_id, name, mime, bytes, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![conversation_id, name, mime, bytes, Self::now()],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    /// Keep a document's full text for this conversation. The same file sent
    /// again (same name, same text) is kept once.
    pub fn keep_attachment_text(&self, conversation_id: &str, name: &str, text: &str) -> anyhow::Result<()> {
        let exists: i64 = self.conn.query_row(
            "SELECT COUNT(*) FROM attachment_texts WHERE conversation_id = ?1 AND name = ?2 AND length(text) = ?3",
            params![conversation_id, name, text.len() as i64],
            |row| row.get(0),
        )?;
        if exists == 0 {
            self.conn.execute(
                "INSERT INTO attachment_texts (conversation_id, name, text, created_at) VALUES (?1, ?2, ?3, ?4)",
                params![conversation_id, name, text, Self::now()],
            )?;
        }
        Ok(())
    }

    /// The documents kept for a conversation, oldest first, as (name, text). Never the app's own order to write an email:
    /// kept beside their files, it came back as a document, and "can you send emails?" wrote the three old ones again.
    pub fn attachment_texts(&self, conversation_id: &str) -> anyhow::Result<Vec<(String, String)>> {
        let mut stmt = self.conn.prepare(
            "SELECT name, text FROM attachment_texts WHERE conversation_id = ?1 AND name <> ?2 ORDER BY id ASC",
        )?;
        let rows = stmt.query_map(params![conversation_id, crate::new_email::ORDER], |row| Ok((row.get(0)?, row.get(1)?)))?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    /// Every stored image for a conversation, oldest first, so the order matches
    /// the order the chips appear in the chat.
    pub fn attachment_images(&self, conversation_id: &str) -> anyhow::Result<Vec<StoredImage>> {
        let mut stmt = self.conn.prepare(
            "SELECT name, mime, bytes FROM attachment_images
             WHERE conversation_id = ?1 ORDER BY id ASC",
        )?;
        let rows = stmt.query_map(params![conversation_id], |row| {
            Ok(StoredImage {
                name: row.get(0)?,
                mime: row.get(1)?,
                bytes: row.get(2)?,
            })
        })?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    /// Remember the engine this conversation is on. None puts it back on the
    /// app-wide choice.
    pub fn conversation_title(&self, id: &str) -> anyhow::Result<Option<String>> {
        let title = self
            .conn
            .query_row("SELECT title FROM conversations WHERE id = ?1", params![id], |row| row.get(0))
            .optional()?;
        Ok(title)
    }

    pub fn set_conversation_title(&self, id: &str, title: &str) -> anyhow::Result<()> {
        self.conn.execute(
            "UPDATE conversations SET title = ?1 WHERE id = ?2",
            params![title, id],
        )?;
        Ok(())
    }

    pub fn set_conversation_model(&self, id: &str, model_id: Option<&str>) -> anyhow::Result<()> {
        self.conn.execute(
            "UPDATE conversations SET model_id = ?1 WHERE id = ?2",
            params![model_id, id],
        )?;
        Ok(())
    }

    /// The engine this conversation is on, if it has one of its own.
    pub fn conversation_model(&self, id: &str) -> anyhow::Result<Option<String>> {
        let model_id: Option<Option<String>> = self
            .conn
            .query_row(
                "SELECT model_id FROM conversations WHERE id = ?1",
                params![id],
                |row| row.get(0),
            )
            .optional()?;
        Ok(model_id.flatten().filter(|id| !id.trim().is_empty()))
    }

    pub fn set_conversation_folder(
        &self,
        id: &str,
        folder_path: Option<&str>,
    ) -> anyhow::Result<()> {
        self.conn.execute(
            "UPDATE conversations SET folder_path = ?1 WHERE id = ?2",
            params![folder_path, id],
        )?;
        Ok(())
    }

    pub fn get_conversation_folder(&self, id: &str) -> anyhow::Result<Option<String>> {
        let result = self.conn.query_row(
            "SELECT folder_path FROM conversations WHERE id = ?1",
            params![id],
            |row| row.get(0),
        );
        match result {
            Ok(v) => Ok(v),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    /// The reply being written so far, kept every second or two while it is written: if the app dies before the reply
    /// is saved (a crash, Quit, a restart for an update, a power cut), the words are not lost.
    pub fn keep_reply_draft(&self, generation: u64, conversation_id: &str, content: &str) -> anyhow::Result<()> {
        self.conn.execute(
            "INSERT OR REPLACE INTO reply_drafts (generation, conversation_id, content, updated_at) VALUES (?1, ?2, ?3, ?4)",
            params![generation as i64, conversation_id, content, Self::now()],
        )?;
        Ok(())
    }

    /// The reply was saved, or ended: its draft goes.
    pub fn drop_reply_draft(&self, generation: u64) -> anyhow::Result<()> {
        self.conn.execute("DELETE FROM reply_drafts WHERE generation = ?1", params![generation as i64])?;
        Ok(())
    }

    /// At start: a draft still here is a reply the app died writing. It is put
    /// in its chat, after the question it answers, unless that chat already
    /// has a reply there; then every draft goes. Returns how many came back.
    pub fn restore_reply_drafts(&self) -> anyhow::Result<usize> {
        let drafts: Vec<(String, String, i64)> = {
            let mut stmt = self.conn.prepare("SELECT conversation_id, content, updated_at FROM reply_drafts ORDER BY updated_at DESC, generation DESC")?;
            let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
            rows.collect::<Result<_, _>>()?
        };
        let mut restored = 0;
        let mut done: Vec<String> = Vec::new();
        for (conversation_id, content, updated_at) in drafts {
            // The newest draft of a chat only: an older one belongs to a reply
            // that was saved.
            if done.contains(&conversation_id) {
                continue;
            }
            done.push(conversation_id.clone());
            let last: Option<(String, i64)> = self
                .conn
                .query_row(
                    "SELECT role, created_at FROM messages WHERE conversation_id = ?1 ORDER BY id DESC LIMIT 1",
                    params![conversation_id],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .ok();
            let waiting = matches!(&last, Some((role, asked)) if role == "user" && *asked <= updated_at);
            if waiting && !content.trim().is_empty() {
                self.add_message(&conversation_id, "assistant", &content)?;
                restored += 1;
            }
        }
        self.conn.execute("DELETE FROM reply_drafts", [])?;
        Ok(restored)
    }

    /// A Send card shown in a chat (email or WhatsApp), kept where it appeared: `position` is how many
    /// messages were on screen before it. Kept apart from the messages so the engine's history and
    /// "the last answer" stay as they were. Hector, 23-24 Nov: nothing shown in a chat may disappear.
    pub fn save_chat_card(&self, conversation_id: &str, position: i64, content: &str) -> anyhow::Result<i64> {
        self.conn.execute(
            "INSERT INTO chat_cards (conversation_id, position, content, created_at) VALUES (?1, ?2, ?3, ?4)",
            params![conversation_id, position, content, Self::now()],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    /// The card's new state (edited text, sent, not sent).
    pub fn update_chat_card(&self, id: i64, content: &str) -> anyhow::Result<()> {
        self.conn.execute("UPDATE chat_cards SET content = ?1 WHERE id = ?2", params![content, id])?;
        Ok(())
    }

    /// Every card of a chat, in the order they were shown: (id, position, content).
    pub fn list_chat_cards(&self, conversation_id: &str) -> anyhow::Result<Vec<(i64, i64, String)>> {
        let mut statement = self.conn.prepare("SELECT id, position, content FROM chat_cards WHERE conversation_id = ?1 ORDER BY id")?;
        let rows = statement.query_map(params![conversation_id], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?;
        Ok(rows.filter_map(Result::ok).collect())
    }

    pub fn add_message(
        &self,
        conversation_id: &str,
        role: &str,
        content: &str,
    ) -> anyhow::Result<()> {
        let now = Self::now();
        self.conn.execute(
            "INSERT INTO messages (conversation_id, role, content, created_at) VALUES (?1, ?2, ?3, ?4)",
            params![conversation_id, role, content, now],
        )?;
        let message_id = self.conn.last_insert_rowid();
        self.conn.execute(
            "UPDATE conversations SET updated_at = ?1 WHERE id = ?2",
            params![now, conversation_id],
        )?;
        // Capture any artifact this reply built. Hooked HERE, not at the ~25 call
        // sites, so no path can ever forget to — every way an assistant message is
        // stored keeps its artifacts. A capture failure must never lose the message,
        // so it is logged rather than propagated.
        if role == "assistant" {
            for a in extract_artifacts_for_storage(content) {
                if let Err(e) = self.save_artifact(
                    conversation_id,
                    Some(message_id),
                    &a.kind,
                    &a.title,
                    &a.content,
                    Some(now),
                ) {
                    log::warn!("Could not store an artifact: {e}"); // no title: people name documents after their own lives
                }
            }
        }
        Ok(())
    }

    /// Stable FNV-1a over the artifact body. Identity is the CONTENT, not the row:
    /// the same page saved twice (a continuation round re-saving the message, a
    /// backfill re-run) must land on one row, not pile up duplicates in the gallery.
    fn artifact_content_hash(kind: &str, content: &str) -> String {
        let mut hash: u64 = 0xcbf29ce484222325;
        for byte in kind
            .as_bytes()
            .iter()
            .chain(b"\x00")
            .chain(content.as_bytes())
        {
            hash ^= u64::from(*byte);
            hash = hash.wrapping_mul(0x100000001b3);
        }
        format!("{hash:016x}")
    }

    /// Save an artifact, or refresh the existing row if this conversation already
    /// holds identical content. Returns the row id either way.
    ///
    /// `created_at` is when the artifact was BUILT, which is not always now: the
    /// backfill stores artifacts from old replies and must carry their original
    /// message's time, or every one of them claims to have been made the moment
    /// the sweep ran.
    pub fn save_artifact(
        &self,
        conversation_id: &str,
        message_id: Option<i64>,
        kind: &str,
        title: &str,
        content: &str,
        created_at: Option<i64>,
    ) -> anyhow::Result<i64> {
        let now = Self::now();
        let created_at = created_at.unwrap_or(now);
        let hash = Self::artifact_content_hash(kind, content);
        if let Some(id) = self
            .conn
            .query_row(
                "SELECT id FROM artifacts WHERE conversation_id = ?1 AND content_hash = ?2",
                params![conversation_id, hash],
                |row| row.get::<_, i64>(0),
            )
            .optional()?
        {
            // Same content — keep the original created_at (it is the same artifact),
            // but let a better title and a known message_id land.
            self.conn.execute(
                "UPDATE artifacts
                 SET title = ?1, updated_at = ?2, message_id = COALESCE(?3, message_id)
                 WHERE id = ?4",
                params![title, now, message_id, id],
            )?;
            return Ok(id);
        }
        self.conn.execute(
            "INSERT INTO artifacts
                 (conversation_id, message_id, kind, title, content, content_hash, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![conversation_id, message_id, kind, title, content, hash, created_at, now],
        )?;
        // Only a genuinely new artifact. The dedup path above is the same one
        // again and would just be noise. The TITLE is not recorded: people name
        // documents after their own lives.
        crate::commands::log_activity(
            "artifact",
            format!("built a {kind} of {} chars", content.chars().count()),
        );
        Ok(self.conn.last_insert_rowid())
    }

    fn artifact_from_row(row: &rusqlite::Row) -> rusqlite::Result<Artifact> {
        Ok(Artifact {
            id: row.get(0)?,
            conversation_id: row.get(1)?,
            message_id: row.get(2)?,
            kind: row.get(3)?,
            title: row.get(4)?,
            content: row.get(5)?,
            created_at: row.get(6)?,
            updated_at: row.get(7)?,
            previous_content: row.get(8)?,
        })
    }

    const ARTIFACT_COLUMNS: &'static str =
        "id, conversation_id, message_id, kind, title, content, created_at, updated_at, \
         previous_content";

    /// The gallery: everything the user has built, newest first.
    pub fn list_artifacts(&self, limit: usize) -> anyhow::Result<Vec<Artifact>> {
        let sql = format!(
            "SELECT {} FROM artifacts ORDER BY created_at DESC, id DESC LIMIT ?1",
            Self::ARTIFACT_COLUMNS
        );
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map(params![limit as i64], Self::artifact_from_row)?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    pub fn list_artifacts_for_conversation(
        &self,
        conversation_id: &str,
    ) -> anyhow::Result<Vec<Artifact>> {
        let sql = format!(
            "SELECT {} FROM artifacts WHERE conversation_id = ?1 ORDER BY created_at ASC, id ASC",
            Self::ARTIFACT_COLUMNS
        );
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map(params![conversation_id], Self::artifact_from_row)?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    /// Move an artifact forward: the current version becomes the one step back,
    /// and the new content takes its place. The chat stores the same content a
    /// moment later, and `save_artifact` matches it by hash, so this stays one
    /// artifact rather than becoming two.
    pub fn apply_artifact_update(&self, id: i64, content: &str) -> anyhow::Result<()> {
        let kind: String = self.conn.query_row(
            "SELECT kind FROM artifacts WHERE id = ?1",
            params![id],
            |row| row.get(0),
        )?;
        let hash = Self::artifact_content_hash(&kind, content);
        self.conn.execute(
            "UPDATE artifacts
             SET previous_content = content, content = ?1, content_hash = ?2, updated_at = ?3
             WHERE id = ?4",
            params![content, hash, Self::now(), id],
        )?;
        Ok(())
    }

    /// Put an artifact back to the version before its last change. The two swap, so
    /// undoing an undo is just undoing again. False when there is nothing to go back
    /// to.
    pub fn undo_artifact(&self, id: i64) -> anyhow::Result<bool> {
        let row: Option<(String, String, Option<String>)> = self
            .conn
            .query_row(
                "SELECT kind, content, previous_content FROM artifacts WHERE id = ?1",
                params![id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .optional()?;
        let Some((kind, content, Some(previous))) = row else {
            return Ok(false);
        };
        let hash = Self::artifact_content_hash(&kind, &previous);
        self.conn.execute(
            "UPDATE artifacts
             SET content = ?1, previous_content = ?2, content_hash = ?3, updated_at = ?4
             WHERE id = ?5",
            params![previous, content, hash, Self::now(), id],
        )?;
        Ok(true)
    }

    pub fn get_artifact(&self, id: i64) -> anyhow::Result<Option<Artifact>> {
        let sql = format!(
            "SELECT {} FROM artifacts WHERE id = ?1",
            Self::ARTIFACT_COLUMNS
        );
        Ok(self
            .conn
            .query_row(&sql, params![id], Self::artifact_from_row)
            .optional()?)
    }

    pub fn delete_artifact(&self, id: i64) -> anyhow::Result<()> {
        self.conn
            .execute("DELETE FROM artifacts WHERE id = ?1", params![id])?;
        Ok(())
    }

    /// Rename an artifact. The title is the user's handle on the thing, so it is
    /// theirs to set — a blank one would leave an unfindable row, so it is refused.
    pub fn rename_artifact(&self, id: i64, title: &str) -> anyhow::Result<()> {
        let title = title.trim();
        if title.is_empty() {
            anyhow::bail!("An artifact needs a name.");
        }
        self.conn.execute(
            "UPDATE artifacts SET title = ?1, updated_at = ?2 WHERE id = ?3",
            params![title, Self::now(), id],
        )?;
        Ok(())
    }

    pub fn count_artifacts(&self) -> anyhow::Result<i64> {
        Ok(self
            .conn
            .query_row("SELECT COUNT(*) FROM artifacts", [], |r| r.get(0))?)
    }

    /// An early backfill stamped every artifact with the time the sweep ran, so a
    /// whole gallery of work claimed to have been made in the same minute. Put each
    /// row's real time back from the message that produced it. Idempotent: rows
    /// already agreeing with their message aren't touched, so this settles to a
    /// no-op once healthy.
    fn repair_artifact_created_at(&self) -> anyhow::Result<usize> {
        let fixed = self.conn.execute(
            "UPDATE artifacts
             SET created_at = (SELECT m.created_at FROM messages m WHERE m.id = artifacts.message_id)
             WHERE message_id IS NOT NULL
               AND EXISTS (
                   SELECT 1 FROM messages m
                   WHERE m.id = artifacts.message_id AND m.created_at <> artifacts.created_at
               )",
            [],
        )?;
        if fixed > 0 {
            log::info!("Repaired the build time of {fixed} artifact(s)");
        }
        Ok(fixed)
    }

    /// One-time sweep of assistant messages written before artifacts had a table,
    /// so everything already built shows up in the gallery instead of only new work.
    /// Safe to re-run: save_artifact dedupes on content, so a second pass is a no-op.
    fn backfill_artifacts(&self) -> anyhow::Result<usize> {
        // Cheap guard: only sweep when the table is empty. Once anything is stored
        // (or the sweep found nothing to store) this costs a single COUNT.
        if self.count_artifacts()? > 0 {
            return Ok(0);
        }
        let mut stmt = self.conn.prepare(
            "SELECT id, conversation_id, content, created_at FROM messages
             WHERE role = 'assistant'
               AND (content LIKE '%<greencube_webpage%' OR content LIKE '%<greencube_artifact%')
             ORDER BY id ASC",
        )?;
        let rows: Vec<(i64, String, String, i64)> = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let mut stored = 0usize;
        for (message_id, conversation_id, content, message_created_at) in rows {
            for a in extract_artifacts_for_storage(&content) {
                match self.save_artifact(
                    &conversation_id,
                    Some(message_id),
                    &a.kind,
                    &a.title,
                    &a.content,
                    // When it was actually built, not when the sweep ran.
                    Some(message_created_at),
                ) {
                    Ok(_) => stored += 1,
                    Err(e) => log::warn!("Backfill skipped an artifact: {e}"), // no title, see above
                }
            }
        }
        if stored > 0 {
            log::info!("Backfilled {stored} artifact(s) from existing conversations");
        }
        Ok(stored)
    }

    pub fn list_conversations(&self) -> anyhow::Result<Vec<ConversationSummary>> {
        let mut stmt = self.conn.prepare(
            "SELECT
                 c.id,
                 c.title,
                 c.updated_at,
                 COALESCE(
                     (
                         SELECT substr(
                             replace(replace(m.content, char(10), ' '), char(13), ' '),
                             1,
                             220
                         )
                         FROM messages m
                         WHERE m.conversation_id = c.id
                         ORDER BY m.id DESC
                         LIMIT 1
                     ),
                     ''
                 ) AS snippet,
                 c.folder_path
             FROM conversations c
             ORDER BY c.updated_at DESC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(ConversationSummary {
                id: row.get(0)?,
                title: row.get(1)?,
                updated_at: row.get(2)?,
                snippet: row.get(3)?,
                folder_path: row.get(4)?,
            })
        })?;
        rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
    }

    pub fn search_conversations(
        &self,
        query: &str,
        limit: usize,
    ) -> anyhow::Result<Vec<ConversationSearchResult>> {
        let normalized = Self::normalize_text(query).to_lowercase();
        if normalized.is_empty() {
            return Ok(Vec::new());
        }

        let like = format!("%{normalized}%");
        let mut stmt = self.conn.prepare(
            "SELECT
                 c.id,
                 c.title,
                 c.updated_at,
                 COALESCE(
                     (
                         SELECT substr(
                             replace(replace(m2.content, char(10), ' '), char(13), ' '),
                             1,
                             220
                         )
                         FROM messages m2
                         WHERE m2.conversation_id = c.id
                           AND lower(m2.content) LIKE ?1
                         ORDER BY m2.id DESC
                         LIMIT 1
                     ),
                     (
                         SELECT substr(
                             replace(replace(m3.content, char(10), ' '), char(13), ' '),
                             1,
                             220
                         )
                         FROM messages m3
                         WHERE m3.conversation_id = c.id
                         ORDER BY m3.id DESC
                         LIMIT 1
                     ),
                     ''
                 ) AS snippet
             FROM conversations c
             WHERE lower(c.title) LIKE ?1
                OR EXISTS (
                    SELECT 1
                    FROM messages m
                    WHERE m.conversation_id = c.id
                      AND lower(m.content) LIKE ?1
                )
             ORDER BY c.updated_at DESC
             LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![like, limit as i64], |row| {
            Ok(ConversationSearchResult {
                id: row.get(0)?,
                title: row.get(1)?,
                updated_at: row.get(2)?,
                snippet: row.get(3)?,
            })
        })?;
        rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
    }

    /// Edit a sent message: removes the person's `user_turn`-th message (0 =
    /// their first) and everything after it, and forgets the summary of older
    /// turns, which may describe what was removed. The edited text is then
    /// sent as a new message. Returns how many messages were removed.
    pub fn remove_from_user_turn(&self, conversation_id: &str, user_turn: usize) -> anyhow::Result<usize> {
        let from: Option<(i64, i64)> = self
            .conn
            .query_row(
                "SELECT id, created_at FROM messages WHERE conversation_id = ?1 AND role = 'user'
                 ORDER BY created_at ASC, id ASC LIMIT 1 OFFSET ?2",
                params![conversation_id, user_turn as i64],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        let Some((id, created_at)) = from else {
            return Ok(0);
        };
        let removed = self.conn.execute(
            "DELETE FROM messages WHERE conversation_id = ?1 AND (created_at > ?2 OR (created_at = ?2 AND id >= ?3))",
            params![conversation_id, created_at, id],
        )?;
        self.conn.execute(
            "DELETE FROM conversation_summaries WHERE conversation_id = ?1",
            params![conversation_id],
        )?;
        Ok(removed)
    }

    pub fn load_messages(&self, conversation_id: &str) -> anyhow::Result<Vec<StoredMessage>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, role, content FROM messages WHERE conversation_id = ?1 ORDER BY created_at ASC",
        )?;
        let rows = stmt.query_map(params![conversation_id], |row| {
            Ok(StoredMessage {
                id: row.get(0)?,
                role: row.get(1)?,
                content: row.get(2)?,
            })
        })?;
        rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
    }

    pub fn load_first_messages(
        &self,
        conversation_id: &str,
        limit: usize,
    ) -> anyhow::Result<Vec<StoredMessage>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, role, content FROM messages WHERE conversation_id = ?1 ORDER BY id ASC LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![conversation_id, limit as i64], |row| {
            Ok(StoredMessage {
                id: row.get(0)?,
                role: row.get(1)?,
                content: row.get(2)?,
            })
        })?;
        rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
    }

    pub fn load_recent_messages(
        &self,
        conversation_id: &str,
        limit: usize,
    ) -> anyhow::Result<Vec<StoredMessage>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, role, content
             FROM (
                 SELECT id, role, content
                 FROM messages
                 WHERE conversation_id = ?1
                 ORDER BY id DESC
                 LIMIT ?2
             )
             ORDER BY id ASC",
        )?;
        let rows = stmt.query_map(params![conversation_id, limit as i64], |row| {
            Ok(StoredMessage {
                id: row.get(0)?,
                role: row.get(1)?,
                content: row.get(2)?,
            })
        })?;
        rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
    }

    pub fn load_messages_after_id(
        &self,
        conversation_id: &str,
        after_id: i64,
    ) -> anyhow::Result<Vec<StoredMessage>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, role, content
             FROM messages
             WHERE conversation_id = ?1 AND id > ?2
             ORDER BY id ASC",
        )?;
        let rows = stmt.query_map(params![conversation_id, after_id], |row| {
            Ok(StoredMessage {
                id: row.get(0)?,
                role: row.get(1)?,
                content: row.get(2)?,
            })
        })?;
        rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
    }

    pub fn delete_conversation(&self, id: &str) -> anyhow::Result<()> {
        self.conn
            .execute("DELETE FROM conversations WHERE id = ?1", params![id])?;
        Ok(())
    }

    pub fn delete_all_conversations(&self) -> anyhow::Result<()> {
        self.conn.execute("DELETE FROM conversations", [])?;
        Ok(())
    }

    pub fn get_conversation_summary(
        &self,
        conversation_id: &str,
    ) -> anyhow::Result<Option<ConversationContextSummary>> {
        let mut stmt = self.conn.prepare(
            "SELECT summary, summarized_through_message_id, updated_at
             FROM conversation_summaries
             WHERE conversation_id = ?1",
        )?;
        let mut rows = stmt.query(params![conversation_id])?;
        if let Some(row) = rows.next()? {
            Ok(Some(ConversationContextSummary {
                summary: row.get(0)?,
                summarized_through_message_id: row.get(1)?,
                updated_at: row.get(2)?,
            }))
        } else {
            Ok(None)
        }
    }

    pub fn upsert_conversation_summary(
        &self,
        conversation_id: &str,
        summary: &str,
        summarized_through_message_id: i64,
    ) -> anyhow::Result<()> {
        let now = Self::now();
        self.conn.execute(
            "INSERT INTO conversation_summaries (
                 conversation_id,
                 summary,
                 summarized_through_message_id,
                 updated_at
             )
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(conversation_id) DO UPDATE SET
                 summary = excluded.summary,
                 summarized_through_message_id = excluded.summarized_through_message_id,
                 updated_at = excluded.updated_at",
            params![conversation_id, summary, summarized_through_message_id, now],
        )?;
        Ok(())
    }

    /// Saved notes that may say what the person likes to be called ("call me
    /// twin", "llámame Héctor"), newest first. A cheap first sieve; the chat
    /// reads the name out of them.
    pub fn address_notes(&self) -> anyhow::Result<Vec<String>> {
        let mut stmt = self.conn.prepare(
            "SELECT content FROM memories
             WHERE (archived IS NULL OR archived = 0)
               AND (lower(content) LIKE '%call me%' OR lower(content) LIKE '%llámame%'
                    OR lower(content) LIKE '%llamame%' OR lower(content) LIKE '%go by%'
                    OR lower(content) LIKE '%nickname%' OR lower(content) LIKE '%apodo%'
                    OR lower(content) LIKE '%to be called%' OR lower(content) LIKE '%llamen%'
                    OR lower(content) LIKE '%llamemos%')
             ORDER BY updated_at DESC, id DESC
             LIMIT 20",
        )?;
        let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
        rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
    }

    pub fn list_memories(&self) -> anyhow::Result<Vec<Memory>> {
        // Never surface a memory whose event has passed (the app may have been
        // open across the expiry moment). Cheap; ignore failure.
        let _ = self.purge_expired_memories();
        let mut stmt = self
            .conn
            .prepare(
                "SELECT id, memory_type, topic, content, canonical_key, source, created_at, updated_at,
                        support_count, last_reinforced_at, provenance, review_status, previous_content, previous_updated_at,
                        folder_path
                 FROM memories
                 ORDER BY updated_at DESC, created_at DESC, id DESC",
            )?;
        let rows = stmt.query_map([], Self::row_to_memory)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
    }

    fn list_memory_records(&self) -> anyhow::Result<Vec<MemoryRecord>> {
        let mut stmt = self.conn.prepare(
            "SELECT
                 id,
                 memory_type,
                 topic,
                 content,
                 canonical_key,
                 source,
                 created_at,
                 updated_at,
                 support_count,
                 last_reinforced_at,
                 provenance,
                 review_status,
                 previous_content,
                 previous_updated_at,
                 folder_path,
                 keywords,
                 archived
             FROM memories
             ORDER BY updated_at DESC, created_at DESC, id DESC",
        )?;
        let rows = stmt.query_map([], Self::row_to_memory_record)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
    }

    fn list_memory_records_for_prompt_scoped(
        &self,
        limit: usize,
        include_local: bool,
    ) -> anyhow::Result<Vec<MemoryRecord>> {
        let scope_filter = Self::memory_scope_filter(include_local);
        let mut stmt = self.conn.prepare(&format!(
            "SELECT
                 id,
                 memory_type,
                 topic,
                 content,
                 canonical_key,
                 source,
                 created_at,
                 updated_at,
                 support_count,
                 last_reinforced_at,
                 provenance,
                 review_status,
                 previous_content,
                 previous_updated_at,
                 folder_path,
                 keywords,
                 archived
             FROM memories
             WHERE archived = 0 AND {scope_filter}
             ORDER BY CASE WHEN source = 'manual' THEN 0 ELSE 1 END,
                      CASE WHEN memory_type = 'detail' THEN 1 ELSE 0 END,
                      updated_at DESC,
                      created_at DESC,
                      id DESC
             LIMIT ?1"
        ))?;
        let rows = stmt.query_map(params![limit as i64], Self::row_to_memory_record)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
    }

    fn memory_retrieval_score(
        &self,
        query: &str,
        query_terms: &HashSet<String>,
        record: &MemoryRecord,
    ) -> i64 {
        let query_lower = crate::text_safe::lower(&query);
        let topic_lower = crate::text_safe::lower(&record.memory.topic);
        let content_lower = crate::text_safe::lower(&record.memory.content);
        let keywords_lower = crate::text_safe::lower(&record.keywords);
        let canonical_lower = record
            .memory
            .canonical_key
            .as_deref()
            .unwrap_or_default()
            .to_lowercase();

        let topic_overlap = Self::token_overlap_count(query_terms, &record.memory.topic) as i64;
        let content_overlap = Self::token_overlap_count(query_terms, &record.memory.content) as i64;
        let keyword_overlap = Self::token_overlap_count(query_terms, &record.keywords) as i64;
        let canonical_overlap = Self::token_overlap_count(query_terms, &canonical_lower) as i64;
        let total_overlap = topic_overlap + content_overlap + keyword_overlap + canonical_overlap;

        let mut score = topic_overlap * 18
            + keyword_overlap * 15
            + canonical_overlap * 12
            + content_overlap * 8;

        if !query_lower.is_empty()
            && (topic_lower.contains(&query_lower)
                || content_lower.contains(&query_lower)
                || keywords_lower.contains(&query_lower))
        {
            score += 28;
        }

        if record.memory.source == "manual" {
            score += 10;
        }

        if record.memory.memory_type == "detail" && Self::is_detail_callback_query(&query_lower) {
            score += 18;
        }

        if record.memory.memory_type == "detail" && Self::is_old_memory_query(&query_lower) {
            score += 10;
        }

        if !record.archived {
            score += 6;
        } else {
            score -= if total_overlap >= 4 { 4 } else { 16 };
        }

        if !Self::is_old_memory_query(&query_lower) {
            let age_seconds = Self::now().saturating_sub(record.memory.updated_at);
            if age_seconds <= 60 * 60 * 24 * 7 {
                score += 6;
            } else if age_seconds <= 60 * 60 * 24 * 30 {
                score += 3;
            }
        }

        score
    }

    pub fn list_memories_for_prompt(&self, limit: usize) -> anyhow::Result<Vec<Memory>> {
        self.list_memories_for_prompt_scoped(limit, false)
    }

    pub fn list_memories_for_prompt_scoped(
        &self,
        limit: usize,
        include_local: bool,
    ) -> anyhow::Result<Vec<Memory>> {
        Ok(self
            .list_memory_records_for_prompt_scoped(limit, include_local)?
            .into_iter()
            .map(|record| record.memory)
            .collect())
    }

    fn search_memory_records_for_prompt_scoped(
        &self,
        query: &str,
        candidate_limit: usize,
        include_local: bool,
    ) -> anyhow::Result<Vec<MemoryRecord>> {
        let Some(match_query) = Self::build_memory_match_query(query) else {
            return self.list_memory_records_for_prompt_scoped(candidate_limit, include_local);
        };
        let scope_filter = Self::memory_scope_filter(include_local);

        let query_lower = crate::text_safe::lower(query);
        let include_archived =
            Self::is_old_memory_query(&query_lower) || Self::is_detail_callback_query(&query_lower);
        let archived_filter = if include_archived {
            ""
        } else {
            "AND m.archived = 0"
        };

        let mut stmt = self.conn.prepare(&format!(
            "SELECT
                 m.id,
                 m.memory_type,
                 m.topic,
                 m.content,
                 m.canonical_key,
                 m.source,
                 m.created_at,
                 m.updated_at
                 ,m.support_count,
                 m.last_reinforced_at,
                 m.provenance,
                 m.review_status,
                 m.previous_content,
                 m.previous_updated_at,
                 m.folder_path
                 ,m.keywords,
                 m.archived
             FROM memories_fts
             JOIN memories m ON m.id = memories_fts.memory_id
             WHERE memories_fts MATCH ?1
               AND m.{scope_filter}
               {archived_filter}
             ORDER BY
                 CASE WHEN m.source = 'manual' THEN 0 ELSE 1 END,
                 m.archived ASC,
                 bm25(memories_fts),
                 CASE WHEN m.memory_type = 'detail' THEN 1 ELSE 0 END,
                 m.updated_at DESC,
                 m.id DESC
             LIMIT ?2"
        ))?;
        let rows = stmt.query_map(
            params![match_query, candidate_limit as i64],
            Self::row_to_memory_record,
        )?;
        let records = rows.collect::<Result<Vec<_>, _>>()?;

        if records.is_empty() {
            self.list_memory_records_for_prompt_scoped(candidate_limit, include_local)
        } else {
            Ok(records)
        }
    }

    pub fn search_memories_for_prompt(
        &self,
        query: &str,
        limit: usize,
    ) -> anyhow::Result<Vec<Memory>> {
        self.search_memories_for_prompt_scoped(query, limit, false)
    }

    pub fn search_memories_for_prompt_scoped(
        &self,
        query: &str,
        limit: usize,
        include_local: bool,
    ) -> anyhow::Result<Vec<Memory>> {
        // Expired dated memories must never reach the prompt.
        let _ = self.purge_expired_memories();
        let candidate_limit = limit
            .saturating_mul(MEMORY_RETRIEVAL_CANDIDATE_LIMIT_MULTIPLIER)
            .max(limit)
            .max(24);
        let query_terms = Self::tokenize_set(query);
        let mut candidates =
            self.search_memory_records_for_prompt_scoped(query, candidate_limit, include_local)?;

        // Always seed with the user's curated manual memories so an FTS flood of
        // automatic rows can't starve them — they compete on score (manual +10)
        // and win queries like "what do you know about me?" that match nothing.
        let seen_ids: HashSet<i64> = candidates.iter().map(|r| r.memory.id).collect();
        for record in self.manual_memory_records_scoped(limit, include_local)? {
            if !seen_ids.contains(&record.memory.id) {
                candidates.push(record);
            }
        }

        // Score every candidate ONCE, then sort. Scoring inside the comparator ran
        // it O(n log n) times instead of n — and each call re-lowercases the whole
        // query (which can be the user's entire message) and re-tokenizes every
        // field of the record. The score is a pure function of (query, record), so
        // all that repeat work was identical. This runs on the critical path of
        // every single message, before the model is even asked.
        let mut scored: Vec<(i64, MemoryRecord)> = candidates
            .into_iter()
            .map(|record| {
                let score = self.memory_retrieval_score(query, &query_terms, &record);
                (score, record)
            })
            .collect();
        scored.sort_by(|(left_score, left), (right_score, right)| {
            right_score
                .cmp(left_score)
                .then_with(|| right.memory.updated_at.cmp(&left.memory.updated_at))
                .then_with(|| right.memory.id.cmp(&left.memory.id))
        });

        let mut seen = HashSet::new();
        let mut selected = Vec::new();
        let query_lower = crate::text_safe::lower(query);
        let include_archived =
            Self::is_old_memory_query(&query_lower) || Self::is_detail_callback_query(&query_lower);

        for (score, record) in scored {
            if record.archived && !include_archived {
                continue;
            }
            if record.memory.source != "manual" && score <= 0 && !query_terms.is_empty() {
                continue;
            }
            if seen.insert(record.memory.id) {
                selected.push(record.memory);
            }
            if selected.len() >= limit {
                break;
            }
        }

        // Only pad remaining slots with the user's explicit manual memories — never
        // backfill unrelated automatic or Obsidian memories into an unrelated chat.
        if selected.len() < limit {
            for record in self.manual_memory_records_scoped(limit, include_local)? {
                if seen.insert(record.memory.id) {
                    selected.push(record.memory);
                }
                if selected.len() >= limit {
                    break;
                }
            }
        }

        Ok(selected)
    }

    fn refresh_memory_metadata(&self) -> anyhow::Result<()> {
        for record in self.list_memory_records()? {
            let expected_keywords = Self::keyword_string_from_parts(
                &record.memory.memory_type,
                &record.memory.topic,
                &record.memory.content,
                record.memory.canonical_key.as_deref(),
            );

            if record.keywords != expected_keywords {
                self.conn.execute(
                    "UPDATE memories
                     SET keywords = ?1
                     WHERE id = ?2",
                    params![expected_keywords, record.memory.id],
                )?;
            }
        }

        Ok(())
    }

    fn refresh_memory_archive_state(&self) -> anyhow::Result<()> {
        let recent_cutoff = Self::now().saturating_sub(ARCHIVE_PROTECT_RECENT_SECONDS);
        let mut active_automatic = 0usize;
        let mut active_details = 0usize;

        for record in self.list_memory_records()? {
            let is_manual = record.memory.source == "manual";
            let is_detail = record.memory.memory_type == "detail";
            let is_recent = record.memory.updated_at >= recent_cutoff;

            let should_archive = if is_manual {
                false
            } else if is_recent {
                false
            } else {
                active_automatic >= ACTIVE_AUTOMATIC_MEMORY_LIMIT
                    || (is_detail && active_details >= ACTIVE_DETAIL_MEMORY_LIMIT)
            };

            if !should_archive && !is_manual {
                active_automatic += 1;
                if is_detail {
                    active_details += 1;
                }
            }

            if record.archived != should_archive {
                self.conn.execute(
                    "UPDATE memories
                     SET archived = ?1
                     WHERE id = ?2",
                    params![if should_archive { 1 } else { 0 }, record.memory.id],
                )?;
            }
        }

        Ok(())
    }

    pub fn save_memory(
        &self,
        memory_type: &str,
        topic: &str,
        content: &str,
        canonical_key: Option<&str>,
        source: &str,
    ) -> anyhow::Result<Memory> {
        self.save_memory_scoped(memory_type, topic, content, canonical_key, source, "online")
    }

    // ── Time-based expiry ─────────────────────────────────────────────────────
    // A memory about a dated one-off event goes stale once the event is past. The
    // date math is hand-rolled (no chrono in the tree): Howard Hinnant's civil ↔
    // days-from-epoch algorithm, exact and dependency-free.

    const SECS_PER_DAY: i64 = 86_400;

    fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
        let y = if m <= 2 { y - 1 } else { y };
        let era = (if y >= 0 { y } else { y - 399 }) / 400;
        let yoe = y - era * 400;
        let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        era * 146097 + doe - 719468
    }

    fn civil_from_days(z: i64) -> (i64, i64, i64) {
        let z = z + 719468;
        let era = (if z >= 0 { z } else { z - 146096 }) / 146097;
        let doe = z - era * 146097;
        let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
        let y = yoe + era * 400;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let d = doy - (153 * mp + 2) / 5 + 1;
        let m = if mp < 10 { mp + 3 } else { mp - 9 };
        (if m <= 2 { y + 1 } else { y }, m, d)
    }

    /// Leading digits of a token → number ("20th" → 20, "3rd" → 3).
    fn leading_num(tok: &str) -> Option<i64> {
        let digits: String = tok.chars().take_while(|c| c.is_ascii_digit()).collect();
        digits.parse().ok()
    }

    fn find_iso_date(toks: &[&str]) -> Option<i64> {
        for t in toks {
            let parts: Vec<&str> = t.split('-').collect();
            if parts.len() == 3 {
                if let (Ok(y), Ok(m), Ok(d)) = (
                    parts[0].parse::<i64>(),
                    parts[1].parse::<i64>(),
                    parts[2].parse::<i64>(),
                ) {
                    if (1970..=2100).contains(&y) && (1..=12).contains(&m) && (1..=31).contains(&d)
                    {
                        return Some(Self::days_from_civil(y, m, d) * Self::SECS_PER_DAY);
                    }
                }
            }
        }
        None
    }

    fn find_month_day(toks: &[&str], created_at: i64) -> Option<i64> {
        const MONTHS: [&str; 12] = [
            "january",
            "february",
            "march",
            "april",
            "may",
            "june",
            "july",
            "august",
            "september",
            "october",
            "november",
            "december",
        ];
        // Spanish, accents already folded ("20 de agosto").
        const MESES: [&str; 12] = [
            "enero", "febrero", "marzo", "abril", "mayo", "junio", "julio", "agosto", "septiembre", "octubre",
            "noviembre", "diciembre",
        ];
        let (cy, cm, cd) = Self::civil_from_days(created_at.div_euclid(Self::SECS_PER_DAY));
        for (i, tok) in toks.iter().enumerate() {
            let month = MONTHS
                .iter()
                .position(|mn| *tok == *mn || (tok.len() >= 3 && mn.starts_with(tok)))
                .or_else(|| MESES.iter().position(|mes| *tok == *mes));
            let Some(month) = month.map(|p| p as i64 + 1) else {
                continue;
            };
            // A day number must be right beside the month, else "I may call" etc.
            // would false-trigger. Look only at the immediate neighbours.
            let mut day = None;
            // "20 de agosto": the day sits two back, across the "de".
            let across_de = i >= 2 && toks[i - 1] == "de";
            for off in [-1i64, 1, 2].into_iter().chain(across_de.then_some(-2)) {
                let idx = i as i64 + off;
                if idx < 0 {
                    continue;
                }
                if let Some(v) = toks.get(idx as usize).and_then(|t| Self::leading_num(t)) {
                    if (1..=31).contains(&v) {
                        day = Some(v);
                        break;
                    }
                }
            }
            let Some(day) = day else { continue };
            // Explicit 4-digit year nearby, else the nearest future occurrence.
            let year = (-1i64..=3)
                .filter_map(|off| {
                    let idx = i as i64 + off;
                    if idx < 0 {
                        return None;
                    }
                    toks.get(idx as usize)
                        .and_then(|t| (t.len() == 4).then(|| Self::leading_num(t)).flatten())
                })
                .find(|y| (2020..=2100).contains(y))
                .unwrap_or(if (month, day) < (cm, cd) { cy + 1 } else { cy });
            return Some(Self::days_from_civil(year, month, day) * Self::SECS_PER_DAY);
        }
        None
    }

    /// "exam on Thursday" — the commonest way anyone dates anything, and the one
    /// shape this was missing. Everything else here needs a number ("in 3 days",
    /// "13 August") or a fixed word ("tomorrow"); a bare weekday matched nothing,
    /// so those memories never expired and kept being asserted as fact.
    ///
    /// Resolves to the NEXT occurrence on or after the day the memory was saved,
    /// so "Thursday" said on Thursday means today. Deliberately no special case
    /// for "next Thursday": it means this-coming to some people and the-one-after
    /// to others, and guessing a week late leaves a stale fact standing — the
    /// exact failure this exists to stop.
    fn find_weekday(toks: &[&str], created_at: i64) -> Option<i64> {
        // Monday = 0. 1970-01-01 was a Thursday, hence the +3.
        const WEEKDAYS: [&str; 7] = [
            "monday",
            "tuesday",
            "wednesday",
            "thursday",
            "friday",
            "saturday",
            "sunday",
        ];
        let target = toks.iter().find_map(|tok| {
            WEEKDAYS.iter().position(|day| {
                *tok == *day
                    // "thurs", "tues", "weds" — but never a 1-2 letter fragment.
                    || (tok.len() >= 3 && day.starts_with(*tok))
                    // "thu", "tue" style three-letter abbreviations with a suffix.
                    || (tok.len() >= 3 && tok.starts_with(&day[..3]) && tok.len() <= day.len())
            })
        });
        // Spanish, only after a word that makes it one day ("el jueves", "este
        // sábado", "el próximo viernes"): "los jueves" is every Thursday, and
        // "Domingo" is also a surname.
        const DIAS: [&str; 7] = ["lunes", "martes", "miercoles", "jueves", "viernes", "sabado", "domingo"];
        const ONE_DAY: [&str; 5] = ["el", "este", "proximo", "para", "hasta"];
        let target = target.or_else(|| {
            toks.windows(2).find_map(|pair| {
                ONE_DAY.contains(&pair[0]).then(|| DIAS.iter().position(|dia| pair[1] == *dia)).flatten()
            })
        })? as i64;

        let created_day = created_at.div_euclid(Self::SECS_PER_DAY);
        let current = (created_day + 3).rem_euclid(7);
        let delta = (target - current).rem_euclid(7);
        // Start of the day AFTER the event: the memory stays useful all through
        // the day itself, and is gone the next morning.
        Some((created_day + delta + 1) * Self::SECS_PER_DAY)
    }

    /// "in 3 days", and in Spanish "en 3 días" / "dentro de 3 días".
    fn find_in_n(toks: &[&str], units: &[&str]) -> Option<i64> {
        for i in 0..toks.len() {
            if matches!(toks[i], "in" | "en") || (toks[i] == "de" && i > 0 && toks[i - 1] == "dentro") {
                if let (Some(nt), Some(ut)) = (toks.get(i + 1), toks.get(i + 2)) {
                    if let Some(n) = Self::leading_num(nt) {
                        if units.iter().any(|unit| ut.starts_with(unit)) && (1..=60).contains(&n) {
                            return Some(n);
                        }
                    }
                }
            }
        }
        None
    }

    /// Lower case with Spanish accents folded, so "miércoles" is one word and
    /// "mañana" reads the same however it was typed.
    fn folded(content: &str) -> String {
        content
            .to_lowercase()
            .chars()
            .map(|c| match c {
                'á' | 'à' | 'ä' => 'a',
                'é' | 'è' => 'e',
                'í' => 'i',
                'ó' => 'o',
                'ú' | 'ü' => 'u',
                'ñ' => 'n',
                other => other,
            })
            .collect()
    }

    /// The epoch second after which a memory should be deleted, or None if it has
    /// no clear one-time date (which must live forever). Conservative: only fires
    /// on an unambiguous date, never on recurring events. Keeps a 2-day grace tail
    /// so a timezone or "tomorrow" fuzziness can't delete it a day early.
    /// Expiry for a memory's one-time event, or None if it has no date / is
    /// recurring / describes something already past.
    ///
    /// A date that had ALREADY passed when the memory was written describes
    /// history ("graduated on 2020-06-15"), not a pending event, so it must never
    /// auto-delete — otherwise stamping old rows would quietly destroy durable
    /// facts. Only events still ahead of the memory get an expiry.
    fn compute_memory_expiry(content: &str, created_at: i64) -> Option<i64> {
        let expiry = Self::compute_memory_expiry_raw(content, created_at)?;
        (expiry > created_at).then_some(expiry)
    }

    fn compute_memory_expiry_raw(content: &str, created_at: i64) -> Option<i64> {
        // Spanish read too: memories keep the person's own words for the day.
        let lower = Self::folded(content);
        for recurring in [
            "birthday",
            "anniversary",
            "every ",
            "each ",
            "weekly",
            "monthly",
            "yearly",
            "annual",
            "cumpleanos",
            "aniversario",
            "cada ",
            "todos los ",
            "todas las ",
            "semanal",
            "mensual",
            "anual",
        ] {
            if lower.contains(recurring) {
                return None;
            }
        }
        let grace = 2 * Self::SECS_PER_DAY;
        let toks: Vec<&str> = lower
            .split(|c: char| !(c.is_ascii_alphanumeric() || c == '-'))
            .filter(|t| !t.is_empty())
            .collect();

        if let Some(ep) = Self::find_iso_date(&toks) {
            return Some(ep + grace);
        }
        if let Some(ep) = Self::find_month_day(&toks, created_at) {
            return Some(ep + grace);
        }
        let day = Self::SECS_PER_DAY;
        if let Some(n) = Self::find_in_n(&toks, &["day", "dia"]) {
            return Some(created_at + (n + 1) * day);
        }
        if let Some(n) = Self::find_in_n(&toks, &["week", "semana"]) {
            return Some(created_at + (n * 7 + 1) * day);
        }
        if lower.contains("tomorrow") {
            return Some(created_at + 2 * day);
        }
        // "mañana" is tomorrow, except as the morning: "esta mañana", "por la
        // mañana". "Pasado mañana" is the day after.
        if let Some(at) = toks.iter().position(|t| *t == "manana") {
            match at.checked_sub(1).map(|i| toks[i]) {
                Some("pasado") => return Some(created_at + 3 * day),
                Some("la" | "las" | "esta" | "por" | "de" | "cada") => {}
                _ => return Some(created_at + 2 * day),
            }
        }
        // After the explicit forms above (an ISO date or "13 August" is more
        // precise than a weekday name) and before the vaguer ones below.
        if let Some(ep) = Self::find_weekday(&toks, created_at) {
            return Some(ep);
        }
        if ["next week", "semana que viene", "proxima semana"].iter().any(|t| lower.contains(t)) {
            return Some(created_at + 12 * day);
        }
        if ["this weekend", "the weekend", "fin de semana"].iter().any(|t| lower.contains(t)) {
            return Some(created_at + 4 * day);
        }
        if lower.contains("this week") || lower.contains("esta semana") {
            return Some(created_at + 8 * day);
        }
        if [
            "tonight",
            "today",
            "this evening",
            "this morning",
            "this afternoon",
            "esta noche",
            "esta tarde",
            "esta manana",
        ]
        .iter()
        .any(|t| lower.contains(t))
            || toks.contains(&"hoy")
        {
            return Some(created_at + day);
        }
        None
    }

    /// Stamp `expires_at` on memories that never got one. Expiry is computed on
    /// write, so rows written before the feature existed (or never re-saved since)
    /// stay NULL and can never be purged. Rows whose content carries no date
    /// resolve to None and are left alone, so this is safe to re-run on open.
    fn backfill_memory_expiry(&self) -> anyhow::Result<usize> {
        let rows: Vec<(i64, String, i64)> = {
            let mut stmt = self
                .conn
                .prepare("SELECT id, content, created_at FROM memories WHERE expires_at IS NULL")?;
            let mapped = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
            mapped.collect::<Result<Vec<_>, _>>()?
        };
        let mut n = 0;
        for (id, content, created_at) in rows {
            if let Some(expiry) = Self::compute_memory_expiry(&content, created_at) {
                self.conn.execute(
                    "UPDATE memories SET expires_at = ?1 WHERE id = ?2",
                    params![expiry, id],
                )?;
                n += 1;
            }
        }
        if n > 0 {
            log::info!("Backfilled expiry on {n} memory(ies)");
        }
        Ok(n)
    }

    /// Delete memories that record a REQUEST rather than the person. Same rule
    /// the capture path now refuses to write, applied to what is already stored:
    /// vaults in the wild hold these, and "the user asked for a comparison
    /// tracker for money spent vs saved" came back in a later chat read out as
    /// though the user had just typed it.
    ///
    /// Automatic rows only. If someone typed a note about a task by hand, that
    /// was a decision.
    fn purge_task_shaped_memories(&self) -> anyhow::Result<usize> {
        let doomed: Vec<i64> = self
            .list_memories()?
            .into_iter()
            .filter(|memory| memory.source == "automatic")
            .filter(|memory| {
                let lowered = crate::text_safe::lower(&memory.content);
                TASK_REPORT_PHRASES
                    .iter()
                    .any(|phrase| lowered.contains(phrase))
            })
            .map(|memory| memory.id)
            .collect();

        for id in &doomed {
            self.delete_memory(*id)?;
        }
        if !doomed.is_empty() {
            log::info!(
                "Removed {} stored task(s) that were never facts about the user",
                doomed.len()
            );
        }
        Ok(doomed.len())
    }

    /// Delete memories whose one-time event has passed. Cheap indexed DELETE; safe
    /// to call often (open, save, retrieval).
    pub fn purge_expired_memories(&self) -> anyhow::Result<usize> {
        let now = Self::now();
        let n = self.conn.execute(
            "DELETE FROM memories WHERE expires_at IS NOT NULL AND expires_at <= ?1",
            params![now],
        )?;
        if n > 0 {
            log::info!("Purged {n} expired memory(ies)");
        }
        Ok(n)
    }

    pub fn save_memory_scoped(
        &self,
        memory_type: &str,
        topic: &str,
        content: &str,
        canonical_key: Option<&str>,
        source: &str,
        memory_scope: &str,
    ) -> anyhow::Result<Memory> {
        let mem = self.save_memory_scoped_inner(
            memory_type,
            topic,
            content,
            canonical_key,
            source,
            memory_scope,
        )?;
        // Stamp (or clear) the expiry from the STORED content, then sweep anything
        // already past. A memory that names a one-off date self-destructs after it.
        let expiry = Self::compute_memory_expiry(&mem.content, mem.created_at);
        self.conn.execute(
            "UPDATE memories SET expires_at = ?1 WHERE id = ?2",
            params![expiry, mem.id],
        )?;
        self.purge_expired_memories()?;
        crate::commands::log_activity(
            "memory",
            format!(
                "saved a {memory_type} memory ({} chars) from {source}, scope {memory_scope}",
                content.chars().count(),
            ),
        );
        Ok(mem)
    }

    fn save_memory_scoped_inner(
        &self,
        memory_type: &str,
        topic: &str,
        content: &str,
        canonical_key: Option<&str>,
        source: &str,
        memory_scope: &str,
    ) -> anyhow::Result<Memory> {
        let normalized_content = Self::normalize_text(content);
        if normalized_content.is_empty() {
            anyhow::bail!("Memory content cannot be empty");
        }

        let memory_type = Self::normalize_memory_type(memory_type);
        let topic = Self::normalize_topic(topic);
        let source = Self::normalize_source(source);
        let memory_scope = Self::normalize_memory_scope(memory_scope);
        let canonical_key = Self::normalize_canonical_key(canonical_key);
        let keywords = Self::keyword_string_from_parts(
            &memory_type,
            &topic,
            &normalized_content,
            canonical_key.as_deref(),
        );
        let now = Self::now();
        let topic_key = Self::normalize_text_key(&topic);
        let canonical_key_ref = canonical_key.as_deref();
        let update_existing = |existing: Memory,
                               final_canonical_key: Option<String>,
                               review_status: &str,
                               previous_content: Option<String>,
                               previous_updated_at: Option<i64>|
         -> anyhow::Result<Memory> {
            let support_count = existing.support_count.saturating_add(1);
            let provenance = Self::merge_provenance(&existing.provenance, &source);
            let review_status = review_status.to_string();

            // `updated_at` is what the vault shows the user as "2 minutes ago",
            // so it has to mean the memory CHANGED — not that the capture pass
            // looked at it again. Capture runs after every turn and a small
            // engine re-emits facts it already knows every time, so this was
            // rewriting the timestamp on untouched rows constantly: the whole
            // vault read as though it had just been rewritten in a conversation
            // where the user had said nothing new about themselves.
            //
            // Reinforcement is still recorded — support_count and
            // last_reinforced_at both move. Only the visible "changed at" stays
            // still when the wording is identical.
            let content_changed = existing.content != normalized_content;
            let updated_at = if content_changed {
                now
            } else {
                existing.updated_at
            };

            self.conn.execute(
                "UPDATE memories
                 SET memory_type = ?1,
                     topic = ?2,
                     content = ?3,
                     canonical_key = ?4,
                     source = ?5,
                     support_count = ?6,
                     last_reinforced_at = ?7,
                     provenance = ?8,
                     review_status = ?9,
                     previous_content = ?10,
                     previous_updated_at = ?11,
                     keywords = ?12,
                     archived = 0,
                     updated_at = ?13
                 WHERE id = ?14",
                params![
                    memory_type.clone(),
                    topic.clone(),
                    normalized_content.clone(),
                    final_canonical_key.clone(),
                    source.clone(),
                    support_count,
                    now,
                    provenance.clone(),
                    review_status.clone(),
                    previous_content.clone(),
                    previous_updated_at,
                    keywords.clone(),
                    updated_at,
                    existing.id
                ],
            )?;

            self.refresh_memory_archive_state()?;

            Ok(Memory {
                id: existing.id,
                memory_type: memory_type.clone(),
                topic: topic.clone(),
                content: normalized_content.clone(),
                canonical_key: final_canonical_key,
                source: source.clone(),
                created_at: existing.created_at,
                updated_at,
                support_count,
                last_reinforced_at: now,
                provenance,
                review_status,
                previous_content,
                previous_updated_at,
                folder_path: existing.folder_path.clone(),
            })
        };

        if let Some(key) = canonical_key.as_deref() {
            let mut stmt = self.conn.prepare(
                "SELECT id, memory_type, topic, content, canonical_key, source, created_at, updated_at,
                        support_count, last_reinforced_at, provenance, review_status, previous_content, previous_updated_at,
                        folder_path
                 FROM memories
                 WHERE canonical_key = ?1
                   AND memory_scope = ?2
                 LIMIT 1",
            )?;
            let existing = stmt
                .query_row(params![key, memory_scope], Self::row_to_memory)
                .optional()?;
            if let Some(existing) = existing {
                let review_status =
                    Self::classify_memory_transition(&existing.content, &normalized_content);
                let previous_content = if review_status == "active" {
                    None
                } else {
                    Some(existing.content.clone())
                };
                let previous_updated_at = if review_status == "active" {
                    None
                } else {
                    Some(existing.updated_at)
                };
                return update_existing(
                    existing,
                    Some(key.to_string()),
                    review_status,
                    previous_content,
                    previous_updated_at,
                );
            }
        }

        let all_memories = self.list_memories_by_scope(&memory_scope)?;
        // The canonical key stays a VETO. It is built as "{type}:{slug(topic)}"
        // from the model-invented topic, so relaxing it looks tempting — but it is
        // also the only thing separating two facts with identical wording
        // ("The name is Luna." for the cat and for the mother). Tried relaxing it
        // for automatic rows; it merged exactly those. Keep the veto.
        // ...EXCEPT when the content identifies its own subject.
        //
        // The veto is built from the model-invented topic, and the model invents
        // a different one every run: the identical sentence arrived filed as
        // preference/"study guide", preference/"preference" and
        // detail/"preference" and was saved THREE times. Twelve memories on the
        // test machine were four real facts.
        //
        // "The name is Luna" still needs the veto, because nothing in it says
        // whose name — that is the case relaxing this broke last time. "Hector
        // strongly dislikes flashcards" does not: it names its subject, so
        // identical wording means the identical fact whatever label the model
        // happened to file it under.
        let subject_is_explicit = Self::content_names_its_subject(&normalized_content);
        let is_canonical_compatible = |memory: &Memory| {
            canonical_key_ref.is_none()
                || memory.canonical_key.as_deref().is_none()
                || memory.canonical_key.as_deref() == canonical_key_ref
                || (subject_is_explicit && Self::content_names_its_subject(&memory.content))
        };

        // Identity is CONTENT, not topic. The topic is a free-text label the model
        // invents per-turn, so gating a merge on it meant the SAME fact under two
        // different labels ("academic" vs "detail") counted as two memories — the
        // live duplicate bug. Same fact (filler-insensitive) + same type + no
        // canonical conflict is the same memory, whatever it was filed under.
        let new_dedup_key = Self::content_dedup_key(&normalized_content);
        let existing_duplicate = all_memories.into_iter().find(|memory| {
            Self::content_dedup_key(&memory.content) == new_dedup_key
                && Self::normalize_memory_type(&memory.memory_type) == memory_type
                && is_canonical_compatible(memory)
        });

        if let Some(existing) = existing_duplicate {
            let merged_key = canonical_key.clone().or(existing.canonical_key.clone());
            return update_existing(existing, merged_key, "active", None, None);
        }

        // No topic gate here, for the same reason the dedup pass above dropped
        // one: the topic is a label the model invents per turn, so the SAME fact
        // arrives filed under "constraint" one turn and "workflow" the next and
        // never merged. Containment (or a shared subject) is the real signal.
        let all_memories = self.list_memories_by_scope(&memory_scope)?;
        let existing_refinement = all_memories.into_iter().find(|memory| {
            Self::normalize_memory_type(&memory.memory_type) == memory_type
                && is_canonical_compatible(memory)
                && Self::content_looks_like_refinement(&memory.content, &normalized_content)
        });

        if let Some(existing) = existing_refinement {
            let merged_key = canonical_key.clone().or(existing.canonical_key.clone());
            let review_status =
                Self::classify_memory_transition(&existing.content, &normalized_content);
            let previous_content = if review_status == "active" {
                None
            } else {
                Some(existing.content.clone())
            };
            let previous_updated_at = if review_status == "active" {
                None
            } else {
                Some(existing.updated_at)
            };
            return update_existing(
                existing,
                merged_key,
                review_status,
                previous_content,
                previous_updated_at,
            );
        }

        let all_memories = self.list_memories_by_scope(&memory_scope)?;
        let existing_topic_match = all_memories.into_iter().find(|memory| {
            Self::normalize_memory_type(&memory.memory_type) == memory_type
                && is_canonical_compatible(memory)
                && Self::normalize_text_key(&memory.topic) == topic_key
        });

        if let Some(existing) = existing_topic_match {
            let merged_key = canonical_key.clone().or(existing.canonical_key.clone());
            let review_status =
                Self::classify_memory_transition(&existing.content, &normalized_content);
            // A "conflicted" topic-only match means two completely different facts share a topic
            // (e.g. "plays Subnautica 2" vs "plays No Man's Sky"). Don't overwrite — let both
            // coexist as separate memories so no information is lost.
            if review_status != "conflicted" {
                let previous_content = if review_status == "active" {
                    None
                } else {
                    Some(existing.content.clone())
                };
                let previous_updated_at = if review_status == "active" {
                    None
                } else {
                    Some(existing.updated_at)
                };
                return update_existing(
                    existing,
                    merged_key,
                    review_status,
                    previous_content,
                    previous_updated_at,
                );
            }
        }

        self.conn.execute(
            "INSERT INTO memories (
                 memory_type,
                 topic,
                 content,
                 canonical_key,
                 source,
                 support_count,
                 last_reinforced_at,
                 provenance,
                 review_status,
                 previous_content,
                 previous_updated_at,
                 keywords,
                 memory_scope,
                 created_at,
                 updated_at
             )
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?14)",
            params![
                memory_type,
                topic,
                normalized_content,
                canonical_key,
                source,
                1i64,
                now,
                source,
                "active",
                Option::<String>::None,
                Option::<i64>::None,
                keywords,
                memory_scope,
                now
            ],
        )?;
        let id = self.conn.last_insert_rowid();
        self.refresh_memory_archive_state()?;
        Ok(Memory {
            id,
            memory_type,
            topic,
            content: normalized_content,
            canonical_key,
            source: source.clone(),
            created_at: now,
            updated_at: now,
            support_count: 1,
            last_reinforced_at: now,
            provenance: source.clone(),
            review_status: "active".to_string(),
            previous_content: None,
            previous_updated_at: None,
            folder_path: None,
        })
    }

    fn list_memories_by_scope(&self, memory_scope: &str) -> anyhow::Result<Vec<Memory>> {
        let memory_scope = Self::normalize_memory_scope(memory_scope);
        let mut stmt = self
            .conn
            .prepare(
                "SELECT id, memory_type, topic, content, canonical_key, source, created_at, updated_at,
                        support_count, last_reinforced_at, provenance, review_status, previous_content, previous_updated_at,
                        folder_path
                 FROM memories
                 WHERE memory_scope = ?1
                 ORDER BY updated_at DESC, created_at DESC, id DESC",
            )?;
        let rows = stmt.query_map(params![memory_scope], Self::row_to_memory)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
    }

    pub fn find_memory_by_canonical_key(
        &self,
        canonical_key: &str,
    ) -> anyhow::Result<Option<Memory>> {
        self.find_memory_by_canonical_key_scoped(canonical_key, false)
    }

    pub fn find_memory_by_canonical_key_scoped(
        &self,
        canonical_key: &str,
        include_local: bool,
    ) -> anyhow::Result<Option<Memory>> {
        let scope_filter = Self::memory_scope_filter(include_local);
        let mut stmt = self.conn.prepare(
            &format!(
                "SELECT id, memory_type, topic, content, canonical_key, source, created_at, updated_at,
                    support_count, last_reinforced_at, provenance, review_status, previous_content, previous_updated_at,
                    folder_path
             FROM memories
             WHERE canonical_key = ?1
               AND {scope_filter}
             LIMIT 1"
            ),
        )?;
        stmt.query_row(params![canonical_key], Self::row_to_memory)
            .optional()
            .map_err(Into::into)
    }

    pub fn add_memory(&self, content: &str) -> anyhow::Result<Memory> {
        self.save_memory("note", "Manual note", content, None, "manual")
    }

    pub fn add_memory_scoped(&self, content: &str, memory_scope: &str) -> anyhow::Result<Memory> {
        self.save_memory_scoped("note", "Manual note", content, None, "manual", memory_scope)
    }

    pub fn delete_memory(&self, id: i64) -> anyhow::Result<()> {
        self.conn
            .execute("DELETE FROM memories WHERE id = ?1", params![id])?;
        self.refresh_memory_archive_state()?;
        Ok(())
    }

    pub fn update_memory_content(&self, id: i64, content: &str) -> anyhow::Result<Memory> {
        let normalized_content = Self::normalize_text(content);
        if normalized_content.is_empty() {
            anyhow::bail!("Memory content cannot be empty");
        }

        let existing = self
            .conn
            .query_row(
                "SELECT id, memory_type, topic, content, canonical_key, source, created_at, updated_at,
                        support_count, last_reinforced_at, provenance, review_status, previous_content, previous_updated_at,
                        folder_path
                 FROM memories
                 WHERE id = ?1
                 LIMIT 1",
                params![id],
                Self::row_to_memory,
            )
            .optional()?
            .ok_or_else(|| anyhow::anyhow!("Memory not found"))?;

        let now = Self::now();
        let keywords = Self::keyword_string_from_parts(
            &existing.memory_type,
            &existing.topic,
            &normalized_content,
            existing.canonical_key.as_deref(),
        );

        self.conn.execute(
            "UPDATE memories
             SET content = ?1,
                 support_count = ?2,
                 last_reinforced_at = ?3,
                 review_status = 'updated',
                 previous_content = ?4,
                 previous_updated_at = ?5,
                 keywords = ?6,
                 archived = 0,
                 updated_at = ?7
             WHERE id = ?8",
            params![
                normalized_content,
                existing.support_count.saturating_add(1),
                now,
                existing.content,
                existing.updated_at,
                keywords,
                now,
                id
            ],
        )?;
        self.refresh_memory_archive_state()?;

        Ok(Memory {
            id,
            memory_type: existing.memory_type,
            topic: existing.topic,
            content: normalized_content,
            canonical_key: existing.canonical_key,
            source: existing.source,
            created_at: existing.created_at,
            updated_at: now,
            support_count: existing.support_count.saturating_add(1),
            last_reinforced_at: now,
            provenance: existing.provenance,
            review_status: "updated".to_string(),
            previous_content: Some(existing.content),
            previous_updated_at: Some(existing.updated_at),
            folder_path: existing.folder_path,
        })
    }

    pub fn update_memory_from_obsidian_export(
        &self,
        id: i64,
        content: &str,
    ) -> anyhow::Result<Option<Memory>> {
        let normalized_content = Self::normalize_text(content);
        if normalized_content.is_empty() {
            return Ok(None);
        }

        let existing = self
            .conn
            .query_row(
                "SELECT id, memory_type, topic, content, canonical_key, source, created_at, updated_at,
                        support_count, last_reinforced_at, provenance, review_status, previous_content, previous_updated_at,
                        folder_path
                 FROM memories
                 WHERE id = ?1
                 LIMIT 1",
                params![id],
                Self::row_to_memory,
            )
            .optional()?;

        let Some(existing) = existing else {
            return Ok(None);
        };

        if Self::normalize_text_key(&existing.content)
            == Self::normalize_text_key(&normalized_content)
        {
            return Ok(Some(existing));
        }

        let now = Self::now();
        let provenance = Self::merge_provenance(&existing.provenance, "obsidian");
        let keywords = Self::keyword_string_from_parts(
            &existing.memory_type,
            &existing.topic,
            &normalized_content,
            existing.canonical_key.as_deref(),
        );

        self.conn.execute(
            "UPDATE memories
             SET content = ?1,
                 source = ?2,
                 support_count = ?3,
                 last_reinforced_at = ?4,
                 provenance = ?5,
                 review_status = 'updated',
                 previous_content = ?6,
                 previous_updated_at = ?7,
                 keywords = ?8,
                 archived = 0,
                 updated_at = ?9
             WHERE id = ?10",
            params![
                normalized_content,
                "manual",
                existing.support_count.saturating_add(1),
                now,
                provenance,
                existing.content,
                existing.updated_at,
                keywords,
                now,
                id
            ],
        )?;
        self.refresh_memory_archive_state()?;

        Ok(Some(Memory {
            id,
            memory_type: existing.memory_type,
            topic: existing.topic,
            content: normalized_content,
            canonical_key: existing.canonical_key,
            source: "manual".to_string(),
            created_at: existing.created_at,
            updated_at: now,
            support_count: existing.support_count.saturating_add(1),
            last_reinforced_at: now,
            provenance,
            review_status: "updated".to_string(),
            previous_content: Some(existing.content),
            previous_updated_at: Some(existing.updated_at),
            folder_path: existing.folder_path,
        }))
    }

    pub fn set_memory_folder(&self, id: i64, folder_path: &str) -> anyhow::Result<()> {
        self.conn.execute(
            "UPDATE memories SET folder_path = ?1 WHERE id = ?2",
            params![folder_path, id],
        )?;
        Ok(())
    }

    pub fn set_memory_conversation_id(&self, id: i64, conversation_id: &str) -> anyhow::Result<()> {
        self.conn.execute(
            "UPDATE memories SET conversation_id = ?1 WHERE id = ?2",
            params![conversation_id, id],
        )?;
        Ok(())
    }

    /// Update folder_path for all memories linked to a conversation.
    /// Called when the user moves a conversation to a different folder.
    pub fn update_memories_folder_for_conversation(
        &self,
        conversation_id: &str,
        folder_path: Option<&str>,
    ) -> anyhow::Result<()> {
        self.conn.execute(
            "UPDATE memories SET folder_path = ?1 WHERE conversation_id = ?2",
            params![folder_path, conversation_id],
        )?;
        Ok(())
    }

    pub fn clear_memories(&self) -> anyhow::Result<()> {
        self.conn.execute("DELETE FROM memories", [])?;
        Ok(())
    }

    pub fn list_memory_folders(&self) -> anyhow::Result<Vec<MemoryFolder>> {
        let mut stmt = self.conn.prepare(
            "SELECT path, title, created_at, updated_at
             FROM memory_folders
             ORDER BY path ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(MemoryFolder {
                path: row.get(0)?,
                title: row.get(1)?,
                created_at: row.get(2)?,
                updated_at: row.get(3)?,
            })
        })?;
        rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
    }

    pub fn upsert_memory_folder(&self, path: &str) -> anyhow::Result<MemoryFolder> {
        let normalized_path = path
            .replace('\\', "/")
            .split('/')
            .map(str::trim)
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join("/");
        if normalized_path.is_empty() {
            anyhow::bail!("Folder name cannot be empty");
        }

        let title = normalized_path
            .split('/')
            .next_back()
            .unwrap_or("Folder")
            .to_string();
        let now = Self::now();
        let existing = self
            .conn
            .query_row(
                "SELECT created_at FROM memory_folders WHERE path = ?1 LIMIT 1",
                params![normalized_path],
                |row| row.get::<_, i64>(0),
            )
            .optional()?;
        let created_at = existing.unwrap_or(now);

        self.conn.execute(
            "INSERT INTO memory_folders (path, title, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(path) DO UPDATE SET
                 title = excluded.title,
                 updated_at = excluded.updated_at",
            params![&normalized_path, &title, created_at, now],
        )?;

        Ok(MemoryFolder {
            path: normalized_path,
            title,
            created_at,
            updated_at: now,
        })
    }

    /// Delete a folder and all its descendant folders plus any memories explicitly
    /// assigned to them (content starts with "Folder: {path}").
    /// Returns `(deleted_memory_ids, deleted_folder_paths)` so callers can clean up
    /// Obsidian exports and update UI state.
    pub fn delete_memory_folder_cascade(
        &self,
        path: &str,
    ) -> anyhow::Result<(Vec<i64>, Vec<String>)> {
        let normalized = path.trim().trim_matches('/');
        let exact_lower = format!("folder: {}", normalized.to_lowercase());
        let sub_lower = format!("folder: {}/", normalized.to_lowercase());

        let mut id_stmt = self.conn.prepare(
            "SELECT id FROM memories
             WHERE LOWER(content) LIKE ?1 || char(10) || '%'
                OR LOWER(TRIM(content)) = ?1
                OR LOWER(content) LIKE ?2 || '%'",
        )?;
        let memory_ids: Vec<i64> = id_stmt
            .query_map(params![exact_lower, sub_lower], |row| row.get(0))?
            .collect::<rusqlite::Result<_>>()?;

        for &id in &memory_ids {
            self.conn
                .execute("DELETE FROM memories WHERE id = ?1", params![id])?;
        }

        let mut folder_stmt = self
            .conn
            .prepare("SELECT path FROM memory_folders WHERE path = ?1 OR path LIKE ?2")?;
        let folder_paths: Vec<String> = folder_stmt
            .query_map(params![normalized, format!("{normalized}/%")], |row| {
                row.get(0)
            })?
            .collect::<rusqlite::Result<_>>()?;

        self.conn.execute(
            "DELETE FROM memory_folders WHERE path = ?1 OR path LIKE ?2",
            params![normalized, format!("{normalized}/%")],
        )?;

        Ok((memory_ids, folder_paths))
    }

    pub fn clear_all_memory_folders(&self) -> anyhow::Result<()> {
        self.conn.execute("DELETE FROM memory_folders", [])?;
        Ok(())
    }

    pub fn get_obsidian_vault_config(&self) -> anyhow::Result<ObsidianVaultConfig> {
        let vault_path = self.get_setting("obsidian_vault_path")?;
        let last_synced_at = self
            .get_setting("obsidian_last_synced_at")?
            .and_then(|value| value.parse::<i64>().ok())
            .filter(|value| *value > 0);
        let note_count = self.count_obsidian_notes()?;

        Ok(ObsidianVaultConfig {
            vault_path,
            note_count,
            last_synced_at,
        })
    }

    pub fn set_obsidian_vault_path(&self, vault_path: Option<&str>) -> anyhow::Result<()> {
        self.set_setting("obsidian_vault_path", vault_path)
    }

    pub fn set_obsidian_last_synced_at(&self, timestamp: Option<i64>) -> anyhow::Result<()> {
        let value = timestamp.map(|value| value.to_string());
        self.set_setting("obsidian_last_synced_at", value.as_deref())
    }

    pub fn count_obsidian_notes(&self) -> anyhow::Result<usize> {
        let count = self
            .conn
            .query_row("SELECT COUNT(*) FROM obsidian_notes", [], |row| {
                row.get::<_, i64>(0)
            })?;
        Ok(count.max(0) as usize)
    }

    pub fn list_obsidian_note_states(&self) -> anyhow::Result<Vec<ObsidianNoteState>> {
        let mut stmt = self.conn.prepare(
            "SELECT relative_path, file_updated_at, content_hash
             FROM obsidian_notes
             ORDER BY relative_path ASC",
        )?;

        let rows = stmt.query_map([], |row| {
            Ok(ObsidianNoteState {
                relative_path: row.get(0)?,
                file_updated_at: row.get(1)?,
                content_hash: row.get(2)?,
            })
        })?;

        let mut states = Vec::new();
        for row in rows {
            states.push(row?);
        }
        Ok(states)
    }

    pub fn list_obsidian_notes(&self, limit: usize) -> anyhow::Result<Vec<ObsidianNote>> {
        let mut stmt = self.conn.prepare(
            "SELECT relative_path, title, cleaned_text, file_updated_at, imported_at
             FROM obsidian_notes
             ORDER BY file_updated_at DESC, relative_path ASC
             LIMIT ?1",
        )?;

        let rows = stmt.query_map(params![limit as i64], |row| {
            Ok(ObsidianNote {
                relative_path: row.get(0)?,
                title: row.get(1)?,
                cleaned_text: row.get(2)?,
                file_updated_at: row.get(3)?,
                imported_at: row.get(4)?,
            })
        })?;

        rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
    }

    pub fn upsert_obsidian_note(
        &self,
        relative_path: &str,
        absolute_path: &str,
        title: &str,
        raw_markdown: &str,
        cleaned_text: &str,
        content_hash: &str,
        file_updated_at: i64,
    ) -> anyhow::Result<()> {
        let imported_at = Self::now();
        self.conn.execute(
            "INSERT INTO obsidian_notes (
                 relative_path,
                 absolute_path,
                 title,
                 raw_markdown,
                 cleaned_text,
                 content_hash,
                 file_updated_at,
                 imported_at
             )
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
             ON CONFLICT(relative_path) DO UPDATE SET
                 absolute_path = excluded.absolute_path,
                 title = excluded.title,
                 raw_markdown = excluded.raw_markdown,
                 cleaned_text = excluded.cleaned_text,
                 content_hash = excluded.content_hash,
                 file_updated_at = excluded.file_updated_at,
                 imported_at = excluded.imported_at",
            params![
                relative_path,
                absolute_path,
                title,
                raw_markdown,
                cleaned_text,
                content_hash,
                file_updated_at,
                imported_at
            ],
        )?;
        Ok(())
    }

    pub fn delete_obsidian_note(&self, relative_path: &str) -> anyhow::Result<()> {
        self.conn.execute(
            "DELETE FROM obsidian_notes WHERE relative_path = ?1",
            params![relative_path],
        )?;
        Ok(())
    }

    pub fn clear_obsidian_notes(&self) -> anyhow::Result<()> {
        self.conn.execute("DELETE FROM obsidian_notes", [])?;
        Ok(())
    }

    /// Collapse duplicates already sitting in the vault. Runs on open, because
    /// fixing the write path helps nobody who is already carrying the junk, and
    /// nobody is going to weed twelve rows by hand.
    ///
    /// Newest-first, so the row that survives is the one with the latest
    /// wording, and it inherits what the copies were worth: a fact confirmed
    /// three times must not drop to the ranking weight of one.
    fn dedupe_memories(&self) -> anyhow::Result<()> {
        let memories = self.list_memories()?;
        let mut seen: std::collections::HashMap<String, i64> = std::collections::HashMap::new();

        for memory in memories {
            // The canonical key is built from a topic the capture model invents
            // fresh every run, so the SAME sentence arrived filed three ways and
            // survived this check three times. When the content says who it is
            // about, the fact itself is the identity and the label is ignored.
            // "The name is Luna" does not say whose, so it keeps the old
            // key-based signature — that is the cat and the mother.
            let signature = if Self::content_names_its_subject(&memory.content) {
                format!("fact:{}", Self::content_dedup_key(&memory.content))
            } else {
                memory
                    .canonical_key
                    .clone()
                    .filter(|key| !key.trim().is_empty())
                    .unwrap_or_else(|| {
                        format!(
                            "{}:{}",
                            Self::normalize_memory_type(&memory.memory_type),
                            Self::normalize_text_key(&memory.content)
                        )
                    })
            };

            match seen.get(&signature) {
                Some(&survivor_id) => {
                    self.conn.execute(
                        "UPDATE memories SET support_count = support_count + ?1 WHERE id = ?2",
                        params![memory.support_count.max(1), survivor_id],
                    )?;
                    self.delete_memory(memory.id)?;
                }
                None => {
                    seen.insert(signature, memory.id);
                }
            }
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::{
        Db, ACTIVE_AUTOMATIC_MEMORY_LIMIT, ACTIVE_DETAIL_MEMORY_LIMIT,
        ARCHIVE_PROTECT_RECENT_SECONDS,
    };
    use rusqlite::params;

    /// 2026-08-10 is a Monday. Anchors the weekday maths to a known calendar
    /// rather than to whatever day the suite happens to run on.
    const MONDAY_2026_08_10: i64 = 1_786_320_000;
    const DAY: i64 = 86_400;

    /// The app died mid-reply: the words written come back in their chat, once, after the question; a reply that was
    /// saved is never doubled by its leftover draft.
    #[test]
    fn a_reply_the_app_died_writing_comes_back_once() {
        let dir = std::env::temp_dir().join(format!("greencube-drafts-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("conversations.db");
        let (crashed, saved) = {
            let db = Db::open(&path).unwrap();
            let crashed = db.create_conversation("crashed").unwrap();
            db.add_message(&crashed, "user", "write an essay").unwrap();
            db.keep_reply_draft(7, &crashed, "The bicycle was invented").unwrap();
            // A reply that was saved, with a draft left behind by a late keep.
            let saved = db.create_conversation("saved").unwrap();
            db.add_message(&saved, "user", "hi").unwrap();
            db.add_message(&saved, "assistant", "Hello!").unwrap();
            db.keep_reply_draft(8, &saved, "Hel").unwrap();
            (crashed, saved)
        };
        // Opened again, as at the next start.
        let db = Db::open(&path).unwrap();
        assert_eq!(db.restore_reply_drafts().unwrap(), 1);
        let messages = db.load_messages(&crashed).unwrap();
        assert_eq!(messages.iter().map(|m| (m.role.as_str(), m.content.as_str())).collect::<Vec<_>>(), [("user", "write an essay"), ("assistant", "The bicycle was invented")]);
        assert_eq!(db.load_messages(&saved).unwrap().len(), 2);
        // Nothing is left to come back a second time.
        assert_eq!(db.restore_reply_drafts().unwrap(), 0);
        assert_eq!(db.load_messages(&crashed).unwrap().len(), 2);
        // An empty draft brings back nothing.
        let empty = db.create_conversation("empty").unwrap();
        db.add_message(&empty, "user", "q").unwrap();
        db.keep_reply_draft(9, &empty, "   ").unwrap();
        assert_eq!(db.restore_reply_drafts().unwrap(), 0);
        drop(db);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// "exam on Thursday" is the commonest way anyone dates anything, and it used
    /// to match no rule at all — so the memory never expired and was still being
    /// asserted weeks later.
    #[test]
    fn a_weekday_memory_dies_the_morning_after_that_day() {
        // Saved Monday, event Thursday: alive through Thursday, gone Friday.
        let expiry = Db::compute_memory_expiry(
            "Has a chemistry exam on redox reactions on Thursday",
            MONDAY_2026_08_10,
        )
        .expect("a weekday should produce an expiry");

        let thursday_midday = MONDAY_2026_08_10 + 3 * DAY + DAY / 2;
        let friday_morning = MONDAY_2026_08_10 + 4 * DAY + 3600;
        assert!(expiry > thursday_midday, "must survive the exam day itself");
        assert!(expiry <= friday_morning, "must be gone the next morning");
    }

    #[test]
    fn a_weekday_named_on_the_day_itself_lasts_until_tomorrow() {
        // "my exam is on Monday", said on Monday, means today — not next week.
        let expiry = Db::compute_memory_expiry("Exam on Monday", MONDAY_2026_08_10)
            .expect("same-day weekday should still expire");
        assert!(expiry > MONDAY_2026_08_10 + DAY / 2);
        assert!(expiry <= MONDAY_2026_08_10 + DAY + 3600);
    }

    #[test]
    fn weekday_expiry_covers_every_day_and_abbreviations() {
        for (name, offset) in [
            ("monday", 0),
            ("tuesday", 1),
            ("wednesday", 2),
            ("thursday", 3),
            ("friday", 4),
            ("saturday", 5),
            ("sunday", 6),
            ("thurs", 3),
            ("tues", 1),
        ] {
            let expiry = Db::compute_memory_expiry(&format!("Test on {name}"), MONDAY_2026_08_10)
                .unwrap_or_else(|| panic!("{name} should produce an expiry"));
            assert_eq!(
                expiry,
                MONDAY_2026_08_10 + (offset + 1) * DAY,
                "wrong expiry for {name}"
            );
        }
    }

    /// The rule that stops this eating durable facts: a recurring event is not a
    /// deadline. "Birthday on Thursday" must never delete itself.
    #[test]
    fn recurring_events_never_expire_even_with_a_weekday() {
        assert!(
            Db::compute_memory_expiry("Her birthday is on Thursday", MONDAY_2026_08_10).is_none()
        );
        assert!(
            Db::compute_memory_expiry("Has football every Tuesday", MONDAY_2026_08_10).is_none()
        );
    }

    /// Spanish memories keep the person's own wording for the day too ("el
    /// miércoles", "mañana", "el 20 de agosto"); read in English only, they
    /// never expired and were asserted as fact for months.
    #[test]
    fn spanish_dates_expire_like_english_ones() {
        let m = MONDAY_2026_08_10;
        for (text, days) in [
            ("Tiene examen de química el miércoles", 3),
            ("Examen de mates el jueves", 4),
            ("Partido este sábado", 6),
            ("Entrega el proyecto el próximo viernes", 5),
            ("Tiene una entrevista mañana", 2),
            ("Tiene médico pasado mañana", 3),
            ("Esta mañana tiene dentista", 1),
            ("Cena con su abuela esta noche", 1),
            ("Va al concierto hoy", 1),
            ("Entrega el trabajo en 3 días", 4),
            ("Se muda dentro de 2 semanas", 15),
            ("Tiene recuperación la semana que viene", 12),
            ("Viaja a Madrid este fin de semana", 4),
        ] {
            assert_eq!(Db::compute_memory_expiry(text, m), Some(m + days * DAY), "{text}");
        }
        let august_20 = Db::days_from_civil(2026, 8, 20) * Db::SECS_PER_DAY + 2 * DAY;
        assert_eq!(Db::compute_memory_expiry("Entrega el trabajo el 20 de agosto", m), Some(august_20));
    }

    #[test]
    fn spanish_recurring_and_undated_facts_never_expire() {
        for text in [
            "Su cumpleaños es el jueves",
            "Juega al fútbol cada martes",
            "Los jueves tiene clase de inglés",
            "Le gusta estudiar por la mañana",
            "Le encanta Plácido Domingo",
            "Estudia química en el instituto",
        ] {
            assert!(Db::compute_memory_expiry(text, MONDAY_2026_08_10).is_none(), "{text}");
        }
    }

    /// A weekday that is merely part of an ordinary sentence must not turn a
    /// durable fact into a self-deleting one.
    #[test]
    fn a_fact_with_no_date_still_never_expires() {
        assert!(
            Db::compute_memory_expiry("Studies chemistry at school", MONDAY_2026_08_10).is_none()
        );
        assert!(Db::compute_memory_expiry("Is allergic to peanuts", MONDAY_2026_08_10).is_none());
    }

    /// Editing the second message drops it and everything after it, and
    /// nothing before it.
    #[test]
    fn editing_a_message_drops_it_and_what_came_after() -> anyhow::Result<()> {
        let dir = std::env::temp_dir().join(format!("gc-edit-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir)?;
        let db = Db::open(&dir.join("conversations.db"))?;
        let chat = db.create_conversation("Edit test")?;
        for (role, text) in [("user", "one"), ("assistant", "1"), ("user", "two"), ("assistant", "2"), ("user", "three"), ("assistant", "3")] {
            db.add_message(&chat, role, text)?;
        }
        assert_eq!(db.remove_from_user_turn(&chat, 1)?, 4);
        let left: Vec<String> = db.load_messages(&chat)?.into_iter().map(|m| m.content).collect();
        assert_eq!(left, vec!["one", "1"]);
        assert_eq!(db.remove_from_user_turn(&chat, 5)?, 0);
        Ok(())
    }

    /// Full Local Mode is gone; what it kept apart joins the rest on the next
    /// launch, and where both held the same fact the newer one survives.
    #[test]
    fn full_local_memories_join_the_rest_and_the_newer_fact_wins() -> anyhow::Result<()> {
        let dir = std::env::temp_dir().join(format!("gc-scopes-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir)?;
        let path = dir.join("conversations.db");
        let db = Db::open(&path)?;
        db.save_memory_scoped("fact", "Name", "Name is Ana", Some("user.name"), "manual", "online")?;
        db.save_memory_scoped("fact", "Name", "Name is Anna", Some("user.name"), "manual", "local")?;
        db.save_memory_scoped("fact", "City", "Lives in Valencia", Some("user.city"), "manual", "online")?;
        db.save_memory_scoped("fact", "City", "Lives in Alicante", Some("user.city"), "manual", "local")?;
        db.save_memory_scoped("note", "Tea", "Likes green tea", None, "manual", "local")?;
        // The local name is the newer fact; the online city is.
        let at = |content: &str, when: i64| {
            db.conn
                .execute("UPDATE memories SET updated_at = ?1 WHERE content = ?2", params![when, content])
        };
        at("Name is Ana", 100)?;
        at("Name is Anna", 200)?;
        at("Lives in Valencia", 300)?;
        at("Lives in Alicante", 100)?;
        drop(db);

        let db = Db::open(&path)?;
        let mut contents: Vec<String> = db.list_memories()?.into_iter().map(|m| m.content).collect();
        contents.sort();
        assert_eq!(contents, ["Likes green tea", "Lives in Valencia", "Name is Anna"]);
        let apart: i64 = db
            .conn
            .query_row("SELECT COUNT(*) FROM memories WHERE memory_scope != 'online'", [], |r| r.get(0))?;
        assert_eq!(apart, 0, "nothing is kept apart any more");
        drop(db);
        let _ = std::fs::remove_dir_all(&dir);
        Ok(())
    }

    #[test]
    fn the_apps_own_order_for_an_email_is_no_document_of_theirs() -> anyhow::Result<()> {
        let dir = std::env::temp_dir().join(format!("gc-order-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir)?;
        let db = Db::open(&dir.join("conversations.db"))?;
        let chat = db.create_conversation("Mail")?;
        db.keep_attachment_text(&chat, crate::new_email::ORDER, "To: ana@example.com")?;
        db.keep_attachment_text(&chat, "lease.pdf", "The rent is 700.")?;
        assert_eq!(db.attachment_texts(&chat)?, [("lease.pdf".to_string(), "The rent is 700.".to_string())]);
        drop(db);
        let _ = std::fs::remove_dir_all(&dir);
        Ok(())
    }

    /// A sent image outlives the session it was sent in, and goes away with the
    /// chat rather than lingering as an orphan.
    #[test]
    fn a_sent_image_is_still_there_after_a_restart() -> anyhow::Result<()> {
        let dir = std::env::temp_dir().join(format!("gc-images-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir)?;
        let path = dir.join("conversations.db");
        let db = Db::open(&path)?;

        let chat = db.create_conversation("Homework photo")?;
        let other = db.create_conversation("Something else")?;
        db.save_attachment_image(&chat, "page1.jpg", "image/jpeg", &[0xFF, 0xD8, 0xFF])?;
        db.save_attachment_image(&chat, "page2.jpg", "image/jpeg", &[0xFF, 0xD8, 0xAA])?;

        let stored = db.attachment_images(&chat)?;
        assert_eq!(stored.len(), 2, "both images belong to this chat");
        assert_eq!(stored[0].name, "page1.jpg", "oldest first, like the chips");
        assert_eq!(stored[0].bytes, vec![0xFF, 0xD8, 0xFF], "the bytes come back intact");
        assert!(
            db.attachment_images(&other)?.is_empty(),
            "and they do not leak into another chat"
        );

        drop(db);
        let reopened = Db::open(&path)?;
        assert_eq!(
            reopened.attachment_images(&chat)?.len(),
            2,
            "the whole point: they survive a restart"
        );

        reopened.delete_conversation(&chat)?;
        assert!(
            reopened.attachment_images(&chat)?.is_empty(),
            "deleting the chat takes its pictures with it"
        );
        Ok(())
    }

    /// The engine belongs to the chat it was chosen in: it is still there when the
    /// app is reopened, and it never follows the user into another chat.
    #[test]
    fn a_conversation_remembers_the_engine_it_was_using() -> anyhow::Result<()> {
        let dir = std::env::temp_dir().join(format!("gc-convmodel-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir)?;
        let path = dir.join("conversations.db");
        let db = Db::open(&path)?;

        let studying = db.create_conversation("Revising cells")?;
        let other = db.create_conversation("Something else")?;
        assert_eq!(
            db.conversation_model(&studying)?,
            None,
            "a new chat has no engine of its own"
        );

        db.set_conversation_model(&studying, Some("gemma4-e4b"))?;
        assert_eq!(
            db.conversation_model(&studying)?.as_deref(),
            Some("gemma4-e4b")
        );
        assert_eq!(
            db.conversation_model(&other)?,
            None,
            "and it does not follow into another chat"
        );

        drop(db);
        let reopened = Db::open(&path)?;
        assert_eq!(
            reopened.conversation_model(&studying)?.as_deref(),
            Some("gemma4-e4b"),
            "it survives a restart"
        );

        reopened.set_conversation_model(&studying, None)?;
        assert_eq!(
            reopened.conversation_model(&studying)?,
            None,
            "and can be put back on automatic"
        );
        Ok(())
    }

    /// The live duplicate bug, from a real vault: twelve memories that were four
    /// facts. The extractor files the same sentence under a different topic
    /// every run, and the canonical key is built from that topic, so each run
    /// saved it again.
    #[test]
    fn the_same_fact_filed_under_different_topics_merges() -> anyhow::Result<()> {
        let dir = std::env::temp_dir().join(format!("gc-dedup-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir)?;
        let db = Db::open(&dir.join("conversations.db"))?;

        // Exactly what was on the machine, in the order it happened.
        db.save_memory(
            "preference",
            "study guide",
            "Hector strongly dislikes receiving flashcards when a study guide is requested.",
            Some("preference:study-guide"),
            "automatic",
        )?;
        db.save_memory(
            "preference",
            "preference",
            "Hector strongly dislikes receiving flashcards when a study guide is requested.",
            Some("preference:preference"),
            "automatic",
        )?;
        // Same fact again, with "The user" instead of the name.
        db.save_memory(
            "preference",
            "flashcards",
            "The user strongly dislikes receiving flashcards when a study guide is requested.",
            Some("preference:flashcards"),
            "automatic",
        )?;

        let flashcard_memories: Vec<_> = db
            .list_memories()?
            .into_iter()
            .filter(|m| m.content.to_lowercase().contains("flashcards"))
            .collect();
        assert_eq!(
            flashcard_memories.len(),
            1,
            "one fact, saved three ways, must be one memory — got {:#?}",
            flashcard_memories
                .iter()
                .map(|m| &m.content)
                .collect::<Vec<_>>()
        );
        Ok(())
    }

    /// Fixing the write path does nothing for a vault that already holds the
    /// junk, and every existing install has some. Rows written before the check
    /// existed are collapsed on open — but only the ones the current rule calls
    /// the same fact.
    #[test]
    fn duplicates_already_in_the_vault_are_merged_on_open() -> anyhow::Result<()> {
        let dir = std::env::temp_dir().join(format!("gc-sweep-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir)?;
        let path = dir.join("conversations.db");
        let db = Db::open(&path)?;

        // Written straight to the table: this is what the OLD save path left
        // behind, which is exactly what the sweep has to clean up.
        let fact = "Hector strongly dislikes receiving flashcards when a study guide is requested.";
        for (topic, key) in [
            ("study guide", "preference:study-guide"),
            ("preference", "preference:preference"),
            ("flashcards", "detail:flashcards"),
        ] {
            db.conn.execute(
                "INSERT INTO memories (memory_type, topic, content, canonical_key, source, \
                 created_at, updated_at, support_count, last_reinforced_at, provenance, review_status) \
                 VALUES ('preference', ?1, ?2, ?3, 'automatic', 1, 1, 1, 1, 'test', 'active')",
                params![topic, fact, key],
            )?;
        }
        // A task, saved as though it were a fact about the person.
        db.conn.execute(
            "INSERT INTO memories (memory_type, topic, content, canonical_key, source, \
             created_at, updated_at, support_count, last_reinforced_at, provenance, review_status) \
             VALUES ('detail', 'detail', 'The user asked for a comparison tracker for money \
             spent vs saved.', 'detail:detail', 'automatic', 1, 1, 1, 1, 'test', 'active')",
            [],
        )?;
        // Two Lunas, filed apart. Neither sentence says whose name, so the sweep
        // must leave both alone.
        for (topic, key) in [
            ("cat name", "detail:cat-name"),
            ("mother name", "detail:mother-name"),
        ] {
            db.conn.execute(
                "INSERT INTO memories (memory_type, topic, content, canonical_key, source, \
                 created_at, updated_at, support_count, last_reinforced_at, provenance, review_status) \
                 VALUES ('detail', ?1, 'The name is Luna.', ?2, 'automatic', 1, 1, 1, 1, 'test', 'active')",
                params![topic, key],
            )?;
        }
        drop(db);

        let reopened = Db::open(&path)?;
        let memories = reopened.list_memories()?;

        let flashcards: Vec<_> = memories
            .iter()
            .filter(|m| m.content.contains("flashcards"))
            .collect();
        assert_eq!(flashcards.len(), 1, "three copies of one fact become one");
        assert!(
            flashcards[0].support_count >= 3,
            "the survivor inherits the support the copies represented, got {}",
            flashcards[0].support_count
        );
        assert_eq!(
            memories
                .iter()
                .filter(|m| m.content.contains("Luna"))
                .count(),
            2,
            "the cat and the mother are still not the same Luna"
        );
        assert!(
            !memories.iter().any(|m| m.content.contains("tracker")),
            "a stored task is not a memory, however long it has been there"
        );
        Ok(())
    }

    /// The vault showed every memory as changed minutes ago in a conversation
    /// where nothing new had been said. Capture runs after every turn, a small
    /// engine re-states facts it already knows, and each re-statement rewrote
    /// the timestamp the vault displays.
    #[test]
    fn re_confirming_a_memory_does_not_make_it_look_edited() -> anyhow::Result<()> {
        let dir = std::env::temp_dir().join(format!("gc-touch-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir)?;
        let db = Db::open(&dir.join("conversations.db"))?;

        let fact = "Is allergic to peanuts.";
        let first = db.save_memory(
            "detail",
            "allergy",
            fact,
            Some("detail:allergy"),
            "automatic",
        )?;

        // The same fact, seen again on a later turn.
        std::thread::sleep(std::time::Duration::from_millis(1100));
        let again = db.save_memory(
            "detail",
            "allergy",
            fact,
            Some("detail:allergy"),
            "automatic",
        )?;
        assert_eq!(
            again.updated_at, first.updated_at,
            "nothing changed, so the vault must not say it did"
        );
        assert!(
            again.support_count > first.support_count,
            "but the confirmation itself is still recorded"
        );
        assert!(
            again.last_reinforced_at > first.last_reinforced_at,
            "and so is when it was last seen"
        );

        // A real edit still moves it.
        let edited = db.save_memory(
            "detail",
            "allergy",
            "Is allergic to peanuts and shellfish.",
            Some("detail:allergy"),
            "automatic",
        )?;
        assert!(
            edited.updated_at > first.updated_at,
            "a changed memory is a changed memory"
        );
        Ok(())
    }

    /// The case that made relaxing this dangerous last time. Neither sentence
    /// says WHOSE name, so only the topic separates them and the veto must hold.
    #[test]
    fn identical_wording_about_different_subjects_stays_separate() -> anyhow::Result<()> {
        let dir = std::env::temp_dir().join(format!("gc-luna-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir)?;
        let db = Db::open(&dir.join("conversations.db"))?;

        db.save_memory(
            "detail",
            "cat name",
            "The name is Luna.",
            Some("detail:cat-name"),
            "automatic",
        )?;
        db.save_memory(
            "detail",
            "mother name",
            "The name is Luna.",
            Some("detail:mother-name"),
            "automatic",
        )?;

        let lunas: Vec<_> = db
            .list_memories()?
            .into_iter()
            .filter(|m| m.content.contains("Luna"))
            .collect();
        assert_eq!(
            lunas.len(),
            2,
            "the cat and the mother are not the same Luna"
        );
        Ok(())
    }

    /// Retrieval sits on the critical path of every message, before the model is
    /// even asked, so it has to be genuinely cheap — not "cheap enough". Guards the
    /// scoring work against creeping back into the sort comparator (which ran it
    /// O(n log n) times, re-lowercasing the whole query on each call).
    #[test]
    fn memory_retrieval_is_fast_enough_to_be_invisible() -> anyhow::Result<()> {
        let temp_dir = std::env::temp_dir().join(format!("gc-db-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&temp_dir)?;
        let db = Db::open(&temp_dir.join("conversations.db"))?;

        // A vault fuller than the archive ceiling, so this is a pessimistic case.
        for i in 0..120 {
            db.save_memory(
                "detail",
                &format!("Topic {i}"),
                &format!("A remembered fact number {i} about studying and projects"),
                Some(&format!("key:{i}")),
                "automatic",
            )?;
        }
        for i in 0..8 {
            db.add_memory(&format!("I am allergic to thing number {i}"))?;
        }

        // A realistically long query — retrieval lowercases and tokenizes it.
        let query = "recommend me a quick snack for studying tonight before my exam ".repeat(20);

        let start = std::time::Instant::now();
        for _ in 0..20 {
            let hits = db.search_memories_for_prompt(&query, 6)?;
            assert!(!hits.is_empty(), "a full vault must return something");
        }
        let per_call = start.elapsed() / 20;
        assert!(
            per_call < std::time::Duration::from_millis(50),
            "memory retrieval must stay imperceptible on the message path; took {per_call:?} per call"
        );
        println!("memory retrieval: {per_call:?} per call over a 128-memory vault");
        Ok(())
    }

    /// The live duplicate bug: capture saved the same fact twice — "User is
    /// studying Organic Chemistry for an exam tomorrow" (topic: academic) and "User
    /// is currently studying Organic Chemistry for an exam tomorrow" (topic: detail)
    /// — because dedupe was gated on the model-invented topic and defeated by one
    /// inserted word. Must merge now; and, just as important, must NOT merge two
    /// genuinely different facts.
    #[test]
    fn same_fact_reworded_merges_but_distinct_facts_do_not() -> anyhow::Result<()> {
        let temp_dir = std::env::temp_dir().join(format!("gc-db-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&temp_dir)?;
        let db = Db::open(&temp_dir.join("conversations.db"))?;

        let a = db.save_memory(
            "detail",
            "academic",
            "User is studying Organic Chemistry for an exam tomorrow.",
            None,
            "automatic",
        )?;
        // Same fact, reworded, different model-invented topic — must land on row a.
        let b = db.save_memory(
            "detail",
            "detail",
            "User is currently studying Organic Chemistry for an exam tomorrow.",
            None,
            "automatic",
        )?;
        assert_eq!(
            a.id, b.id,
            "a reworded restatement of one fact must merge, not duplicate"
        );

        // Distinct facts of the same type must stay separate — dedupe must never be
        // so eager that it destroys a real memory.
        let peanuts = db.save_memory(
            "detail",
            "allergy",
            "User is allergic to peanuts.",
            None,
            "automatic",
        )?;
        let shellfish = db.save_memory(
            "detail",
            "allergy",
            "User is allergic to shellfish.",
            None,
            "automatic",
        )?;
        assert_ne!(
            peanuts.id, shellfish.id,
            "different allergies are different facts"
        );

        let ids: std::collections::HashSet<i64> =
            db.list_memories()?.into_iter().map(|m| m.id).collect();
        assert_eq!(
            ids.len(),
            3,
            "expected exactly 3 rows: the merged pair + 2 allergies"
        );
        Ok(())
    }

    /// A restatement that only ADDS words is one fact being refined, and must
    /// merge even though the model files it under a different invented topic —
    /// the live "constraint" vs "workflow" duplicate. Facts that merely share a
    /// word must still stay apart.
    #[test]
    fn a_longer_restatement_merges_across_invented_topics() -> anyhow::Result<()> {
        let temp_dir = std::env::temp_dir().join(format!("gc-db-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&temp_dir)?;
        let db = Db::open(&temp_dir.join("conversations.db"))?;

        let first = db.save_memory(
            "detail",
            "constraint",
            "User has an exam in French.",
            None,
            "automatic",
        )?;
        // Same fact, spelled out more, filed under a topic the model invented
        // differently. Previously the topic gate kept these as two rows.
        let refined = db.save_memory(
            "detail",
            "workflow",
            "User has an exam in French next month.",
            None,
            "automatic",
        )?;
        assert_eq!(
            first.id, refined.id,
            "a refined restatement must merge regardless of the invented topic"
        );

        // Guardrail: sharing a word is NOT being the same fact.
        let math = db.save_memory(
            "detail",
            "exams",
            "User has a math exam.",
            None,
            "automatic",
        )?;
        let bio = db.save_memory(
            "detail",
            "exams",
            "User has a biology exam.",
            None,
            "automatic",
        )?;
        assert_ne!(math.id, bio.id, "different exams are different facts");

        // KNOWN LIMITATION, asserted so it can't regress silently: a restatement
        // that CHANGES a value ("3 weeks" -> "2 weeks") is not detected as a
        // supersession, because it is lexically indistinguishable from two
        // genuinely different facts. See the note on the rejected subject-merge.
        let three = db.save_memory(
            "detail",
            "profile",
            "User has finals in Math and Biology in 3 weeks.",
            None,
            "automatic",
        )?;
        let two = db.save_memory(
            "detail",
            "profile",
            "User has finals in Math and Biology in 2 weeks.",
            None,
            "automatic",
        )?;
        assert_ne!(
            three.id, two.id,
            "documents today's behaviour: a changed value still creates a second row"
        );
        Ok(())
    }

    #[test]
    fn manual_memories_win_retrieval_against_a_crowded_vault() -> anyhow::Result<()> {
        // Reproduces the live phase-1 failure: with ~70 legacy automatic rows,
        // three fresh MANUAL memories (allergy / exam date / football club)
        // must still be retrieved for the queries a user actually asks.
        let temp_dir = std::env::temp_dir().join(format!("gc-db-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&temp_dir)?;
        let db = Db::open(&temp_dir.join("conversations.db"))?;

        // Legacy noise: study-flavoured automatic rows like the real vault had.
        for i in 0..70 {
            db.save_memory(
                "study",
                &format!("Study topic {i}"),
                &format!("Studied mitosis, meiosis and photosynthesis quiz session number {i} for many days"),
                Some(&format!("study:{i}")),
                "automatic",
            )?;
        }
        // The user's three manual adds.
        let allergy = db.add_memory("I'm allergic to peanuts")?;
        let exam = db.add_memory("My exam on organic chemistry is on July 20")?;
        let club = db.add_memory("My favorite football club is Barca")?;

        let hits = |query: &str| -> Vec<i64> {
            db.search_memories_for_prompt(query, 6)
                .unwrap()
                .into_iter()
                .map(|m| m.id)
                .collect()
        };

        let exam_q = hits("how many days until my exam?");
        assert!(
            exam_q.contains(&exam.id),
            "exam memory must be retrieved for an exam question; got ids {exam_q:?}"
        );
        let about_q = hits("what do you know about me?");
        assert!(
            about_q.contains(&allergy.id)
                && about_q.contains(&exam.id)
                && about_q.contains(&club.id),
            "all three manual memories must surface for 'about me'; got ids {about_q:?}"
        );
        let snack_q = hits("recommend me a quick snack for studying");
        assert!(
            snack_q.contains(&allergy.id),
            "allergy must be retrieved for a food question; got ids {snack_q:?}"
        );
        Ok(())
    }

    /// A memory about a dated one-off event must expire after it; a memory with no
    /// date, and a recurring one, must live forever. This is the "chemistry exam
    /// tomorrow still haunting you next week" bug.
    #[test]
    fn dated_memories_expire_but_timeless_ones_do_not() -> anyhow::Result<()> {
        const DAY: i64 = 86_400;
        let t0 = 1_700_000_000i64; // a fixed "now" the memory was said at

        // Relative: "tomorrow" → gone in ~2 days.
        let exam = Db::compute_memory_expiry("User has a chemistry exam tomorrow", t0);
        assert_eq!(exam, Some(t0 + 2 * DAY));

        // No date → never expires.
        assert_eq!(
            Db::compute_memory_expiry("User is allergic to peanuts", t0),
            None
        );
        assert_eq!(
            Db::compute_memory_expiry("User lives in Barcelona", t0),
            None
        );

        // Recurring → never expires even though it names a date.
        assert_eq!(
            Db::compute_memory_expiry("User's birthday is on July 20", t0),
            None
        );

        // Absolute month/day resolves to a real calendar day (+ 2-day grace).
        let dated = Db::compute_memory_expiry("Exam on July 20", t0).expect("should expire");
        let (y, m, d) = Db::civil_from_days((dated - 2 * DAY) / DAY);
        assert_eq!((m, d), (7, 20), "expiry pinned to July 20; got {y}-{m}-{d}");

        // "in 3 days" → four days out.
        assert_eq!(
            Db::compute_memory_expiry("Dentist appointment in 3 days", t0),
            Some(t0 + 4 * DAY)
        );

        // End to end: a past-dated memory is purged; a future one and a timeless
        // one survive.
        let temp_dir = std::env::temp_dir().join(format!("gc-db-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&temp_dir)?;
        let db = Db::open(&temp_dir.join("conversations.db"))?;
        let stale = db.add_memory("I have a chemistry exam tomorrow")?;
        // Force it into the past.
        db.conn.execute(
            "UPDATE memories SET created_at = ?1, expires_at = ?2 WHERE id = ?3",
            params![t0, t0 + 2 * DAY, stale.id],
        )?;
        let keep = db.add_memory("I am allergic to shellfish")?;
        db.purge_expired_memories()?;
        let ids: Vec<i64> = db.list_memories()?.into_iter().map(|m| m.id).collect();
        assert!(
            !ids.contains(&stale.id),
            "the stale exam memory must be purged"
        );
        assert!(ids.contains(&keep.id), "the allergy must survive");
        Ok(())
    }

    /// Expiry is stamped on write, so a memory saved before the feature existed —
    /// or simply never re-saved since — carries `expires_at = NULL`, which the
    /// purge's `IS NOT NULL` filter can never match. That is how a real "exam
    /// tomorrow" note survived four days and kept being asserted as current fact.
    /// The backfill must stamp those rows so they die on schedule, WITHOUT nuking
    /// durable facts that merely mention a date already past when written.
    #[test]
    fn unstamped_memories_are_backfilled_then_purged() -> anyhow::Result<()> {
        const DAY: i64 = 86_400;
        let temp_dir = std::env::temp_dir().join(format!("gc-db-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&temp_dir)?;
        let db = Db::open(&temp_dir.join("conversations.db"))?;
        let four_days_ago = Db::now() - 4 * DAY;

        let haunting = db.add_memory("User is studying Organic Chemistry for an exam tomorrow")?;
        let historical = db.add_memory("User graduated on 2020-06-15")?;
        let timeless = db.add_memory("User is allergic to shellfish")?;
        // Reproduce the real rows: written days ago, never stamped with an expiry.
        for id in [haunting.id, historical.id, timeless.id] {
            db.conn.execute(
                "UPDATE memories SET created_at = ?1, expires_at = NULL WHERE id = ?2",
                params![four_days_ago, id],
            )?;
        }

        // The purge alone is blind to them — this is the bug.
        db.purge_expired_memories()?;
        let ids: Vec<i64> = db.list_memories()?.into_iter().map(|m| m.id).collect();
        assert!(
            ids.contains(&haunting.id),
            "purge cannot see NULL-expiry rows; that is why the exam note haunted"
        );

        db.backfill_memory_expiry()?;
        db.purge_expired_memories()?;
        let ids: Vec<i64> = db.list_memories()?.into_iter().map(|m| m.id).collect();
        assert!(
            !ids.contains(&haunting.id),
            "backfill must stamp the stale exam memory so the purge removes it"
        );
        assert!(
            ids.contains(&historical.id),
            "a date already past when written is history, not a pending event"
        );
        assert!(ids.contains(&timeless.id), "timeless facts must survive");
        Ok(())
    }

    /// Saving an assistant reply must capture its artifact automatically (the hook
    /// lives in add_message so no call site can forget), dedupe re-saves of the same
    /// content, and ignore a page the model never finished.
    #[test]
    fn assistant_replies_store_their_artifacts_once() -> anyhow::Result<()> {
        let temp_dir = std::env::temp_dir().join(format!("gc-db-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&temp_dir)?;
        let db = Db::open(&temp_dir.join("conversations.db"))?;
        let conv_id = db.create_conversation("Artifacts")?;

        let page = format!(
            "Here you go.\n\n<greencube_webpage title=\"BMI Calculator\">\
             <!DOCTYPE html><html><body>{}</body></html></greencube_webpage>",
            "<div>calculator</div>".repeat(20)
        );
        db.add_message(&conv_id, "assistant", &page)?;
        let stored = db.list_artifacts(50)?;
        assert_eq!(stored.len(), 1, "the reply's web page must be captured");
        assert_eq!(stored[0].kind, "webpage");
        assert_eq!(stored[0].title, "BMI Calculator");
        assert!(stored[0].content.contains("<!DOCTYPE html>"));

        // The same page again (a re-save / continuation round) is the same artifact.
        db.add_message(&conv_id, "assistant", &page)?;
        assert_eq!(
            db.list_artifacts(50)?.len(),
            1,
            "identical content must not duplicate"
        );

        // A card artifact takes its kind and title from its own JSON.
        db.add_message(
            &conv_id,
            "assistant",
            "<greencube_artifact>{\"type\":\"quiz\",\"title\":\"Cell Biology\",\"questions\":[]}</greencube_artifact>",
        )?;
        let all = db.list_artifacts(50)?;
        assert_eq!(all.len(), 2);
        assert!(all
            .iter()
            .any(|a| a.kind == "quiz" && a.title == "Cell Biology"));

        // A page the model never closed is not a keepable artifact.
        db.add_message(
            &conv_id,
            "assistant",
            "<greencube_webpage title=\"Periodic Table\"><!DOCTYPE html><html><body>cut off",
        )?;
        assert_eq!(
            db.list_artifacts(50)?.len(),
            2,
            "an unfinished page must not reach the gallery"
        );

        // A plain reply stores nothing.
        db.add_message(&conv_id, "assistant", "Just a normal answer.")?;
        assert_eq!(db.list_artifacts(50)?.len(), 2);
        Ok(())
    }

    /// An artifact is dated when it was BUILT. The backfill stores artifacts from
    /// old replies, so it must carry each message's own time — stamping "now" made
    /// a whole gallery of work claim to have been made in the same minute.
    #[test]
    fn backfilled_artifacts_keep_the_time_they_were_built() -> anyhow::Result<()> {
        let temp_dir = std::env::temp_dir().join(format!("gc-db-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&temp_dir)?;
        let db = Db::open(&temp_dir.join("conversations.db"))?;
        let conv_id = db.create_conversation("Old chat")?;

        let page = format!(
            "<greencube_webpage title=\"Old Page\"><!DOCTYPE html><html><body>{}</body></html></greencube_webpage>",
            "<p>content</p>".repeat(30)
        );
        db.add_message(&conv_id, "assistant", &page)?;

        // Backdate the message the way a pre-artifacts chat looks, then break the
        // artifact's date the way the first backfill did.
        let long_ago = 1_700_000_000i64;
        let message_id: i64 = db.conn.query_row(
            "SELECT id FROM messages WHERE role='assistant' LIMIT 1",
            [],
            |r| r.get(0),
        )?;
        db.conn.execute(
            "UPDATE messages SET created_at = ?1 WHERE id = ?2",
            params![long_ago, message_id],
        )?;
        db.conn
            .execute("UPDATE artifacts SET created_at = 9999999999", [])?;

        assert_eq!(
            db.repair_artifact_created_at()?,
            1,
            "the wrong date must be repaired"
        );
        assert_eq!(
            db.list_artifacts(10)?[0].created_at,
            long_ago,
            "an artifact is dated when it was built, not when the sweep ran"
        );
        // Healthy rows are left alone, so the repair settles to a no-op.
        assert_eq!(
            db.repair_artifact_created_at()?,
            0,
            "repair must be idempotent"
        );
        Ok(())
    }

    #[test]
    fn memory_database_round_trip_and_search() -> anyhow::Result<()> {
        let temp_dir = std::env::temp_dir().join(format!("gc-db-test-{}", uuid::Uuid::new_v4()));
        let db_path = temp_dir.join("conversations.db");

        std::fs::create_dir_all(&temp_dir)?;

        {
            let db = Db::open(&db_path)?;

            let manual = db.add_memory("I like pizza and orange juice")?;
            assert_eq!(manual.source, "manual");

            let workflow = db.save_memory(
                "workflow",
                "Shell preference",
                "Uses PowerShell for local builds",
                Some("workflow:shell"),
                "automatic",
            )?;
            let detail = db.save_memory(
                "detail",
                "Car color",
                "The car we discussed last month was blue",
                Some("detail:car-color"),
                "automatic",
            )?;

            let matches = db.search_memories_for_prompt("PowerShell builds", 5)?;
            assert!(
                matches.iter().any(|memory| memory.id == workflow.id),
                "expected workflow memory to be searchable through FTS"
            );

            let detail_matches = db.search_memories_for_prompt("what color was the car", 5)?;
            assert!(
                detail_matches.iter().any(|memory| memory.id == detail.id),
                "expected detail memory to be searchable through FTS"
            );

            let updated = db.save_memory(
                "workflow",
                "Shell preference",
                "Uses PowerShell and cargo check for local builds",
                Some("workflow:shell"),
                "automatic",
            )?;

            assert_eq!(updated.id, workflow.id);
            assert_eq!(updated.canonical_key.as_deref(), Some("workflow:shell"));
            assert!(updated.content.contains("cargo check"));

            let keywords: String = db.conn.query_row(
                "SELECT keywords FROM memories WHERE id = ?1",
                params![detail.id],
                |row| row.get(0),
            )?;
            assert!(keywords.contains("car"));
            assert!(keywords.contains("blue"));

            let all_memories = db.list_memories()?;
            assert_eq!(all_memories.len(), 3);
            assert!(all_memories.iter().any(|memory| memory.id == manual.id));
            assert!(all_memories.iter().any(|memory| memory.id == workflow.id));
            assert!(all_memories.iter().any(|memory| memory.id == detail.id));

            db.clear_memories()?;
            assert!(db.list_memories()?.is_empty());
        }

        std::fs::remove_dir_all(&temp_dir)?;
        Ok(())
    }

    #[test]
    fn obsidian_notes_can_be_listed_for_vault_view() -> anyhow::Result<()> {
        let temp_dir =
            std::env::temp_dir().join(format!("gc-obsidian-notes-test-{}", uuid::Uuid::new_v4()));
        let db_path = temp_dir.join("conversations.db");
        std::fs::create_dir_all(&temp_dir)?;

        {
            let db = Db::open(&db_path)?;
            db.upsert_obsidian_note(
                "People/Mother.md",
                "C:/Vault/People/Mother.md",
                "Mother",
                "# Mother\nShe likes tea.",
                "Mother\nShe likes tea.",
                "hash-a",
                123,
            )?;

            let notes = db.list_obsidian_notes(10)?;
            assert_eq!(notes.len(), 1);
            assert_eq!(notes[0].relative_path, "People/Mother.md");
            assert_eq!(notes[0].title, "Mother");
            assert!(notes[0].cleaned_text.contains("tea"));
        }

        let _ = std::fs::remove_dir_all(temp_dir);
        Ok(())
    }

    #[test]
    fn obsidian_export_can_update_original_manual_memory() -> anyhow::Result<()> {
        let temp_dir =
            std::env::temp_dir().join(format!("gc-obsidian-export-test-{}", uuid::Uuid::new_v4()));
        let db_path = temp_dir.join("conversations.db");
        std::fs::create_dir_all(&temp_dir)?;

        {
            let db = Db::open(&db_path)?;
            let memory = db.add_memory("The car was blue.")?;
            let updated = db
                .update_memory_from_obsidian_export(memory.id, "The car was green.")?
                .expect("expected linked memory to update");

            assert_eq!(updated.id, memory.id);
            assert_eq!(updated.content, "The car was green.");
            assert_eq!(updated.review_status, "updated");
            assert_eq!(
                updated.previous_content.as_deref(),
                Some("The car was blue.")
            );
            assert!(updated.provenance.contains("obsidian"));
            assert_eq!(db.list_memories()?.len(), 1);
        }

        let _ = std::fs::remove_dir_all(temp_dir);
        Ok(())
    }

    #[test]
    fn archived_detail_memory_still_surfaces_for_specific_callback_query() -> anyhow::Result<()> {
        let temp_dir = std::env::temp_dir().join(format!("gc-db-test-{}", uuid::Uuid::new_v4()));
        let db_path = temp_dir.join("conversations.db");

        std::fs::create_dir_all(&temp_dir)?;

        {
            let db = Db::open(&db_path)?;

            let detail = db.save_memory(
                "detail",
                "Car color",
                "The car from the old story was blue",
                Some("detail:car-color"),
                "automatic",
            )?;

            let old_timestamp = Db::now().saturating_sub(ARCHIVE_PROTECT_RECENT_SECONDS + 60);
            db.conn.execute(
                "UPDATE memories
                 SET created_at = ?1,
                     updated_at = ?1
                 WHERE id = ?2",
                params![old_timestamp, detail.id],
            )?;

            for index in 0..(ACTIVE_AUTOMATIC_MEMORY_LIMIT + ACTIVE_DETAIL_MEMORY_LIMIT + 12) {
                db.save_memory(
                    "workflow",
                    &format!("Workflow {index}"),
                    &format!("Recent build workflow pattern number {index}"),
                    None,
                    "automatic",
                )?;
            }

            db.refresh_memory_archive_state()?;

            let archived: i64 = db.conn.query_row(
                "SELECT archived FROM memories WHERE id = ?1",
                params![detail.id],
                |row| row.get(0),
            )?;
            assert_eq!(archived, 1, "expected the old detail memory to be archived");

            let matches =
                db.search_memories_for_prompt("what color was the car we talked about before", 5)?;
            assert!(
                matches.iter().any(|memory| memory.id == detail.id),
                "expected the archived detail memory to remain retrievable"
            );
            assert_eq!(
                matches.first().map(|memory| memory.id),
                Some(detail.id),
                "expected the specific archived callback fact to rank first"
            );
        }

        std::fs::remove_dir_all(&temp_dir)?;
        Ok(())
    }

    #[test]
    fn age_callback_query_prefers_matching_family_age_detail() -> anyhow::Result<()> {
        let temp_dir = std::env::temp_dir().join(format!("gc-db-test-{}", uuid::Uuid::new_v4()));
        let db_path = temp_dir.join("conversations.db");

        std::fs::create_dir_all(&temp_dir)?;

        {
            let db = Db::open(&db_path)?;

            let mother_age = db.save_memory(
                "detail",
                "Mother age",
                "The user's mother is 49 years old.",
                Some("detail:mother-age"),
                "automatic",
            )?;

            db.save_memory(
                "detail",
                "Weekly workout days",
                "The user's mother is scheduled for 5 workout days each week.",
                Some("detail:weekly-workout-days"),
                "automatic",
            )?;

            let matches = db.search_memories_for_prompt("what is the age of my mother", 3)?;

            assert_eq!(
                matches.first().map(|memory| memory.id),
                Some(mother_age.id),
                "expected the matching family-age detail to rank first"
            );
        }

        std::fs::remove_dir_all(&temp_dir)?;
        Ok(())
    }

    #[test]
    fn named_pet_drinking_detail_is_retrievable() -> anyhow::Result<()> {
        let temp_dir = std::env::temp_dir().join(format!("gc-db-test-{}", uuid::Uuid::new_v4()));
        let db_path = temp_dir.join("conversations.db");

        std::fs::create_dir_all(&temp_dir)?;

        {
            let db = Db::open(&db_path)?;

            let drinking_detail = db.save_memory(
                "detail",
                "Anthony Edwars water drinking",
                "Anthony Edwars, the user's cat, does not drink water.",
                Some("detail:anthony-edwars-water-drinking"),
                "automatic",
            )?;

            let matches = db.search_memories_for_prompt("does anthony edwars drink water", 3)?;

            assert_eq!(
                matches.first().map(|memory| memory.id),
                Some(drinking_detail.id),
                "expected the named pet drinking fact to rank first"
            );
        }

        std::fs::remove_dir_all(&temp_dir)?;
        Ok(())
    }

    #[test]
    fn refined_memory_updates_existing_row_instead_of_creating_duplicate() -> anyhow::Result<()> {
        let temp_dir = std::env::temp_dir().join(format!("gc-db-test-{}", uuid::Uuid::new_v4()));
        let db_path = temp_dir.join("conversations.db");

        std::fs::create_dir_all(&temp_dir)?;

        {
            let db = Db::open(&db_path)?;

            let initial = db.save_memory(
                "profile",
                "User name",
                "Pawel",
                Some("profile:user-name"),
                "automatic",
            )?;

            let refined = db.save_memory(
                "profile",
                "User name",
                "Pawel Kazimierczak",
                Some("profile:user-name"),
                "automatic",
            )?;

            assert_eq!(
                refined.id, initial.id,
                "expected refinement to update the same row"
            );
            assert_eq!(refined.support_count, 2);
            assert_eq!(refined.review_status, "updated");
            assert_eq!(refined.previous_content.as_deref(), Some("Pawel"));
            assert_eq!(refined.previous_updated_at, Some(initial.updated_at));
            assert_eq!(refined.provenance, "automatic");

            let memories = db.list_memories()?;
            let name_memories = memories
                .iter()
                .filter(|memory| memory.memory_type == "profile")
                .collect::<Vec<_>>();
            assert_eq!(
                name_memories.len(),
                1,
                "expected only one profile memory to remain"
            );
            assert_eq!(name_memories[0].content, "Pawel Kazimierczak");
        }

        std::fs::remove_dir_all(&temp_dir)?;
        Ok(())
    }

    #[test]
    fn conflicting_memory_keeps_history_and_provenance() -> anyhow::Result<()> {
        let temp_dir = std::env::temp_dir().join(format!("gc-db-test-{}", uuid::Uuid::new_v4()));
        let db_path = temp_dir.join("conversations.db");

        std::fs::create_dir_all(&temp_dir)?;

        {
            let db = Db::open(&db_path)?;

            let initial = db.save_memory(
                "detail",
                "Favorite color",
                "The user's favorite color is blue.",
                Some("detail:favorite-color"),
                "automatic",
            )?;

            let updated = db.save_memory(
                "detail",
                "Favorite color",
                "The user's favorite color is red.",
                Some("detail:favorite-color"),
                "manual",
            )?;

            assert_eq!(updated.id, initial.id);
            assert_eq!(updated.review_status, "conflicted");
            assert_eq!(
                updated.previous_content.as_deref(),
                Some("The user's favorite color is blue.")
            );
            assert_eq!(updated.previous_updated_at, Some(initial.updated_at));
            assert_eq!(updated.support_count, 2);
            assert_eq!(updated.provenance, "automatic, manual");

            let stored = db
                .find_memory_by_canonical_key("detail:favorite-color")?
                .expect("expected favorite color memory to exist");
            assert_eq!(stored.id, initial.id);
            assert_eq!(stored.review_status, "conflicted");
            assert_eq!(
                stored.previous_content.as_deref(),
                Some("The user's favorite color is blue.")
            );
            assert_eq!(stored.provenance, "automatic, manual");
        }

        std::fs::remove_dir_all(&temp_dir)?;
        Ok(())
    }

    #[test]
    fn identical_content_for_different_subjects_stays_separate() -> anyhow::Result<()> {
        let temp_dir = std::env::temp_dir().join(format!("gc-db-test-{}", uuid::Uuid::new_v4()));
        let db_path = temp_dir.join("conversations.db");

        std::fs::create_dir_all(&temp_dir)?;

        {
            let db = Db::open(&db_path)?;

            let cat_name = db.save_memory(
                "detail",
                "Cat name",
                "The name is Luna.",
                Some("detail:cat-name"),
                "automatic",
            )?;

            let mother_name = db.save_memory(
                "detail",
                "Mother name",
                "The name is Luna.",
                Some("detail:mother-name"),
                "automatic",
            )?;

            assert_ne!(mother_name.id, cat_name.id);

            let memories = db.list_memories()?;
            let matching = memories
                .iter()
                .filter(|memory| memory.content == "The name is Luna.")
                .collect::<Vec<_>>();
            assert_eq!(matching.len(), 2);
        }

        std::fs::remove_dir_all(&temp_dir)?;
        Ok(())
    }

    #[test]
    fn rewinding_conversation_invalidates_compacted_summary() -> anyhow::Result<()> {
        let temp_dir = std::env::temp_dir().join(format!("gc-db-test-{}", uuid::Uuid::new_v4()));
        let db_path = temp_dir.join("conversations.db");

        std::fs::create_dir_all(&temp_dir)?;

        {
            let db = Db::open(&db_path)?;
            let conv_id = db.create_conversation("Compaction rewind test")?;
            db.add_message(&conv_id, "user", "First question about budgets")?;
            db.add_message(&conv_id, "assistant", "Budget is 1200 EUR.")?;
            db.add_message(&conv_id, "user", "Second question about dates")?;
            db.add_message(&conv_id, "assistant", "Deadline is May 14.")?;

            let all = db.load_messages(&conv_id)?;
            assert_eq!(all.len(), 4);

            db.upsert_conversation_summary(&conv_id, "- Budget is 1200 EUR.", all[1].id)?;
            let stored = db.get_conversation_summary(&conv_id)?;
            assert!(stored.is_some());

            // Editing/rewinding from user turn 1 must clear the stored summary so
            // stale context cannot leak back into the edited branch.
            let removed = db.remove_from_user_turn(&conv_id, 1)?;
            assert_eq!(removed, 2);
            assert!(db.get_conversation_summary(&conv_id)?.is_none());
        }

        std::fs::remove_dir_all(&temp_dir)?;
        Ok(())
    }
}
