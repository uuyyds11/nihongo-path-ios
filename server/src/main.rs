mod db;
mod fsrs;
mod mobile_ext;
mod routes;

use axum::Router;
use db::{init_sqlite, AppCatalog, AppState};
use std::env;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Instant;
use tower_http::cors::{Any, CorsLayer};
use tower_http::services::{ServeDir, ServeFile};

fn resolve_project_root() -> PathBuf {
    let candidates = [
        env::current_dir().ok(),
        env::current_dir()
            .ok()
            .and_then(|p| p.parent().map(|pp| pp.to_path_buf())),
        env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|pp| pp.to_path_buf())),
        env::current_exe().ok().and_then(|p| {
            p.parent()
                .and_then(|p2| p2.parent())
                .and_then(|p3| p3.parent())
                .map(|pp| pp.to_path_buf())
        }),
        Some(PathBuf::from("D:\\Develop_Sofware\\nihongo-path-mobile")),
    ];

    for cand in candidates.into_iter().flatten() {
        if cand.join("data").join("seed-bundle.json").exists() {
            return cand;
        }
    }

    PathBuf::from("D:\\Develop_Sofware\\nihongo-path-mobile")
}

#[tokio::main]
async fn main() {
    let boot_start = Instant::now();
    let root = resolve_project_root();
    let data_dir = root.join("data");
    let dist_dir = root.join("dist-web");
    let db_path = data_dir.join("nihongo_path_mobile.db");

    println!("[Nihongo Mobile] Root directory : {}", root.display());
    println!("[Nihongo Mobile] SQLite database: {}", db_path.display());

    let catalog = AppCatalog::load(&data_dir).expect("Failed to load curriculum catalog");
    let conn = init_sqlite(&db_path, &data_dir, &catalog).expect("Failed to initialize SQLite");

    let state = AppState {
        db: Arc::new(Mutex::new(conn)),
        catalog: Arc::new(catalog),
        db_path,
    };

    let cors = CorsLayer::new()
        .allow_origin(Any)
        .allow_methods(Any)
        .allow_headers(Any);

    let index_file = dist_dir.join("index.html");
    let spa_service = ServeDir::new(&dist_dir).fallback(ServeFile::new(index_file));

    let api = routes::api_router().merge(mobile_ext::mobile_router());

    let app = Router::new()
        .nest("/api", api)
        .fallback_service(spa_service)
        .layer(cors)
        .with_state(state);

    let port: u16 = env::var("PORT")
        .ok()
        .and_then(|p| p.parse().ok())
        .unwrap_or(3081);
    let bind_host = env::var("BIND_HOST").unwrap_or_else(|_| "0.0.0.0".to_string());
    let ip: std::net::IpAddr = bind_host
        .parse()
        .unwrap_or_else(|_| "0.0.0.0".parse().unwrap());
    let addr = SocketAddr::from((ip, port));

    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .unwrap_or_else(|e| panic!("Failed to bind {}: {}", addr, e));

    let lan_urls = mobile_ext::detect_lan_urls(port);
    println!(
        "[Nihongo Mobile] Ready in {:?} -> Listening on http://0.0.0.0:{}",
        boot_start.elapsed(),
        port
    );
    for u in &lan_urls {
        println!("[Nihongo Mobile] iPhone Safari URL -> {}", u);
    }

    axum::serve(listener, app)
        .await
        .expect("Axum mobile server crashed");
}
