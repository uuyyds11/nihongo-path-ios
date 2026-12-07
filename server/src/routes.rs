use crate::db::{AppState, PitchEntry};
use crate::fsrs::{
    compute_mastery_level, levenshtein_similarity, normalize_jp_answer, schedule_fsrs, MemoryState,
    Rating,
};
use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    response::IntoResponse,
    routing::{delete, get, post},
    Json, Router,
};
use chrono::{Duration, Utc};
use rusqlite::{params, OptionalExtension};
use serde::Deserialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use uuid::Uuid;

const USER_ID: &str = "local-user";

pub fn api_router() -> Router<AppState> {
    Router::new()
        .route("/health", get(health_handler))
        .route("/dashboard", get(dashboard_handler))
        .route("/learning-path", get(get_learning_path).post(set_learning_path))
        .route("/placement/questions", get(get_placement_questions))
        .route("/placement/complete", post(complete_placement))
        .route("/session/today", get(get_today_session))
        .route("/session/goal", post(update_daily_goal))
        .route("/session/answer", post(submit_session_answer))
        .route("/session/complete", post(complete_session))
        .route("/kana", get(get_kana_data))
        .route("/practice/kana-mode", post(practice_kana_mode))
        .route("/practice/pronunciation", post(practice_pronunciation))
        .route("/conjugation", get(get_conjugation_data))
        .route("/conjugation/answer", post(submit_conjugation_answer))
        .route("/kanji", get(get_kanji_data))
        .route("/kanji/practice", post(practice_kanji))
        .route("/cloze", get(get_cloze_data))
        .route("/cloze/answer", post(submit_cloze_answer))
        .route(
            "/reading/documents",
            get(list_reading_docs).post(create_reading_doc),
        )
        .route(
            "/reading/documents/{id}",
            get(get_reading_doc).delete(delete_reading_doc),
        )
        .route(
            "/reading/saved-items",
            get(list_saved_reading_items).post(save_reading_item),
        )
        .route("/reading/saved-items/{id}", delete(delete_saved_reading_item))
        .route("/reading/practice", post(practice_saved_reading_item))
        .route("/listening", get(list_listening))
        .route("/listening/{id}", get(get_listening_workspace))
        .route("/listening/{id}/event", post(post_listening_event))
        .route("/listening/{id}/dictation", post(post_listening_dictation))
        .route("/listening/{id}/shadowing", post(post_listening_shadowing))
        .route("/listening/{id}/loop", post(post_listening_loop))
        .route("/output", get(list_output_tasks))
        .route("/output/{id}", get(get_output_workspace))
        .route("/output/{id}/submit", post(submit_output_task))
        .route("/output/{id}/self-rating", post(rate_output_task))
        .route("/library", get(get_library_overview))
        .route("/library/{topic_code}", get(get_topic_detail))
        .route("/review", get(get_review_center))
        .route("/growth", get(get_growth_report))
        .route("/search", get(search_all))
        .route("/backup/export", get(export_backup))
        .route("/backup/import", post(import_backup))
}

async fn health_handler() -> Json<Value> {
    Json(json!({ "ok": true, "engine": "rust-axum-sqlite", "version": "2.0.0" }))
}

fn record_fsrs_event(
    conn: &rusqlite::Connection,
    item_id: &str,
    question_type: &str,
    skill: &str,
    is_correct: bool,
    response_ms: i64,
    rating: Rating,
    submitted_text: &str,
) -> MemoryState {
    let now = Utc::now();
    let now_iso = now.to_rfc3339();
    let today = now.format("%Y-%m-%d").to_string();

    let prev_state: Option<MemoryState> = conn
        .query_row(
            "SELECT dueAt, stability, difficulty, elapsedDays, scheduledDays, reps, lapses, learningState, lastReviewAt, lastRating
             FROM memory_states WHERE userId = ?1 AND knowledgeItemId = ?2",
            params![USER_ID, item_id],
            |r| {
                Ok(MemoryState {
                    due_at: r.get(0)?,
                    stability: r.get(1)?,
                    difficulty: r.get(2)?,
                    elapsed_days: r.get(3)?,
                    scheduled_days: r.get(4)?,
                    reps: r.get(5)?,
                    lapses: r.get(6)?,
                    learning_state: r.get(7)?,
                    last_review_at: r.get(8)?,
                    last_rating: r.get(9)?,
                })
            },
        )
        .optional()
        .unwrap_or(None);

    let next_mem = schedule_fsrs(prev_state.as_ref(), rating);

    let _ = conn.execute(
        "INSERT INTO memory_states
         (userId, knowledgeItemId, dueAt, stability, difficulty, elapsedDays, scheduledDays, reps, lapses, learningState, lastReviewAt, lastRating, updatedAt)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)
         ON CONFLICT(userId, knowledgeItemId) DO UPDATE SET
           dueAt = excluded.dueAt,
           stability = excluded.stability,
           difficulty = excluded.difficulty,
           elapsedDays = excluded.elapsedDays,
           scheduledDays = excluded.scheduledDays,
           reps = excluded.reps,
           lapses = excluded.lapses,
           learningState = excluded.learningState,
           lastReviewAt = excluded.lastReviewAt,
           lastRating = excluded.lastRating,
           updatedAt = excluded.updatedAt",
        params![
            USER_ID,
            item_id,
            next_mem.due_at,
            next_mem.stability,
            next_mem.difficulty,
            next_mem.elapsed_days,
            next_mem.scheduled_days,
            next_mem.reps,
            next_mem.lapses,
            next_mem.learning_state,
            next_mem.last_review_at,
            next_mem.last_rating,
            now_iso
        ],
    );

    let prev_counts: (i64, i64) = conn
        .query_row(
            "SELECT totalAttempts, correctAttempts FROM mastery_states WHERE userId = ?1 AND knowledgeItemId = ?2",
            params![USER_ID, item_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .unwrap_or(None)
        .unwrap_or((0, 0));

    let total_attempts = prev_counts.0 + 1;
    let correct_attempts = prev_counts.1 + if is_correct { 1 } else { 0 };
    let (level, score) = compute_mastery_level(total_attempts, correct_attempts, next_mem.stability);

    let _ = conn.execute(
        "INSERT INTO mastery_states (userId, knowledgeItemId, level, score, totalAttempts, correctAttempts, updatedAt)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
         ON CONFLICT(userId, knowledgeItemId) DO UPDATE SET
           level = excluded.level,
           score = excluded.score,
           totalAttempts = excluded.totalAttempts,
           correctAttempts = excluded.correctAttempts,
           updatedAt = excluded.updatedAt",
        params![USER_ID, item_id, level, score, total_attempts, correct_attempts, now_iso],
    );

    let _ = conn.execute(
        "INSERT INTO answer_events
         (id, userId, knowledgeItemId, questionType, skill, isCorrect, responseTimeMs, rating, submittedText, occurredAt, studyDate)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
        params![
            Uuid::new_v4().to_string(),
            USER_ID,
            item_id,
            question_type,
            skill,
            if is_correct { 1 } else { 0 },
            response_ms,
            rating.as_str(),
            submitted_text,
            now_iso,
            today
        ],
    );

    next_mem
}

fn build_heatmap_and_forecast(conn: &rusqlite::Connection) -> (Vec<Value>, Vec<Value>, i64) {
    let today = Utc::now().date_naive();

    // Daily counts for last 112 days (16 weeks)
    let mut day_counts: HashMap<String, i64> = HashMap::new();
    if let Ok(mut stmt) = conn.prepare(
        "SELECT studyDate, COUNT(*) FROM answer_events WHERE userId = ?1 GROUP BY studyDate",
    ) {
        if let Ok(rows) = stmt.query_map(params![USER_ID], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))
        }) {
            for row in rows.flatten() {
                day_counts.insert(row.0, row.1);
            }
        }
    }
    if let Ok(mut stmt) = conn.prepare(
        "SELECT date FROM study_sessions WHERE userId = ?1 AND status = 'completed'",
    ) {
        if let Ok(rows) = stmt.query_map(params![USER_ID], |r| r.get::<_, String>(0)) {
            for d in rows.flatten() {
                day_counts.entry(d).or_insert(5);
            }
        }
    }

    let mut heatmap = Vec::with_capacity(112);
    for i in (0..112).rev() {
        let d = today - Duration::days(i);
        let ds = d.format("%Y-%m-%d").to_string();
        let count = *day_counts.get(&ds).unwrap_or(&0);
        heatmap.push(json!({ "date": ds, "count": count }));
    }

    // Calculate streak
    let mut streak = 0i64;
    let mut cursor = today;
    loop {
        let ds = cursor.format("%Y-%m-%d").to_string();
        if *day_counts.get(&ds).unwrap_or(&0) > 0 {
            streak += 1;
            cursor -= Duration::days(1);
        } else if cursor == today {
            // Check yesterday if not studied yet today
            cursor -= Duration::days(1);
            let ys = cursor.format("%Y-%m-%d").to_string();
            if *day_counts.get(&ys).unwrap_or(&0) > 0 {
                continue;
            } else {
                break;
            }
        } else {
            break;
        }
    }

    // 7-day FSRS review forecast
    let mut due_dates: Vec<String> = Vec::new();
    if let Ok(mut stmt) =
        conn.prepare("SELECT substr(dueAt, 1, 10) FROM memory_states WHERE userId = ?1")
    {
        if let Ok(rows) = stmt.query_map(params![USER_ID], |r| r.get::<_, String>(0)) {
            for d in rows.flatten() {
                due_dates.push(d);
            }
        }
    }

    let today_str = today.format("%Y-%m-%d").to_string();
    let mut forecast = Vec::with_capacity(7);
    for offset in 0..7 {
        let target = today + Duration::days(offset);
        let ts = target.format("%Y-%m-%d").to_string();
        let count = if offset == 0 {
            due_dates.iter().filter(|d| d.as_str() <= today_str.as_str()).count()
        } else {
            due_dates.iter().filter(|d| d.as_str() == ts.as_str()).count()
        };
        let label = match offset {
            0 => "今天".to_string(),
            1 => "明天".to_string(),
            _ => target.format("%m/%d").to_string(),
        };
        forecast.push(json!({
            "date": ts,
            "label": label,
            "dueCount": count
        }));
    }

    (heatmap, forecast, streak)
}

