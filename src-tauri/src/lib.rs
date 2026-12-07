use nihongo_core::NihongoCore;
use serde_json::Value;
use tauri::Manager;

#[tauri::command]
fn nihongo_rpc(
    core: tauri::State<'_, NihongoCore>,
    method: String,
    path: String,
    body: Option<Value>,
) -> Result<Value, String> {
    core.handle_rpc(&method, &path, body)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            let data_dir = app
                .path()
                .app_data_dir()
                .expect("Failed to resolve iOS/App data directory");
            let db_path = data_dir.join("nihongo_ios.db");
            let core = NihongoCore::new(&db_path)
                .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?;
            app.manage(core);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![nihongo_rpc])
        .run(tauri::generate_context!())
        .expect("error while running Nihongo Path Tauri application");
}
