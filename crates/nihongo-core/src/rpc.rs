use crate::db::{CoreState, PitchEntry};
use crate::fsrs::{
    compute_mastery_level, levenshtein_similarity, normalize_jp_answer, schedule_fsrs, MemoryState,
    Rating,
};
use chrono::{Duration, Utc};
use rusqlite::{params, OptionalExtension};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use uuid::Uuid;

const USER_ID: &str = "local-user";

pub fn dispatch(state: &CoreState, method: &str, raw_path: &str, body: Value) -> Result<Value, String> {
    let m = method.to_uppercase();
    let (path, query_str) = match raw_path.split_once('?') {
        Some((p, q)) => (p, q),
        None => (raw_path, ""),
    };

    match (m.as_str(), path) {
        ("GET", "/health") => Ok(json!({ "ok": true, "engine": "tauri-nihongo-core-offline", "version": "2.0.0" })),
        ("GET", "/network-info") => Ok(json!({
            "edition": "tauri-ios-native-offline",
            "port": 0,
            "recommendedUrl": "tauri://localhost (纯离线原生运行中)",
            "lanUrls": [],
            "offlineNative": true
        })),
        ("GET", "/dashboard") => Ok(get_dashboard(state)),
        ("GET", "/learning-path") => Ok(get_learning_path(state)),
        ("POST", "/learning-path") => Ok(set_learning_path(state, &body)),
        ("GET", "/session/today") => Ok(get_today_session(state)),
        ("POST", "/session/goal") => Ok(set_goal(state, &body)),
        ("POST", "/session/answer") => submit_session_answer(state, &body),
        ("POST", "/session/complete") => Ok(complete_session(state, &body)),
        ("GET", "/kana") => Ok(get_kana(state)),
        ("POST", "/practice/kana-mode") => Ok(practice_kana(state, &body)),
        ("GET", "/conjugation") => Ok(json!({ "words": state.catalog.conjugation_catalog })),
        ("POST", "/conjugation/answer") => submit_conjugation(state, &body),
        ("GET", "/kanji") => Ok(json!({ "kanji": state.catalog.kanji_catalog, "progress": {} })),
        ("POST", "/kanji/practice") => Ok(practice_kanji(state, &body)),
        ("GET", "/cloze") => Ok(json!({ "items": state.catalog.cloze_catalog, "progress": {} })),
        ("POST", "/cloze/answer") => submit_cloze(state, &body),
        ("GET", "/reading/documents") => Ok(list_reading_docs(state)),
        ("POST", "/reading/documents") => create_reading_doc(state, &body),
        ("GET", "/reading/saved-items") => Ok(list_saved_vocab(state)),
        ("POST", "/reading/saved-items") => save_vocab(state, &body),
        ("GET", "/listening") => Ok(json!({ "tracks": state.catalog.listening_catalog })),
        ("GET", "/output") => Ok(json!({ "tasks": state.catalog.output_catalog })),
        ("GET", "/library") => Ok(get_library(state)),
        ("GET", "/search") => Ok(search_catalog(state, query_str)),
        ("GET", "/backup/export") | ("GET", "/sync/bundle") => Ok(export_sync_bundle(state)),
        ("POST", "/backup/import") | ("POST", "/sync/bundle") => Ok(merge_sync_bundle(state, &body)),
        _ => {
            // Dynamic route patterns
            if let Some(id) = path.strip_prefix("/reading/documents/") {
                if m == "GET" {
                    return get_reading_doc(state, id);
                } else if m == "DELETE" {
                    let conn = state.db.lock().unwrap();
                    let _ = conn.execute(
                        "DELETE FROM reading_documents WHERE id = ?1 AND userId = ?2 AND isPreset = 0",
                        params![id, USER_ID],
                    );
                    return Ok(json!({ "ok": true }));
                }
            }
            if let Some(id) = path.strip_prefix("/reading/saved-items/") {
                if m == "DELETE" {
                    let conn = state.db.lock().unwrap();
                    let _ = conn.execute("DELETE FROM reader_saved_items WHERE id = ?1 AND userId = ?2", params![id, USER_ID]);
                    return Ok(json!({ "ok": true }));
                }
            }
            if let Some(rest) = path.strip_prefix("/listening/") {
                if let Some(id) = rest.strip_suffix("/dictation") {
                    return submit_dictation(state, id, &body);
                }
                if m == "GET" && !rest.contains('/') {
                    let track = state
                        .catalog
                        .listening_catalog
                        .iter()
                        .find(|t| t.get("knowledgeItemId").and_then(|v| v.as_str()) == Some(rest))
                        .cloned()
                        .ok_or_else(|| "未找到听力材料".to_string())?;
                    return Ok(json!({ "track": track, "progress": {} }));
                }
                return Ok(json!({ "ok": true }));
            }
            if let Some(rest) = path.strip_prefix("/output/") {
                if let Some(id) = rest.strip_suffix("/submit") {
                    return submit_output(state, id, &body);
                }
                if m == "GET" {
                    let task = state
                        .catalog
                        .output_catalog
                        .iter()
                        .find(|t| t.get("id").and_then(|v| v.as_str()) == Some(rest))
                        .cloned()
                        .ok_or_else(|| "未找到输出任务".to_string())?;
                    return Ok(json!({ "task": task, "progress": {} }));
                }
            }
            Err(format!("Unsupported RPC route: {} {}", m, path))
        }
    }
}

