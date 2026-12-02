//! The Playwright tests' server: packs the test db as the installer ships it, runs the app's first-run build on its
//! own thread with a fresh user.db, and switches the loopback server on at the given port, as the app's launch does
//! (src-tauri/src/lib.rs `setup`), without a window.
//!
//! Usage: sibawayh-e2e-server <testdata dir> <work dir, emptied first unless E2E_KEEP is set> <port>

use std::path::PathBuf;

use sibawayh_api::AppState;
use sibawayh_db::{firstrun, Loopback, UserDb};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().collect();
    let [_, testdata, work, port] = args.as_slice() else {
        return Err("usage: sibawayh-e2e-server <testdata dir> <work dir> <port>".into());
    };
    let (testdata, work, port) = (PathBuf::from(testdata), PathBuf::from(work), port.parse::<u16>()?);
    // E2E_KEEP=1 keeps the work dir (a second launch over the same data, as QA probes it)
    let keep = std::env::var_os("E2E_KEEP").is_some();
    if work.exists() && !keep {
        std::fs::remove_dir_all(&work)?;
    }
    std::fs::create_dir_all(&work)?;
    let packed = work.join("packed");
    if !packed.join(firstrun::MANIFEST).is_file() {
        firstrun::pack(&testdata, &packed, &["lexicon.db", "books.db"], 3, 2)?;
    }

    let user = UserDb::open(&work.join("user.db"))?;
    user.set_loopback(Loopback { enabled: true, port })?;
    let state = AppState::new(user);
    let builder = state.clone();
    let data = work.join("data");
    std::thread::spawn(move || builder.build_and_open(&packed, &data));
    state.start_loopback().await.map_err(|e| e.to_string())?;
    eprintln!("e2e server: http://127.0.0.1:{port}/v1/status");
    tokio::signal::ctrl_c().await?;
    Ok(())
}
