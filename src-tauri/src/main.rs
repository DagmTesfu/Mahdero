#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use serde_json::{json, Value};
use std::time::Duration;
mod folders;

const MODEL: &str = "llama3.2:3b";

#[tauri::command]
async fn check_model() -> Result<(), String> {
    let client = reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(3))
        .timeout(Duration::from_secs(120))
        .build()
        .map_err(|_| "Could not initialize the local connection.")?;
    let response = client
        .post("http://127.0.0.1:11434/api/generate")
        .json(&json!({
            "model": MODEL, "prompt": "Reply only with OK", "stream": false,
            "options": {"num_ctx": 512, "num_predict": 8, "temperature": 0}
        }))
        .send()
        .await
        .map_err(|error| {
            if error.is_timeout() {
                "Ollama took too long to respond. Try again after the model loads."
            } else {
                "Start Ollama and try again."
            }
        })?;
    if response.status() == 404 {
        return Err(format!("Install {MODEL} in Ollama and try again."));
    }
    if !response.status().is_success() {
        return Err("Ollama could not run the model.".into());
    }
    let result: Value = response
        .json()
        .await
        .map_err(|_| "Invalid Ollama response.")?;
    if result["done"] == true
        && result["response"]
            .as_str()
            .is_some_and(|s| !s.trim().is_empty())
    {
        Ok(())
    } else {
        Err("The model returned no text.".into())
    }
}

fn main() {
    let mut args = std::env::args_os().skip(1);
    if args.next().is_some_and(|arg| arg == "--extract") {
        let ok = args
            .next()
            .and_then(|arg| arg.into_string().ok())
            .is_some_and(|kind| folders::extract::worker(&kind));
        std::process::exit(if ok { 0 } else { 1 });
    }
    tauri::Builder::default()
        .manage(folders::Folders::default())
        .setup(|app| {
            tauri::WebviewWindowBuilder::from_config(app, &app.config().app.windows[0])?
                .on_navigation(|url| {
                    matches!(
                        url.origin().ascii_serialization().as_str(),
                        "http://tauri.localhost" | "https://tauri.localhost"
                    ) || (cfg!(debug_assertions)
                        && url.origin().ascii_serialization() == "http://127.0.0.1:1420")
                })
                .build()?;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            check_model,
            folders::folders,
            folders::choose_folder,
            folders::list_files,
            folders::index_folder,
            folders::search_folder,
            folders::revoke_folder,
        ])
        .run(tauri::generate_context!())
        .expect("Mahdero failed to start");
}