fn record_fsrs(
    conn: &rusqlite::Connection,
    item_id: &str,
    q_type: &str,
    skill: &str,
    is_correct: bool,
    rating: Rating,
    submitted: &str,
) -> MemoryState {
    let now = Utc::now();
    let now_iso = now.to_rfc3339();
    let today = now.format("%Y-%m-%d").to_string();

    let prev: Option<MemoryState> = conn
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

    let next_mem = schedule_fsrs(prev.as_ref(), rating);
    let _ = conn.execute(
        "INSERT INTO memory_states
         (userId, knowledgeItemId, dueAt, stability, difficulty, elapsedDays, scheduledDays, reps, lapses, learningState, lastReviewAt, lastRating, updatedAt)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)
         ON CONFLICT(userId, knowledgeItemId) DO UPDATE SET
           dueAt = excluded.dueAt, stability = excluded.stability, difficulty = excluded.difficulty,
           scheduledDays = excluded.scheduledDays, reps = excluded.reps, lapses = excluded.lapses,
           learningState = excluded.learningState, lastReviewAt = excluded.lastReviewAt,
           lastRating = excluded.lastRating, updatedAt = excluded.updatedAt",
        params![
            USER_ID, item_id, next_mem.due_at, next_mem.stability, next_mem.difficulty,
            next_mem.elapsed_days, next_mem.scheduled_days, next_mem.reps, next_mem.lapses,
            next_mem.learning_state, next_mem.last_review_at, next_mem.last_rating, now_iso
        ],
    );

    let counts: (i64, i64) = conn
        .query_row(
            "SELECT totalAttempts, correctAttempts FROM mastery_states WHERE userId = ?1 AND knowledgeItemId = ?2",
            params![USER_ID, item_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .unwrap_or(None)
        .unwrap_or((0, 0));

    let tot = counts.0 + 1;
    let cor = counts.1 + if is_correct { 1 } else { 0 };
    let (lvl, score) = compute_mastery_level(tot, cor, next_mem.stability);

    let _ = conn.execute(
        "INSERT INTO mastery_states (userId, knowledgeItemId, level, score, totalAttempts, correctAttempts, updatedAt)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
         ON CONFLICT(userId, knowledgeItemId) DO UPDATE SET
           level = excluded.level, score = excluded.score, totalAttempts = excluded.totalAttempts,
           correctAttempts = excluded.correctAttempts, updatedAt = excluded.updatedAt",
        params![USER_ID, item_id, lvl, score, tot, cor, now_iso],
    );

    let _ = conn.execute(
        "INSERT INTO answer_events (id, userId, knowledgeItemId, questionType, skill, isCorrect, responseTimeMs, rating, submittedText, occurredAt, studyDate)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, 0, ?7, ?8, ?9, ?10)",
        params![
            Uuid::new_v4().to_string(),
            USER_ID,
            item_id,
            q_type,
            skill,
            if is_correct { 1 } else { 0 },
            rating.as_str(),
            submitted,
            now_iso,
            today
        ],
    );

    next_mem
}

fn get_dashboard(state: &CoreState) -> Value {
    let conn = state.db.lock().unwrap();
    let now_iso = Utc::now().to_rfc3339();
    let today = Utc::now().date_naive();

    let pref: Option<Value> = conn
        .query_row(
            "SELECT startMode, currentLevel, updatedAt FROM user_learning_preferences WHERE userId = ?1",
            params![USER_ID],
            |r| Ok(json!({ "startMode": r.get::<_, String>(0)?, "currentLevel": r.get::<_, String>(1)?, "updatedAt": r.get::<_, String>(2)? })),
        )
        .optional()
        .unwrap_or(None);

    let kana_done: i64 = conn
        .query_row("SELECT COUNT(DISTINCT itemId) FROM kana_mode_progress WHERE userId = ?1", params![USER_ID], |r| r.get(0))
        .unwrap_or(0);
    let due_count: i64 = conn
        .query_row("SELECT COUNT(*) FROM memory_states WHERE userId = ?1 AND dueAt <= ?2", params![USER_ID, now_iso], |r| r.get(0))
        .unwrap_or(0);
    let goal_min: i64 = conn
        .query_row("SELECT targetMinutes FROM daily_goals WHERE userId = ?1", params![USER_ID], |r| r.get(0))
        .unwrap_or(15);
    let saved_vocab: i64 = conn
        .query_row("SELECT COUNT(*) FROM reader_saved_items WHERE userId = ?1", params![USER_ID], |r| r.get(0))
        .unwrap_or(0);
    let mastered: i64 = conn
        .query_row("SELECT COUNT(*) FROM mastery_states WHERE userId = ?1 AND level IN ('mastered','familiar')", params![USER_ID], |r| r.get(0))
        .unwrap_or(0);

    let mut day_counts: HashMap<String, i64> = HashMap::new();
    if let Ok(mut st) = conn.prepare("SELECT studyDate, COUNT(*) FROM answer_events WHERE userId = ?1 GROUP BY studyDate") {
        if let Ok(rows) = st.query_map(params![USER_ID], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))) {
            for r in rows.flatten() {
                day_counts.insert(r.0, r.1);
            }
        }
    }

    let mut heatmap = Vec::new();
    for i in (0..56).rev() {
        let d = (today - Duration::days(i)).format("%Y-%m-%d").to_string();
        heatmap.push(json!({ "date": d, "count": *day_counts.get(&d).unwrap_or(&0) }));
    }

    let mut due_dates: Vec<String> = Vec::new();
    if let Ok(mut st) = conn.prepare("SELECT substr(dueAt,1,10) FROM memory_states WHERE userId = ?1") {
        if let Ok(rows) = st.query_map(params![USER_ID], |r| r.get::<_, String>(0)) {
            for d in rows.flatten() {
                due_dates.push(d);
            }
        }
    }
    let today_s = today.format("%Y-%m-%d").to_string();
    let forecast: Vec<Value> = (0..7)
        .map(|off| {
            let t = today + Duration::days(off);
            let ts = t.format("%Y-%m-%d").to_string();
            let c = if off == 0 {
                due_dates.iter().filter(|d| d.as_str() <= today_s.as_str()).count()
            } else {
                due_dates.iter().filter(|d| d.as_str() == ts.as_str()).count()
            };
            let label = match off {
                0 => "今天".to_string(),
                1 => "明天".to_string(),
                _ => t.format("%m/%d").to_string(),
            };
            json!({ "date": ts, "label": label, "dueCount": c })
        })
        .collect();

    let cur_lvl = pref.as_ref().and_then(|p| p.get("currentLevel")).and_then(|v| v.as_str()).unwrap_or("n5");
    let mut mastered_ids = HashSet::new();
    if let Ok(mut st) = conn.prepare("SELECT knowledgeItemId FROM mastery_states WHERE userId = ?1") {
        if let Ok(rows) = st.query_map(params![USER_ID], |r| r.get::<_, String>(0)) {
            for id in rows.flatten() {
                mastered_ids.insert(id);
            }
        }
    }

    let total_kana = state.catalog.all_kana.len() as i64;
    let mut route = vec![json!({
        "code": "kana",
        "title": "五十音基础",
        "completed": kana_done,
        "total": total_kana,
        "status": if cur_lvl == "kana" { "current" } else { "available" }
    })];
    for (code, title) in [
        ("n5", "JLPT N5 · 日常入门"),
        ("n4", "JLPT N4 · 句型进阶"),
        ("n3", "JLPT N3 · 职场说明"),
        ("n2", "JLPT N2 · 社会新闻"),
        ("n1", "JLPT N1 · 论述语感"),
    ] {
        let mut tot = 0i64;
        let mut done = 0i64;
        for (id, l) in &state.catalog.item_level_map {
            if l == code {
                tot += 1;
                if mastered_ids.contains(id) {
                    done += 1;
                }
            }
        }
        route.push(json!({
            "code": code,
            "title": title,
            "completed": done,
            "total": tot,
            "status": if cur_lvl == code { "current" } else { "available" }
        }));
    }

    json!({
        "learningPreference": pref,
        "goalMinutes": goal_min,
        "streak": if day_counts.contains_key(&today_s) { 1 } else { 0 },
        "completedKanaCount": kana_done,
        "totalKanaCount": total_kana,
        "dueReviewCount": due_count,
        "savedVocabCount": saved_vocab,
        "masteredItemsCount": mastered,
        "forecast": forecast,
        "heatmap": heatmap,
        "route": route
    })
}

