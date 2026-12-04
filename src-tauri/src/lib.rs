//! The Tauri shell: the `/v1` API mounted in memory behind the `sibawayh://` URI scheme, the
//! first-run build on a thread of its own, the loopback server when the user's setting turns it on, and the export
//! saved through the system's dialog ([`export`]). The work is in crates/sibawayh-db and crates/sibawayh-api;
//! nothing here reads the data.
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

mod export;

use std::ffi::OsString;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::{Arc, OnceLock};

use axum::Router;
use sibawayh_api::{dispatch, router, AppState};
use sibawayh_db::UserDb;
use tauri::{App, AppHandle, Manager, Runtime};

use export::AskPath;

/// The URI scheme the frontend's `fetch` reaches the API through: `sibawayh://localhost/v1/…` on Linux and macOS,
/// `http://sibawayh.localhost/v1/…` on Windows (Tauri's `register_uri_scheme_protocol`); the API reads only the path.
const SCHEME: &str = "sibawayh";

/// The origins of the app's own window: `tauri://localhost` (Linux, macOS), `http://tauri.localhost` and
/// `https://tauri.localhost` (Windows, per `useHttpsScheme`). Tauri's own protocols name the same (`window_origin`).
const WINDOW_ORIGINS: [&str; 3] = ["tauri://localhost", "http://tauri.localhost", "https://tauri.localhost"];

/// The dev server's origin (`devUrl` in tauri.conf.json), the window's in a debug build only.
const DEV_ORIGIN: &str = "http://localhost:1420";

/// Whether `origin` is the app's own window; the dev server's only when `dev` (a debug build).
fn is_window(origin: &[u8], dev: bool) -> bool {
    WINDOW_ORIGINS.iter().any(|o| o.as_bytes() == origin) || (dev && origin == DEV_ORIGIN.as_bytes())
}

/// The API, once the app has set it up; until then the scheme answers 503 `starting`.
type Api = Arc<OnceLock<Router>>;

/// Where the app keeps its data, and where it finds the packed data.
#[derive(Clone)]
struct Dirs {
    /// the app's data folder: user.db, and the built data in `data/`
    data: PathBuf,
    /// the packed data
    packed: PathBuf,
}

/// The packed data: `$SIBAWAYH_PACKED` (development: the output of sibawayh-pack), else the bundled resources'
/// `data/`.
fn packed_dir(env: Option<OsString>, resources: PathBuf) -> PathBuf {
    env.map_or_else(|| resources.join("data"), PathBuf::from)
}

/// The app's folders, as the system gives them.
fn dirs<R: Runtime>(app: &App<R>) -> tauri::Result<Dirs> {
    let packed = packed_dir(std::env::var_os("SIBAWAYH_PACKED"), app.path().resource_dir()?);
    Ok(Dirs { data: app.path().app_data_dir()?, packed })
}

/// The launch: user.db opened, the first-run build started on its own thread, the loopback server started if the
/// setting says so, and the API handed to the scheme.
fn setup(dirs: Dirs, api: &OnceLock<Router>) -> Result<AppState, Box<dyn std::error::Error>> {
    std::fs::create_dir_all(&dirs.data)?;
    let state = AppState::new(UserDb::open(&dirs.data.join("user.db"))?);
    api.set(router(state.clone())).map_err(|_| "the API was set up twice")?;
    let (packed, data) = (dirs.packed, dirs.data.join("data"));
    let builder = state.clone();
    std::thread::Builder::new().name("first-run build".into()).spawn(move || builder.build_and_open(&packed, &data))?;
    let loopback = state.clone();
    tauri::async_runtime::spawn(async move {
        if let Err(e) = loopback.start_loopback().await {
            eprintln!("Sibawayh: the loopback server: {e}");
        }
    });
    Ok(state)
}

