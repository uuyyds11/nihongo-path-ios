use crate::db::AppState;
use axum::{
    extract::State,
    routing::{get, post},
    Json, Router,
};
use serde_json::{json, Value};
use std::path::Path;
use std::process::Command;

pub fn mobile_router() -> Router<AppState> {
    Router::new()
        .route("/network-info", get(network_info_handler))
        .route("/sync/win", post(sync_with_windows_edition))
}

pub fn detect_lan_urls(port: u16) -> Vec<String> {
    let mut primary = Vec::new();
    let mut secondary = Vec::new();

    #[cfg(target_os = "windows")]
    {
        if let Ok(out) = Command::new("ipconfig").output() {
            let text = String::from_utf8_lossy(&out.stdout);
            for line in text.lines() {
                if line.contains("IPv4") {
                    if let Some(ip_part) = line.split(':').nth(1) {
                        let ip = ip_part.trim();
                        if ip.starts_with("192.168.") || ip.starts_with("10.") || ip.starts_with("100.") {
                            primary.push(format!("http://{}:{}", ip, port));
                        } else if !ip.starts_with("127.")
                            && !ip.starts_with("169.254.")
                            && !ip.starts_with("198.18.")
                        {
                            secondary.push(format!("http://{}:{}", ip, port));
                        }
                    }
                }
            }
        }
    }

    primary.extend(secondary);
    primary.dedup();
    if primary.is_empty() {
        primary.push(format!("http://127.0.0.1:{}", port));
    }
    primary
}

async fn network_info_handler() -> Json<Value> {
    let port: u16 = std::env::var("PORT")
        .ok()
        .and_then(|p| p.parse().ok())
        .unwrap_or(3081);
    let urls = detect_lan_urls(port);
    let win_db_exists = Path::new("D:\\Develop_Sofware\\nihongo-path\\data\\nihongo_path.db").exists();

    Json(json!({
        "edition": "ios-mobile-pwa",
        "port": port,
        "recommendedUrl": urls.first().cloned().unwrap_or_else(|| format!("http://127.0.0.1:{}", port)),
        "lanUrls": urls,
        "winEditionDetected": win_db_exists
    }))
}

