pub mod db;
pub mod fsrs;
pub mod rpc;

use db::{init_sqlite_embedded, AppCatalog, CoreState};
use serde_json::Value;
use std::path::Path;
use std::sync::{Arc, Mutex};

/// Embedded seed JSONs compiled directly into the iOS / Desktop binary!
/// Enables 100% offline first-launch on iPhone in Airplane Mode with zero external files.
pub const EMBEDDED_SEED_BUNDLE: &str = include_str!("../../../data/seed-bundle.json");
pub const EMBEDDED_ENRICHED_FEATURES: &str = include_str!("../../../data/enriched-features.json");

pub struct NihongoCore {
    pub state: CoreState,
}

impl NihongoCore {
    /// Initialize offline engine at the given SQLite file path (e.g., iOS `app_data_dir/nihongo_ios.db`).
    pub fn new(db_path: &Path) -> Result<Self, String> {
        if let Some(parent) = db_path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let catalog = AppCatalog::from_embedded(EMBEDDED_SEED_BUNDLE, EMBEDDED_ENRICHED_FEATURES)?;
        let conn = init_sqlite_embedded(db_path, &catalog)?;
        Ok(Self {
            state: CoreState {
                db: Arc::new(Mutex::new(conn)),
                catalog: Arc::new(catalog),
            },
        })
    }

    /// Transport-agnostic RPC router invoked directly by Tauri `#[tauri::command]` on iOS!
    pub fn handle_rpc(&self, method: &str, path: &str, body: Option<Value>) -> Result<Value, String> {
        rpc::dispatch(&self.state, method, path, body.unwrap_or(Value::Null))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn test_offline_core_rpc_roundtrip() {
        let tmp_db = std::env::temp_dir().join(format!("nihongo_test_{}.db", uuid::Uuid::new_v4()));
        let core = NihongoCore::new(&tmp_db).expect("Init offline core");

        let health = core.handle_rpc("GET", "/health", None).unwrap();
        assert_eq!(health["ok"], json!(true));

        let dash = core.handle_rpc("GET", "/dashboard", None).unwrap();
        assert_eq!(dash["totalKanaCount"], json!(71));

        let conj = core
            .handle_rpc(
                "POST",
                "/conjugation/answer",
                Some(json!({ "wordId": "conj-kaku", "formCode": "te", "submitted": "かいて" })),
            )
            .unwrap();
        assert_eq!(conj["isCorrect"], json!(true));

        let bundle = core.handle_rpc("GET", "/sync/bundle", None).unwrap();
        assert!(bundle["memoryStates"].as_array().unwrap().len() >= 1);

        let _ = std::fs::remove_file(tmp_db);
    }
}