/// One request of the scheme. The window's page is another origin than the scheme, so its `fetch` needs the answer
/// to name the page's origin, and a JSON POST's preflight answered, as Tauri's own protocols do. Only the window's
/// origins are named ([`is_window`]); a request from any other page (a frame, a page navigated to, `null`) is
/// refused, 403 `forbidden_origin` with no CORS header. A request with no Origin (not from a page's
/// cross-origin fetch) gets no CORS header. The loopback server sends none; this is not it.
async fn answer(api: &OnceLock<Router>, request: http::Request<Vec<u8>>, dev: bool) -> http::Response<Vec<u8>> {
    use http::header::{
        ACCESS_CONTROL_ALLOW_HEADERS, ACCESS_CONTROL_ALLOW_METHODS, ACCESS_CONTROL_ALLOW_ORIGIN,
        ACCESS_CONTROL_REQUEST_METHOD, ORIGIN,
    };
    let Some(origin) = request.headers().get(ORIGIN).cloned() else {
        return dispatch(api.get().cloned(), request).await;
    };
    if !is_window(origin.as_bytes(), dev) {
        let named = String::from_utf8_lossy(origin.as_bytes()).into_owned();
        return sibawayh_api::ApiError::ForbiddenOrigin(named).into_http();
    }
    let preflight =
        request.method() == http::Method::OPTIONS && request.headers().contains_key(ACCESS_CONTROL_REQUEST_METHOD);
    let mut res = if preflight {
        let mut res = http::Response::new(Vec::new());
        *res.status_mut() = http::StatusCode::NO_CONTENT;
        let h = res.headers_mut();
        h.insert(ACCESS_CONTROL_ALLOW_METHODS, http::HeaderValue::from_static("GET, POST"));
        h.insert(ACCESS_CONTROL_ALLOW_HEADERS, http::HeaderValue::from_static("content-type"));
        res
    } else {
        dispatch(api.get().cloned(), request).await
    };
    res.headers_mut().insert(ACCESS_CONTROL_ALLOW_ORIGIN, origin);
    res
}

/// The app on `builder` (the real runtime, or the tests' mock one): the scheme, the export command, and the setup
/// with `dirs` and `ask` (where to save the export).
fn app<R: Runtime>(
    builder: tauri::Builder<R>,
    api: Api,
    dirs: impl Fn(&App<R>) -> tauri::Result<Dirs> + Send + 'static,
    ask: impl FnOnce(AppHandle<R>) -> AskPath + Send + 'static,
) -> tauri::Builder<R> {
    let for_scheme = Arc::clone(&api);
    builder
        .manage(Arc::clone(&api))
        .invoke_handler(tauri::generate_handler![export::export_user_data])
        .register_asynchronous_uri_scheme_protocol(SCHEME, move |_ctx, request, responder| {
            let api = Arc::clone(&for_scheme);
            tauri::async_runtime::spawn(async move {
                responder.respond(answer(&api, request, cfg!(debug_assertions)).await)
            });
        })
        .setup(move |app| {
            app.manage(setup(dirs(app)?, &api)?);
            app.manage(ask(app.handle().clone()));
            Ok(())
        })
}

/// The process's exit: success, or the error said on stderr.
pub fn exit_code(result: tauri::Result<()>) -> ExitCode {
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("Sibawayh: {e}");
            ExitCode::FAILURE
        }
    }
}

/// Runs the app until its window closes.
pub fn run() -> tauri::Result<()> {
    let builder = tauri::Builder::default();
    // one app at a time: started again, it brings the running one's window forward and ends, so two never build or
    // open the same data (on Windows the second failed: its files in use). First, before the other plugins.
    #[cfg(desktop)]
    let builder = builder.plugin(tauri_plugin_single_instance::init(|app, _, _| {
        if let Some(window) = app.get_webview_window("main") {
            let _ = window.unminimize();
            let _ = window.show();
            let _ = window.set_focus();
        }
    }));
    let builder = builder.plugin(tauri_plugin_dialog::init());
    app(builder, Api::default(), dirs, export::save_dialog).run(tauri::generate_context!())
}

#[cfg(test)]
mod tests {
    use std::net::{Ipv4Addr, TcpListener, TcpStream};
    use std::path::Path;
    use std::time::{Duration, Instant};

    use serde_json::Value;
    use sibawayh_db::{firstrun, keys, Loopback};
    use tauri::test::{mock_app, mock_builder, mock_context, noop_assets};

    use super::*;
    use sibawayh_api::Data;

    fn get(api: &OnceLock<Router>, path: &str) -> (http::StatusCode, Value) {
        let req = http::Request::get(format!("sibawayh://localhost{path}")).body(Vec::new()).unwrap();
        let res = tauri::async_runtime::block_on(answer(api, req, false));
        (res.status(), serde_json::from_slice(res.body()).unwrap())
    }