async fn dashboard_handler(State(state): State<AppState>) -> Json<Value> {
    let conn = state.db.lock().unwrap();
    let now_iso = Utc::now().to_rfc3339();

    let preference: Option<Value> = conn
        .query_row(
            "SELECT startMode, currentLevel, currentTopicId, updatedAt FROM user_learning_preferences WHERE userId = ?1",
            params![USER_ID],
            |r| {
                Ok(json!({
                    "startMode": r.get::<_, String>(0)?,
                    "currentLevel": r.get::<_, String>(1)?,
                    "currentTopicId": r.get::<_, Option<String>>(2)?,
                    "updatedAt": r.get::<_, String>(3)?
                }))
            },
        )
        .optional()
        .unwrap_or(None);

    let completed_kana_count: i64 = conn
        .query_row(
            "SELECT COUNT(DISTINCT itemId) FROM kana_mode_progress WHERE userId = ?1 AND status IN ('mastered', 'review', 'familiar')",
            params![USER_ID],
            |r| r.get(0),
        )
        .unwrap_or(0);

    let due_review_count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM memory_states WHERE userId = ?1 AND dueAt <= ?2",
            params![USER_ID, now_iso],
            |r| r.get(0),
        )
        .unwrap_or(0);

    let goal_minutes: i64 = conn
        .query_row(
            "SELECT targetMinutes FROM daily_goals WHERE userId = ?1",
            params![USER_ID],
            |r| r.get(0),
        )
        .unwrap_or(15);

    let saved_vocab_count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM reader_saved_items WHERE userId = ?1",
            params![USER_ID],
            |r| r.get(0),
        )
        .unwrap_or(0);

    let mastered_items_count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM mastery_states WHERE userId = ?1 AND level IN ('mastered', 'familiar')",
            params![USER_ID],
            |r| r.get(0),
        )
        .unwrap_or(0);

    let (heatmap, forecast, streak) = build_heatmap_and_forecast(&conn);

    // Build stage route map
    let mut mastered_set = HashSet::new();
    if let Ok(mut stmt) = conn.prepare(
        "SELECT knowledgeItemId FROM mastery_states WHERE userId = ?1 AND level IN ('mastered', 'familiar', 'learning')",
    ) {
        if let Ok(rows) = stmt.query_map(params![USER_ID], |r| r.get::<_, String>(0)) {
            for id in rows.flatten() {
                mastered_set.insert(id);
            }
        }
    }

    let current_level = preference
        .as_ref()
        .and_then(|p| p.get("currentLevel"))
        .and_then(|v| v.as_str())
        .unwrap_or("kana");

    let total_kana = state.catalog.all_kana.len() as i64;
    let mut route_stages = vec![json!({
        "code": "kana",
        "title": "五十音基础",
        "completed": completed_kana_count,
        "total": total_kana,
        "status": if completed_kana_count >= total_kana { "completed" } else if current_level == "kana" { "current" } else { "available" }
    })];

    for (code, title) in [
        ("n5", "JLPT N5 · 日常入门"),
        ("n4", "JLPT N4 · 句型进阶"),
        ("n3", "JLPT N3 · 职场与说明"),
        ("n2", "JLPT N2 · 社会与新闻"),
        ("n1", "JLPT N1 · 论述与语感"),
    ] {
        let mut stage_total = 0i64;
        let mut stage_done = 0i64;
        for (item_id, lvl) in &state.catalog.item_level_map {
            if lvl == code {
                stage_total += 1;
                if mastered_set.contains(item_id) {
                    stage_done += 1;
                }
            }
        }
        let status = if stage_total > 0 && stage_done >= stage_total {
            "completed"
        } else if current_level == code {
            "current"
        } else if stage_done > 0 {
            "in_progress"
        } else {
            "available"
        };
        route_stages.push(json!({
            "code": code,
            "title": title,
            "completed": stage_done,
            "total": stage_total,
            "status": status
        }));
    }

    let tasks = vec![
        json!({
            "id": "task-daily-loop",
            "title": format!("今日核心闭环（{} 分钟）", goal_minutes),
            "subtitle": if due_review_count > 0 {
                format!("优先清空 {} 个到期 FSRS 记忆项 + 新知巩固", due_review_count)
            } else {
                "按当前路线推进高优先级词汇、假名与句型练习".to_string()
            },
            "href": "/today",
            "badge": "主线推荐"
        }),
        json!({
            "id": "task-conjugation",
            "title": "动词与形容词活用闪电特训",
            "subtitle": "ます / て / ない / 可能 / 被动 / 使役变形肌肉记忆",
            "href": "/conjugation",
            "badge": "高频提速"
        }),
        json!({
            "id": "task-reading",
            "title": "沉浸式分级阅读与生词挖掘",
            "subtitle": "三档振假名切换 · 点词即看声调折线与一键入库 FSRS",
            "href": "/reading",
            "badge": "语境输入"
        }),
        json!({
            "id": "task-listening",
            "title": "Echo Loop 八阶精听与听写",
            "subtitle": "盲听定级 → 逐句精听听写 → 影子跟读复述",
            "href": "/listening",
            "badge": "听力闭环"
        }),
    ];

    Json(json!({
        "learningPreference": preference,
        "goalMinutes": goal_minutes,
        "streak": streak,
        "completedKanaCount": completed_kana_count,
        "totalKanaCount": total_kana,
        "dueReviewCount": due_review_count,
        "savedVocabCount": saved_vocab_count,
        "masteredItemsCount": mastered_items_count,
        "tasks": tasks,
        "route": route_stages,
        "forecast": forecast,
        "heatmap": heatmap
    }))
}

