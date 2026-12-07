use chrono::Utc;
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

#[derive(Clone)]
pub struct AppState {
    pub db: Arc<Mutex<Connection>>,
    pub catalog: Arc<AppCatalog>,
    pub db_path: PathBuf,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PitchEntry {
    pub surface: String,
    pub reading: String,
    pub accent: i32,
    pub meaning: String,
    pub level: String,
    #[serde(default)]
    pub note: Option<String>,
}

#[derive(Debug)]
pub struct AppCatalog {
    pub seed_raw: Value,
    pub enriched_raw: Value,
    pub kana_rows: Value,
    pub all_kana: Vec<Value>,
    pub courses: Vec<Value>,
    pub curriculum: Vec<Value>,
    pub pronunciation_coaches: Vec<Value>,
    pub listening_catalog: Vec<Value>,
    pub output_catalog: Vec<Value>,
    pub conjugation_catalog: Vec<Value>,
    pub kanji_catalog: Vec<Value>,
    pub cloze_catalog: Vec<Value>,
    pub graded_readings: Vec<Value>,
    pub pitch_dictionary: Vec<PitchEntry>,
    pub pitch_by_surface: HashMap<String, PitchEntry>,
    pub knowledge_by_id: HashMap<String, Value>,
    pub explanations_by_item: HashMap<String, Value>,
    pub questions_by_id: HashMap<String, Value>,
    pub questions_by_item: HashMap<String, Vec<Value>>,
    pub item_level_map: HashMap<String, String>,
}

impl AppCatalog {
    pub fn load(data_dir: &Path) -> Result<Self, String> {
        let seed_path = data_dir.join("seed-bundle.json");
        let enriched_path = data_dir.join("enriched-features.json");

        let seed_str = fs::read_to_string(&seed_path)
            .map_err(|e| format!("Failed to read {}: {}", seed_path.display(), e))?;
        let enriched_str = fs::read_to_string(&enriched_path)
            .map_err(|e| format!("Failed to read {}: {}", enriched_path.display(), e))?;

        let seed_raw: Value = serde_json::from_str(&seed_str)
            .map_err(|e| format!("Invalid seed-bundle.json: {}", e))?;
        let enriched_raw: Value = serde_json::from_str(&enriched_str)
            .map_err(|e| format!("Invalid enriched-features.json: {}", e))?;

        let kana_rows = seed_raw.get("kanaRows").cloned().unwrap_or(Value::Array(vec![]));
        let all_kana = seed_raw
            .get("allKana")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();
        let courses = seed_raw
            .get("curriculumCourses")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();
        let curriculum = seed_raw
            .get("allCurriculum")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();
        let pronunciation_coaches = seed_raw
            .get("pronunciationCoaches")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();
        let listening_catalog = seed_raw
            .get("listeningCatalog")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();
        let output_catalog = seed_raw
            .get("outputCatalog")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();

        let conjugation_catalog = enriched_raw
            .get("conjugationCatalog")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();
        let kanji_catalog = enriched_raw
            .get("kanjiCatalog")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();
        let cloze_catalog = enriched_raw
            .get("clozeGrammarCatalog")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();
        let graded_readings = enriched_raw
            .get("gradedReadings")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();

        let pitch_dictionary: Vec<PitchEntry> = enriched_raw
            .get("pitchDictionary")
            .cloned()
            .and_then(|v| serde_json::from_value(v).ok())
            .unwrap_or_default();

        let mut pitch_by_surface = HashMap::new();
        for entry in &pitch_dictionary {
            pitch_by_surface
                .entry(entry.surface.clone())
                .or_insert_with(|| entry.clone());
        }

        let mut knowledge_by_id = HashMap::new();
        let mut explanations_by_item = HashMap::new();
        let mut questions_by_id = HashMap::new();
        let mut questions_by_item: HashMap<String, Vec<Value>> = HashMap::new();
        let mut item_level_map = HashMap::new();

        // Index kana core
        if let Some(kana_core) = seed_raw.get("kanaCoreSeed") {
            if let Some(items) = kana_core.get("knowledgeItems").and_then(|v| v.as_array()) {
                for item in items {
                    if let Some(id) = item.get("id").and_then(|v| v.as_str()) {
                        knowledge_by_id.insert(id.to_string(), item.clone());
                        item_level_map.insert(id.to_string(), "kana".to_string());
                    }
                }
            }
            if let Some(qts) = kana_core.get("questionTemplates").and_then(|v| v.as_array()) {
                for qt in qts {
                    if let Some(id) = qt.get("id").and_then(|v| v.as_str()) {
                        questions_by_id.insert(id.to_string(), qt.clone());
                    }
                    if let Some(item_id) = qt.get("primaryKnowledgeItemId").and_then(|v| v.as_str()) {
                        questions_by_item
                            .entry(item_id.to_string())
                            .or_default()
                            .push(qt.clone());
                    }
                }
            }
        }

        // Index all curriculum topics
        for topic_def in &curriculum {
            let level = topic_def
                .get("topic")
                .and_then(|t| t.get("courseId"))
                .and_then(|v| v.as_str())
                .unwrap_or("course-n5")
                .replace("course-", "");

            if let Some(items) = topic_def.get("knowledgeItems").and_then(|v| v.as_array()) {
                for item in items {
                    if let Some(id) = item.get("id").and_then(|v| v.as_str()) {
                        knowledge_by_id.insert(id.to_string(), item.clone());
                        item_level_map.insert(id.to_string(), level.clone());
                    }
                }
            }
            if let Some(exps) = topic_def.get("explanations").and_then(|v| v.as_array()) {
                for exp in exps {
                    if let Some(item_id) = exp.get("knowledgeItemId").and_then(|v| v.as_str()) {
                        explanations_by_item.insert(item_id.to_string(), exp.clone());
                    }
                }
            }
            if let Some(qts) = topic_def.get("questionTemplates").and_then(|v| v.as_array()) {
                for qt in qts {
                    if let Some(id) = qt.get("id").and_then(|v| v.as_str()) {
                        questions_by_id.insert(id.to_string(), qt.clone());
                    }
                    if let Some(item_id) = qt.get("primaryKnowledgeItemId").and_then(|v| v.as_str()) {
                        questions_by_item
                            .entry(item_id.to_string())
                            .or_default()
                            .push(qt.clone());
                    }
                }
            }
        }

        Ok(Self {
            seed_raw,
            enriched_raw,
            kana_rows,
            all_kana,
            courses,
            curriculum,
            pronunciation_coaches,
            listening_catalog,
            output_catalog,
            conjugation_catalog,
            kanji_catalog,
            cloze_catalog,
            graded_readings,
            pitch_dictionary,
            pitch_by_surface,
            knowledge_by_id,
            explanations_by_item,
            questions_by_id,
            questions_by_item,
            item_level_map,
        })
    }
}

pub fn init_sqlite(db_path: &Path, data_dir: &Path, catalog: &AppCatalog) -> Result<Connection, String> {
    let conn = Connection::open(db_path).map_err(|e| format!("Open SQLite failed: {}", e))?;

    conn.execute_batch(
        "
        PRAGMA journal_mode = WAL;
        PRAGMA synchronous = NORMAL;
        PRAGMA temp_store = MEMORY;
        PRAGMA cache_size = -32000;

        CREATE TABLE IF NOT EXISTS users (
            id TEXT PRIMARY KEY,
            displayName TEXT NOT NULL,
            createdAt TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS daily_goals (
            userId TEXT PRIMARY KEY,
            targetMinutes INTEGER NOT NULL DEFAULT 15,
            updatedAt TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS user_learning_preferences (
            userId TEXT PRIMARY KEY,
            startMode TEXT NOT NULL,
            currentLevel TEXT NOT NULL,
            currentTopicId TEXT,
            placementAttemptId TEXT,
            updatedAt TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS kana_mode_progress (
            id TEXT PRIMARY KEY,
            userId TEXT NOT NULL,
            itemId TEXT NOT NULL,
            mode TEXT NOT NULL,
            status TEXT NOT NULL,
            srsLevel INTEGER NOT NULL DEFAULT 0,
            correctCount INTEGER NOT NULL DEFAULT 0,
            wrongCount INTEGER NOT NULL DEFAULT 0,
            streak INTEGER NOT NULL DEFAULT 0,
            lastPracticedAt TEXT,
            nextReviewAt TEXT,
            UNIQUE(userId, itemId, mode)
        );

        CREATE TABLE IF NOT EXISTS pronunciation_progress (
            id TEXT PRIMARY KEY,
            userId TEXT NOT NULL,
            itemId TEXT NOT NULL,
            status TEXT NOT NULL,
            practiceCount INTEGER NOT NULL DEFAULT 0,
            lastPracticedAt TEXT NOT NULL,
            lastSelfRating TEXT NOT NULL,
            UNIQUE(userId, itemId)
        );

        CREATE TABLE IF NOT EXISTS mistake_records (
            id TEXT PRIMARY KEY,
            userId TEXT NOT NULL,
            itemId TEXT NOT NULL,
            mode TEXT NOT NULL,
            direction TEXT NOT NULL,
            wrongCount INTEGER NOT NULL DEFAULT 1,
            lastWrongAt TEXT,
            lastCorrectAt TEXT,
            active INTEGER NOT NULL DEFAULT 1,
            UNIQUE(userId, itemId, mode, direction)
        );

        CREATE TABLE IF NOT EXISTS memory_states (
            userId TEXT NOT NULL,
            knowledgeItemId TEXT NOT NULL,
            dueAt TEXT NOT NULL,
            stability REAL NOT NULL,
            difficulty REAL NOT NULL,
            elapsedDays INTEGER NOT NULL DEFAULT 0,
            scheduledDays INTEGER NOT NULL DEFAULT 0,
            reps INTEGER NOT NULL DEFAULT 0,
            lapses INTEGER NOT NULL DEFAULT 0,
            learningState TEXT NOT NULL,
            lastReviewAt TEXT,
            lastRating TEXT,
            updatedAt TEXT NOT NULL,
            PRIMARY KEY(userId, knowledgeItemId)
        );

        CREATE TABLE IF NOT EXISTS mastery_states (
            userId TEXT NOT NULL,
            knowledgeItemId TEXT NOT NULL,
            level TEXT NOT NULL,
            score REAL NOT NULL,
            totalAttempts INTEGER NOT NULL DEFAULT 0,
            correctAttempts INTEGER NOT NULL DEFAULT 0,
            updatedAt TEXT NOT NULL,
            PRIMARY KEY(userId, knowledgeItemId)
        );

        CREATE TABLE IF NOT EXISTS answer_events (
            id TEXT PRIMARY KEY,
            userId TEXT NOT NULL,
            knowledgeItemId TEXT NOT NULL,
            questionType TEXT NOT NULL,
            skill TEXT NOT NULL,
            isCorrect INTEGER NOT NULL,
            responseTimeMs INTEGER NOT NULL DEFAULT 0,
            rating TEXT NOT NULL,
            submittedText TEXT NOT NULL DEFAULT '',
            occurredAt TEXT NOT NULL,
            studyDate TEXT NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_answer_events_date ON answer_events(userId, studyDate);

        CREATE TABLE IF NOT EXISTS study_sessions (
            id TEXT PRIMARY KEY,
            userId TEXT NOT NULL,
            date TEXT NOT NULL,
            status TEXT NOT NULL,
            targetMinutes INTEGER NOT NULL,
            startedAt TEXT NOT NULL,
            completedAt TEXT,
            summaryJson TEXT,
            UNIQUE(userId, date)
        );

        CREATE TABLE IF NOT EXISTS session_tasks (
            id TEXT PRIMARY KEY,
            sessionId TEXT NOT NULL,
            userId TEXT NOT NULL,
            orderIndex INTEGER NOT NULL,
            segment TEXT NOT NULL,
            status TEXT NOT NULL,
            knowledgeItemId TEXT NOT NULL,
            questionTemplateId TEXT NOT NULL,
            questionType TEXT NOT NULL,
            promptJson TEXT NOT NULL,
            answerJson TEXT NOT NULL,
            explanationJson TEXT,
            resultJson TEXT,
            completedAt TEXT
        );
        CREATE INDEX IF NOT EXISTS idx_session_tasks_session ON session_tasks(sessionId, orderIndex);

        CREATE TABLE IF NOT EXISTS listening_progress (
            userId TEXT NOT NULL,
            knowledgeItemId TEXT NOT NULL,
            playCount INTEGER NOT NULL DEFAULT 0,
            slowPlayCount INTEGER NOT NULL DEFAULT 0,
            transcriptRevealCount INTEGER NOT NULL DEFAULT 0,
            dictationAttemptCount INTEGER NOT NULL DEFAULT 0,
            dictationBestScore REAL NOT NULL DEFAULT 0,
            shadowingAttemptCount INTEGER NOT NULL DEFAULT 0,
            shadowingStatus TEXT NOT NULL DEFAULT 'unseen',
            completedSessionCount INTEGER NOT NULL DEFAULT 0,
            loopStatus TEXT NOT NULL DEFAULT 'not_started',
            loopStage TEXT NOT NULL DEFAULT 'initial',
            loopPhase TEXT NOT NULL DEFAULT 'blind_listening',
            currentSentenceIndex INTEGER NOT NULL DEFAULT 0,
            difficultyRating TEXT,
            loopCycle INTEGER NOT NULL DEFAULT 1,
            nextLoopReviewAt TEXT,
            lastPracticedAt TEXT,
            updatedAt TEXT NOT NULL,
            PRIMARY KEY(userId, knowledgeItemId)
        );

        CREATE TABLE IF NOT EXISTS output_progress (
            userId TEXT NOT NULL,
            taskId TEXT NOT NULL,
            practiceCount INTEGER NOT NULL DEFAULT 0,
            completionCount INTEGER NOT NULL DEFAULT 0,
            hintRevealCount INTEGER NOT NULL DEFAULT 0,
            sampleRevealCount INTEGER NOT NULL DEFAULT 0,
            lastSubmission TEXT,
            lastSelfRating TEXT,
            bestScore REAL NOT NULL DEFAULT 0,
            status TEXT NOT NULL DEFAULT 'new',
            lastPracticedAt TEXT,
            updatedAt TEXT NOT NULL,
            PRIMARY KEY(userId, taskId)
        );

        CREATE TABLE IF NOT EXISTS reading_documents (
            id TEXT PRIMARY KEY,
            userId TEXT NOT NULL,
            title TEXT NOT NULL,
            summary TEXT NOT NULL DEFAULT '',
            body TEXT NOT NULL,
            level TEXT NOT NULL,
            sourceUrl TEXT,
            isPreset INTEGER NOT NULL DEFAULT 0,
            createdAt TEXT NOT NULL,
            updatedAt TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS reader_saved_items (
            id TEXT PRIMARY KEY,
            userId TEXT NOT NULL,
            documentId TEXT NOT NULL,
            itemType TEXT NOT NULL,
            surface TEXT NOT NULL,
            surfaceHash TEXT NOT NULL,
            reading TEXT NOT NULL DEFAULT '',
            pitchAccent INTEGER,
            meaning TEXT NOT NULL,
            contextSentence TEXT NOT NULL,
            knowledgeItemId TEXT NOT NULL,
            createdAt TEXT NOT NULL,
            UNIQUE(userId, surfaceHash)
        );

        CREATE TABLE IF NOT EXISTS conjugation_progress (
            userId TEXT NOT NULL,
            wordId TEXT NOT NULL,
            formCode TEXT NOT NULL,
            correctCount INTEGER NOT NULL DEFAULT 0,
            wrongCount INTEGER NOT NULL DEFAULT 0,
            streak INTEGER NOT NULL DEFAULT 0,
            lastPracticedAt TEXT NOT NULL,
            PRIMARY KEY(userId, wordId, formCode)
        );

        CREATE TABLE IF NOT EXISTS kanji_progress (
            userId TEXT NOT NULL,
            kanjiId TEXT NOT NULL,
            status TEXT NOT NULL DEFAULT 'learning',
            correctCount INTEGER NOT NULL DEFAULT 0,
            wrongCount INTEGER NOT NULL DEFAULT 0,
            lastPracticedAt TEXT NOT NULL,
            PRIMARY KEY(userId, kanjiId)
        );

        CREATE TABLE IF NOT EXISTS cloze_progress (
            userId TEXT NOT NULL,
            clozeId TEXT NOT NULL,
            correctCount INTEGER NOT NULL DEFAULT 0,
            wrongCount INTEGER NOT NULL DEFAULT 0,
            streak INTEGER NOT NULL DEFAULT 0,
            lastPracticedAt TEXT NOT NULL,
            PRIMARY KEY(userId, clozeId)
        );

        CREATE TABLE IF NOT EXISTS placement_records (
            id TEXT PRIMARY KEY,
            userId TEXT NOT NULL,
            recommendedLevel TEXT NOT NULL,
            scorePercent INTEGER NOT NULL,
            detailJson TEXT NOT NULL,
            createdAt TEXT NOT NULL
        );
        ",
    )
    .map_err(|e| format!("Schema init failed: {}", e))?;

    let now = Utc::now().to_rfc3339();

    // Ensure local-user exists
    conn.execute(
        "INSERT OR IGNORE INTO users (id, displayName, createdAt) VALUES ('local-user', '本地学习者', ?1)",
        params![now],
    )
    .map_err(|e| e.to_string())?;

    // Import legacy user seed on first initialization if kana_mode_progress is empty
    let existing_kana_count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM kana_mode_progress WHERE userId = 'local-user'",
            [],
            |r| r.get(0),
        )
        .unwrap_or(0);

    let legacy_path = data_dir.join("legacy-user-seed.json");
    if existing_kana_count == 0 && legacy_path.exists() {
        if let Ok(legacy_str) = fs::read_to_string(&legacy_path) {
            if let Ok(legacy_val) = serde_json::from_str::<Value>(&legacy_str) {
                let goal_min = legacy_val
                    .get("dailyGoalMinutes")
                    .and_then(|v| v.as_i64())
                    .unwrap_or(20);
                let _ = conn.execute(
                    "INSERT OR IGNORE INTO daily_goals (userId, targetMinutes, updatedAt) VALUES ('local-user', ?1, ?2)",
                    params![goal_min, now],
                );

                if let Some(records) = legacy_val.get("kanaModeProgress").and_then(|v| v.as_array()) {
                    for rec in records {
                        let _ = conn.execute(
                            "INSERT OR IGNORE INTO kana_mode_progress
                             (id, userId, itemId, mode, status, srsLevel, correctCount, wrongCount, streak, lastPracticedAt, nextReviewAt)
                             VALUES (?1, 'local-user', ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                            params![
                                rec.get("id").and_then(|v| v.as_str()).unwrap_or(""),
                                rec.get("itemId").and_then(|v| v.as_str()).unwrap_or(""),
                                rec.get("mode").and_then(|v| v.as_str()).unwrap_or("recognition"),
                                rec.get("status").and_then(|v| v.as_str()).unwrap_or("learning"),
                                rec.get("srsLevel").and_then(|v| v.as_i64()).unwrap_or(1),
                                rec.get("correctCount").and_then(|v| v.as_i64()).unwrap_or(1),
                                rec.get("wrongCount").and_then(|v| v.as_i64()).unwrap_or(0),
                                rec.get("streak").and_then(|v| v.as_i64()).unwrap_or(1),
                                rec.get("lastPracticedAt").and_then(|v| v.as_str()),
                                rec.get("nextReviewAt").and_then(|v| v.as_str()),
                            ],
                        );
                    }
                }
            }
        }
    }

    conn.execute(
        "INSERT OR IGNORE INTO daily_goals (userId, targetMinutes, updatedAt) VALUES ('local-user', 15, ?1)",
        params![now],
    )
    .map_err(|e| e.to_string())?;

    // Seed graded reading documents so Reading Lab is immediately rich out of the box
    for doc in &catalog.graded_readings {
        let id = doc.get("id").and_then(|v| v.as_str()).unwrap_or_default();
        let title = doc.get("title").and_then(|v| v.as_str()).unwrap_or_default();
        let summary = doc.get("summary").and_then(|v| v.as_str()).unwrap_or_default();
        let level = doc
            .get("level")
            .and_then(|v| v.as_str())
            .unwrap_or("N5")
            .to_lowercase();
        let sentences = doc
            .get("sentences")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();
        let body: String = sentences
            .iter()
            .filter_map(|s| s.get("japanese").and_then(|v| v.as_str()))
            .collect::<Vec<_>>()
            .join("\n");

        if !id.is_empty() && !body.is_empty() {
            let _ = conn.execute(
                "INSERT OR IGNORE INTO reading_documents
                 (id, userId, title, summary, body, level, sourceUrl, isPreset, createdAt, updatedAt)
                 VALUES (?1, 'local-user', ?2, ?3, ?4, ?5, NULL, 1, ?6, ?6)",
                params![id, title, summary, body, level, now],
            );
        }
    }

    Ok(conn)
}