    /// The test db packed into `<tmp>/packed`, as the installer ships it.
    fn packed(tmp: &Path) -> PathBuf {
        let testdata = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../testdata");
        let packed = tmp.join("packed");
        firstrun::pack(&testdata, &packed, &["lexicon.db", "books.db"], 3, 2).unwrap();
        packed
    }

    /// No save dialog: a test that saves says where ([`saving_to`]).
    fn no_dialog(_: AppHandle<tauri::test::MockRuntime>) -> AskPath {
        Arc::new(|_| panic!("no dialog in this test"))
    }

    /// Runs the app's setup, as its event loop's start does, without the loop (the mock runtime's loop never ends).
    #[expect(deprecated, reason = "run_iteration is the one call that runs the setup and returns, on the mock runtime")]
    fn launch(app: &mut App<tauri::test::MockRuntime>) {
        app.run_iteration(|_, _| {});
    }

    /// Asks `until` again until it holds, for at most a minute (the build runs on its own thread).
    fn wait(what: &str, mut until: impl FnMut() -> bool) {
        let end = Instant::now() + Duration::from_secs(60);
        while !until() {
            assert!(Instant::now() < end, "{what}: not within a minute");
            std::thread::yield_now();
        }
    }

    // the packed data is $SIBAWAYH_PACKED when set, else the bundled resources' data/
    #[test]
    fn a2_packed_data_from_the_environment_or_the_resources() {
        assert_eq!(packed_dir(Some("/dev/packed".into()), "/app/res".into()), PathBuf::from("/dev/packed"));
        assert_eq!(packed_dir(None, "/app/res".into()), PathBuf::from("/app/res/data"));
        // macOS has a resource folder only inside the .app bundle, which a test binary is not
        if cfg!(not(target_os = "macos")) {
            let d = dirs(&mock_app()).unwrap();
            assert!(d.data.is_absolute() && d.packed.is_absolute(), "{} {}", d.data.display(), d.packed.display());
        }
    }

    // the launch through Tauri (its mock runtime): the scheme answers a JSON 503 until the API is set up; then the
    // first-run build runs on its own thread, and the API serves the built data
    #[test]
    fn a2_i1_launch_builds_the_data_and_serves_the_api() {
        let tmp = tempfile::TempDir::new().unwrap();
        let api = Api::default();
        let (status, body) = get(&api, "/v1/status");
        assert_eq!((status, body["error"].as_str()), (http::StatusCode::SERVICE_UNAVAILABLE, Some("starting")));

        let d = Dirs { data: tmp.path().join("app"), packed: packed(tmp.path()) };
        let mut launched = app(mock_builder(), Arc::clone(&api), move |_| Ok(d.clone()), no_dialog)
            .build(mock_context(noop_assets()))
            .unwrap();
        assert!(!tmp.path().join("app/user.db").exists(), "nothing before the setup");
        launch(&mut launched);
        assert!(tmp.path().join("app/user.db").is_file());
        wait("the build", || get(&api, "/v1/status").1["state"] != "building");
        let (status, body) = get(&api, "/v1/status");
        assert_eq!((status, body["state"].as_str()), (http::StatusCode::OK, Some("ready")), "{body}");
        let id = keys::item_uuid(Some("root"), "كتب");
        let (status, body) = get(&api, &format!("/v1/items/{id}"));
        assert_eq!((status, body["display"].as_str()), (http::StatusCode::OK, Some("كتب")));
        // the state the setup made is the app's
        assert!(launched.try_state::<AppState>().is_some());
    }

    // the loopback server starts at launch when user.db says so, and only then
    #[test]
    fn i1_launch_starts_the_loopback_server_when_the_setting_says_so() {
        let tmp = tempfile::TempDir::new().unwrap();
        let port = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap().local_addr().unwrap().port();
        let data = tmp.path().join("app");
        std::fs::create_dir_all(&data).unwrap();
        UserDb::open(&data.join("user.db")).unwrap().set_loopback(Loopback { enabled: true, port }).unwrap();
        let state = setup(Dirs { data, packed: tmp.path().join("none") }, &OnceLock::new()).unwrap();
        wait("the loopback server", || TcpStream::connect((Ipv4Addr::LOCALHOST, port)).is_ok());
        wait("the build to fail", || !matches!(state.data(), Ok(Data::Building(_))));
        let address = tauri::async_runtime::block_on(state.loopback().address());
        assert_eq!(address.map(|a| a.port()), Some(port));
        // the API is set up once
        let api = OnceLock::new();
        let other = setup(Dirs { data: tmp.path().join("app2"), packed: tmp.path().join("none") }, &api).unwrap();
        wait("the build to fail", || !matches!(other.data(), Ok(Data::Building(_))));
        let again = setup(Dirs { data: tmp.path().join("app3"), packed: tmp.path().join("none") }, &api);
        assert!(again.err().unwrap().to_string().contains("twice"));
        assert!(!tmp.path().join("app3/data").exists(), "nothing started");
        tauri::async_runtime::block_on(state.loopback().update(&state, |_| Ok(Loopback { enabled: false, port })))
            .unwrap();
    }