fn get_learning_path(state: &CoreState) -> Value {
    let conn = state.db.lock().unwrap();
    let pref = conn
        .query_row(
            "SELECT startMode, currentLevel, updatedAt FROM user_learning_preferences WHERE userId = ?1",
            params![USER_ID],
            |r| Ok(json!({ "startMode": r.get::<_, String>(0)?, "currentLevel": r.get::<_, String>(1)?, "updatedAt": r.get::<_, String>(2)? })),
        )
        .optional()
        .unwrap_or(None);
    json!({ "preference": pref })
}

fn set_learning_path(state: &CoreState, body: &Value) -> Value {
    let conn = state.db.lock().unwrap();
    let now = Utc::now().to_rfc3339();
    let lvl = body.get("level").and_then(|v| v.as_str()).unwrap_or("n5").to_lowercase();
    let mode = body.get("startMode").and_then(|v| v.as_str()).unwrap_or("manual");
    let _ = conn.execute(
        "INSERT INTO user_learning_preferences (userId, startMode, currentLevel, updatedAt)
         VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT(userId) DO UPDATE SET startMode = excluded.startMode, currentLevel = excluded.currentLevel, updatedAt = excluded.updatedAt",
        params![USER_ID, mode, lvl, now],
    );
    let today = Utc::now().format("%Y-%m-%d").to_string();
    if let Ok(Some(sid)) = conn
        .query_row("SELECT id FROM study_sessions WHERE userId = ?1 AND date = ?2 AND status != 'completed'", params![USER_ID, today], |r| r.get::<_, String>(0))
        .optional()
    {
        let _ = conn.execute("DELETE FROM session_tasks WHERE sessionId = ?1", params![sid]);
        let _ = conn.execute("DELETE FROM study_sessions WHERE id = ?1", params![sid]);
    }
    json!({ "preference": { "startMode": mode, "currentLevel": lvl, "updatedAt": now } })
}

fn load_tasks(conn: &rusqlite::Connection, sid: &str) -> Vec<Value> {
    let mut out = Vec::new();
    if let Ok(mut st) = conn.prepare(
        "SELECT id, orderIndex, segment, status, knowledgeItemId, questionTemplateId, questionType, promptJson, answerJson, explanationJson, resultJson
         FROM session_tasks WHERE sessionId = ?1 ORDER BY orderIndex ASC",
    ) {
        if let Ok(rows) = st.query_map(params![sid], |r| {
            Ok(json!({
                "id": r.get::<_, String>(0)?,
                "orderIndex": r.get::<_, i64>(1)?,
                "segment": r.get::<_, String>(2)?,
                "status": r.get::<_, String>(3)?,
                "knowledgeItemId": r.get::<_, String>(4)?,
                "questionTemplateId": r.get::<_, String>(5)?,
                "questionType": r.get::<_, String>(6)?,
                "prompt": serde_json::from_str::<Value>(&r.get::<_, String>(7)?).unwrap_or(json!({})),
                "answer": serde_json::from_str::<Value>(&r.get::<_, String>(8)?).unwrap_or(json!({})),
                "explanation": r.get::<_, Option<String>>(9)?.and_then(|s| serde_json::from_str::<Value>(&s).ok()),
                "result": r.get::<_, Option<String>>(10)?.and_then(|s| serde_json::from_str::<Value>(&s).ok())
            }))
        }) {
            for row in rows.flatten() {
                out.push(row);
            }
        }
    }
    out
}

