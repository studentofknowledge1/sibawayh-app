//! Export in the window: the webview may ignore a page's download link, so the
//! window's page invokes `export_user_data`, which asks where to save with the system's save dialog and writes the
//! file itself. The file is the body of `GET /v1/export` with the same query, byte for byte, as the browser saves it.
//! The dialog is opened from Rust, so the window's capability grants no dialog or file permission.

use std::path::PathBuf;
use std::sync::Arc;

use serde_json::{json, Value};
use tauri::{AppHandle, Runtime, State};
use tauri_plugin_dialog::DialogExt;
use tokio::sync::oneshot;

use crate::Api;

/// The name the save dialog proposes, the one the browser's download uses.
pub(crate) const FILE_NAME: &str = "sibawayh-user-data.json";

/// Asks the user where to save a file named so: the path, or None when they cancel.
pub(crate) type AskPath = Arc<dyn Fn(&'static str) -> oneshot::Receiver<Option<PathBuf>> + Send + Sync>;

/// The system's save dialog (Tauri's dialog plugin), for JSON files.
pub(crate) fn save_dialog<R: Runtime>(app: AppHandle<R>) -> AskPath {
    Arc::new(move |name| {
        let (tx, rx) = oneshot::channel();
        app.dialog().file().set_file_name(name).add_filter("JSON", &["json"]).save_file(move |path| {
            // a command no longer waiting (its window closed) has nothing to be told
            drop(tx.send(path.and_then(|p| p.into_path().ok())));
        });
        rx
    })
}

/// The command's failure: the API's error body (`{"error", "message"}`), or `not_saved` when the file could not be
/// written.
fn not_saved(message: String) -> Value {
    json!({"error": "not_saved", "message": message})
}

/// Saves the export of the parts that `query` picks (the query of `GET /v1/export`, `translations=all&bookmarks=true`)
/// where the user says: the path it was saved to, or None when the user cancelled. A query the API refuses is its
/// error, and no dialog opens.
#[tauri::command]
pub(crate) async fn export_user_data(
    api: State<'_, Api>,
    ask: State<'_, AskPath>,
    query: String,
) -> Result<Option<PathBuf>, Value> {
    let request = http::Request::get(format!("/v1/export?{query}"))
        .body(Vec::new())
        .map_err(|e| json!({"error": "bad_request", "message": e.to_string()}))?;
    let response = sibawayh_api::dispatch(api.get().cloned(), request).await;
    let (parts, body) = response.into_parts();
    if !parts.status.is_success() {
        return Err(serde_json::from_slice(&body).unwrap_or_else(|_| not_saved(format!("{}", parts.status))));
    }
    let Ok(Some(path)) = ask(FILE_NAME).await else { return Ok(None) };
    let write = tauri::async_runtime::spawn_blocking(move || std::fs::write(&path, body).map(|()| path));
    let written = write.await.map_err(|e| not_saved(e.to_string()))?;
    written.map(Some).map_err(|e| not_saved(e.to_string()))
}