    // the window's page (tauri://localhost; http:// or https://tauri.localhost on Windows; the dev server in a debug
    // build) is another origin than the scheme: its fetch needs the answer to name its origin, and a JSON POST's
    // preflight answered, as Tauri's own protocols do. Any other page (a frame, a page navigated to, a sandboxed
    // `null`, the dev server in a release build) is refused with no CORS header. A request with no Origin gets
    // no CORS header (the loopback server sends none). Windows reaches the scheme as
    // http://sibawayh.localhost.
    #[test]
    fn i1_scheme_names_only_the_windows_own_origins() {
        let api = OnceLock::new();
        api.set(router(AppState::new(UserDb::open_in_memory().unwrap()))).unwrap();
        let call = |method: &str, origin: Option<&str>, dev: bool| {
            let mut req = http::Request::builder().method(method).uri("sibawayh://localhost/v1/settings");
            if let Some(o) = origin {
                req = req.header(http::header::ORIGIN, o).header(http::header::ACCESS_CONTROL_REQUEST_METHOD, "POST");
            }
            tauri::async_runtime::block_on(answer(&api, req.body(Vec::new()).unwrap(), dev))
        };
        let no_cors =
            |res: &http::Response<Vec<u8>>| res.headers().keys().all(|k| !k.as_str().starts_with("access-control-"));
        let allowed = [
            ("tauri://localhost", false),
            ("http://tauri.localhost", false),
            ("https://tauri.localhost", false),
            ("http://localhost:1420", true),
        ];
        for (origin, dev) in allowed {
            let res = call("GET", Some(origin), dev);
            assert_eq!(res.status(), http::StatusCode::OK);
            assert_eq!(res.headers()[http::header::ACCESS_CONTROL_ALLOW_ORIGIN], origin);
            let res = call("OPTIONS", Some(origin), dev);
            assert_eq!(res.status(), http::StatusCode::NO_CONTENT, "{origin}: the preflight");
            assert_eq!(res.headers()[http::header::ACCESS_CONTROL_ALLOW_ORIGIN], origin);
            assert_eq!(res.headers()[http::header::ACCESS_CONTROL_ALLOW_METHODS], "GET, POST");
            assert_eq!(res.headers()[http::header::ACCESS_CONTROL_ALLOW_HEADERS], "content-type");
        }
        let refused = [
            ("https://evil.example", true),
            ("null", true),
            ("http://localhost:1420", false),
            ("tauri://localhost.evil.example", true),
            ("http://tauri.localhost:8080", true),
            ("TAURI://LOCALHOST", true),
            ("http://localhost:1421", true),
        ];
        for (origin, dev) in refused {
            for method in ["GET", "OPTIONS", "POST"] {
                let res = call(method, Some(origin), dev);
                assert_eq!(res.status(), http::StatusCode::FORBIDDEN, "{method} from {origin}");
                assert!(no_cors(&res), "{method} from {origin}: {:?}", res.headers());
                let body: Value = serde_json::from_slice(res.body()).unwrap();
                assert_eq!(body["error"], "forbidden_origin");
            }
        }
        let res = call("GET", None, true);
        assert_eq!(res.status(), http::StatusCode::OK);
        assert!(no_cors(&res), "{:?}", res.headers());
        assert_eq!(call("OPTIONS", None, true).status(), http::StatusCode::METHOD_NOT_ALLOWED, "no preflight, no CORS");
        // Windows: the scheme as http://sibawayh.localhost, the window as http(s)://tauri.localhost
        let req = http::Request::get("http://sibawayh.localhost/v1/settings")
            .header(http::header::ORIGIN, "https://tauri.localhost")
            .body(Vec::new())
            .unwrap();
        let res = tauri::async_runtime::block_on(answer(&api, req, false));
        assert_eq!(res.status(), http::StatusCode::OK);
        assert_eq!(res.headers()[http::header::ACCESS_CONTROL_ALLOW_ORIGIN], "https://tauri.localhost");
    }