fn get_today_session(state: &CoreState) -> Value {
    let conn = state.db.lock().unwrap();
    let now_iso = Utc::now().to_rfc3339();
    let today = Utc::now().format("%Y-%m-%d").to_string();
    let goal: i64 = conn
        .query_row("SELECT targetMinutes FROM daily_goals WHERE userId = ?1", params![USER_ID], |r| r.get(0))
        .unwrap_or(15);
    let cur_lvl: String = conn
        .query_row("SELECT currentLevel FROM user_learning_preferences WHERE userId = ?1", params![USER_ID], |r| r.get(0))
        .optional()
        .unwrap_or(None)
        .unwrap_or_else(|| "n5".to_string());

    let existing: Option<(String, String, Option<String>)> = conn
        .query_row("SELECT id, status, summaryJson FROM study_sessions WHERE userId = ?1 AND date = ?2", params![USER_ID, today], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .optional()
        .unwrap_or(None);

    let (sid, status, sum) = if let Some((id, st, sm)) = existing {
        (id, st, sm.and_then(|s| serde_json::from_str::<Value>(&s).ok()))
    } else {
        let id = format!("session-{}", Uuid::new_v4());
        let count: usize = if goal == 10 { 8 } else if goal == 20 { 14 } else { 10 };
        let _ = conn.execute(
            "INSERT INTO study_sessions (id, userId, date, status, targetMinutes, startedAt) VALUES (?1, ?2, ?3, 'active', ?4, ?5)",
            params![id, USER_ID, today, goal, now_iso],
        );

        let mut chosen = Vec::new();
        let mut seen = HashSet::new();
        for (item_id, lvl) in &state.catalog.item_level_map {
            if chosen.len() >= count {
                break;
            }
            if lvl == &cur_lvl && state.catalog.questions_by_item.contains_key(item_id) && seen.insert(item_id.clone()) {
                chosen.push((item_id.clone(), "new_lesson"));
            }
        }
        for (idx, (item_id, seg)) in chosen.iter().enumerate() {
            if let Some(qts) = state.catalog.questions_by_item.get(item_id) {
                let qt = &qts[0];
                let exp = state.catalog.explanations_by_item.get(item_id).map(|v| v.to_string());
                let _ = conn.execute(
                    "INSERT INTO session_tasks (id, sessionId, userId, orderIndex, segment, status, knowledgeItemId, questionTemplateId, questionType, promptJson, answerJson, explanationJson)
                     VALUES (?1, ?2, ?3, ?4, ?5, 'pending', ?6, ?7, ?8, ?9, ?10, ?11)",
                    params![
                        format!("{}-task-{}", id, idx + 1),
                        id,
                        USER_ID,
                        (idx + 1) as i64,
                        seg,
                        item_id,
                        qt.get("id").and_then(|v| v.as_str()).unwrap_or(""),
                        qt.get("questionType").and_then(|v| v.as_str()).unwrap_or("typed_recall"),
                        qt.get("prompt").unwrap_or(&json!({})).to_string(),
                        qt.get("answer").unwrap_or(&json!({})).to_string(),
                        exp
                    ],
                );
            }
        }
        (id, "active".to_string(), None)
    };

    let tasks = load_tasks(&conn, &sid);
    json!({
        "session": { "id": sid, "date": today, "status": status, "targetMinutes": goal, "currentLevel": cur_lvl, "summary": sum },
        "tasks": tasks,
        "goal": { "targetMinutes": goal }
    })
}

fn set_goal(state: &CoreState, body: &Value) -> Value {
    let mins = body.get("targetMinutes").and_then(|v| v.as_i64()).unwrap_or(15);
    let now = Utc::now().to_rfc3339();
    let conn = state.db.lock().unwrap();
    let _ = conn.execute(
        "INSERT INTO daily_goals (userId, targetMinutes, updatedAt) VALUES (?1, ?2, ?3)
         ON CONFLICT(userId) DO UPDATE SET targetMinutes = excluded.targetMinutes, updatedAt = excluded.updatedAt",
        params![USER_ID, mins, now],
    );
    json!({ "targetMinutes": mins })
}

fn submit_session_answer(state: &CoreState, body: &Value) -> Result<Value, String> {
    let sid = body.get("sessionId").and_then(|v| v.as_str()).unwrap_or("");
    let tid = body.get("taskId").and_then(|v| v.as_str()).unwrap_or("");
    let submitted = body.get("submittedAnswer").and_then(|v| v.as_str()).unwrap_or("");

    let conn = state.db.lock().unwrap();
    let now_iso = Utc::now().to_rfc3339();
    let (item_id, qt_type, ans_str): (String, String, String) = conn
        .query_row(
            "SELECT knowledgeItemId, questionType, answerJson FROM session_tasks WHERE id = ?1 AND sessionId = ?2",
            params![tid, sid],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .map_err(|_| "未找到该题目".to_string())?;

    let ans_val: Value = serde_json::from_str(&ans_str).unwrap_or(json!({}));
    let sub_norm = normalize_jp_answer(submitted);
    let mut cands = Vec::new();
    for k in ["value", "correctOptionId", "expected"] {
        if let Some(s) = ans_val.get(k).and_then(|v| v.as_str()) {
            cands.push(s.to_string());
        }
    }
    if let Some(arr) = ans_val.get("accepted").and_then(|v| v.as_array()) {
        for v in arr {
            if let Some(s) = v.as_str() {
                cands.push(s.to_string());
            }
        }
    }
    let expected = cands.first().cloned().unwrap_or_default();
    let ok = !sub_norm.is_empty() && cands.iter().any(|c| normalize_jp_answer(c) == sub_norm);

    let mem = record_fsrs(
        &conn,
        &item_id,
        &qt_type,
        "review",
        ok,
        if ok { Rating::Good } else { Rating::Again },
        submitted,
    );

    let res_json = json!({
        "isCorrect": ok,
        "expectedAnswer": expected,
        "scheduledDays": mem.scheduled_days,
        "willRetryLater": false
    });
    let _ = conn.execute(
        "UPDATE session_tasks SET status = 'completed', resultJson = ?1, completedAt = ?2 WHERE id = ?3",
        params![res_json.to_string(), now_iso, tid],
    );

    let tasks = load_tasks(&conn, sid);
    Ok(json!({ "feedback": res_json, "tasks": tasks }))
}

fn complete_session(state: &CoreState, body: &Value) -> Value {
    let sid = body.get("sessionId").and_then(|v| v.as_str()).unwrap_or("");
    let conn = state.db.lock().unwrap();
    let now_iso = Utc::now().to_rfc3339();
    let tasks = load_tasks(&conn, sid);
    let tot = tasks.len();
    let cor = tasks
        .iter()
        .filter(|t| t.get("result").and_then(|r| r.get("isCorrect")).and_then(|v| v.as_bool()) == Some(true))
        .count();
    let pct = if tot > 0 { ((cor as f64 / tot as f64) * 100.0).round() as i64 } else { 100 };
    let summary = json!({ "totalAnswered": tot, "correctCount": cor, "accuracyPercent": pct });
    let _ = conn.execute(
        "UPDATE study_sessions SET status = 'completed', completedAt = ?1, summaryJson = ?2 WHERE id = ?3",
        params![now_iso, summary.to_string(), sid],
    );
    json!({ "ok": true, "summary": summary })
}

fn get_kana(state: &CoreState) -> Value {
    json!({
        "kanaRows": state.catalog.kana_rows,
        "allKana": state.catalog.all_kana,
        "modeProgress": []
    })
}

fn practice_kana(state: &CoreState, body: &Value) -> Value {
    let item_id = body.get("itemId").and_then(|v| v.as_str()).unwrap_or("kana-a");
    let mode = body.get("mode").and_then(|v| v.as_str()).unwrap_or("recognition");
    let ok = body.get("isCorrect").and_then(|v| v.as_bool()).unwrap_or(true);
    let now_iso = Utc::now().to_rfc3339();
    let conn = state.db.lock().unwrap();
    let _ = conn.execute(
        "INSERT INTO kana_mode_progress (id, userId, itemId, mode, status, srsLevel, correctCount, wrongCount, streak, lastPracticedAt)
         VALUES (?1, ?2, ?3, ?4, 'mastered', 3, 1, 0, 1, ?5)
         ON CONFLICT(userId, itemId, mode) DO UPDATE SET correctCount = correctCount + 1, lastPracticedAt = excluded.lastPracticedAt",
        params![format!("{}-{}-{}", USER_ID, item_id, mode), USER_ID, item_id, mode, now_iso],
    );
    record_fsrs(&conn, item_id, mode, "kana", ok, if ok { Rating::Good } else { Rating::Again }, "");
    json!({ "ok": true })
}

fn submit_conjugation(state: &CoreState, body: &Value) -> Result<Value, String> {
    let wid = body.get("wordId").and_then(|v| v.as_str()).unwrap_or("");
    let fcode = body.get("formCode").and_then(|v| v.as_str()).unwrap_or("");
    let sub = body.get("submitted").and_then(|v| v.as_str()).unwrap_or("");

    let word = state
        .catalog
        .conjugation_catalog
        .iter()
        .find(|w| w.get("id").and_then(|v| v.as_str()) == Some(wid))
        .ok_or_else(|| "未找到词汇".to_string())?;
    let form = word
        .get("forms")
        .and_then(|v| v.as_array())
        .and_then(|arr| arr.iter().find(|f| f.get("formCode").and_then(|v| v.as_str()) == Some(fcode)))
        .ok_or_else(|| "未找到变形".to_string())?;

    let ek = form.get("kanji").and_then(|v| v.as_str()).unwrap_or("");
    let er = form.get("reading").and_then(|v| v.as_str()).unwrap_or("");
    let note = form.get("ruleNote").and_then(|v| v.as_str()).unwrap_or("");
    let sn = normalize_jp_answer(sub);
    let ok = !sn.is_empty() && (sn == normalize_jp_answer(ek) || sn == normalize_jp_answer(er));

    let conn = state.db.lock().unwrap();
    record_fsrs(&conn, &format!("{}-{}", wid, fcode), "conjugation", "grammar", ok, if ok { Rating::Good } else { Rating::Again }, sub);

    Ok(json!({ "isCorrect": ok, "expectedKanji": ek, "expectedReading": er, "ruleNote": note }))
}

fn practice_kanji(state: &CoreState, body: &Value) -> Value {
    let kid = body.get("kanjiId").and_then(|v| v.as_str()).unwrap_or("");
    let ok = body.get("isCorrect").and_then(|v| v.as_bool()).unwrap_or(true);
    let conn = state.db.lock().unwrap();
    let mem = record_fsrs(&conn, kid, "kanji", "kanji", ok, if ok { Rating::Good } else { Rating::Again }, "");
    json!({ "ok": true, "scheduledDays": mem.scheduled_days })
}

fn submit_cloze(state: &CoreState, body: &Value) -> Result<Value, String> {
    let cid = body.get("clozeId").and_then(|v| v.as_str()).unwrap_or("");
    let sub = body.get("submitted").and_then(|v| v.as_str()).unwrap_or("");
    let item = state
        .catalog
        .cloze_catalog
        .iter()
        .find(|c| c.get("id").and_then(|v| v.as_str()) == Some(cid))
        .ok_or_else(|| "未找到语法题".to_string())?;

    let accepted: Vec<String> = item
        .get("acceptedAnswers")
        .and_then(|v| v.as_array())
        .map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect())
        .unwrap_or_default();
    let sn = normalize_jp_answer(sub);
    let ok = !sn.is_empty() && accepted.iter().any(|a| normalize_jp_answer(a) == sn);

    let conn = state.db.lock().unwrap();
    let mem = record_fsrs(&conn, cid, "cloze", "grammar", ok, if ok { Rating::Good } else { Rating::Again }, sub);

    Ok(json!({
        "isCorrect": ok,
        "acceptedAnswers": accepted,
        "contrastNote": item.get("contrastNote"),
        "fullTranslation": item.get("fullTranslation"),
        "scheduledDays": mem.scheduled_days
    }))
}

fn tokenize_pitch(text: &str, dict: &HashMap<String, PitchEntry>) -> Vec<Value> {
    let chars: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i].is_whitespace() {
            i += 1;
            continue;
        }
        let max_l = (chars.len() - i).min(10);
        let mut hit: Option<(usize, &PitchEntry)> = None;
        for l in (1..=max_l).rev() {
            let s: String = chars[i..i + l].iter().collect();
            if let Some(e) = dict.get(&s) {
                hit = Some((l, e));
                break;
            }
        }
        if let Some((l, e)) = hit {
            out.push(json!({ "surface": e.surface, "reading": e.reading, "accent": e.accent, "meaning": e.meaning, "level": e.level, "known": true }));
            i += l;
        } else {
            out.push(json!({ "surface": chars[i].to_string(), "reading": "", "accent": null, "meaning": "", "level": "", "known": false }));
            i += 1;
        }
    }
    out
}