async fn get_learning_path(State(state): State<AppState>) -> Json<Value> {
    let conn = state.db.lock().unwrap();
    let pref = conn
        .query_row(
            "SELECT startMode, currentLevel, currentTopicId, updatedAt FROM user_learning_preferences WHERE userId = ?1",
            params![USER_ID],
            |r| {
                Ok(json!({
                    "startMode": r.get::<_, String>(0)?,
                    "currentLevel": r.get::<_, String>(1)?,
                    "currentTopicId": r.get::<_, Option<String>>(2)?,
                    "updatedAt": r.get::<_, String>(3)?
                }))
            },
        )
        .optional()
        .unwrap_or(None);

    Json(json!({ "preference": pref }))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SetPathReq {
    level: String,
    #[serde(default)]
    start_mode: Option<String>,
}

async fn set_learning_path(
    State(state): State<AppState>,
    Json(req): Json<SetPathReq>,
) -> Json<Value> {
    let conn = state.db.lock().unwrap();
    let now = Utc::now().to_rfc3339();
    let mode = req.start_mode.unwrap_or_else(|| "manual".to_string());
    let level = req.level.to_lowercase();

    let _ = conn.execute(
        "INSERT INTO user_learning_preferences (userId, startMode, currentLevel, updatedAt)
         VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT(userId) DO UPDATE SET
           startMode = excluded.startMode,
           currentLevel = excluded.currentLevel,
           updatedAt = excluded.updatedAt",
        params![USER_ID, mode, level, now],
    );

    // Reset today's uncompleted session so new tasks match the new level immediately
    let today = Utc::now().format("%Y-%m-%d").to_string();
    if let Ok(Some(sid)) = conn
        .query_row(
            "SELECT id FROM study_sessions WHERE userId = ?1 AND date = ?2 AND status != 'completed'",
            params![USER_ID, today],
            |r| r.get::<_, String>(0),
        )
        .optional()
    {
        let _ = conn.execute("DELETE FROM session_tasks WHERE sessionId = ?1", params![sid]);
        let _ = conn.execute("DELETE FROM study_sessions WHERE id = ?1", params![sid]);
    }

    Json(json!({
        "preference": {
            "startMode": mode,
            "currentLevel": level,
            "updatedAt": now
        }
    }))
}

async fn get_placement_questions(State(state): State<AppState>) -> Json<Value> {
    let mut selected = Vec::new();
    for lvl in ["kana", "n5", "n4", "n3", "n2", "n1"] {
        let mut count = 0;
        for (item_id, item_lvl) in &state.catalog.item_level_map {
            if item_lvl == lvl {
                if let Some(qts) = state.catalog.questions_by_item.get(item_id) {
                    if let Some(qt) = qts.iter().find(|q| {
                        let qt_type = q.get("questionType").and_then(|v| v.as_str()).unwrap_or("");
                        qt_type == "multiple_choice" || qt_type == "typed_recall" || qt_type == "grammar_gap"
                    }) {
                        selected.push(json!({
                            "id": qt.get("id"),
                            "knowledgeItemId": item_id,
                            "level": lvl,
                            "questionType": qt.get("questionType"),
                            "prompt": qt.get("prompt"),
                            "answer": qt.get("answer")
                        }));
                        count += 1;
                        if count >= 2 {
                            break;
                        }
                    }
                }
            }
        }
    }
    Json(json!({ "questions": selected }))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CompletePlacementReq {
    recommended_level: String,
    score_percent: i64,
    detail: Value,
}

async fn complete_placement(
    State(state): State<AppState>,
    Json(req): Json<CompletePlacementReq>,
) -> Json<Value> {
    let conn = state.db.lock().unwrap();
    let now = Utc::now().to_rfc3339();
    let id = Uuid::new_v4().to_string();
    let level = req.recommended_level.to_lowercase();

    let _ = conn.execute(
        "INSERT INTO placement_records (id, userId, recommendedLevel, scorePercent, detailJson, createdAt)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![id, USER_ID, level, req.score_percent, req.detail.to_string(), now],
    );

    let _ = conn.execute(
        "INSERT INTO user_learning_preferences (userId, startMode, currentLevel, placementAttemptId, updatedAt)
         VALUES (?1, 'placement', ?2, ?3, ?4)
         ON CONFLICT(userId) DO UPDATE SET
           startMode = 'placement',
           currentLevel = excluded.currentLevel,
           placementAttemptId = excluded.placementAttemptId,
           updatedAt = excluded.updatedAt",
        params![USER_ID, level, id, now],
    );

    Json(json!({
        "ok": true,
        "recommendedLevel": level,
        "scorePercent": req.score_percent
    }))
}

fn load_session_tasks(conn: &rusqlite::Connection, session_id: &str) -> Vec<Value> {
    let mut tasks = Vec::new();
    if let Ok(mut stmt) = conn.prepare(
        "SELECT id, orderIndex, segment, status, knowledgeItemId, questionTemplateId, questionType, promptJson, answerJson, explanationJson, resultJson
         FROM session_tasks WHERE sessionId = ?1 ORDER BY orderIndex ASC",
    ) {
        if let Ok(rows) = stmt.query_map(params![session_id], |r| {
            let prompt: Value = serde_json::from_str(&r.get::<_, String>(7)?).unwrap_or(json!({}));
            let answer: Value = serde_json::from_str(&r.get::<_, String>(8)?).unwrap_or(json!({}));
            let exp: Option<Value> = r
                .get::<_, Option<String>>(9)?
                .and_then(|s| serde_json::from_str(&s).ok());
            let res: Option<Value> = r
                .get::<_, Option<String>>(10)?
                .and_then(|s| serde_json::from_str(&s).ok());
            Ok(json!({
                "id": r.get::<_, String>(0)?,
                "orderIndex": r.get::<_, i64>(1)?,
                "segment": r.get::<_, String>(2)?,
                "status": r.get::<_, String>(3)?,
                "knowledgeItemId": r.get::<_, String>(4)?,
                "questionTemplateId": r.get::<_, String>(5)?,
                "questionType": r.get::<_, String>(6)?,
                "prompt": prompt,
                "answer": answer,
                "explanation": exp,
                "result": res
            }))
        }) {
            for row in rows.flatten() {
                tasks.push(row);
            }
        }
    }
    tasks
}

async fn get_today_session(State(state): State<AppState>) -> Json<Value> {
    let conn = state.db.lock().unwrap();
    let now_iso = Utc::now().to_rfc3339();
    let today = Utc::now().format("%Y-%m-%d").to_string();

    let goal_minutes: i64 = conn
        .query_row(
            "SELECT targetMinutes FROM daily_goals WHERE userId = ?1",
            params![USER_ID],
            |r| r.get(0),
        )
        .unwrap_or(15);

    let current_level: String = conn
        .query_row(
            "SELECT currentLevel FROM user_learning_preferences WHERE userId = ?1",
            params![USER_ID],
            |r| r.get(0),
        )
        .optional()
        .unwrap_or(None)
        .unwrap_or_else(|| "n5".to_string());

    let existing_session: Option<(String, String, Option<String>)> = conn
        .query_row(
            "SELECT id, status, summaryJson FROM study_sessions WHERE userId = ?1 AND date = ?2",
            params![USER_ID, today],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()
        .unwrap_or(None);

    let (session_id, status, summary_val) = if let Some((sid, st, sum_str)) = existing_session {
        let sum = sum_str.and_then(|s| serde_json::from_str::<Value>(&s).ok());
        (sid, st, sum)
    } else {
        let sid = format!("session-{}", Uuid::new_v4());
        let target_count: usize = match goal_minutes {
            10 => 8,
            20 => 14,
            _ => 10,
        };

        let _ = conn.execute(
            "INSERT INTO study_sessions (id, userId, date, status, targetMinutes, startedAt)
             VALUES (?1, ?2, ?3, 'active', ?4, ?5)",
            params![sid, USER_ID, today, goal_minutes, now_iso],
        );

        // 1) Collect due FSRS items first
        let mut chosen_items: Vec<(String, &'static str)> = Vec::new();
        let mut seen = HashSet::new();

        if let Ok(mut stmt) = conn.prepare(
            "SELECT knowledgeItemId FROM memory_states WHERE userId = ?1 AND dueAt <= ?2 ORDER BY dueAt ASC LIMIT ?3",
        ) {
            if let Ok(rows) = stmt.query_map(params![USER_ID, now_iso, (target_count / 2) as i64], |r| {
                r.get::<_, String>(0)
            }) {
                for id in rows.flatten() {
                    if state.catalog.questions_by_item.contains_key(&id) && seen.insert(id.clone()) {
                        chosen_items.push((id, "due_review"));
                    }
                }
            }
        }

        // 2) Fill remaining with current level items not yet mastered
        let mut mastered_ids = HashSet::new();
        if let Ok(mut stmt) = conn.prepare(
            "SELECT knowledgeItemId FROM mastery_states WHERE userId = ?1 AND level = 'mastered'",
        ) {
            if let Ok(rows) = stmt.query_map(params![USER_ID], |r| r.get::<_, String>(0)) {
                for id in rows.flatten() {
                    mastered_ids.insert(id);
                }
            }
        }

        for (item_id, lvl) in &state.catalog.item_level_map {
            if chosen_items.len() >= target_count {
                break;
            }
            if lvl == &current_level
                && !mastered_ids.contains(item_id)
                && state.catalog.questions_by_item.contains_key(item_id)
                && seen.insert(item_id.clone())
            {
                chosen_items.push((item_id.clone(), "new_lesson"));
            }
        }

        // Fallback if still fewer than target_count
        for (item_id, _) in &state.catalog.item_level_map {
            if chosen_items.len() >= target_count {
                break;
            }
            if state.catalog.questions_by_item.contains_key(item_id) && seen.insert(item_id.clone()) {
                chosen_items.push((item_id.clone(), "consolidation"));
            }
        }

        for (idx, (item_id, segment)) in chosen_items.iter().enumerate() {
            if let Some(qts) = state.catalog.questions_by_item.get(item_id) {
                let qt = qts
                    .iter()
                    .find(|q| {
                        q.get("questionType")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            != "speaking_self_rating"
                    })
                    .unwrap_or(&qts[0]);

                let qt_id = qt.get("id").and_then(|v| v.as_str()).unwrap_or("");
                let qt_type = qt
                    .get("questionType")
                    .and_then(|v| v.as_str())
                    .unwrap_or("typed_recall");
                let prompt_str = qt.get("prompt").unwrap_or(&json!({})).to_string();
                let answer_str = qt.get("answer").unwrap_or(&json!({})).to_string();
                let exp_str = state
                    .catalog
                    .explanations_by_item
                    .get(item_id)
                    .map(|v| v.to_string());

                let _ = conn.execute(
                    "INSERT INTO session_tasks
                     (id, sessionId, userId, orderIndex, segment, status, knowledgeItemId, questionTemplateId, questionType, promptJson, answerJson, explanationJson)
                     VALUES (?1, ?2, ?3, ?4, ?5, 'pending', ?6, ?7, ?8, ?9, ?10, ?11)",
                    params![
                        format!("{}-task-{}", sid, idx + 1),
                        sid,
                        USER_ID,
                        (idx + 1) as i64,
                        segment,
                        item_id,
                        qt_id,
                        qt_type,
                        prompt_str,
                        answer_str,
                        exp_str
                    ],
                );
            }
        }

        (sid, "active".to_string(), None)
    };

    let tasks = load_session_tasks(&conn, &session_id);

    Json(json!({
        "session": {
            "id": session_id,
            "date": today,
            "status": status,
            "targetMinutes": goal_minutes,
            "currentLevel": current_level,
            "summary": summary_val
        },
        "tasks": tasks,
        "goal": { "targetMinutes": goal_minutes }
    }))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GoalReq {
    target_minutes: i64,
}

async fn update_daily_goal(
    State(state): State<AppState>,
    Json(req): Json<GoalReq>,
) -> Json<Value> {
    let mins = match req.target_minutes {
        10 | 15 | 20 => req.target_minutes,
        _ => 15,
    };
    let conn = state.db.lock().unwrap();
    let now = Utc::now().to_rfc3339();
    let _ = conn.execute(
        "INSERT INTO daily_goals (userId, targetMinutes, updatedAt) VALUES (?1, ?2, ?3)
         ON CONFLICT(userId) DO UPDATE SET targetMinutes = excluded.targetMinutes, updatedAt = excluded.updatedAt",
        params![USER_ID, mins, now],
    );
    Json(json!({ "targetMinutes": mins, "updatedAt": now }))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SessionAnswerReq {
    session_id: String,
    task_id: String,
    submitted_answer: String,
    #[serde(default)]
    response_time_ms: i64,
}

fn check_question_answer(answer_json: &Value, submitted: &str) -> (bool, String) {
    let sub_norm = normalize_jp_answer(submitted);
    let mut accepted: Vec<String> = Vec::new();

    if let Some(s) = answer_json.get("value").and_then(|v| v.as_str()) {
        accepted.push(s.to_string());
    }
    if let Some(s) = answer_json.get("correctOptionId").and_then(|v| v.as_str()) {
        accepted.push(s.to_string());
    }
    if let Some(s) = answer_json.get("expected").and_then(|v| v.as_str()) {
        accepted.push(s.to_string());
    }
    if let Some(arr) = answer_json.get("accepted").and_then(|v| v.as_array()) {
        for v in arr {
            if let Some(s) = v.as_str() {
                accepted.push(s.to_string());
            }
        }
    }
    if let Some(arr) = answer_json.get("acceptedValues").and_then(|v| v.as_array()) {
        for v in arr {
            if let Some(s) = v.as_str() {
                accepted.push(s.to_string());
            }
        }
    }
    if let Some(arr) = answer_json.get("orderedTokens").and_then(|v| v.as_array()) {
        let joined = arr
            .iter()
            .filter_map(|v| v.as_str())
            .collect::<Vec<_>>()
            .join("");
        if !joined.is_empty() {
            accepted.push(joined);
        }
    }

    let primary_display = accepted.first().cloned().unwrap_or_default();
    if sub_norm.is_empty() {
        return (false, primary_display);
    }
    let ok = accepted
        .iter()
        .any(|cand| normalize_jp_answer(cand) == sub_norm);
    (ok, primary_display)
}

async fn submit_session_answer(
    State(state): State<AppState>,
    Json(req): Json<SessionAnswerReq>,
) -> impl IntoResponse {
    let conn = state.db.lock().unwrap();
    let now_iso = Utc::now().to_rfc3339();

    let row: Option<(String, String, String, String, String)> = conn
        .query_row(
            "SELECT knowledgeItemId, questionTemplateId, questionType, answerJson, segment
             FROM session_tasks WHERE id = ?1 AND sessionId = ?2",
            params![req.task_id, req.session_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
        )
        .optional()
        .unwrap_or(None);

    let Some((item_id, qt_id, qt_type, ans_str, segment)) = row else {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "未找到该题目" })),
        );
    };

    let ans_val: Value = serde_json::from_str(&ans_str).unwrap_or(json!({}));
    let (is_correct, expected_answer) = check_question_answer(&ans_val, &req.submitted_answer);

    let rating = if !is_correct {
        Rating::Again
    } else if req.response_time_ms > 0 && req.response_time_ms < 4500 {
        Rating::Easy
    } else {
        Rating::Good
    };

    let mem = record_fsrs_event(
        &conn,
        &item_id,
        &qt_type,
        "review",
        is_correct,
        req.response_time_ms,
        rating,
        &req.submitted_answer,
    );

    let mut will_retry = false;
    if !is_correct && segment != "mistake_retry" {
        // Delayed retry at end of session!
        let max_order: i64 = conn
            .query_row(
                "SELECT COALESCE(MAX(orderIndex), 0) FROM session_tasks WHERE sessionId = ?1",
                params![req.session_id],
                |r| r.get(0),
            )
            .unwrap_or(10);

        if let Some(qts) = state.catalog.questions_by_item.get(&item_id) {
            let alt_qt = qts
                .iter()
                .find(|q| q.get("id").and_then(|v| v.as_str()).unwrap_or("") != qt_id)
                .unwrap_or(&qts[0]);
            let exp_str = state
                .catalog
                .explanations_by_item
                .get(&item_id)
                .map(|v| v.to_string());

            let _ = conn.execute(
                "INSERT INTO session_tasks
                 (id, sessionId, userId, orderIndex, segment, status, knowledgeItemId, questionTemplateId, questionType, promptJson, answerJson, explanationJson)
                 VALUES (?1, ?2, ?3, ?4, 'mistake_retry', 'pending', ?5, ?6, ?7, ?8, ?9, ?10)",
                params![
                    format!("{}-retry-{}", req.session_id, max_order + 1),
                    req.session_id,
                    USER_ID,
                    max_order + 1,
                    item_id,
                    alt_qt.get("id").and_then(|v| v.as_str()).unwrap_or(&qt_id),
                    alt_qt
                        .get("questionType")
                        .and_then(|v| v.as_str())
                        .unwrap_or(&qt_type),
                    alt_qt.get("prompt").unwrap_or(&json!({})).to_string(),
                    alt_qt.get("answer").unwrap_or(&ans_val).to_string(),
                    exp_str
                ],
            );
            will_retry = true;
        }
    }

    let result_json = json!({
        "isCorrect": is_correct,
        "submittedAnswer": req.submitted_answer,
        "expectedAnswer": expected_answer,
        "scheduledDays": mem.scheduled_days,
        "willRetryLater": will_retry
    });

    let _ = conn.execute(
        "UPDATE session_tasks SET status = 'completed', resultJson = ?1, completedAt = ?2 WHERE id = ?3",
        params![result_json.to_string(), now_iso, req.task_id],
    );

    let tasks = load_session_tasks(&conn, &req.session_id);
    let all_done = tasks
        .iter()
        .all(|t| t.get("status").and_then(|v| v.as_str()) == Some("completed"));

    (
        StatusCode::OK,
        Json(json!({
            "feedback": result_json,
            "tasks": tasks,
            "allDone": all_done
        })),
    )
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CompleteSessionReq {
    session_id: String,
}

async fn complete_session(
    State(state): State<AppState>,
    Json(req): Json<CompleteSessionReq>,
) -> Json<Value> {
    let conn = state.db.lock().unwrap();
    let now_iso = Utc::now().to_rfc3339();
    let tasks = load_session_tasks(&conn, &req.session_id);

    let total = tasks.len();
    let correct = tasks
        .iter()
        .filter(|t| {
            t.get("result")
                .and_then(|r| r.get("isCorrect"))
                .and_then(|v| v.as_bool())
                == Some(true)
        })
        .count();
    let accuracy = if total > 0 {
        ((correct as f64 / total as f64) * 100.0).round() as i64
    } else {
        100
    };

    let summary = json!({
        "totalAnswered": total,
        "correctCount": correct,
        "accuracyPercent": accuracy,
        "completedAt": now_iso
    });

    let _ = conn.execute(
        "UPDATE study_sessions SET status = 'completed', completedAt = ?1, summaryJson = ?2 WHERE id = ?3",
        params![now_iso, summary.to_string(), req.session_id],
    );

    Json(json!({ "ok": true, "summary": summary }))
}

// === Kana & Pronunciation ===
async fn get_kana_data(State(state): State<AppState>) -> Json<Value> {
    let conn = state.db.lock().unwrap();
    let mut mode_progress = Vec::new();
    if let Ok(mut stmt) = conn.prepare(
        "SELECT itemId, mode, status, srsLevel, correctCount, wrongCount, streak, nextReviewAt
         FROM kana_mode_progress WHERE userId = ?1",
    ) {
        if let Ok(rows) = stmt.query_map(params![USER_ID], |r| {
            Ok(json!({
                "itemId": r.get::<_, String>(0)?,
                "mode": r.get::<_, String>(1)?,
                "status": r.get::<_, String>(2)?,
                "srsLevel": r.get::<_, i64>(3)?,
                "correctCount": r.get::<_, i64>(4)?,
                "wrongCount": r.get::<_, i64>(5)?,
                "streak": r.get::<_, i64>(6)?,
                "nextReviewAt": r.get::<_, Option<String>>(7)?
            }))
        }) {
            for row in rows.flatten() {
                mode_progress.push(row);
            }
        }
    }

    let mut pron_progress = Vec::new();
    if let Ok(mut stmt) = conn.prepare(
        "SELECT itemId, status, practiceCount, lastSelfRating FROM pronunciation_progress WHERE userId = ?1",
    ) {
        if let Ok(rows) = stmt.query_map(params![USER_ID], |r| {
            Ok(json!({
                "itemId": r.get::<_, String>(0)?,
                "status": r.get::<_, String>(1)?,
                "practiceCount": r.get::<_, i64>(2)?,
                "lastSelfRating": r.get::<_, String>(3)?
            }))
        }) {
            for row in rows.flatten() {
                pron_progress.push(row);
            }
        }
    }

    Json(json!({
        "kanaRows": state.catalog.kana_rows,
        "allKana": state.catalog.all_kana,
        "modeProgress": mode_progress,
        "pronunciationProgress": pron_progress
    }))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct KanaPracticeReq {
    item_id: String,
    mode: String,
    #[serde(default)]
    direction: String,
    is_correct: bool,
    #[serde(default)]
    submitted_answer: String,
}

async fn practice_kana_mode(
    State(state): State<AppState>,
    Json(req): Json<KanaPracticeReq>,
) -> Json<Value> {
    let conn = state.db.lock().unwrap();
    let now = Utc::now();
    let now_iso = now.to_rfc3339();

    let prev: (i64, i64, i64, i64) = conn
        .query_row(
            "SELECT srsLevel, correctCount, wrongCount, streak FROM kana_mode_progress WHERE userId = ?1 AND itemId = ?2 AND mode = ?3",
            params![USER_ID, req.item_id, req.mode],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .optional()
        .unwrap_or(None)
        .unwrap_or((0, 0, 0, 0));

    let srs = if req.is_correct {
        (prev.0 + 1).min(6)
    } else {
        (prev.0 - 1).max(0)
    };
    let correct = prev.1 + if req.is_correct { 1 } else { 0 };
    let wrong = prev.2 + if req.is_correct { 0 } else { 1 };
    let streak = if req.is_correct { prev.3 + 1 } else { 0 };
    let status = if srs >= 3 {
        "mastered"
    } else if srs >= 1 {
        "learning"
    } else {
        "review"
    };
    let next_review = (now + Duration::days(srs.max(1)))
        .format("%Y-%m-%d")
        .to_string();

    let rec_id = format!("{}-{}-{}", USER_ID, req.item_id, req.mode);
    let _ = conn.execute(
        "INSERT INTO kana_mode_progress
         (id, userId, itemId, mode, status, srsLevel, correctCount, wrongCount, streak, lastPracticedAt, nextReviewAt)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
         ON CONFLICT(userId, itemId, mode) DO UPDATE SET
           status = excluded.status,
           srsLevel = excluded.srsLevel,
           correctCount = excluded.correctCount,
           wrongCount = excluded.wrongCount,
           streak = excluded.streak,
           lastPracticedAt = excluded.lastPracticedAt,
           nextReviewAt = excluded.nextReviewAt",
        params![
            rec_id,
            USER_ID,
            req.item_id,
            req.mode,
            status,
            srs,
            correct,
            wrong,
            streak,
            now_iso,
            next_review
        ],
    );

    if !req.is_correct {
        let mid = format!("{}-{}-{}-{}", USER_ID, req.item_id, req.mode, req.direction);
        let _ = conn.execute(
            "INSERT INTO mistake_records (id, userId, itemId, mode, direction, wrongCount, lastWrongAt, active)
             VALUES (?1, ?2, ?3, ?4, ?5, 1, ?6, 1)
             ON CONFLICT(userId, itemId, mode, direction) DO UPDATE SET
               wrongCount = wrongCount + 1,
               lastWrongAt = excluded.lastWrongAt,
               active = 1",
            params![mid, USER_ID, req.item_id, req.mode, req.direction, now_iso],
        );
    } else if streak >= 2 {
        let _ = conn.execute(
            "UPDATE mistake_records SET active = 0, lastCorrectAt = ?1 WHERE userId = ?2 AND itemId = ?3 AND mode = ?4",
            params![now_iso, USER_ID, req.item_id, req.mode],
        );
    }

    record_fsrs_event(
        &conn,
        &req.item_id,
        &req.mode,
        "kana",
        req.is_correct,
        0,
        if req.is_correct { Rating::Good } else { Rating::Again },
        &req.submitted_answer,
    );

    Json(json!({
        "progress": {
            "itemId": req.item_id,
            "mode": req.mode,
            "status": status,
            "srsLevel": srs,
            "correctCount": correct,
            "wrongCount": wrong,
            "streak": streak,
            "nextReviewAt": next_review
        }
    }))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PronReq {
    item_id: String,
    rating: String,
}

async fn practice_pronunciation(
    State(state): State<AppState>,
    Json(req): Json<PronReq>,
) -> Json<Value> {
    let conn = state.db.lock().unwrap();
    let now_iso = Utc::now().to_rfc3339();
    let is_steady = req.rating == "steady";
    let status = if is_steady { "steady" } else { "needs_practice" };
    let id = format!("{}-pron-{}", USER_ID, req.item_id);

    let _ = conn.execute(
        "INSERT INTO pronunciation_progress (id, userId, itemId, status, practiceCount, lastPracticedAt, lastSelfRating)
         VALUES (?1, ?2, ?3, ?4, 1, ?5, ?6)
         ON CONFLICT(userId, itemId) DO UPDATE SET
           status = excluded.status,
           practiceCount = practiceCount + 1,
           lastPracticedAt = excluded.lastPracticedAt,
           lastSelfRating = excluded.lastSelfRating",
        params![id, USER_ID, req.item_id, status, now_iso, req.rating],
    );

    record_fsrs_event(
        &conn,
        &req.item_id,
        "pronunciation",
        "pronunciation",
        is_steady,
        0,
        if is_steady { Rating::Good } else { Rating::Hard },
        &req.rating,
    );

    Json(json!({
        "record": {
            "itemId": req.item_id,
            "status": status,
            "lastSelfRating": req.rating
        }
    }))
}

// === NEW MODULE 1: Verb & Adjective Conjugation Drill ===
async fn get_conjugation_data(State(state): State<AppState>) -> Json<Value> {
    let conn = state.db.lock().unwrap();
    let mut stats = Vec::new();
    if let Ok(mut stmt) = conn.prepare(
        "SELECT wordId, formCode, correctCount, wrongCount, streak FROM conjugation_progress WHERE userId = ?1",
    ) {
        if let Ok(rows) = stmt.query_map(params![USER_ID], |r| {
            Ok(json!({
                "wordId": r.get::<_, String>(0)?,
                "formCode": r.get::<_, String>(1)?,
                "correctCount": r.get::<_, i64>(2)?,
                "wrongCount": r.get::<_, i64>(3)?,
                "streak": r.get::<_, i64>(4)?
            }))
        }) {
            for row in rows.flatten() {
                stats.push(row);
            }
        }
    }

    Json(json!({
        "words": state.catalog.conjugation_catalog,
        "progress": stats
    }))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ConjugationAnswerReq {
    word_id: String,
    form_code: String,
    submitted: String,
    #[serde(default)]
    response_time_ms: i64,
}

async fn submit_conjugation_answer(
    State(state): State<AppState>,
    Json(req): Json<ConjugationAnswerReq>,
) -> impl IntoResponse {
    let Some(word) = state
        .catalog
        .conjugation_catalog
        .iter()
        .find(|w| w.get("id").and_then(|v| v.as_str()) == Some(&req.word_id))
    else {
        return (StatusCode::NOT_FOUND, Json(json!({ "error": "未找到词汇" })));
    };

    let Some(form) = word
        .get("forms")
        .and_then(|v| v.as_array())
        .and_then(|arr| {
            arr.iter()
                .find(|f| f.get("formCode").and_then(|v| v.as_str()) == Some(&req.form_code))
        })
    else {
        return (StatusCode::NOT_FOUND, Json(json!({ "error": "未找到目标活用形" })));
    };

    let exp_kanji = form.get("kanji").and_then(|v| v.as_str()).unwrap_or("");
    let exp_reading = form.get("reading").and_then(|v| v.as_str()).unwrap_or("");
    let rule_note = form.get("ruleNote").and_then(|v| v.as_str()).unwrap_or("");

    let sub_norm = normalize_jp_answer(&req.submitted);
    let is_correct = !sub_norm.is_empty()
        && (sub_norm == normalize_jp_answer(exp_kanji)
            || sub_norm == normalize_jp_answer(exp_reading));

    let conn = state.db.lock().unwrap();
    let now_iso = Utc::now().to_rfc3339();
    let _ = conn.execute(
        "INSERT INTO conjugation_progress (userId, wordId, formCode, correctCount, wrongCount, streak, lastPracticedAt)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
         ON CONFLICT(userId, wordId, formCode) DO UPDATE SET
           correctCount = correctCount + ?4,
           wrongCount = wrongCount + ?5,
           streak = CASE WHEN ?4 = 1 THEN streak + 1 ELSE 0 END,
           lastPracticedAt = excluded.lastPracticedAt",
        params![
            USER_ID,
            req.word_id,
            req.form_code,
            if is_correct { 1 } else { 0 },
            if is_correct { 0 } else { 1 },
            if is_correct { 1 } else { 0 },
            now_iso
        ],
    );

    let fsrs_key = format!("{}-{}", req.word_id, req.form_code);
    record_fsrs_event(
        &conn,
        &fsrs_key,
        "conjugation",
        "grammar",
        is_correct,
        req.response_time_ms,
        if is_correct { Rating::Good } else { Rating::Again },
        &req.submitted,
    );

    (
        StatusCode::OK,
        Json(json!({
            "isCorrect": is_correct,
            "expectedKanji": exp_kanji,
            "expectedReading": exp_reading,
            "ruleNote": rule_note
        })),
    )
}

// === NEW MODULE 2: Kanji Workshop ===
async fn get_kanji_data(State(state): State<AppState>) -> Json<Value> {
    let conn = state.db.lock().unwrap();
    let mut progress = HashMap::new();
    if let Ok(mut stmt) = conn.prepare(
        "SELECT kanjiId, status, correctCount, wrongCount FROM kanji_progress WHERE userId = ?1",
    ) {
        if let Ok(rows) = stmt.query_map(params![USER_ID], |r| {
            Ok((
                r.get::<_, String>(0)?,
                json!({
                    "status": r.get::<_, String>(1)?,
                    "correctCount": r.get::<_, i64>(2)?,
                    "wrongCount": r.get::<_, i64>(3)?
                }),
            ))
        }) {
            for (k, v) in rows.flatten() {
                progress.insert(k, v);
            }
        }
    }

    Json(json!({
        "kanji": state.catalog.kanji_catalog,
        "progress": progress
    }))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct KanjiPracticeReq {
    kanji_id: String,
    is_correct: bool,
}

async fn practice_kanji(
    State(state): State<AppState>,
    Json(req): Json<KanjiPracticeReq>,
) -> Json<Value> {
    let conn = state.db.lock().unwrap();
    let now_iso = Utc::now().to_rfc3339();
    let status = if req.is_correct { "mastered" } else { "learning" };

    let _ = conn.execute(
        "INSERT INTO kanji_progress (userId, kanjiId, status, correctCount, wrongCount, lastPracticedAt)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)
         ON CONFLICT(userId, kanjiId) DO UPDATE SET
           status = CASE WHEN correctCount + ?4 >= 2 THEN 'mastered' ELSE 'learning' END,
           correctCount = correctCount + ?4,
           wrongCount = wrongCount + ?5,
           lastPracticedAt = excluded.lastPracticedAt",
        params![
            USER_ID,
            req.kanji_id,
            status,
            if req.is_correct { 1 } else { 0 },
            if req.is_correct { 0 } else { 1 },
            now_iso
        ],
    );

    let mem = record_fsrs_event(
        &conn,
        &req.kanji_id,
        "kanji_recall",
        "kanji",
        req.is_correct,
        0,
        if req.is_correct { Rating::Good } else { Rating::Again },
        "",
    );

    Json(json!({
        "ok": true,
        "kanjiId": req.kanji_id,
        "scheduledDays": mem.scheduled_days
    }))
}

// === NEW MODULE 3: Bunpro-style Cloze Grammar ===
async fn get_cloze_data(State(state): State<AppState>) -> Json<Value> {
    let conn = state.db.lock().unwrap();
    let mut progress = HashMap::new();
    if let Ok(mut stmt) = conn.prepare(
        "SELECT clozeId, correctCount, wrongCount, streak FROM cloze_progress WHERE userId = ?1",
    ) {
        if let Ok(rows) = stmt.query_map(params![USER_ID], |r| {
            Ok((
                r.get::<_, String>(0)?,
                json!({
                    "correctCount": r.get::<_, i64>(1)?,
                    "wrongCount": r.get::<_, i64>(2)?,
                    "streak": r.get::<_, i64>(3)?
                }),
            ))
        }) {
            for (k, v) in rows.flatten() {
                progress.insert(k, v);
            }
        }
    }

    Json(json!({
        "items": state.catalog.cloze_catalog,
        "progress": progress
    }))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ClozeAnswerReq {
    cloze_id: String,
    submitted: String,
}

async fn submit_cloze_answer(
    State(state): State<AppState>,
    Json(req): Json<ClozeAnswerReq>,
) -> impl IntoResponse {
    let Some(item) = state
        .catalog
        .cloze_catalog
        .iter()
        .find(|c| c.get("id").and_then(|v| v.as_str()) == Some(&req.cloze_id))
    else {
        return (StatusCode::NOT_FOUND, Json(json!({ "error": "未找到语法题目" })));
    };

    let accepted: Vec<String> = item
        .get("acceptedAnswers")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|x| x.as_str().map(|s| s.to_string()))
                .collect()
        })
        .unwrap_or_default();

    let sub_norm = normalize_jp_answer(&req.submitted);
    let is_correct = !sub_norm.is_empty()
        && accepted.iter().any(|a| normalize_jp_answer(a) == sub_norm);

    let conn = state.db.lock().unwrap();
    let now_iso = Utc::now().to_rfc3339();
    let _ = conn.execute(
        "INSERT INTO cloze_progress (userId, clozeId, correctCount, wrongCount, streak, lastPracticedAt)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)
         ON CONFLICT(userId, clozeId) DO UPDATE SET
           correctCount = correctCount + ?3,
           wrongCount = wrongCount + ?4,
           streak = CASE WHEN ?3 = 1 THEN streak + 1 ELSE 0 END,
           lastPracticedAt = excluded.lastPracticedAt",
        params![
            USER_ID,
            req.cloze_id,
            if is_correct { 1 } else { 0 },
            if is_correct { 0 } else { 1 },
            if is_correct { 1 } else { 0 },
            now_iso
        ],
    );

    let mem = record_fsrs_event(
        &conn,
        &req.cloze_id,
        "cloze_grammar",
        "grammar",
        is_correct,
        0,
        if is_correct { Rating::Good } else { Rating::Again },
        &req.submitted,
    );

    (
        StatusCode::OK,
        Json(json!({
            "isCorrect": is_correct,
            "acceptedAnswers": accepted,
            "contrastNote": item.get("contrastNote"),
            "fullTranslation": item.get("fullTranslation"),
            "scheduledDays": mem.scheduled_days
        })),
    )
}

// === Reading Lab (Satori + JPDB Vocab Mining) ===
fn tokenize_with_pitch(text: &str, dict: &HashMap<String, PitchEntry>) -> Vec<Value> {
    let chars: Vec<char> = text.chars().collect();
    let mut tokens = Vec::new();
    let mut i = 0;

    while i < chars.len() {
        let ch = chars[i];
        if ch.is_whitespace() {
            i += 1;
            continue;
        }
        // Try longest dictionary match (up to 10 chars)
        let max_len = (chars.len() - i).min(10);
        let mut matched: Option<(usize, &PitchEntry)> = None;
        for len in (1..=max_len).rev() {
            let slice: String = chars[i..i + len].iter().collect();
            if let Some(entry) = dict.get(&slice) {
                matched = Some((len, entry));
                break;
            }
        }

        if let Some((len, entry)) = matched {
            tokens.push(json!({
                "surface": entry.surface,
                "reading": entry.reading,
                "accent": entry.accent,
                "meaning": entry.meaning,
                "level": entry.level,
                "note": entry.note,
                "known": true
            }));
            i += len;
        } else {
            // Group contiguous punctuation vs contiguous unknown characters
            if matches!(ch, '。' | '、' | '！' | '？' | '「' | '」' | '（' | '）' | ',') {
                tokens.push(json!({
                    "surface": ch.to_string(),
                    "reading": "",
                    "accent": null,
                    "meaning": "",
                    "level": "",
                    "known": false
                }));
                i += 1;
            } else {
                let mut end = i + 1;
                let is_kanji = ('\u{4E00}'..='\u{9FFF}').contains(&ch);
                while end < chars.len() && (end - i) < 4 {
                    let next_c = chars[end];
                    let next_kanji = ('\u{4E00}'..='\u{9FFF}').contains(&next_c);
                    if next_kanji != is_kanji {
                        break;
                    }
                    let rem: String = chars[end..(chars.len()).min(end + 4)].iter().collect();
                    if dict.keys().any(|k| rem.starts_with(k)) {
                        break;
                    }
                    end += 1;
                }
                let surface: String = chars[i..end].iter().collect();
                tokens.push(json!({
                    "surface": surface,
                    "reading": "",
                    "accent": null,
                    "meaning": "",
                    "level": "",
                    "known": false
                }));
                i = end;
            }
        }
    }

    tokens
}

async fn list_reading_docs(State(state): State<AppState>) -> Json<Value> {
    let conn = state.db.lock().unwrap();
    let mut docs = Vec::new();
    if let Ok(mut stmt) = conn.prepare(
        "SELECT d.id, d.title, d.summary, d.body, d.level, d.sourceUrl, d.isPreset, d.createdAt,
                (SELECT COUNT(*) FROM reader_saved_items s WHERE s.documentId = d.id AND s.userId = d.userId)
         FROM reading_documents d WHERE d.userId = ?1 ORDER BY d.isPreset DESC, d.createdAt DESC",
    ) {
        if let Ok(rows) = stmt.query_map(params![USER_ID], |r| {
            let body: String = r.get(3)?;
            let preview: String = body.chars().take(72).collect();
            Ok(json!({
                "id": r.get::<_, String>(0)?,
                "title": r.get::<_, String>(1)?,
                "summary": r.get::<_, String>(2)?,
                "preview": preview,
                "level": r.get::<_, String>(4)?,
                "sourceUrl": r.get::<_, Option<String>>(5)?,
                "isPreset": r.get::<_, i64>(6)? == 1,
                "createdAt": r.get::<_, String>(7)?,
                "savedCount": r.get::<_, i64>(8)?
            }))
        }) {
            for row in rows.flatten() {
                docs.push(row);
            }
        }
    }
    Json(json!({ "documents": docs }))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CreateDocReq {
    title: String,
    body: String,
    level: String,
    #[serde(default)]
    source_url: Option<String>,
}

async fn create_reading_doc(
    State(state): State<AppState>,
    Json(req): Json<CreateDocReq>,
) -> impl IntoResponse {
    if req.title.trim().is_empty() || req.body.trim().is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "标题与正文不能为空" })),
        );
    }
    let conn = state.db.lock().unwrap();
    let id = format!("doc-{}", Uuid::new_v4());
    let now = Utc::now().to_rfc3339();
    let preview: String = req.body.trim().chars().take(60).collect();

    let _ = conn.execute(
        "INSERT INTO reading_documents (id, userId, title, summary, body, level, sourceUrl, isPreset, createdAt, updatedAt)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 0, ?8, ?8)",
        params![
            id,
            USER_ID,
            req.title.trim(),
            preview,
            req.body.trim(),
            req.level.to_lowercase(),
            req.source_url,
            now
        ],
    );

    (StatusCode::CREATED, Json(json!({ "id": id })))
}

async fn get_reading_doc(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> impl IntoResponse {
    let conn = state.db.lock().unwrap();
    let doc_row: Option<(String, String, String, String, Option<String>, i64)> = conn
        .query_row(
            "SELECT title, summary, body, level, sourceUrl, isPreset FROM reading_documents WHERE id = ?1 AND userId = ?2",
            params![id, USER_ID],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)),
        )
        .optional()
        .unwrap_or(None);

    let Some((title, summary, body, level, source_url, is_preset)) = doc_row else {
        return (StatusCode::NOT_FOUND, Json(json!({ "error": "未找到阅读材料" })));
    };

    // Check if preset graded reading has pre-built sentence translations & tokens
    let sentences: Vec<Value> = if let Some(preset) = state
        .catalog
        .graded_readings
        .iter()
        .find(|g| g.get("id").and_then(|v| v.as_str()) == Some(&id))
    {
        preset
            .get("sentences")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default()
    } else {
        body.lines()
            .flat_map(|line| line.split_inclusive(&['。', '！', '？'][..]))
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .map(|s| {
                json!({
                    "japanese": s,
                    "translation": "",
                    "tokens": tokenize_with_pitch(s, &state.catalog.pitch_by_surface)
                })
            })
            .collect()
    };

    let mut saved_surfaces = HashSet::new();
    if let Ok(mut stmt) =
        conn.prepare("SELECT surface FROM reader_saved_items WHERE userId = ?1")
    {
        if let Ok(rows) = stmt.query_map(params![USER_ID], |r| r.get::<_, String>(0)) {
            for s in rows.flatten() {
                saved_surfaces.insert(s);
            }
        }
    }

    (
        StatusCode::OK,
        Json(json!({
            "document": {
                "id": id,
                "title": title,
                "summary": summary,
                "body": body,
                "level": level,
                "sourceUrl": source_url,
                "isPreset": is_preset == 1
            },
            "sentences": sentences,
            "savedSurfaces": saved_surfaces
        })),
    )
}

async fn delete_reading_doc(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Json<Value> {
    let conn = state.db.lock().unwrap();
    let _ = conn.execute(
        "DELETE FROM reading_documents WHERE id = ?1 AND userId = ?2 AND isPreset = 0",
        params![id, USER_ID],
    );
    Json(json!({ "ok": true }))
}

async fn list_saved_reading_items(State(state): State<AppState>) -> Json<Value> {
    let conn = state.db.lock().unwrap();
    let mut items = Vec::new();
    if let Ok(mut stmt) = conn.prepare(
        "SELECT s.id, s.documentId, s.itemType, s.surface, s.reading, s.pitchAccent, s.meaning, s.contextSentence, s.knowledgeItemId, s.createdAt,
                m.dueAt, m.scheduledDays, ms.level
         FROM reader_saved_items s
         LEFT JOIN memory_states m ON m.userId = s.userId AND m.knowledgeItemId = s.knowledgeItemId
         LEFT JOIN mastery_states ms ON ms.userId = s.userId AND ms.knowledgeItemId = s.knowledgeItemId
         WHERE s.userId = ?1
         ORDER BY s.createdAt DESC",
    ) {
        if let Ok(rows) = stmt.query_map(params![USER_ID], |r| {
            Ok(json!({
                "id": r.get::<_, String>(0)?,
                "documentId": r.get::<_, String>(1)?,
                "itemType": r.get::<_, String>(2)?,
                "surface": r.get::<_, String>(3)?,
                "reading": r.get::<_, String>(4)?,
                "pitchAccent": r.get::<_, Option<i32>>(5)?,
                "meaning": r.get::<_, String>(6)?,
                "contextSentence": r.get::<_, String>(7)?,
                "knowledgeItemId": r.get::<_, String>(8)?,
                "createdAt": r.get::<_, String>(9)?,
                "dueAt": r.get::<_, Option<String>>(10)?,
                "scheduledDays": r.get::<_, Option<i64>>(11)?,
                "masteryLevel": r.get::<_, Option<String>>(12)?.unwrap_or_else(|| "new".to_string())
            }))
        }) {
            for row in rows.flatten() {
                items.push(row);
            }
        }
    }
    Json(json!({ "items": items }))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SaveReadingReq {
    document_id: String,
    #[serde(default)]
    item_type: String,
    surface: String,
    #[serde(default)]
    reading: String,
    #[serde(default)]
    pitch_accent: Option<i32>,
    #[serde(default)]
    meaning: String,
    #[serde(default)]
    context_sentence: String,
}

async fn save_reading_item(
    State(state): State<AppState>,
    Json(req): Json<SaveReadingReq>,
) -> impl IntoResponse {
    let surface = req.surface.trim().to_string();
    if surface.is_empty() {
        return (StatusCode::BAD_REQUEST, Json(json!({ "error": "词面不能为空" })));
    }

    let mut hasher = Sha256::new();
    hasher.update(surface.as_bytes());
    let surface_hash = format!("{:x}", hasher.finalize());

    let pitch_entry = state.catalog.pitch_by_surface.get(&surface);
    let reading = if !req.reading.is_empty() {
        req.reading
    } else {
        pitch_entry.map(|p| p.reading.clone()).unwrap_or_default()
    };
    let meaning = if !req.meaning.is_empty() {
        req.meaning
    } else {
        pitch_entry
            .map(|p| p.meaning.clone())
            .unwrap_or_else(|| "个人阅读采词".to_string())
    };
    let accent = req.pitch_accent.or_else(|| pitch_entry.map(|p| p.accent));

    let id = format!("saved-{}", Uuid::new_v4());
    let k_id = format!("reader-vocab-{}", &surface_hash[..12]);
    let now = Utc::now().to_rfc3339();
    let item_type = if req.item_type.is_empty() {
        "word".to_string()
    } else {
        req.item_type
    };

    let conn = state.db.lock().unwrap();
    let _ = conn.execute(
        "INSERT INTO reader_saved_items
         (id, userId, documentId, itemType, surface, surfaceHash, reading, pitchAccent, meaning, contextSentence, knowledgeItemId, createdAt)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)
         ON CONFLICT(userId, surfaceHash) DO UPDATE SET
           contextSentence = excluded.contextSentence",
        params![
            id,
            USER_ID,
            req.document_id,
            item_type,
            surface,
            surface_hash,
            reading,
            accent,
            meaning,
            req.context_sentence,
            k_id,
            now
        ],
    );

    // Immediately enqueue into FSRS memory_states as due so it enters spaced repetition!
    let _ = conn.execute(
        "INSERT OR IGNORE INTO memory_states
         (userId, knowledgeItemId, dueAt, stability, difficulty, elapsedDays, scheduledDays, reps, lapses, learningState, updatedAt)
         VALUES (?1, ?2, ?3, 1.0, 5.5, 0, 0, 0, 0, 'learning', ?3)",
        params![USER_ID, k_id, now],
    );

    (
        StatusCode::CREATED,
        Json(json!({ "ok": true, "surface": surface, "knowledgeItemId": k_id })),
    )
}

async fn delete_saved_reading_item(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Json<Value> {
    let conn = state.db.lock().unwrap();
    let _ = conn.execute(
        "DELETE FROM reader_saved_items WHERE id = ?1 AND userId = ?2",
        params![id, USER_ID],
    );
    Json(json!({ "ok": true }))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PracticeReadingReq {
    saved_item_id: String,
    submitted_answer: String,
}

async fn practice_saved_reading_item(
    State(state): State<AppState>,
    Json(req): Json<PracticeReadingReq>,
) -> impl IntoResponse {
    let conn = state.db.lock().unwrap();
    let row: Option<(String, String, String, String)> = conn
        .query_row(
            "SELECT surface, reading, meaning, knowledgeItemId FROM reader_saved_items WHERE id = ?1 AND userId = ?2",
            params![req.saved_item_id, USER_ID],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .optional()
        .unwrap_or(None);

    let Some((surface, reading, meaning, k_id)) = row else {
        return (StatusCode::NOT_FOUND, Json(json!({ "error": "生词不存在" })));
    };

    let sub = normalize_jp_answer(&req.submitted_answer);
    let is_correct = !sub.is_empty()
        && (sub == normalize_jp_answer(&surface)
            || (!reading.is_empty() && sub == normalize_jp_answer(&reading))
            || meaning.contains(req.submitted_answer.trim()));

    let mem = record_fsrs_event(
        &conn,
        &k_id,
        "vocab_mining",
        "reading",
        is_correct,
        0,
        if is_correct { Rating::Good } else { Rating::Again },
        &req.submitted_answer,
    );

    (
        StatusCode::OK,
        Json(json!({
            "isCorrect": is_correct,
            "surface": surface,
            "reading": reading,
            "meaning": meaning,
            "scheduledDays": mem.scheduled_days
        })),
    )
}

// === Listening Lab & 8-Stage Echo Loop ===
const LOOP_STAGES: [&str; 8] = [
    "initial", "same_day", "d1", "d2", "d4", "d7", "d14", "d28",
];

fn next_loop_stage_and_hours(stage: &str) -> Option<(&'static str, i64)> {
    match stage {
        "initial" => Some(("same_day", 4)),
        "same_day" => Some(("d1", 20)),
        "d1" => Some(("d2", 24)),
        "d2" => Some(("d4", 48)),
        "d4" => Some(("d7", 72)),
        "d7" => Some(("d14", 168)),
        "d14" => Some(("d28", 336)),
        _ => None,
    }
}

async fn list_listening(State(state): State<AppState>) -> Json<Value> {
    let conn = state.db.lock().unwrap();
    let mut prog_map = HashMap::new();
    if let Ok(mut stmt) = conn.prepare(
        "SELECT knowledgeItemId, playCount, dictationBestScore, shadowingStatus, loopStatus, loopStage, loopPhase, nextLoopReviewAt
         FROM listening_progress WHERE userId = ?1",
    ) {
        if let Ok(rows) = stmt.query_map(params![USER_ID], |r| {
            Ok((
                r.get::<_, String>(0)?,
                json!({
                    "playCount": r.get::<_, i64>(1)?,
                    "dictationBestScore": r.get::<_, f64>(2)?,
                    "shadowingStatus": r.get::<_, String>(3)?,
                    "loopStatus": r.get::<_, String>(4)?,
                    "loopStage": r.get::<_, String>(5)?,
                    "loopPhase": r.get::<_, String>(6)?,
                    "nextLoopReviewAt": r.get::<_, Option<String>>(7)?
                }),
            ))
        }) {
            for (k, v) in rows.flatten() {
                prog_map.insert(k, v);
            }
        }
    }

    let tracks: Vec<Value> = state
        .catalog
        .listening_catalog
        .iter()
        .map(|t| {
            let id = t
                .get("knowledgeItemId")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let mut obj = t.clone();
            if let Some(m) = obj.as_object_mut() {
                m.insert(
                    "progress".to_string(),
                    prog_map.get(id).cloned().unwrap_or_else(|| {
                        json!({
                            "playCount": 0,
                            "dictationBestScore": 0.0,
                            "shadowingStatus": "unseen",
                            "loopStatus": "not_started",
                            "loopStage": "initial",
                            "loopPhase": "blind_listening"
                        })
                    }),
                );
            }
            obj
        })
        .collect();

    Json(json!({ "tracks": tracks, "stages": LOOP_STAGES }))
}

async fn get_listening_workspace(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> impl IntoResponse {
    let Some(track) = state
        .catalog
        .listening_catalog
        .iter()
        .find(|t| t.get("knowledgeItemId").and_then(|v| v.as_str()) == Some(&id))
    else {
        return (StatusCode::NOT_FOUND, Json(json!({ "error": "未找到听力材料" })));
    };

    let conn = state.db.lock().unwrap();
    let prog = conn
        .query_row(
            "SELECT playCount, slowPlayCount, dictationAttemptCount, dictationBestScore, shadowingStatus, loopStatus, loopStage, loopPhase, difficultyRating, nextLoopReviewAt
             FROM listening_progress WHERE userId = ?1 AND knowledgeItemId = ?2",
            params![USER_ID, id],
            |r| {
                Ok(json!({
                    "playCount": r.get::<_, i64>(0)?,
                    "slowPlayCount": r.get::<_, i64>(1)?,
                    "dictationAttemptCount": r.get::<_, i64>(2)?,
                    "dictationBestScore": r.get::<_, f64>(3)?,
                    "shadowingStatus": r.get::<_, String>(4)?,
                    "loopStatus": r.get::<_, String>(5)?,
                    "loopStage": r.get::<_, String>(6)?,
                    "loopPhase": r.get::<_, String>(7)?,
                    "difficultyRating": r.get::<_, Option<String>>(8)?,
                    "nextLoopReviewAt": r.get::<_, Option<String>>(9)?
                }))
            },
        )
        .optional()
        .unwrap_or(None)
        .unwrap_or_else(|| {
            json!({
                "playCount": 0,
                "slowPlayCount": 0,
                "dictationAttemptCount": 0,
                "dictationBestScore": 0.0,
                "shadowingStatus": "unseen",
                "loopStatus": "in_progress",
                "loopStage": "initial",
                "loopPhase": "blind_listening"
            })
        });

    (
        StatusCode::OK,
        Json(json!({
            "track": track,
            "progress": prog,
            "stages": LOOP_STAGES
        })),
    )
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ListeningEventReq {
    event_type: String,
}

async fn post_listening_event(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(req): Json<ListeningEventReq>,
) -> Json<Value> {
    let conn = state.db.lock().unwrap();
    let now = Utc::now().to_rfc3339();
    let play_inc = if req.event_type == "play" { 1 } else { 0 };
    let slow_inc = if req.event_type == "slow_play" { 1 } else { 0 };

    let _ = conn.execute(
        "INSERT INTO listening_progress (userId, knowledgeItemId, playCount, slowPlayCount, loopStatus, lastPracticedAt, updatedAt)
         VALUES (?1, ?2, ?3, ?4, 'in_progress', ?5, ?5)
         ON CONFLICT(userId, knowledgeItemId) DO UPDATE SET
           playCount = playCount + ?3,
           slowPlayCount = slowPlayCount + ?4,
           lastPracticedAt = excluded.lastPracticedAt,
           updatedAt = excluded.updatedAt",
        params![USER_ID, id, play_inc, slow_inc, now],
    );

    Json(json!({ "ok": true }))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct DictationReq {
    submitted: String,
    #[serde(default)]
    sentence_text: Option<String>,
}

async fn post_listening_dictation(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(req): Json<DictationReq>,
) -> impl IntoResponse {
    let Some(track) = state
        .catalog
        .listening_catalog
        .iter()
        .find(|t| t.get("knowledgeItemId").and_then(|v| v.as_str()) == Some(&id))
    else {
        return (StatusCode::NOT_FOUND, Json(json!({ "error": "未找到听力材料" })));
    };

    let target = req.sentence_text.unwrap_or_else(|| {
        track
            .get("transcript")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string()
    });

    let similarity = levenshtein_similarity(&target, &req.submitted);
    let score_pct = (similarity * 100.0).round();
    let is_good = score_pct >= 75.0;

    let conn = state.db.lock().unwrap();
    let now = Utc::now().to_rfc3339();
    let _ = conn.execute(
        "INSERT INTO listening_progress
         (userId, knowledgeItemId, dictationAttemptCount, dictationBestScore, loopStatus, loopPhase, lastPracticedAt, updatedAt)
         VALUES (?1, ?2, 1, ?3, 'in_progress', 'shadowing', ?4, ?4)
         ON CONFLICT(userId, knowledgeItemId) DO UPDATE SET
           dictationAttemptCount = dictationAttemptCount + 1,
           dictationBestScore = MAX(dictationBestScore, ?3),
           loopPhase = CASE WHEN ?3 >= 75.0 THEN 'shadowing' ELSE loopPhase END,
           lastPracticedAt = excluded.lastPracticedAt,
           updatedAt = excluded.updatedAt",
        params![USER_ID, id, score_pct, now],
    );

    record_fsrs_event(
        &conn,
        &id,
        "dictation",
        "listening",
        is_good,
        0,
        if score_pct >= 90.0 {
            Rating::Easy
        } else if is_good {
            Rating::Good
        } else {
            Rating::Hard
        },
        &req.submitted,
    );

    (
        StatusCode::OK,
        Json(json!({
            "scorePercent": score_pct,
            "expected": target,
            "passed": is_good
        })),
    )
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ShadowingReq {
    status: String,
}

async fn post_listening_shadowing(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(req): Json<ShadowingReq>,
) -> Json<Value> {
    let conn = state.db.lock().unwrap();
    let now = Utc::now().to_rfc3339();
    let is_steady = req.status == "steady";

    let _ = conn.execute(
        "INSERT INTO listening_progress
         (userId, knowledgeItemId, shadowingAttemptCount, shadowingStatus, loopStatus, loopPhase, lastPracticedAt, updatedAt)
         VALUES (?1, ?2, 1, ?3, 'in_progress', 'retelling', ?4, ?4)
         ON CONFLICT(userId, knowledgeItemId) DO UPDATE SET
           shadowingAttemptCount = shadowingAttemptCount + 1,
           shadowingStatus = excluded.shadowingStatus,
           loopPhase = 'retelling',
           lastPracticedAt = excluded.lastPracticedAt,
           updatedAt = excluded.updatedAt",
        params![USER_ID, id, req.status, now],
    );

    record_fsrs_event(
        &conn,
        &id,
        "shadowing",
        "listening",
        is_steady,
        0,
        if is_steady { Rating::Good } else { Rating::Hard },
        &req.status,
    );

    Json(json!({ "ok": true, "status": req.status }))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct LoopActionReq {
    action: String,
    #[serde(default)]
    value: Option<String>,
}

async fn post_listening_loop(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(req): Json<LoopActionReq>,
) -> Json<Value> {
    let conn = state.db.lock().unwrap();
    let now = Utc::now();
    let now_iso = now.to_rfc3339();

    let cur_stage: String = conn
        .query_row(
            "SELECT loopStage FROM listening_progress WHERE userId = ?1 AND knowledgeItemId = ?2",
            params![USER_ID, id],
            |r| r.get(0),
        )
        .optional()
        .unwrap_or(None)
        .unwrap_or_else(|| "initial".to_string());

    if req.action == "complete_stage" {
        if let Some((next_stage, hours)) = next_loop_stage_and_hours(&cur_stage) {
            let due = (now + Duration::hours(hours)).to_rfc3339();
            let _ = conn.execute(
                "INSERT INTO listening_progress
                 (userId, knowledgeItemId, loopStatus, loopStage, loopPhase, nextLoopReviewAt, completedSessionCount, lastPracticedAt, updatedAt)
                 VALUES (?1, ?2, 'scheduled', ?3, 'blind_listening', ?4, 1, ?5, ?5)
                 ON CONFLICT(userId, knowledgeItemId) DO UPDATE SET
                   loopStatus = 'scheduled',
                   loopStage = ?3,
                   loopPhase = 'blind_listening',
                   nextLoopReviewAt = ?4,
                   completedSessionCount = completedSessionCount + 1,
                   lastPracticedAt = ?5,
                   updatedAt = ?5",
                params![USER_ID, id, next_stage, due, now_iso],
            );
            return Json(json!({ "ok": true, "nextStage": next_stage, "nextReviewAt": due }));
        } else {
            let _ = conn.execute(
                "UPDATE listening_progress SET loopStatus = 'passed', updatedAt = ?1 WHERE userId = ?2 AND knowledgeItemId = ?3",
                params![now_iso, USER_ID, id],
            );
            return Json(json!({ "ok": true, "nextStage": "passed" }));
        }
    }

    if let Some(val) = req.value {
        let _ = conn.execute(
            "INSERT INTO listening_progress (userId, knowledgeItemId, difficultyRating, loopStatus, loopPhase, updatedAt)
             VALUES (?1, ?2, ?3, 'in_progress', 'intensive_dictation', ?4)
             ON CONFLICT(userId, knowledgeItemId) DO UPDATE SET
               difficultyRating = ?3,
               loopPhase = 'intensive_dictation',
               updatedAt = ?4",
            params![USER_ID, id, val, now_iso],
        );
    }

    Json(json!({ "ok": true }))
}

// === Output Lab ===
async fn list_output_tasks(State(state): State<AppState>) -> Json<Value> {
    let conn = state.db.lock().unwrap();
    let mut prog_map = HashMap::new();
    if let Ok(mut stmt) = conn.prepare(
        "SELECT taskId, status, practiceCount, bestScore, lastSelfRating FROM output_progress WHERE userId = ?1",
    ) {
        if let Ok(rows) = stmt.query_map(params![USER_ID], |r| {
            Ok((
                r.get::<_, String>(0)?,
                json!({
                    "status": r.get::<_, String>(1)?,
                    "practiceCount": r.get::<_, i64>(2)?,
                    "bestScore": r.get::<_, f64>(3)?,
                    "lastSelfRating": r.get::<_, Option<String>>(4)?
                }),
            ))
        }) {
            for (k, v) in rows.flatten() {
                prog_map.insert(k, v);
            }
        }
    }

    let tasks: Vec<Value> = state
        .catalog
        .output_catalog
        .iter()
        .map(|t| {
            let id = t.get("id").and_then(|v| v.as_str()).unwrap_or("");
            let mut obj = t.clone();
            if let Some(m) = obj.as_object_mut() {
                m.insert(
                    "progress".to_string(),
                    prog_map.get(id).cloned().unwrap_or_else(|| {
                        json!({ "status": "new", "practiceCount": 0, "bestScore": 0.0 })
                    }),
                );
            }
            obj
        })
        .collect();

    Json(json!({ "tasks": tasks }))
}

async fn get_output_workspace(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> impl IntoResponse {
    let Some(task) = state
        .catalog
        .output_catalog
        .iter()
        .find(|t| t.get("id").and_then(|v| v.as_str()) == Some(&id))
    else {
        return (StatusCode::NOT_FOUND, Json(json!({ "error": "未找到输出任务" })));
    };

    let conn = state.db.lock().unwrap();
    let prog = conn
        .query_row(
            "SELECT status, practiceCount, bestScore, lastSubmission, lastSelfRating FROM output_progress WHERE userId = ?1 AND taskId = ?2",
            params![USER_ID, id],
            |r| {
                Ok(json!({
                    "status": r.get::<_, String>(0)?,
                    "practiceCount": r.get::<_, i64>(1)?,
                    "bestScore": r.get::<_, f64>(2)?,
                    "lastSubmission": r.get::<_, Option<String>>(3)?,
                    "lastSelfRating": r.get::<_, Option<String>>(4)?
                }))
            },
        )
        .optional()
        .unwrap_or(None)
        .unwrap_or_else(|| json!({ "status": "new", "practiceCount": 0, "bestScore": 0.0 }));

    (StatusCode::OK, Json(json!({ "task": task, "progress": prog })))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct OutputSubmitReq {
    submitted: String,
}

async fn submit_output_task(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(req): Json<OutputSubmitReq>,
) -> impl IntoResponse {
    let Some(task) = state
        .catalog
        .output_catalog
        .iter()
        .find(|t| t.get("id").and_then(|v| v.as_str()) == Some(&id))
    else {
        return (StatusCode::NOT_FOUND, Json(json!({ "error": "未找到输出任务" })));
    };

    let keywords: Vec<String> = task
        .get("keywords")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|x| x.as_str().map(|s| s.to_string()))
                .collect()
        })
        .unwrap_or_default();

    let mut matched = Vec::new();
    let mut missing = Vec::new();
    for kw in &keywords {
        if req.submitted.contains(kw) {
            matched.push(kw.clone());
        } else {
            missing.push(kw.clone());
        }
    }

    let char_len = req.submitted.trim().chars().count();
    let kw_ratio = if keywords.is_empty() {
        1.0
    } else {
        matched.len() as f64 / keywords.len() as f64
    };
    let len_score = (char_len as f64 / 18.0).min(1.0);
    let score = ((kw_ratio * 0.65 + len_score * 0.35) * 100.0).round();

    let conn = state.db.lock().unwrap();
    let now = Utc::now().to_rfc3339();
    let _ = conn.execute(
        "INSERT INTO output_progress (userId, taskId, practiceCount, lastSubmission, bestScore, status, lastPracticedAt, updatedAt)
         VALUES (?1, ?2, 1, ?3, ?4, 'practicing', ?5, ?5)
         ON CONFLICT(userId, taskId) DO UPDATE SET
           practiceCount = practiceCount + 1,
           lastSubmission = ?3,
           bestScore = MAX(bestScore, ?4),
           lastPracticedAt = ?5,
           updatedAt = ?5",
        params![USER_ID, id, req.submitted, score, now],
    );

    record_fsrs_event(
        &conn,
        &id,
        "output_writing",
        "output",
        score >= 60.0,
        0,
        if score >= 80.0 { Rating::Good } else { Rating::Hard },
        &req.submitted,
    );

    (
        StatusCode::OK,
        Json(json!({
            "score": score,
            "matchedKeywords": matched,
            "missingKeywords": missing,
            "sampleAnswer": task.get("sampleAnswer")
        })),
    )
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct OutputRateReq {
    rating: String,
}

async fn rate_output_task(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(req): Json<OutputRateReq>,
) -> Json<Value> {
    let conn = state.db.lock().unwrap();
    let now = Utc::now().to_rfc3339();
    let status = if req.rating == "steady" {
        "completed"
    } else {
        "practicing"
    };
    let _ = conn.execute(
        "UPDATE output_progress SET lastSelfRating = ?1, status = ?2, completionCount = completionCount + 1, updatedAt = ?3 WHERE userId = ?4 AND taskId = ?5",
        params![req.rating, status, now, USER_ID, id],
    );
    Json(json!({ "ok": true, "status": status }))
}

// === Curriculum Library ===
async fn get_library_overview(State(state): State<AppState>) -> Json<Value> {
    let conn = state.db.lock().unwrap();
    let mut mastered_ids = HashSet::new();
    if let Ok(mut stmt) = conn.prepare(
        "SELECT knowledgeItemId FROM mastery_states WHERE userId = ?1 AND level IN ('mastered', 'familiar')",
    ) {
        if let Ok(rows) = stmt.query_map(params![USER_ID], |r| r.get::<_, String>(0)) {
            for id in rows.flatten() {
                mastered_ids.insert(id);
            }
        }
    }

    let courses: Vec<Value> = state
        .catalog
        .courses
        .iter()
        .map(|course| {
            let cid = course.get("id").and_then(|v| v.as_str()).unwrap_or("");
            let topics: Vec<Value> = state
                .catalog
                .curriculum
                .iter()
                .filter(|t| {
                    t.get("topic")
                        .and_then(|tp| tp.get("courseId"))
                        .and_then(|v| v.as_str())
                        == Some(cid)
                })
                .map(|t| {
                    let tp = t.get("topic").cloned().unwrap_or(json!({}));
                    let items = t
                        .get("knowledgeItems")
                        .and_then(|v| v.as_array())
                        .cloned()
                        .unwrap_or_default();
                    let completed = items
                        .iter()
                        .filter(|it| {
                            it.get("id")
                                .and_then(|v| v.as_str())
                                .map(|id| mastered_ids.contains(id))
                                .unwrap_or(false)
                        })
                        .count();
                    json!({
                        "topic": tp,
                        "itemCount": items.len(),
                        "completedCount": completed
                    })
                })
                .collect();

            json!({
                "course": course,
                "topics": topics
            })
        })
        .collect();

    Json(json!({
        "kanaCount": state.catalog.all_kana.len(),
        "courses": courses
    }))
}

async fn get_topic_detail(
    State(state): State<AppState>,
    Path(topic_code): Path<String>,
) -> impl IntoResponse {
    let Some(topic_def) = state.catalog.curriculum.iter().find(|t| {
        t.get("topic")
            .and_then(|tp| tp.get("code"))
            .and_then(|v| v.as_str())
            == Some(&topic_code)
    }) else {
        return (StatusCode::NOT_FOUND, Json(json!({ "error": "未找到该单元" })));
    };

    // Attach pronunciation coaches and pitch accent entries matching items in this topic
    let item_ids: HashSet<String> = topic_def
        .get("knowledgeItems")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|i| i.get("id").and_then(|v| v.as_str()).map(|s| s.to_string()))
                .collect()
        })
        .unwrap_or_default();

    let coaches: Vec<Value> = state
        .catalog
        .pronunciation_coaches
        .iter()
        .filter(|c| {
            c.get("knowledgeItemId")
                .and_then(|v| v.as_str())
                .map(|id| item_ids.contains(id))
                .unwrap_or(false)
        })
        .cloned()
        .collect();

    (
        StatusCode::OK,
        Json(json!({
            "definition": topic_def,
            "pronunciationCoaches": coaches,
            "pitchMap": state.catalog.pitch_by_surface
        })),
    )
}

// === Review & Growth Center ===
async fn get_review_center(State(state): State<AppState>) -> Json<Value> {
    let conn = state.db.lock().unwrap();
    let now_iso = Utc::now().to_rfc3339();

    let mut due_fsrs = Vec::new();
    if let Ok(mut stmt) = conn.prepare(
        "SELECT knowledgeItemId, dueAt, lapses, stability FROM memory_states WHERE userId = ?1 AND dueAt <= ?2 ORDER BY dueAt ASC LIMIT 40",
    ) {
        if let Ok(rows) = stmt.query_map(params![USER_ID, now_iso], |r| {
            let kid: String = r.get(0)?;
            let title = state
                .catalog
                .knowledge_by_id
                .get(&kid)
                .and_then(|k| k.get("title"))
                .and_then(|v| v.as_str())
                .unwrap_or(&kid)
                .to_string();
            Ok(json!({
                "id": kid,
                "title": title,
                "dueAt": r.get::<_, String>(1)?,
                "lapses": r.get::<_, i64>(2)?,
                "stability": r.get::<_, f64>(3)?
            }))
        }) {
            for row in rows.flatten() {
                due_fsrs.push(row);
            }
        }
    }

    let mut kana_mistakes = Vec::new();
    if let Ok(mut stmt) = conn.prepare(
        "SELECT itemId, mode, wrongCount, lastWrongAt FROM mistake_records WHERE userId = ?1 AND active = 1 ORDER BY wrongCount DESC",
    ) {
        if let Ok(rows) = stmt.query_map(params![USER_ID], |r| {
            Ok(json!({
                "itemId": r.get::<_, String>(0)?,
                "mode": r.get::<_, String>(1)?,
                "wrongCount": r.get::<_, i64>(2)?,
                "lastWrongAt": r.get::<_, Option<String>>(3)?
            }))
        }) {
            for row in rows.flatten() {
                kana_mistakes.push(row);
            }
        }
    }

    let mut weak_conjugations = Vec::new();
    if let Ok(mut stmt) = conn.prepare(
        "SELECT wordId, formCode, wrongCount, correctCount FROM conjugation_progress WHERE userId = ?1 AND wrongCount > 0 ORDER BY wrongCount DESC LIMIT 15",
    ) {
        if let Ok(rows) = stmt.query_map(params![USER_ID], |r| {
            Ok(json!({
                "wordId": r.get::<_, String>(0)?,
                "formCode": r.get::<_, String>(1)?,
                "wrongCount": r.get::<_, i64>(2)?,
                "correctCount": r.get::<_, i64>(3)?
            }))
        }) {
            for row in rows.flatten() {
                weak_conjugations.push(row);
            }
        }
    }

    Json(json!({
        "dueFsrs": due_fsrs,
        "kanaMistakes": kana_mistakes,
        "weakConjugations": weak_conjugations
    }))
}

async fn get_growth_report(State(state): State<AppState>) -> Json<Value> {
    let conn = state.db.lock().unwrap();
    let (heatmap, forecast, streak) = build_heatmap_and_forecast(&conn);

    let mut skill_counts: HashMap<String, (i64, i64)> = HashMap::new();
    if let Ok(mut stmt) = conn.prepare(
        "SELECT skill, COUNT(*), SUM(isCorrect) FROM answer_events WHERE userId = ?1 GROUP BY skill",
    ) {
        if let Ok(rows) = stmt.query_map(params![USER_ID], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, Option<i64>>(2)?.unwrap_or(0),
            ))
        }) {
            for (sk, tot, cor) in rows.flatten() {
                skill_counts.insert(sk, (tot, cor));
            }
        }
    }

    let skills = [
        ("kana", "五十音与发音"),
        ("grammar", "语法与活用变形"),
        ("kanji", "汉字拆解与读音"),
        ("reading", "分级阅读与采词"),
        ("listening", "精听听写与跟读"),
        ("output", "主动造句与复述"),
    ]
    .iter()
    .map(|(code, label)| {
        let (tot, cor) = skill_counts.get(*code).copied().unwrap_or((0, 0));
        let acc = if tot > 0 {
            ((cor as f64 / tot as f64) * 100.0).round() as i64
        } else {
            0
        };
        json!({
            "skill": code,
            "label": label,
            "attempts": tot,
            "correct": cor,
            "accuracy": acc
        })
    })
    .collect::<Vec<_>>();

    let total_events: i64 = skill_counts.values().map(|v| v.0).sum();

    Json(json!({
        "streak": streak,
        "totalAnswers": total_events,
        "skills": skills,
        "heatmap": heatmap,
        "forecast": forecast
    }))
}

// === Instant Global Search (`Ctrl+K`) ===
#[derive(Deserialize)]
struct SearchQuery {
    #[serde(default)]
    q: String,
}

async fn search_all(
    State(state): State<AppState>,
    Query(query): Query<SearchQuery>,
) -> Json<Value> {
    let q = query.q.trim().to_lowercase();
    if q.is_empty() {
        return Json(json!({ "results": [] }));
    }

    let mut results = Vec::new();

    for entry in &state.catalog.pitch_dictionary {
        if entry.surface.to_lowercase().contains(&q)
            || entry.reading.contains(&q)
            || entry.meaning.to_lowercase().contains(&q)
        {
            results.push(json!({
                "kind": "vocab",
                "title": entry.surface,
                "reading": entry.reading,
                "accent": entry.accent,
                "subtitle": entry.meaning,
                "level": entry.level,
                "href": "/reading"
            }));
            if results.len() >= 18 {
                break;
            }
        }
    }

    for k in &state.catalog.kanji_catalog {
        let ch = k.get("character").and_then(|v| v.as_str()).unwrap_or("");
        let meaning = k.get("meaning").and_then(|v| v.as_str()).unwrap_or("");
        if ch.contains(&q) || meaning.contains(&q) {
            results.push(json!({
                "kind": "kanji",
                "title": ch,
                "reading": k.get("onyomi"),
                "subtitle": meaning,
                "level": k.get("level"),
                "href": "/kanji"
            }));
        }
    }

    for c in &state.catalog.cloze_catalog {
        let title = c.get("grammarTitle").and_then(|v| v.as_str()).unwrap_or("");
        if title.to_lowercase().contains(&q) {
            results.push(json!({
                "kind": "grammar",
                "title": title,
                "subtitle": c.get("fullTranslation"),
                "level": c.get("level"),
                "href": "/cloze"
            }));
        }
    }

    results.truncate(24);
    Json(json!({ "results": results }))
}

// === 1-Click Local Progress Backup & Restore ===
async fn export_backup(State(state): State<AppState>) -> Json<Value> {
    let conn = state.db.lock().unwrap();

    let mut saved_vocab = Vec::new();
    if let Ok(mut stmt) = conn.prepare(
        "SELECT documentId, itemType, surface, reading, pitchAccent, meaning, contextSentence FROM reader_saved_items WHERE userId = ?1",
    ) {
        if let Ok(rows) = stmt.query_map(params![USER_ID], |r| {
            Ok(json!({
                "documentId": r.get::<_, String>(0)?,
                "itemType": r.get::<_, String>(1)?,
                "surface": r.get::<_, String>(2)?,
                "reading": r.get::<_, String>(3)?,
                "pitchAccent": r.get::<_, Option<i32>>(4)?,
                "meaning": r.get::<_, String>(5)?,
                "contextSentence": r.get::<_, String>(6)?
            }))
        }) {
            for r in rows.flatten() {
                saved_vocab.push(r);
            }
        }
    }

    let mut memory = Vec::new();
    if let Ok(mut stmt) = conn.prepare(
        "SELECT knowledgeItemId, dueAt, stability, difficulty, scheduledDays, reps, lapses, learningState FROM memory_states WHERE userId = ?1",
    ) {
        if let Ok(rows) = stmt.query_map(params![USER_ID], |r| {
            Ok(json!({
                "knowledgeItemId": r.get::<_, String>(0)?,
                "dueAt": r.get::<_, String>(1)?,
                "stability": r.get::<_, f64>(2)?,
                "difficulty": r.get::<_, f64>(3)?,
                "scheduledDays": r.get::<_, i64>(4)?,
                "reps": r.get::<_, i64>(5)?,
                "lapses": r.get::<_, i64>(6)?,
                "learningState": r.get::<_, String>(7)?
            }))
        }) {
            for r in rows.flatten() {
                memory.push(r);
            }
        }
    }

    Json(json!({
        "exportedAt": Utc::now().to_rfc3339(),
        "app": "Nihongo Path Rust+React v2",
        "memoryStates": memory,
        "savedVocabulary": saved_vocab
    }))
}

async fn import_backup(
    State(state): State<AppState>,
    Json(payload): Json<Value>,
) -> Json<Value> {
    let conn = state.db.lock().unwrap();
    let now = Utc::now().to_rfc3339();
    let mut imported = 0usize;

    if let Some(mem_arr) = payload.get("memoryStates").and_then(|v| v.as_array()) {
        for m in mem_arr {
            if let Some(kid) = m.get("knowledgeItemId").and_then(|v| v.as_str()) {
                let _ = conn.execute(
                    "INSERT OR REPLACE INTO memory_states
                     (userId, knowledgeItemId, dueAt, stability, difficulty, elapsedDays, scheduledDays, reps, lapses, learningState, updatedAt)
                     VALUES (?1, ?2, ?3, ?4, ?5, 0, ?6, ?7, ?8, ?9, ?10)",
                    params![
                        USER_ID,
                        kid,
                        m.get("dueAt").and_then(|v| v.as_str()).unwrap_or(&now),
                        m.get("stability").and_then(|v| v.as_f64()).unwrap_or(2.0),
                        m.get("difficulty").and_then(|v| v.as_f64()).unwrap_or(5.0),
                        m.get("scheduledDays").and_then(|v| v.as_i64()).unwrap_or(1),
                        m.get("reps").and_then(|v| v.as_i64()).unwrap_or(1),
                        m.get("lapses").and_then(|v| v.as_i64()).unwrap_or(0),
                        m.get("learningState").and_then(|v| v.as_str()).unwrap_or("review"),
                        now
                    ],
                );
                imported += 1;
            }
        }
    }

    Json(json!({ "ok": true, "importedRecords": imported }))
}