    /// The CSP's directives, each with its sources.
    fn csp_directives(csp: &str) -> std::collections::BTreeMap<&str, Vec<&str>> {
        csp.split(';')
            .filter_map(|d| {
                let mut words = d.split_whitespace();
                Some((words.next()?, words.collect()))
            })
            .collect()
    }

    /// The `url(…)`, `src="…"` and `href="…"` targets in `text`.
    fn references(text: &str) -> Vec<&str> {
        let mut out = Vec::new();
        for (open, close) in [("url(", ")"), ("src=\"", "\""), ("href=\"", "\"")] {
            for (i, _) in text.match_indices(open) {
                let rest = &text[i + open.len()..];
                out.push(rest[..rest.find(close).unwrap()].trim_matches(['"', '\'']));
            }
        }
        out
    }

    // the window's Content-Security-Policy (tauri.conf.json) names only the app's own: its bundled assets ('self'),
    // the API's scheme (sibawayh:, http://sibawayh.localhost on Windows) and Tauri's IPC, nothing remote and nothing
    // inline; the bundled page refers only to its own files (and fonts inlined as data:); the app builds with that
    // config and launches on the mock runtime, its window made
    #[test]
    fn i1_the_window_loads_under_a_strict_csp_of_its_own_assets_and_scheme() {
        let context = tauri::generate_context!(test = true);
        let csp = context.config().app.security.csp.as_ref().map(ToString::to_string).unwrap();
        let directives = csp_directives(&csp);
        let own =
            ["'self'", "'none'", "data:", "ipc:", "http://ipc.localhost", "sibawayh:", "http://sibawayh.localhost"];
        for (directive, sources) in &directives {
            assert!(!sources.is_empty(), "{directive}");
            for s in sources {
                assert!(own.contains(s), "{directive} {s}: not the app's own");
            }
        }
        assert_eq!(directives["default-src"], ["'self'"]);
        assert_eq!((&directives["script-src"], &directives["style-src"]), (&vec!["'self'"], &vec!["'self'"]));
        assert_eq!(directives["object-src"], ["'none'"]);
        for api in ["sibawayh:", "http://sibawayh.localhost"] {
            assert!(directives["connect-src"].contains(&api), "the API's {api}");
        }
        let dist = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../dist");
        let mut pages = vec![dist.join("index.html")];
        for entry in std::fs::read_dir(dist.join("assets")).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_some_and(|e| e == "css") {
                pages.push(path);
            }
        }
        for page in &pages {
            let text = std::fs::read_to_string(page).unwrap();
            for r in references(&text) {
                if r.starts_with("data:font/") {
                    continue;
                }
                let file = r.strip_prefix('/').map_or_else(|| page.parent().unwrap().join(r), |p| dist.join(p));
                assert!(file.is_file(), "{}: {r} is not a bundled file", page.display());
            }
        }