async fn sync_with_windows_edition(State(state): State<AppState>) -> Json<Value> {
    let win_db_path = Path::new("D:\\Develop_Sofware\\nihongo-path\\data\\nihongo_path.db");
    if !win_db_path.exists() {
        return Json(json!({
            "ok": false,
            "message": "未检测到桌面端数据库 D:\\Develop_Sofware\\nihongo-path\\data\\nihongo_path.db"
        }));
    }

    let conn = state.db.lock().unwrap();
    let escaped_path = win_db_path.to_string_lossy().replace('\'', "''");

    let attach_sql = format!("ATTACH DATABASE '{}' AS win_db;", escaped_path);
    if let Err(e) = conn.execute_batch(&attach_sql) {
        return Json(json!({
            "ok": false,
            "message": format!("连接桌面端数据库失败：{}", e)
        }));
    }

    // Bidirectional merge (newest updatedAt / max counts win!)
    let merge_sql = "
        -- Pull newer FSRS memory_states from Win -> Mobile
        INSERT INTO main.memory_states
        SELECT * FROM win_db.memory_states w
        WHERE true
        ON CONFLICT(userId, knowledgeItemId) DO UPDATE SET
          dueAt = excluded.dueAt,
          stability = excluded.stability,
          difficulty = excluded.difficulty,
          elapsedDays = excluded.elapsedDays,
          scheduledDays = excluded.scheduledDays,
          reps = MAX(main.memory_states.reps, excluded.reps),
          lapses = MAX(main.memory_states.lapses, excluded.lapses),
          learningState = excluded.learningState,
          lastReviewAt = excluded.lastReviewAt,
          lastRating = excluded.lastRating,
          updatedAt = excluded.updatedAt
        WHERE excluded.updatedAt > main.memory_states.updatedAt;

        -- Push newer FSRS memory_states from Mobile -> Win
        INSERT INTO win_db.memory_states
        SELECT * FROM main.memory_states m
        WHERE true
        ON CONFLICT(userId, knowledgeItemId) DO UPDATE SET
          dueAt = excluded.dueAt,
          stability = excluded.stability,
          difficulty = excluded.difficulty,
          elapsedDays = excluded.elapsedDays,
          scheduledDays = excluded.scheduledDays,
          reps = MAX(win_db.memory_states.reps, excluded.reps),
          lapses = MAX(win_db.memory_states.lapses, excluded.lapses),
          learningState = excluded.learningState,
          lastReviewAt = excluded.lastReviewAt,
          lastRating = excluded.lastRating,
          updatedAt = excluded.updatedAt
        WHERE excluded.updatedAt > win_db.memory_states.updatedAt;

        -- Bidirectional mastery_states
        INSERT INTO main.mastery_states
        SELECT * FROM win_db.mastery_states WHERE true
        ON CONFLICT(userId, knowledgeItemId) DO UPDATE SET
          level = excluded.level,
          score = MAX(main.mastery_states.score, excluded.score),
          totalAttempts = MAX(main.mastery_states.totalAttempts, excluded.totalAttempts),
          correctAttempts = MAX(main.mastery_states.correctAttempts, excluded.correctAttempts),
          updatedAt = excluded.updatedAt
        WHERE excluded.updatedAt > main.mastery_states.updatedAt;

        INSERT INTO win_db.mastery_states
        SELECT * FROM main.mastery_states WHERE true
        ON CONFLICT(userId, knowledgeItemId) DO UPDATE SET
          level = excluded.level,
          score = MAX(win_db.mastery_states.score, excluded.score),
          totalAttempts = MAX(win_db.mastery_states.totalAttempts, excluded.totalAttempts),
          correctAttempts = MAX(win_db.mastery_states.correctAttempts, excluded.correctAttempts),
          updatedAt = excluded.updatedAt
        WHERE excluded.updatedAt > win_db.mastery_states.updatedAt;

        -- Bidirectional saved reading vocabulary
        INSERT OR IGNORE INTO main.reader_saved_items SELECT * FROM win_db.reader_saved_items;
        INSERT OR IGNORE INTO win_db.reader_saved_items SELECT * FROM main.reader_saved_items;

        -- Bidirectional answer_events log
        INSERT OR IGNORE INTO main.answer_events SELECT * FROM win_db.answer_events;
        INSERT OR IGNORE INTO win_db.answer_events SELECT * FROM main.answer_events;

        -- Bidirectional kana_mode_progress
        INSERT INTO main.kana_mode_progress
        SELECT * FROM win_db.kana_mode_progress WHERE true
        ON CONFLICT(userId, itemId, mode) DO UPDATE SET
          status = excluded.status,
          srsLevel = MAX(main.kana_mode_progress.srsLevel, excluded.srsLevel),
          correctCount = MAX(main.kana_mode_progress.correctCount, excluded.correctCount),
          wrongCount = MAX(main.kana_mode_progress.wrongCount, excluded.wrongCount),
          streak = MAX(main.kana_mode_progress.streak, excluded.streak),
          lastPracticedAt = excluded.lastPracticedAt,
          nextReviewAt = excluded.nextReviewAt;

        INSERT INTO win_db.kana_mode_progress
        SELECT * FROM main.kana_mode_progress WHERE true
        ON CONFLICT(userId, itemId, mode) DO UPDATE SET
          status = excluded.status,
          srsLevel = MAX(win_db.kana_mode_progress.srsLevel, excluded.srsLevel),
          correctCount = MAX(win_db.kana_mode_progress.correctCount, excluded.correctCount),
          wrongCount = MAX(win_db.kana_mode_progress.wrongCount, excluded.wrongCount),
          streak = MAX(win_db.kana_mode_progress.streak, excluded.streak),
          lastPracticedAt = excluded.lastPracticedAt,
          nextReviewAt = excluded.nextReviewAt;
    ";

    let sync_res = conn.execute_batch(merge_sql);
    let _ = conn.execute_batch("DETACH DATABASE win_db;");

    match sync_res {
        Ok(_) => {
            let total_mem: i64 = conn
                .query_row("SELECT COUNT(*) FROM memory_states", [], |r| r.get(0))
                .unwrap_or(0);
            Json(json!({
                "ok": true,
                "syncedMemoryItems": total_mem,
                "message": "已与 Windows 桌面版完成双向增量合并！"
            }))
        }
        Err(e) => Json(json!({
            "ok": false,
            "message": format!("同步合并出错：{}", e)
        })),
    }
}