fn list_reading_docs(state: &CoreState) -> Value {
    let conn = state.db.lock().unwrap();
    let mut docs = Vec::new();
    if let Ok(mut st) = conn.prepare("SELECT id, title, summary, level, isPreset FROM reading_documents WHERE userId = ?1 ORDER BY isPreset DESC, createdAt DESC") {
        if let Ok(rows) = st.query_map(params![USER_ID], |r| {
            Ok(json!({
                "id": r.get::<_, String>(0)?,
                "title": r.get::<_, String>(1)?,
                "summary": r.get::<_, String>(2)?,
                "level": r.get::<_, String>(3)?,
                "isPreset": r.get::<_, i64>(4)? == 1
            }))
        }) {
            for r in rows.flatten() {
                docs.push(r);
            }
        }
    }
    json!({ "documents": docs })
}

fn create_reading_doc(state: &CoreState, body: &Value) -> Result<Value, String> {
    let title = body.get("title").and_then(|v| v.as_str()).unwrap_or("").trim();
    let text = body.get("body").and_then(|v| v.as_str()).unwrap_or("").trim();
    let level = body.get("level").and_then(|v| v.as_str()).unwrap_or("n4");
    if title.is_empty() || text.is_empty() {
        return Err("标题或正文不能为空".to_string());
    }
    let id = format!("doc-{}", Uuid::new_v4());
    let now = Utc::now().to_rfc3339();
    let conn = state.db.lock().unwrap();
    let _ = conn.execute(
        "INSERT INTO reading_documents (id, userId, title, summary, body, level, isPreset, createdAt, updatedAt)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, 0, ?7, ?7)",
        params![id, USER_ID, title, text.chars().take(48).collect::<String>(), text, level, now],
    );
    Ok(json!({ "id": id }))
}