        let tmp = tempfile::TempDir::new().unwrap();
        let api = Api::default();
        let d = Dirs { data: tmp.path().join("app"), packed: packed(tmp.path()) };
        let mut launched =
            app(mock_builder(), Arc::clone(&api), move |_| Ok(d.clone()), no_dialog).build(context).unwrap();
        launch(&mut launched);
        assert!(launched.get_webview_window("main").is_some(), "the window");
        wait("the build", || get(&api, "/v1/status").1["state"] != "building");
        assert_eq!(get(&api, "/v1/status").1["state"], "ready");
    }

    /// The export command invoked from the window's page, as `invoke("export_user_data", { query })` sends it.
    fn invoke_export(window: &tauri::WebviewWindow<tauri::test::MockRuntime>, args: Value) -> Result<Value, Value> {
        let request = tauri::webview::InvokeRequest {
            cmd: "export_user_data".into(),
            callback: tauri::ipc::CallbackFn(0),
            error: tauri::ipc::CallbackFn(1),
            url: "tauri://localhost".parse().unwrap(),
            body: tauri::ipc::InvokeBody::Json(args),
            headers: Default::default(),
            invoke_key: tauri::test::INVOKE_KEY.to_string(),
        };
        tauri::test::get_ipc_response(window, request).map(|b| b.deserialize::<Value>().unwrap())
    }

    // in the window, where a download link may do nothing: the page invokes `export_user_data` with the
    // export's query; the system's save dialog (here the test's answers) proposes the browser's file name, and the
    // file written is `GET /v1/export`'s body byte for byte; cancelled, nothing is written; a query the API refuses
    // is its error and opens no dialog; a file that cannot be written is `not_saved`. The window's capability and
    // CSP are the app's own (tauri.conf.json, capabilities/), unchanged by the dialog
    #[test]
    fn j1_export_in_the_window_saves_the_apis_file_through_the_save_dialog() {
        use std::collections::VecDeque;
        use std::sync::Mutex;

        let tmp = tempfile::TempDir::new().unwrap();
        let saved = tmp.path().join("chosen.json");
        let answers = Arc::new(Mutex::new(VecDeque::from([
            Some(saved.clone()),
            None,
            Some(tmp.path().join("no such folder/x.json")),
        ])));
        let asked = Arc::new(Mutex::new(Vec::new()));
        let (a, q) = (Arc::clone(&answers), Arc::clone(&asked));
        let saving_to = move |_: AppHandle<tauri::test::MockRuntime>| -> AskPath {
            Arc::new(move |name| {
                q.lock().unwrap().push(name);
                let (tx, rx) = tokio::sync::oneshot::channel();
                tx.send(a.lock().unwrap().pop_front().unwrap()).unwrap();
                rx
            })
        };
        let api = Api::default();
        let d = Dirs { data: tmp.path().join("app"), packed: packed(tmp.path()) };
        let context = tauri::generate_context!(test = true);
        let mut launched =
            app(mock_builder(), Arc::clone(&api), move |_| Ok(d.clone()), saving_to).build(context).unwrap();
        launch(&mut launched);
        wait("the build", || get(&api, "/v1/status").1["state"] != "building");
        let window = launched.get_webview_window("main").unwrap();
        let query = "translations=all&bookmarks=true&settings=true";
        let req = http::Request::get(format!("sibawayh://localhost/v1/export?{query}")).body(Vec::new()).unwrap();
        let from_api = tauri::async_runtime::block_on(dispatch(api.get().cloned(), req)).into_body();

        let path = invoke_export(&window, serde_json::json!({ "query": query })).unwrap();
        assert_eq!(path, Value::String(saved.display().to_string()));
        assert_eq!(std::fs::read(&saved).unwrap(), from_api, "the API's file, byte for byte");
        assert_eq!(*asked.lock().unwrap(), [export::FILE_NAME]);
        std::fs::remove_file(&saved).unwrap();

        assert_eq!(invoke_export(&window, serde_json::json!({ "query": query })), Ok(Value::Null), "cancelled");
        assert!(!saved.exists(), "nothing written");

        for bad in ["", "translations=e%20n", "history=maybe"] {
            let err = invoke_export(&window, serde_json::json!({ "query": bad })).unwrap_err();
            assert_eq!(err["error"], "bad_request", "{bad}: {err}");
        }
        assert_eq!(asked.lock().unwrap().len(), 2, "no dialog for a refused query");

        let err = invoke_export(&window, serde_json::json!({ "query": query })).unwrap_err();
        assert_eq!(err["error"], "not_saved", "{err}");
        assert!(err["message"].as_str().is_some_and(|m| !m.is_empty()), "{err}");
        assert!(invoke_export(&window, serde_json::json!({})).is_err(), "no query");
        assert!(answers.lock().unwrap().is_empty());
        // the dialog is opened from Rust: the window is granted no dialog or file permission, only setting its own
        // title in the interface's language
        let capability =
            std::fs::read_to_string(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("capabilities/default.json"));
        let capability: Value = serde_json::from_str(&capability.unwrap()).unwrap();
        assert_eq!(capability["permissions"], serde_json::json!(["core:default", "core:window:allow-set-title"]));
    }

    // the process says why it failed, and exits with a failure
    #[test]
    fn exit_code_says_failure() {
        assert_eq!(exit_code(Ok(())), ExitCode::SUCCESS);
        assert_eq!(exit_code(Err(tauri::Error::FailedToReceiveMessage)), ExitCode::FAILURE);
    }
}
