use chrono::{Duration, Utc};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Rating {
    Again,
    Hard,
    Good,
    Easy,
}

impl Rating {
    pub fn as_str(&self) -> &'static str {
        match self {
            Rating::Again => "again",
            Rating::Hard => "hard",
            Rating::Good => "good",
            Rating::Easy => "easy",
        }
    }

    pub fn score_grade(&self) -> f64 {
        match self {
            Rating::Again => 1.0,
            Rating::Hard => 2.0,
            Rating::Good => 3.0,
            Rating::Easy => 4.0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryState {
    pub due_at: String,
    pub stability: f64,
    pub difficulty: f64,
    pub elapsed_days: i64,
    pub scheduled_days: i64,
    pub reps: i64,
    pub lapses: i64,
    pub learning_state: String,
    pub last_review_at: Option<String>,
    pub last_rating: Option<String>,
}

/// FSRS-5 inspired scheduling update
pub fn schedule_fsrs(prev: Option<&MemoryState>, rating: Rating) -> MemoryState {
    let now = Utc::now();
    let now_iso = now.to_rfc3339();

    if let Some(state) = prev {
        let elapsed = if let Some(last_str) = &state.last_review_at {
            chrono::DateTime::parse_from_rfc3339(last_str)
                .map(|dt| (now - dt.with_timezone(&Utc)).num_days().max(0))
                .unwrap_or(1)
        } else {
            1
        };

        let g = rating.score_grade();
        let next_diff = (state.difficulty - 0.55 * (g - 3.0)).clamp(1.0, 10.0);

        let (stability, scheduled_days, lapses, learning_state, due_at) = match rating {
            Rating::Again => {
                let s = (state.stability * 0.35).max(0.4);
                let due = (now + Duration::minutes(15)).to_rfc3339();
                (s, 0, state.lapses + 1, "relearning".to_string(), due)
            }
            Rating::Hard => {
                let s = (state.stability * 1.25 + 0.5).max(1.0);
                let days = (s.round() as i64).max(1);
                let due = (now + Duration::days(days)).to_rfc3339();
                (s, days, state.lapses, "review".to_string(), due)
            }
            Rating::Good => {
                let factor = 1.8 + (10.0 - next_diff) * 0.14;
                let s = (state.stability * factor + 0.8).max(1.5);
                let days = (s.round() as i64).max(1);
                let due = (now + Duration::days(days)).to_rfc3339();
                (s, days, state.lapses, "review".to_string(), due)
            }
            Rating::Easy => {
                let factor = 2.5 + (10.0 - next_diff) * 0.18;
                let s = (state.stability * factor + 1.8).max(3.0);
                let days = (s.round() as i64).max(3);
                let due = (now + Duration::days(days)).to_rfc3339();
                (s, days, state.lapses, "review".to_string(), due)
            }
        };

        MemoryState {
            due_at,
            stability,
            difficulty: next_diff,
            elapsed_days: elapsed,
            scheduled_days,
            reps: state.reps + 1,
            lapses,
            learning_state,
            last_review_at: Some(now_iso),
            last_rating: Some(rating.as_str().to_string()),
        }
    } else {
        // First review
        let (stability, diff, days, state_name, due_at) = match rating {
            Rating::Again => (
                0.5,
                6.8,
                0,
                "learning",
                (now + Duration::minutes(10)).to_rfc3339(),
            ),
            Rating::Hard => (
                1.2,
                6.0,
                1,
                "learning",
                (now + Duration::days(1)).to_rfc3339(),
            ),
            Rating::Good => (
                2.5,
                5.0,
                2,
                "review",
                (now + Duration::days(2)).to_rfc3339(),
            ),
            Rating::Easy => (
                4.8,
                3.8,
                4,
                "review",
                (now + Duration::days(4)).to_rfc3339(),
            ),
        };

        MemoryState {
            due_at,
            stability,
            difficulty: diff,
            elapsed_days: 0,
            scheduled_days: days,
            reps: 1,
            lapses: if rating == Rating::Again { 1 } else { 0 },
            learning_state: state_name.to_string(),
            last_review_at: Some(now_iso),
            last_rating: Some(rating.as_str().to_string()),
        }
    }
}

pub fn compute_mastery_level(total_attempts: i64, correct_attempts: i64, stability: f64) -> (String, f64) {
    if total_attempts <= 0 {
        return ("new".to_string(), 0.0);
    }
    let accuracy = (correct_attempts as f64) / (total_attempts as f64);
    let stability_bonus = (stability / 10.0).min(0.35);
    let score = (accuracy * 0.72 + stability_bonus).clamp(0.0, 1.0);
    let level = if correct_attempts >= 3 && accuracy >= 0.8 && stability >= 4.0 {
        "mastered"
    } else if correct_attempts >= 2 && accuracy >= 0.65 {
        "familiar"
    } else {
        "learning"
    };
    (level.to_string(), (score * 1000.0).round() / 1000.0)
}

pub fn normalize_jp_answer(input: &str) -> String {
    input
        .trim()
        .chars()
        .filter(|c| {
            !matches!(
                c,
                ' ' | '　' | '。' | '、' | '！' | '？' | '!' | '?' | '「' | '」' | '\n' | '\r' | '\t'
            )
        })
        .collect::<String>()
        .to_lowercase()
}

pub fn levenshtein_similarity(expected: &str, actual: &str) -> f64 {
    let a: Vec<char> = normalize_jp_answer(expected).chars().collect();
    let b: Vec<char> = normalize_jp_answer(actual).chars().collect();
    if a.is_empty() && b.is_empty() {
        return 1.0;
    }
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }

    let mut prev: Vec<usize> = (0..=b.len()).collect();
    let mut curr = vec![0usize; b.len() + 1];

    for (i, ca) in a.iter().enumerate() {
        curr[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let cost = if ca == cb { 0 } else { 1 };
            curr[j + 1] = (prev[j + 1] + 1)
                .min(curr[j] + 1)
                .min(prev[j] + cost);
        }
        std::mem::swap(&mut prev, &mut curr);
    }

    let dist = prev[b.len()];
    let max_len = a.len().max(b.len());
    ((1.0 - (dist as f64 / max_len as f64)).max(0.0) * 100.0).round() / 100.0
}