fn get_reading_doc(state: &CoreState, id: &str) -> Result<Value, String> {
    let conn = state.db.lock().unwrap();
    let (title, summary, body, level): (String, String, String, String) = conn
        .query_row(
            "SELECT title, summary, body, level FROM reading_documents WHERE id = ?1 AND userId = ?2",
            params![id, USER_ID],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .map_err(|_| "未找到阅读文章".to_string())?;

    let sentences = if let Some(preset) = state.catalog.graded_readings.iter().find(|g| g.get("id").and_then(|v| v.as_str()) == Some(id)) {
        preset.get("sentences").and_then(|v| v.as_array()).cloned().unwrap_or_default()
    } else {
        body.lines()
            .filter(|l| !l.trim().is_empty())
            .map(|s| json!({ "japanese": s, "translation": "", "tokens": tokenize_pitch(s, &state.catalog.pitch_by_surface) }))
            .collect()
    };

    let mut saved = Vec::new();
    if let Ok(mut st) = conn.prepare("SELECT surface FROM reader_saved_items WHERE userId = ?1") {
        if let Ok(rows) = st.query_map(params![USER_ID], |r| r.get::<_, String>(0)) {
            for s in rows.flatten() {
                saved.push(s);
            }
        }
    }

    Ok(json!({
        "document": { "id": id, "title": title, "summary": summary, "level": level },
        "sentences": sentences,
        "savedSurfaces": saved
    }))
}

fn list_saved_vocab(state: &CoreState) -> Value {
    let conn = state.db.lock().unwrap();
    let mut items = Vec::new();
    if let Ok(mut st) = conn.prepare("SELECT id, surface, reading, pitchAccent, meaning, contextSentence FROM reader_saved_items WHERE userId = ?1 ORDER BY createdAt DESC") {
        if let Ok(rows) = st.query_map(params![USER_ID], |r| {
            Ok(json!({
                "id": r.get::<_, String>(0)?,
                "surface": r.get::<_, String>(1)?,
                "reading": r.get::<_, String>(2)?,
                "pitchAccent": r.get::<_, Option<i32>>(3)?,
                "meaning": r.get::<_, String>(4)?,
                "contextSentence": r.get::<_, String>(5)?
            }))
        }) {
            for r in rows.flatten() {
                items.push(r);
            }
        }
    }
    json!({ "items": items })
}

fn save_vocab(state: &CoreState, body: &Value) -> Result<Value, String> {
    let surface = body.get("surface").and_then(|v| v.as_str()).unwrap_or("").trim();
    if surface.is_empty() {
        return Err("词面不能为空".to_string());
    }
    let mut h = Sha256::new();
    h.update(surface.as_bytes());
    let hash = format!("{:x}", h.finalize());
    let k_id = format!("reader-vocab-{}", &hash[..12]);
    let now = Utc::now().to_rfc3339();
    let conn = state.db.lock().unwrap();

    let _ = conn.execute(
        "INSERT OR REPLACE INTO reader_saved_items
         (id, userId, documentId, itemType, surface, surfaceHash, reading, pitchAccent, meaning, contextSentence, knowledgeItemId, createdAt)
         VALUES (?1, ?2, ?3, 'word', ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
        params![
            format!("saved-{}", &hash[..12]),
            USER_ID,
            body.get("documentId").and_then(|v| v.as_str()).unwrap_or("reading-n5-cafe"),
            surface,
            hash,
            body.get("reading").and_then(|v| v.as_str()).unwrap_or(""),
            body.get("pitchAccent").and_then(|v| v.as_i64()),
            body.get("meaning").and_then(|v| v.as_str()).unwrap_or("阅读采词"),
            body.get("contextSentence").and_then(|v| v.as_str()).unwrap_or(""),
            k_id,
            now
        ],
    );
    let _ = conn.execute(
        "INSERT OR IGNORE INTO memory_states (userId, knowledgeItemId, dueAt, stability, difficulty, elapsedDays, scheduledDays, reps, lapses, learningState, updatedAt)
         VALUES (?1, ?2, ?3, 1.0, 5.5, 0, 0, 0, 0, 'learning', ?3)",
        params![USER_ID, k_id, now],
    );
    Ok(json!({ "ok": true, "knowledgeItemId": k_id }))
}

fn submit_dictation(state: &CoreState, id: &str, body: &Value) -> Result<Value, String> {
    let sub = body.get("submitted").and_then(|v| v.as_str()).unwrap_or("");
    let target = body.get("sentenceText").and_then(|v| v.as_str()).unwrap_or("");
    let pct = (levenshtein_similarity(target, sub) * 100.0).round();
    let conn = state.db.lock().unwrap();
    record_fsrs(&conn, id, "dictation", "listening", pct >= 75.0, if pct >= 75.0 { Rating::Good } else { Rating::Hard }, sub);
    Ok(json!({ "scorePercent": pct, "expected": target, "passed": pct >= 75.0 }))
}

fn submit_output(state: &CoreState, id: &str, body: &Value) -> Result<Value, String> {
    let sub = body.get("submitted").and_then(|v| v.as_str()).unwrap_or("");
    let task = state
        .catalog
        .output_catalog
        .iter()
        .find(|t| t.get("id").and_then(|v| v.as_str()) == Some(id))
        .ok_or_else(|| "未找到输出任务".to_string())?;
    let score = ((sub.chars().count() as f64 / 15.0).min(1.0) * 100.0).round();
    let conn = state.db.lock().unwrap();
    record_fsrs(&conn, id, "output", "output", score >= 60.0, Rating::Good, sub);
    Ok(json!({ "score": score, "sampleAnswer": task.get("sampleAnswer") }))
}

fn get_library(state: &CoreState) -> Value {
    let courses: Vec<Value> = state
        .catalog
        .courses
        .iter()
        .map(|c| {
            let cid = c.get("id").and_then(|v| v.as_str()).unwrap_or("");
            let topics: Vec<Value> = state
                .catalog
                .curriculum
                .iter()
                .filter(|t| t.get("topic").and_then(|tp| tp.get("courseId")).and_then(|v| v.as_str()) == Some(cid))
                .map(|t| {
                    let count = t.get("knowledgeItems").and_then(|v| v.as_array()).map(|a| a.len()).unwrap_or(0);
                    json!({ "topic": t.get("topic"), "itemCount": count, "completedCount": 0 })
                })
                .collect();
            json!({ "course": c, "topics": topics })
        })
        .collect();
    json!({ "courses": courses })
}

fn search_catalog(state: &CoreState, query_str: &str) -> Value {
    let q = query_str
        .split('&')
        .find_map(|kv| kv.strip_prefix("q="))
        .unwrap_or("")
        .to_lowercase();
    if q.is_empty() {
        return json!({ "results": [] });
    }
    let mut results = Vec::new();
    for entry in &state.catalog.pitch_dictionary {
        if entry.surface.to_lowercase().contains(&q) || entry.reading.contains(&q) || entry.meaning.contains(&q) {
            results.push(json!({
                "kind": "vocab",
                "title": entry.surface,
                "reading": entry.reading,
                "accent": entry.accent,
                "subtitle": entry.meaning,
                "level": entry.level
            }));
            if results.len() >= 18 {
                break;
            }
        }
    }
    json!({ "results": results })
}

/// Exports full event-sourced + FSRS sync bundle for offline iOS <-> Windows PC wireless sync!
pub fn export_sync_bundle(state: &CoreState) -> Value {
    let conn = state.db.lock().unwrap();
    let mut memory = Vec::new();
    if let Ok(mut st) = conn.prepare(
        "SELECT knowledgeItemId, dueAt, stability, difficulty, scheduledDays, reps, lapses, learningState, updatedAt FROM memory_states WHERE userId = ?1",
    ) {
        if let Ok(rows) = st.query_map(params![USER_ID], |r| {
            Ok(json!({
                "knowledgeItemId": r.get::<_, String>(0)?,
                "dueAt": r.get::<_, String>(1)?,
                "stability": r.get::<_, f64>(2)?,
                "difficulty": r.get::<_, f64>(3)?,
                "scheduledDays": r.get::<_, i64>(4)?,
                "reps": r.get::<_, i64>(5)?,
                "lapses": r.get::<_, i64>(6)?,
                "learningState": r.get::<_, String>(7)?,
                "updatedAt": r.get::<_, String>(8)?
            }))
        }) {
            for r in rows.flatten() {
                memory.push(r);
            }
        }
    }

    let mut events = Vec::new();
    if let Ok(mut st) = conn.prepare(
        "SELECT id, knowledgeItemId, questionType, skill, isCorrect, rating, occurredAt, studyDate FROM answer_events WHERE userId = ?1 ORDER BY occurredAt DESC LIMIT 500",
    ) {
        if let Ok(rows) = st.query_map(params![USER_ID], |r| {
            Ok(json!({
                "id": r.get::<_, String>(0)?,
                "knowledgeItemId": r.get::<_, String>(1)?,
                "questionType": r.get::<_, String>(2)?,
                "skill": r.get::<_, String>(3)?,
                "isCorrect": r.get::<_, i64>(4)?,
                "rating": r.get::<_, String>(5)?,
                "occurredAt": r.get::<_, String>(6)?,
                "studyDate": r.get::<_, String>(7)?
            }))
        }) {
            for r in rows.flatten() {
                events.push(r);
            }
        }
    }

    json!({
        "exportedAt": Utc::now().to_rfc3339(),
        "app": "Nihongo Path Sync v2",
        "memoryStates": memory,
        "answerEvents": events
    })
}

pub fn merge_sync_bundle(state: &CoreState, payload: &Value) -> Value {
    let conn = state.db.lock().unwrap();
    let now = Utc::now().to_rfc3339();
    let mut merged = 0usize;

    if let Some(arr) = payload.get("memoryStates").and_then(|v| v.as_array()) {
        for m in arr {
            if let Some(kid) = m.get("knowledgeItemId").and_then(|v| v.as_str()) {
                let incoming_upd = m.get("updatedAt").and_then(|v| v.as_str()).unwrap_or(&now);
                let _ = conn.execute(
                    "INSERT INTO memory_states
                     (userId, knowledgeItemId, dueAt, stability, difficulty, elapsedDays, scheduledDays, reps, lapses, learningState, updatedAt)
                     VALUES (?1, ?2, ?3, ?4, ?5, 0, ?6, ?7, ?8, ?9, ?10)
                     ON CONFLICT(userId, knowledgeItemId) DO UPDATE SET
                       dueAt = excluded.dueAt,
                       stability = excluded.stability,
                       difficulty = excluded.difficulty,
                       scheduledDays = excluded.scheduledDays,
                       reps = MAX(memory_states.reps, excluded.reps),
                       lapses = MAX(memory_states.lapses, excluded.lapses),
                       learningState = excluded.learningState,
                       updatedAt = excluded.updatedAt
                     WHERE excluded.updatedAt >= memory_states.updatedAt",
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
                        incoming_upd
                    ],
                );
                merged += 1;
            }
        }
    }

    if let Some(ev_arr) = payload.get("answerEvents").and_then(|v| v.as_array()) {
        for ev in ev_arr {
            if let Some(eid) = ev.get("id").and_then(|v| v.as_str()) {
                let _ = conn.execute(
                    "INSERT OR IGNORE INTO answer_events (id, userId, knowledgeItemId, questionType, skill, isCorrect, responseTimeMs, rating, submittedText, occurredAt, studyDate)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, 0, ?7, '', ?8, ?9)",
                    params![
                        eid,
                        USER_ID,
                        ev.get("knowledgeItemId").and_then(|v| v.as_str()).unwrap_or(""),
                        ev.get("questionType").and_then(|v| v.as_str()).unwrap_or("review"),
                        ev.get("skill").and_then(|v| v.as_str()).unwrap_or("review"),
                        ev.get("isCorrect").and_then(|v| v.as_i64()).unwrap_or(1),
                        ev.get("rating").and_then(|v| v.as_str()).unwrap_or("good"),
                        ev.get("occurredAt").and_then(|v| v.as_str()).unwrap_or(&now),
                        ev.get("studyDate").and_then(|v| v.as_str()).unwrap_or("2026-12-04")
                    ],
                );
            }
        }
    }

    json!({ "ok": true, "importedRecords": merged })
}
