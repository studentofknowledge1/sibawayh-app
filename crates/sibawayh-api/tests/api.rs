//! The API skeleton, through its router in memory, and the loopback server on a real socket; on the test db,
//! packed and built as the first launch does.
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};
use std::net::{Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use axum::body::Body;
use axum::Router;
use http::{header, Method, Request, StatusCode};
use http_body_util::BodyExt;
use serde_json::{json, Value};
use sibawayh_api::{guard::guarded, router, AppState, DOCS_PATH, OPENAPI_PATH, TRAIL_LEN};
use sibawayh_db::firstrun::{self, Progress, Step};
use sibawayh_db::text::has_harakat;
use sibawayh_db::{keys, Lexicon, Loopback, UserDb};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tower::ServiceExt;
use uuid::Uuid;

fn testdata() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../testdata")
}

/// The test db packed and built once per run, in target/tmp: (packed, built).
fn built() -> &'static (PathBuf, PathBuf) {
    static BUILT: OnceLock<(PathBuf, PathBuf)> = OnceLock::new();
    BUILT.get_or_init(|| {
        let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("api-testdata");
        let (packed, data) = (root.join("packed"), root.join("data"));
        firstrun::pack(&testdata(), &packed, &["lexicon.db", "books.db"], 3, 2).unwrap();
        firstrun::ensure(&packed, &data, &mut |_| std::ops::ControlFlow::Continue(())).unwrap();
        (packed, data)
    })
}

fn ready() -> AppState {
    AppState::ready(UserDb::open_in_memory().unwrap(), Lexicon::open_dir(&built().1).unwrap())
}

async fn send(app: Router, req: Request<Body>) -> (StatusCode, http::HeaderMap, Vec<u8>) {
    let res = app.oneshot(req).await.unwrap();
    let (parts, body) = res.into_parts();
    (parts.status, parts.headers, body.collect().await.unwrap().to_bytes().to_vec())
}

async fn get(app: Router, uri: &str) -> (StatusCode, Value) {
    let (status, _, body) = send(app, Request::get(uri).body(Body::empty()).unwrap()).await;
    (status, serde_json::from_slice(&body).unwrap_or(Value::Null))
}

fn post_json(uri: &str, body: &Value) -> Request<Body> {
    Request::post(uri).header(header::CONTENT_TYPE, "application/json").body(Body::from(body.to_string())).unwrap()
}

// every route is under /v1/ and in the OpenAPI description; the writes (POST) are all to user.db: the settings, the
// translations, the history, the bookmarks, an import
#[test]
fn i1_every_route_is_under_v1_and_documented() {
    let spec = serde_json::to_value(sibawayh_api::openapi()).unwrap();
    let paths = spec["paths"].as_object().unwrap();
    let mut routes: Vec<String> = Vec::new();
    for (path, ops) in paths {
        assert!(path.starts_with("/v1/"), "{path}");
        for method in ops.as_object().unwrap().keys() {
            routes.push(format!("{method} {path}"));
        }
    }
    routes.sort();
    assert_eq!(
        routes,
        [
            "get /v1/bookmarks",
            "get /v1/books",
            "get /v1/books/{book}/hits",
            "get /v1/books/{book}/pages/{page}",
            "get /v1/export",
            "get /v1/history",
            "get /v1/items/{id}",
            "get /v1/items/{id}/words",
            "get /v1/lookup",
            "get /v1/settings",
            "get /v1/status",
            "get /v1/trail",
            "get /v1/translations",
            "get /v1/words/{id}",
            "post /v1/bookmarks",
            "post /v1/bookmarks/delete",
            "post /v1/history",
            "post /v1/history/clear",
            "post /v1/import",
            "post /v1/settings",
            "post /v1/translations",
            "post /v1/translations/delete",
            "post /v1/translations/translated"
        ]
    );
    let mut ids = Vec::new();
    for (path, ops) in paths {
        for (method, op) in ops.as_object().unwrap() {
            let ok = op["responses"]["200"].is_object() || op["responses"]["201"].is_object();
            assert!(ok, "{method} {path} documents its answer");
            assert!(op["summary"].is_string() || op["description"].is_string(), "{method} {path} says what it does");
            ids.push(op["operationId"].as_str().unwrap_or_else(|| panic!("{method} {path} has no operationId")));
        }
    }
    // OpenAPI 3.1 §4.8.10: unique among all operations (Swagger's Execute resolves an operation by it)
    ids.sort_unstable();
    assert_eq!(
        ids,
        [
            "add_bookmark",
            "add_history",
            "add_translation",
            "clear_history",
            "delete_bookmark",
            "delete_translation",
            "export_user_data",
            "get_book_hits",
            "get_book_page",
            "get_bookmarks",
            "get_history",
            "get_item",
            "get_item_words",
            "get_library",
            "get_settings",
            "get_status",
            "get_trail",
            "get_translations",
            "get_word",
            "import_user_data",
            "lookup",
            "set_settings",
            "translated_nodes"
        ]
    );
}

// /docs is the Swagger page of every route, its assets served from the binary, with no network
#[tokio::test]
async fn i1_docs_page_works_offline() {
    let app = router(ready());
    let (status, headers, _) = send(app.clone(), Request::get(DOCS_PATH).body(Body::empty()).unwrap()).await;
    assert!(status.is_redirection(), "{status}");
    assert_eq!(headers[header::LOCATION], "/docs/");
    let (status, _, page) = send(app.clone(), Request::get("/docs/").body(Body::empty()).unwrap()).await;
    assert_eq!(status, StatusCode::OK);
    let page = String::from_utf8(page).unwrap();
    assert!(page.contains("swagger-ui"));
    for asset in ["swagger-ui-bundle.js", "swagger-ui-standalone-preset.js", "swagger-ui.css", "swagger-initializer.js"]
    {
        assert!(page.contains(asset), "{asset} is linked");
        let (status, _, body) =
            send(app.clone(), Request::get(format!("/docs/{asset}")).body(Body::empty()).unwrap()).await;
        assert_eq!(status, StatusCode::OK, "{asset}");
        assert!(body.len() > 100, "{asset} is served from the binary");
    }
    // the page loads nothing from elsewhere, and the initializer points at our description, with no validator
    assert!(!page.contains("http://") && !page.contains("https://"), "{page}");
    let (_, _, init) =
        send(app.clone(), Request::get("/docs/swagger-initializer.js").body(Body::empty()).unwrap()).await;
    let init = String::from_utf8(init).unwrap();
    assert!(init.contains(OPENAPI_PATH), "{init}");
    assert!(init.contains("\"validatorUrl\": \"none\""), "{init}");
    let (status, spec) = get(app, OPENAPI_PATH).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(spec["paths"].as_object().unwrap().len(), 19);
}

// GET /v1/status names the first-run build's step and its progress, then says ready (the first run's progress, through the API)
#[tokio::test]
async fn a2_status_reports_the_build_step_and_progress() {
    let state = AppState::new(UserDb::open_in_memory().unwrap());
    let (status, body) = get(router(state.clone()), "/v1/status").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["state"], "building");
    assert_eq!(body["progress"], Value::Null);
    state.set_progress(Progress { step: Step::Search, done: 3, total: 10 });
    let (_, body) = get(router(state.clone()), "/v1/status").await;
    insta::assert_json_snapshot!("status_building", body, { ".version" => "[version]" });
    // every step by its name, as the screen shows it
    for (step, name) in
        [(Step::Decompress, "decompress"), (Step::Indexes, "indexes"), (Step::Search, "search"), (Step::Ids, "ids")]
    {
        state.set_progress(Progress { step, done: 1, total: 2 });
        let (_, body) = get(router(state.clone()), "/v1/status").await;
        assert_eq!(body["progress"], json!({"step": name, "done": 1, "total": 2}), "{step:?}");
    }
    // the lexicon routes wait for the build
    let id = keys::item_uuid(Some("root"), "كتب");
    let (status, body) = get(router(state.clone()), &format!("/v1/items/{id}")).await;
    assert_eq!((status, body["error"].as_str()), (StatusCode::SERVICE_UNAVAILABLE, Some("building")));
    // the build runs to its end: ready, and the lexicon answers
    let (packed, data) = built();
    let st = state.clone();
    let (packed, data) = (packed.clone(), data.clone());
    tokio::task::spawn_blocking(move || st.build_and_open(&packed, &data)).await.unwrap();
    let (_, body) = get(router(state.clone()), "/v1/status").await;
    assert_eq!((body["state"].as_str(), &body["progress"]), (Some("ready"), &Value::Null));
    let (status, _) = get(router(state), &format!("/v1/items/{id}")).await;
    assert_eq!(status, StatusCode::OK);
}

// a build that fails says so, and why, and the lexicon routes say it too
#[tokio::test]
async fn a2_status_reports_a_failed_build() {
    let state = AppState::new(UserDb::open_in_memory().unwrap());
    let tmp = tempfile::TempDir::new().unwrap();
    let st = state.clone();
    let dir = tmp.path().to_owned();
    tokio::task::spawn_blocking(move || st.build_and_open(&dir.join("nothing packed"), &dir.join("data")))
        .await
        .unwrap();
    let (_, body) = get(router(state.clone()), "/v1/status").await;
    assert_eq!(body["state"], "failed");
    assert!(body["error"].as_str().unwrap().contains("file"), "{body}");
    let id = keys::item_uuid(Some("root"), "كتب");
    let (status, body) = get(router(state), &format!("/v1/items/{id}")).await;
    assert_eq!((status, body["error"].as_str()), (StatusCode::INTERNAL_SERVER_ERROR, Some("build_failed")));
}

// an item is named by its UUIDv5, and nothing it returns is a row number
#[tokio::test]
async fn i1_items_carry_their_uuids_never_row_numbers() {
    let app = router(ready());
    let id = keys::item_uuid(Some("root"), "كتب");
    let (status, body) = get(app.clone(), &format!("/v1/items/{id}")).await;
    assert_eq!(status, StatusCode::OK);
    insta::assert_json_snapshot!("item_ktb", body);
    assert!(body.as_object().unwrap().values().all(|v| !v.is_number()), "no row number: {body}");
    for (grp, display, kind) in
        [("noun", "بصم", "noun"), ("particle", "إذا", "particle"), ("unused", "ج ف ق", "unused")]
    {
        let (status, body) = get(app.clone(), &format!("/v1/items/{}", keys::item_uuid(Some(grp), display))).await;
        assert_eq!(
            (status, body["kind"].as_str(), body["display"].as_str()),
            (StatusCode::OK, Some(kind), Some(display))
        );
    }
    let (status, body) = get(app.clone(), &format!("/v1/items/{}", keys::item_uuid(Some("root"), "ززز"))).await;
    assert_eq!((status, body["error"].as_str()), (StatusCode::NOT_FOUND, Some("not_found")));
    let (status, body) = get(app.clone(), "/v1/items/9431").await;
    assert_eq!((status, body["error"].as_str()), (StatusCode::BAD_REQUEST, Some("bad_request")));
}

// a link's target opens by its UUID: `GET /v1/items/{id}` is the item whole, the very item a lookup gives
// (its meanings, links, counts, variants, entries), with `via` "id", no query (not `named`) and no form matched
#[tokio::test]
async fn c5_an_item_by_its_uuid_is_the_lookups_item_with_no_form_matched() {
    let app = router(ready());
    for (query, grp, display) in [
        ("كتب", "root", "كتب"),
        ("أبو", "root", "أبو"),
        ("بصم", "noun", "بصم"),
        ("إذا", "particle", "إذا"),
        ("جفق", "unused", "ج ف ق"),
        ("لا", "particle", "لا"),
    ] {
        let id = keys::item_uuid(Some(grp), display);
        let (_, found) = get(app.clone(), &lookup_uri(query)).await;
        let mut want = found["items"].as_array().unwrap().iter().find(|i| i["id"] == json!(id)).cloned().unwrap();
        for (field, none) in
            [("via", json!("id")), ("named", json!(false)), ("forms", json!([])), ("matched_words", json!([]))]
        {
            want[field] = none;
        }
        want["exception"] = json!(false);
        want["exceptions"] = json!([]);
        let (status, item) = get(app.clone(), &format!("/v1/items/{id}")).await;
        assert_eq!((status, &item), (StatusCode::OK, &want), "{display}");
    }
}

// off by default, on the default port the settings show
#[tokio::test]
async fn i1_loopback_is_off_by_default() {
    let state = ready();
    state.start_loopback().await.unwrap();
    assert_eq!(state.loopback().address().await, None);
    let (status, body) = get(router(state), "/v1/settings").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["loopback"], json!({"enabled": false, "port": 28461}), "the loopback's defaults");
}

// the interface's language, font, font size, theme and view are settings, their
// defaults on a new user.db; a change sets what it names and leaves the rest, the loopback's included; kept in
// user.db across restarts; the reading theme among them
#[tokio::test]
async fn k2_interface_settings_through_the_api_kept_across_restarts() {
    let tmp = tempfile::TempDir::new().unwrap();
    let user = tmp.path().join("user.db");
    let open = || AppState::ready(UserDb::open(&user).unwrap(), Lexicon::open_dir(&built().1).unwrap());
    let app = router(open());
    let (status, body) = get(app.clone(), "/v1/settings").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        body,
        json!({"loopback": {"enabled": false, "port": 28461}, "interface": {"language": "ar", "font": "Amiri", "font_size": 18, "theme": "light", "view": "advanced", "translation_language": ""}, "welcomed": false})
    );
    let change = json!({"interface": {"language": "en", "font": "Scheherazade New", "font_size": 24}});
    let (status, changed) = post(app.clone(), "/v1/settings", &change).await;
    let want = json!({"language": "en", "font": "Scheherazade New", "font_size": 24, "theme": "light", "view": "advanced", "translation_language": ""});
    assert_eq!((status, &changed["interface"]), (StatusCode::OK, &want));
    let (_, changed) =
        post(app.clone(), "/v1/settings", &json!({"interface": {"theme": "dark", "view": "simple"}})).await;
    let want = json!({"language": "en", "font": "Scheherazade New", "font_size": 24, "theme": "dark", "view": "simple", "translation_language": ""});
    assert_eq!(changed["interface"], want, "what is left out stays");
    let (_, changed) = post(app.clone(), "/v1/settings", &json!({"loopback": {"port": 28_470}})).await;
    assert_eq!(changed["interface"], want, "a change of the loopback leaves the interface");
    let (_, changed) = post(app.clone(), "/v1/settings", &json!({"interface": {"font": "Lateef"}})).await;
    assert_eq!(changed["loopback"], json!({"enabled": false, "port": 28_470}), "and the other way round");
    // the reading theme, taken, answered and read back
    let (status, changed) = post(app.clone(), "/v1/settings", &json!({"interface": {"theme": "reading"}})).await;
    let want = json!({"language": "en", "font": "Lateef", "font_size": 24, "theme": "reading", "view": "simple", "translation_language": ""});
    assert_eq!((status, &changed["interface"]), (StatusCode::OK, &want));
    assert_eq!(get(app.clone(), "/v1/settings").await.1, changed, "read back");
    drop(app);
    let (_, after) = get(router(open()), "/v1/settings").await;
    assert_eq!(after, changed, "kept across a restart");
}

// the welcome shows only while unseen; `welcomed` is false
// on a new user.db, set by a POST that leaves the other settings, read back, and kept across a restart
#[tokio::test]
async fn a2_welcomed_through_the_api_kept_across_restarts() {
    let tmp = tempfile::TempDir::new().unwrap();
    let user = tmp.path().join("user.db");
    let open = || AppState::ready(UserDb::open(&user).unwrap(), Lexicon::open_dir(&built().1).unwrap());
    let app = router(open());
    let (status, before) = get(app.clone(), "/v1/settings").await;
    assert_eq!((status, &before["welcomed"]), (StatusCode::OK, &json!(false)), "a new user.db");
    let (status, changed) = post(app.clone(), "/v1/settings", &json!({"welcomed": true})).await;
    assert_eq!((status, &changed["welcomed"]), (StatusCode::OK, &json!(true)));
    assert_eq!(
        (&changed["loopback"], &changed["interface"]),
        (&before["loopback"], &before["interface"]),
        "the rest stays"
    );
    let (_, changed) = post(app.clone(), "/v1/settings", &json!({"interface": {"theme": "dark"}})).await;
    assert_eq!(changed["welcomed"], json!(true), "left out, it stays");
    assert_eq!(get(app.clone(), "/v1/settings").await.1, changed, "read back");
    drop(app);
    assert_eq!(get(router(open()), "/v1/settings").await.1["welcomed"], json!(true), "kept across a restart");
}

/// A port free at the time of asking.
fn free_port() -> u16 {
    std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap().local_addr().unwrap().port()
}

/// A raw HTTP/1.1 GET on a socket: the status line's code and the whole answer.
async fn raw(addr: SocketAddr, host: &str, path: &str) -> (u16, String) {
    raw_request(addr, &format!("GET {path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n")).await
}

/// A raw HTTP/1.1 JSON POST on a socket, kept alive as curl does; the answer within 10 s or the test fails.
async fn raw_post(addr: SocketAddr, path: &str, body: &Value) -> (u16, String) {
    let body = body.to_string();
    let req = format!(
        "POST {path} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
        addr.port(),
        body.len()
    );
    let answer = tokio::time::timeout(std::time::Duration::from_secs(10), raw_request(addr, &req)).await;
    answer.unwrap_or_else(|_| panic!("no answer in 10 s to POST {path} {body}"))
}

/// Writes `req` and reads until the server closes the connection.
async fn raw_request(addr: SocketAddr, req: &str) -> (u16, String) {
    let mut s = TcpStream::connect(addr).await.unwrap();
    s.write_all(req.as_bytes()).await.unwrap();
    let mut out = String::new();
    s.read_to_string(&mut out).await.unwrap();
    let code = out.split(' ').nth(1).and_then(|c| c.parse().ok()).unwrap_or(0);
    (code, out)
}

// the loopback server moved, then switched off, by a request it serves itself: each answers 200 at once, is
// in user.db, and has taken effect when the answer arrives
#[tokio::test]
async fn i1_loopback_changed_through_itself_answers_and_is_saved() {
    let tmp = tempfile::TempDir::new().unwrap();
    let user = tmp.path().join("user.db");
    let state = AppState::ready(UserDb::open(&user).unwrap(), Lexicon::open_dir(&built().1).unwrap());
    let first = free_port();
    let on = json!({"loopback": {"enabled": true, "port": first}});
    assert_eq!(send(router(state.clone()), post_json("/v1/settings", &on)).await.0, StatusCode::OK);
    let old = SocketAddr::from((Ipv4Addr::LOCALHOST, first));

    // moved, through itself
    let port = free_port();
    let (code, answer) = raw_post(old, "/v1/settings", &json!({"loopback": {"port": port}})).await;
    assert_eq!(code, 200, "{answer}");
    let body: Value = serde_json::from_str(answer.split("\r\n\r\n").nth(1).unwrap()).unwrap();
    assert_eq!(body["loopback"], json!({"enabled": true, "port": port}), "{answer}");
    assert_eq!(UserDb::open(&user).unwrap().loopback().unwrap(), Loopback { enabled: true, port }, "saved");
    let new = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    assert_eq!(state.loopback().address().await, Some(new));
    assert!(TcpStream::connect(old).await.is_err(), "the old port is closed");
    assert_eq!(raw(new, &format!("127.0.0.1:{port}"), "/v1/status").await.0, 200);

    // switched off, through itself
    let (code, answer) = raw_post(new, "/v1/settings", &json!({"loopback": {"enabled": false}})).await;
    assert_eq!(code, 200, "{answer}");
    let body: Value = serde_json::from_str(answer.split("\r\n\r\n").nth(1).unwrap()).unwrap();
    assert_eq!(body["loopback"], json!({"enabled": false, "port": port}), "{answer}");
    assert_eq!(UserDb::open(&user).unwrap().loopback().unwrap(), Loopback { enabled: false, port }, "saved");
    assert_eq!(state.loopback().address().await, None);
    assert!(TcpStream::connect(new).await.is_err(), "the port is closed");

    // and the settings are not left locked: the next change goes through
    let on = json!({"loopback": {"enabled": true, "port": port}});
    let res = tokio::time::timeout(
        std::time::Duration::from_secs(10),
        send(router(state.clone()), post_json("/v1/settings", &on)),
    );
    assert_eq!(res.await.unwrap().0, StatusCode::OK);
    let (code, _) = raw_post(new, "/v1/settings", &json!({"loopback": {"enabled": false}})).await;
    assert_eq!(code, 200);
}

// switched on in the settings, on the port they show, on 127.0.0.1 only, behind the Host guard; switched off, gone;
// the setting is kept in user.db and applied at the next launch
#[tokio::test]
async fn i1_loopback_switched_on_listens_on_127_0_0_1_only() {
    let tmp = tempfile::TempDir::new().unwrap();
    let user = tmp.path().join("user.db");
    let state = AppState::ready(UserDb::open(&user).unwrap(), Lexicon::open_dir(&built().1).unwrap());
    let port = free_port();
    let change = json!({"loopback": {"enabled": true, "port": port}});
    let (status, _, body) = send(router(state.clone()), post_json("/v1/settings", &change)).await;
    assert_eq!(status, StatusCode::OK, "{}", String::from_utf8_lossy(&body));
    let addr = state.loopback().address().await.unwrap();
    assert_eq!(addr, SocketAddr::from((Ipv4Addr::LOCALHOST, port)), "loopback only, never the LAN");
    let (code, answer) = raw(addr, &format!("127.0.0.1:{port}"), "/v1/status").await;
    assert_eq!(code, 200, "{answer}");
    assert!(!answer.to_lowercase().contains("access-control-"), "no CORS header: {answer}");
    assert_eq!(raw(addr, &format!("localhost:{port}"), "/v1/settings").await.0, 200);
    let (code, answer) = raw(addr, &format!("evil.example:{port}"), "/v1/status").await;
    assert_eq!(code, 403, "{answer}");
    assert!(answer.contains("forbidden_host"));
    assert_eq!(UserDb::open(&user).unwrap().loopback().unwrap(), Loopback { enabled: true, port }, "kept in user.db");
    // switched off: nothing listens any more
    let change = json!({"loopback": {"enabled": false}});
    assert_eq!(send(router(state.clone()), post_json("/v1/settings", &change)).await.0, StatusCode::OK);
    assert_eq!(state.loopback().address().await, None);
    assert!(TcpStream::connect(addr).await.is_err(), "the port is closed");
    assert_eq!(UserDb::open(&user).unwrap().loopback().unwrap(), Loopback { enabled: false, port });
    // the next launch reads the setting from user.db and starts the server it says
    UserDb::open(&user).unwrap().set_loopback(Loopback { enabled: true, port }).unwrap();
    let next = AppState::ready(UserDb::open(&user).unwrap(), Lexicon::open_dir(&built().1).unwrap());
    next.start_loopback().await.unwrap();
    assert_eq!(next.loopback().address().await, Some(addr));
    assert_eq!(raw(addr, &format!("127.0.0.1:{port}"), "/v1/status").await.0, 200);
    next.loopback().apply(&next, Loopback { enabled: false, port }, async || Ok(())).await.unwrap();
}

// a port that cannot be listened on is refused, and the setting stays as it was
#[tokio::test]
async fn i1_loopback_on_a_busy_port_changes_nothing() {
    let state = ready();
    let busy = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let port = busy.local_addr().unwrap().port();
    let change = json!({"loopback": {"enabled": true, "port": port}});
    let (status, _, body) = send(router(state.clone()), post_json("/v1/settings", &change)).await;
    let body: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!((status, body["error"].as_str()), (StatusCode::CONFLICT, Some("conflict")));
    assert_eq!(state.loopback().address().await, None);
    let (_, body) = get(router(state.clone()), "/v1/settings").await;
    assert_eq!(body["loopback"]["enabled"], false);
    // moving a running server to a busy port keeps it where it was
    let first = free_port();
    state.loopback().apply(&state, Loopback { enabled: true, port: first }, async || Ok(())).await.unwrap();
    let err = state.loopback().apply(&state, Loopback { enabled: true, port }, async || Ok(())).await.unwrap_err();
    assert!(err.to_string().contains(&port.to_string()));
    assert_eq!(state.loopback().address().await.map(|a| a.port()), Some(first));
    // a setting that cannot be saved changes nothing either: still on the first port, the other one let go
    let other = free_port();
    let fail = async || Err(sibawayh_api::ApiError::Internal("user.db is read-only".into()));
    let err = state.loopback().apply(&state, Loopback { enabled: true, port: other }, fail).await.unwrap_err();
    assert!(err.to_string().contains("read-only"), "{err}");
    assert_eq!(state.loopback().address().await.map(|a| a.port()), Some(first));
    assert!(TcpStream::connect((Ipv4Addr::LOCALHOST, other)).await.is_err(), "the new port was let go");
    let fail = async || Err(sibawayh_api::ApiError::Internal("user.db is read-only".into()));
    assert!(state.loopback().apply(&state, Loopback { enabled: false, port: first }, fail).await.is_err());
    assert_eq!(state.loopback().address().await.map(|a| a.port()), Some(first), "not switched off");
    // asked again for the port it is on, it stays
    assert_eq!(
        state
            .loopback()
            .apply(&state, Loopback { enabled: true, port: first }, async || Ok(()))
            .await
            .unwrap()
            .map(|a| a.port()),
        Some(first)
    );
}

// two changes at once take effect one at a time, each on top of the other: "off" and "move" sent together
// end off, on the new port, in user.db and in the server, whichever runs first. A change in progress (its save held
// open) lets both come in before either is saved, the order that lost the "off".
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn i1_concurrent_settings_changes_never_lose_one() {
    let state = ready();
    let first = free_port();
    let on = json!({"loopback": {"enabled": true, "port": first}});
    assert_eq!(send(router(state.clone()), post_json("/v1/settings", &on)).await.0, StatusCode::OK);
    let (open, held) = tokio::sync::oneshot::channel::<()>();
    let in_progress = {
        let state = state.clone();
        let setting = Loopback { enabled: true, port: first };
        tokio::spawn(async move {
            state
                .loopback()
                .apply(&state, setting, async || {
                    held.await.map_err(|e| sibawayh_api::ApiError::Internal(e.to_string()))
                })
                .await
        })
    };
    let port = free_port();
    let post = |change: Value| {
        let app = router(state.clone());
        tokio::spawn(async move { send(app, post_json("/v1/settings", &change)).await.0 })
    };
    let off = post(json!({"loopback": {"enabled": false}}));
    let moved = post(json!({"loopback": {"port": port}}));
    // both are in (they wait for the change in progress, whatever they did before); the result does not depend on it
    for _ in 0..1000 {
        tokio::task::yield_now().await;
    }
    open.send(()).unwrap();
    in_progress.await.unwrap().unwrap();
    assert_eq!((off.await.unwrap(), moved.await.unwrap()), (StatusCode::OK, StatusCode::OK));
    let saved = state.with_user(|u| Ok(u.loopback().unwrap())).await.unwrap();
    assert_eq!(saved, Loopback { enabled: false, port }, "the off is kept");
    assert_eq!(state.loopback().address().await, None, "and nothing listens");
}

/// The guarded router of a loopback server on port 9.
fn guarded_app() -> Router {
    guarded(router(ready()), 9)
}

fn req(method: Method, uri: &str, host: Option<&str>, content_type: Option<&str>, body: &str) -> Request<Body> {
    let mut r = Request::builder().method(method).uri(uri);
    if let Some(h) = host {
        r = r.header(header::HOST, h);
    }
    if let Some(c) = content_type {
        r = r.header(header::CONTENT_TYPE, c);
    }
    r.body(Body::from(body.to_owned())).unwrap()
}

// DNS rebinding: a Host other than 127.0.0.1:<port> or localhost:<port> is refused, on every path
#[tokio::test]
async fn i1_guard_refuses_another_host() {
    for host in [Some("127.0.0.1:9"), Some("localhost:9")] {
        let (status, _, _) = send(guarded_app(), req(Method::GET, "/v1/status", host, None, "")).await;
        assert_eq!(status, StatusCode::OK, "{host:?}");
    }
    for host in [Some("evil.example:9"), Some("127.0.0.1:10"), Some("localhost"), Some("127.0.0.1"), None] {
        for path in ["/v1/status", "/docs/", "/nowhere"] {
            let (status, _, body) = send(guarded_app(), req(Method::GET, path, host, None, "")).await;
            assert_eq!(status, StatusCode::FORBIDDEN, "{host:?} {path}");
            let body: Value = serde_json::from_slice(&body).unwrap();
            assert_eq!(body["error"], "forbidden_host");
        }
    }
}

// no form posts: a write must be Content-Type: application/json
#[tokio::test]
async fn i1_guard_refuses_a_post_that_is_not_json() {
    let host = Some("127.0.0.1:9");
    let form = "loopback=on";
    // a type that only starts like JSON is not JSON (no check by prefix)
    for ct in [
        None,
        Some("application/x-www-form-urlencoded"),
        Some("text/plain"),
        Some("multipart/form-data"),
        Some("application/jsonp"),
        Some("application/json-seq"),
        Some("application/jsonx; charset=utf-8"),
    ] {
        for path in ["/v1/settings", "/v1/status"] {
            let (status, _, body) = send(guarded_app(), req(Method::POST, path, host, ct, form)).await;
            assert_eq!(status, StatusCode::UNSUPPORTED_MEDIA_TYPE, "{ct:?} {path}");
            let body: Value = serde_json::from_slice(&body).unwrap();
            assert_eq!(body["error"], "unsupported_media_type");
        }
    }
    let change = r#"{"loopback": {"enabled": false}}"#;
    for ct in ["application/json", "application/json; charset=utf-8"] {
        let (status, _, _) = send(guarded_app(), req(Method::POST, "/v1/settings", host, Some(ct), change)).await;
        assert_eq!(status, StatusCode::OK, "{ct}");
    }
    // in memory too, every write takes JSON only (the paths from the OpenAPI description: a new POST is checked)
    let spec = serde_json::to_value(sibawayh_api::openapi()).unwrap();
    let posts: Vec<&String> = spec["paths"]
        .as_object()
        .unwrap()
        .iter()
        .filter(|(_, ops)| ops.get("post").is_some())
        .map(|(p, _)| p)
        .collect();
    assert_eq!(posts.len(), 9);
    for path in posts {
        let uri = if path == "/v1/import" { "/v1/import?history=true" } else { path };
        let (status, _, _) = send(router(ready()), req(Method::POST, uri, None, Some("text/plain"), "{}")).await;
        assert_eq!(status, StatusCode::UNSUPPORTED_MEDIA_TYPE, "{path}");
    }
}

// no CORS: a browser's preflight and a cross-origin request get no access-control header
#[tokio::test]
async fn i1_no_cors_header_is_ever_sent() {
    let host = Some("127.0.0.1:9");
    for method in [Method::OPTIONS, Method::GET] {
        let mut r = req(method.clone(), "/v1/status", host, None, "");
        r.headers_mut().insert(header::ORIGIN, "https://evil.example".parse().unwrap());
        r.headers_mut().insert(header::ACCESS_CONTROL_REQUEST_METHOD, "POST".parse().unwrap());
        let (_, headers, _) = send(guarded_app(), r).await;
        assert!(headers.keys().all(|k| !k.as_str().starts_with("access-control-")), "{method}: {headers:?}");
    }
}

// a change of settings must be one: a wrong field, a wrong type or port 0 is refused
#[tokio::test]
async fn i1_settings_refuse_what_is_not_a_change() {
    let app = router(ready());
    let (_, before) = get(app.clone(), "/v1/settings").await;
    for body in [
        json!({"theme": "dark"}),
        json!({"loopback": {"enabled": "yes"}}),
        json!({"loopback": {"port": 0}}),
        json!({"loopback": {"port": 0}, "interface": {"theme": "dark"}}),
        json!({"loopback": {"enabled": true}, "interface": {"theme": "dark", "font_size": 33}}),
        json!({"interface": {"font_size": 11}}),
        json!({"interface": {"font_size": -1}}),
        json!({"interface": {"font_size": 18.5}}),
        json!({"interface": {"font": "Arial", "theme": "dark"}}),
        json!({"interface": {"font": "amiri"}}),
        json!({"interface": {"font": "Noto Naskh Arabic"}}),
        json!({"interface": {"language": "fr"}}),
        json!({"interface": {"theme": "blue"}}),
        // a theme is named in lower case; the view beside it is not saved either
        json!({"interface": {"theme": "Reading", "view": "simple"}}),
        json!({"interface": {"view": "expert"}}),
        json!({"interface": {"colour": "red"}}),
        json!({"interface": "dark"}),
    ] {
        let (status, _, b) = send(app.clone(), post_json("/v1/settings", &body)).await;
        let b: Value = serde_json::from_slice(&b).unwrap();
        assert_eq!((status, b["error"].as_str()), (StatusCode::BAD_REQUEST, Some("bad_request")), "{body}");
    }
    assert_eq!(get(app.clone(), "/v1/settings").await.1, before, "nothing changed");
    for edge in [12, 32] {
        let (status, b) = post(app.clone(), "/v1/settings", &json!({"interface": {"font_size": edge}})).await;
        assert_eq!((status, &b["interface"]["font_size"]), (StatusCode::OK, &json!(edge)));
    }
    let (status, _, b) = send(
        router(ready()),
        Request::post("/v1/settings").header(header::CONTENT_TYPE, "application/json").body(Body::from("{")).unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{}", String::from_utf8_lossy(&b));
}

fn sha256(path: &Path) -> String {
    use sha2::Digest;
    let mut h = sha2::Sha256::new();
    std::io::copy(&mut std::fs::File::open(path).unwrap(), &mut h).unwrap();
    format!("{:x}", h.finalize())
}

// no route writes lexicon.db or books.db: after every route, their sha256s are unchanged
#[tokio::test]
async fn i1_no_route_writes_the_lexicon_or_the_books() {
    let data = &built().1;
    let dbs = ["lexicon.db", "books.db"].map(|d| data.join(d));
    let before = dbs.clone().map(|d| sha256(&d));
    let app = router(ready());
    let id = keys::item_uuid(Some("root"), "كتب");
    for uri in ["/v1/status".to_owned(), format!("/v1/items/{id}"), "/v1/settings".to_owned(), OPENAPI_PATH.to_owned()]
    {
        assert_eq!(get(app.clone(), &uri).await.0, StatusCode::OK, "{uri}");
    }
    let change = json!({"loopback": {"enabled": false, "port": 28462}});
    assert_eq!(send(app, post_json("/v1/settings", &change)).await.0, StatusCode::OK);
    assert_eq!(dbs.map(|d| sha256(&d)), before);
}

// every failure is a status and {error, message}, an unknown route and a wrong method too
#[tokio::test]
async fn i1_unknown_routes_and_methods_answer_json_errors() {
    for (method, uri, status, code) in [
        (Method::GET, "/v1/nowhere", StatusCode::NOT_FOUND, "not_found"),
        (Method::GET, "/v1/items/", StatusCode::NOT_FOUND, "not_found"),
        (Method::GET, "/v1", StatusCode::NOT_FOUND, "not_found"),
        (Method::PUT, "/v1/settings", StatusCode::METHOD_NOT_ALLOWED, "method_not_allowed"),
        (Method::DELETE, "/v1/status", StatusCode::METHOD_NOT_ALLOWED, "method_not_allowed"),
    ] {
        let r = req(method.clone(), uri, None, Some("application/json"), "{}");
        let (got, headers, body) = send(router(ready()), r).await;
        assert_eq!(got, status, "{method} {uri}");
        assert_eq!(headers[header::CONTENT_TYPE], "application/json", "{method} {uri}");
        let body: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
        assert_eq!(body["error"], code, "{method} {uri}: {body}");
        assert!(body["message"].as_str().unwrap().contains(uri), "{method} {uri}: {body}");
    }
    // behind the guards too
    let (status, _, body) = send(guarded_app(), req(Method::GET, "/v1/nowhere", Some("127.0.0.1:9"), None, "")).await;
    let body: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
    assert_eq!((status, body["error"].as_str()), (StatusCode::NOT_FOUND, Some("not_found")));
}

// the app's custom URI scheme: a request in, a response out, in memory
#[tokio::test]
async fn i1_dispatch_serves_the_custom_scheme() {
    let req = http::Request::get("sibawayh://localhost/v1/status").body(Vec::new()).unwrap();
    let res = sibawayh_api::dispatch(Some(router(ready())), req).await;
    assert_eq!(res.status(), StatusCode::OK);
    let body: Value = serde_json::from_slice(res.body()).unwrap();
    assert_eq!(body["state"], "ready");
    // before the app has set up its API, a JSON 503 too
    let req = http::Request::get("sibawayh://localhost/v1/status").body(Vec::new()).unwrap();
    let res = sibawayh_api::dispatch(None, req).await;
    assert_eq!(
        (res.status(), &res.headers()[header::CONTENT_TYPE]),
        (StatusCode::SERVICE_UNAVAILABLE, &"application/json".parse::<http::HeaderValue>().unwrap())
    );
    let body: Value = serde_json::from_slice(res.body()).unwrap();
    assert_eq!(body["error"], "starting", "{body}");
    assert!(body["message"].is_string());
}

/// `/v1/lookup?q=<word>`, the word percent-encoded.
fn lookup_uri(word: &str) -> String {
    let q: String = word
        .bytes()
        .map(|b| if b.is_ascii_alphanumeric() { char::from(b).to_string() } else { format!("%{b:02X}") })
        .collect();
    format!("/v1/lookup?q={q}")
}

/// Every key of a JSON value, at any depth.
fn keys_of(v: &Value, out: &mut Vec<String>) {
    match v {
        Value::Object(m) => {
            for (k, v) in m {
                out.push(k.clone());
                keys_of(v, out);
            }
        }
        Value::Array(a) => a.iter().for_each(|v| keys_of(v, out)),
        _ => {}
    }
}

// lookup كتب answers the root كتب, its root meaning first (Maqāyīs), and its counts; the whole answer is a
// snapshot, byte-stable, and carries no row id (no `id` but the items' and words' UUIDs, books by name)
#[tokio::test]
async fn b1_lookup_ktb_root_meaning_first_and_counts() {
    let app = router(ready());
    let (status, _, bytes) = send(app.clone(), Request::get(lookup_uri("كتب")).body(Body::empty()).unwrap()).await;
    assert_eq!(status, StatusCode::OK);
    let body: Value = serde_json::from_slice(&bytes).unwrap();
    let ktb = &body["items"][0];
    assert_eq!(
        (body["stage"].as_str(), ktb["kind"].as_str(), ktb["display"].as_str()),
        (Some("lexicon"), Some("root"), Some("كتب"))
    );
    assert_eq!(ktb["id"].as_str(), Some(keys::item_uuid(Some("root"), "كتب").to_string().as_str()));
    let lead = &ktb["root_meanings"][0]["references"][0]["quote"];
    assert_eq!(lead["text"].as_str(), Some("أصلٌ صحيح واحد يدلُّ على جمع شيء إلى شيءٍ"));
    assert_eq!(lead["book"]["name"].as_str(), Some("maqayis"));
    assert!(lead["volume"].is_string() && lead["page"].is_string());
    assert_eq!(ktb["counts"]["books"], 21);
    let mut keys = Vec::new();
    keys_of(&body, &mut keys);
    let words: usize =
        body["items"].as_array().unwrap().iter().map(|i| i["matched_words"].as_array().unwrap().len()).sum();
    assert_eq!(
        keys.iter().filter(|k| *k == "id").count(),
        body["items"].as_array().unwrap().len() + words,
        "only UUIDs"
    );
    assert_eq!(ktb["counts"]["words"], 412, "its words are its rows");
    let (_, _, again) = send(app, Request::get(lookup_uri("كتب")).body(Body::empty()).unwrap()).await;
    assert_eq!(bytes, again, "byte-stable");
    insta::assert_json_snapshot!("lookup_ktb", body);
}

// through the API: راح under روح and ريح with their proofs; ءبو leads to أبو; بصم a noun with no
// words; ززززز not found; تحتاج in the books; زز too short
#[tokio::test]
async fn b4_to_b7_lookup_through_the_api() {
    let app = router(ready());
    let (_, body) = get(app.clone(), &lookup_uri("راح")).await;
    let displays: Vec<&str> = body["items"].as_array().unwrap().iter().filter_map(|i| i["display"].as_str()).collect();
    assert!(displays.contains(&"روح") && displays.contains(&"ريح"), "{displays:?}");
    for i in body["items"].as_array().unwrap().iter().filter(|i| i["display"] == "روح" || i["display"] == "ريح") {
        assert_eq!(i["exception"], true);
        assert!(i["exceptions"][0]["quote"].is_string() && i["exceptions"][0]["book"]["name"].is_string());
    }
    let (_, body) = get(app.clone(), &lookup_uri("ءبو")).await;
    assert_eq!(
        (body["items"][0]["display"].as_str(), body["items"][0]["via"].as_str()),
        (Some("أبو"), Some("variant"))
    );
    let (_, body) = get(app.clone(), &lookup_uri("بصم")).await;
    assert_eq!((body["items"][0]["kind"].as_str(), &body["items"][0]["has_words"]), (Some("noun"), &json!(false)));
    let (_, body) = get(app.clone(), &lookup_uri("ج ف ق")).await;
    assert_eq!(body["items"][0]["kind"].as_str(), Some("unused"));
    let (_, body) = get(app.clone(), &lookup_uri("ززززز")).await;
    assert_eq!(
        body,
        json!({"query": "ززززز", "folded": "ززززز", "found_as": null, "stage": "not_found", "items": [], "books": []})
    );
    let (_, body) = get(app.clone(), &lookup_uri("تحتاج")).await;
    assert_eq!(body["stage"].as_str(), Some("books"));
    assert!(
        body["books"][0]["book"].is_string()
            && body["books"][0]["title"].is_string()
            && body["books"][0]["pages"].is_number()
    );
    let (_, body) = get(app.clone(), &lookup_uri("زز")).await;
    assert_eq!(body["stage"].as_str(), Some("too_short"));
}

/// Each reference's page opens (`GET /v1/books/{book}/pages/{page}`), its printed volume and page the reference's.
async fn opens_its_page(app: &Router, refs: &[Value]) {
    for r in refs {
        let uri = format!("/v1/books/{}/pages/{}", r["book"]["name"].as_str().unwrap(), r["page_id"]);
        let (status, page) = get(app.clone(), &uri).await;
        assert_eq!((status, &page["volume"], &page["page"]), (StatusCode::OK, &r["volume"], &r["page"]), "{r}");
    }
}

/// Each proof's place (`end_page`, `start_b`, `end_b`) opens its page (`GET /v1/books/{book}/pages/{page}` with
/// it) with exactly its quote highlighted, as a reference's does, its printed volume and page the
/// proof's.
async fn opens_highlighted(app: &Router, proofs: &[Value]) {
    for p in proofs {
        let (start_b, end_b) = (p["start_b"].as_u64().unwrap(), p["end_b"].as_u64().unwrap());
        assert_eq!(p["end_page"], p["page_id"], "{p}");
        let uri = format!(
            "/v1/books/{}/pages/{}?quote_page={}&start_b={start_b}&end_page={}&end_b={end_b}",
            p["book"]["name"].as_str().unwrap(),
            p["page_id"],
            p["page_id"],
            p["end_page"]
        );
        let (status, page) = get(app.clone(), &uri).await;
        assert_eq!((status, &page["volume"], &page["page"]), (StatusCode::OK, &p["volume"], &p["page"]), "{p}");
        assert_eq!(page["highlight"], json!({"start_b": start_b, "end_b": end_b}), "{p}");
        // the quote, then the harakat right after it on the page (U+064B-065F, U+0670), if any
        let text = page["text"].as_str().unwrap();
        let marks = text[start_b as usize..end_b as usize].strip_prefix(p["quote"].as_str().unwrap());
        assert!(marks.is_some_and(|m| m.chars().all(|c| matches!(c, '\u{064B}'..='\u{065F}' | '\u{0670}'))), "{p}");
    }
}

// the flag of a word under two roots names both: `lookup راح` gives, under روح, each of its forms the db
// lists under two roots with the proof of each (the root it places the form under, by name and by the UUID it carries
// in the lookup, the book, the page, the quote, its place there), روح then ريح (the db's order), the forms in the
// matched forms' order; under ريح the same, in the same order. Each proof's place opens its page with the quote
// highlighted, and the harakat after it on the page (al-Ṣiḥāḥ's «راح» is «راحُ» there, 67..75, al-ʿAyn's «راحٌ»,
// 1316..1324), each root opens by its UUID; the fields are in the OpenAPI description. A snapshot
#[tokio::test]
async fn b4_lookup_rah_names_both_roots_with_their_proofs_under_either() {
    let app = router(ready());
    let (status, _, bytes) = send(app.clone(), Request::get(lookup_uri("راح")).body(Body::empty()).unwrap()).await;
    assert_eq!(status, StatusCode::OK);
    let body: Value = serde_json::from_slice(&bytes).unwrap();
    let (rwh, rih) = (&item_in(&body, "root", "روح")["exceptions"], &item_in(&body, "root", "ريح")["exceptions"]);
    assert_eq!(rwh, rih, "the same proofs in the same order under either root");
    let proofs = rwh.as_array().unwrap();
    assert_eq!(proofs.len(), 14, "seven forms under both roots");
    for pair in proofs.chunks(2) {
        assert_eq!(
            (&pair[0]["form"], &pair[0]["root"], &pair[1]["root"]),
            (&pair[1]["form"], &json!("روح"), &json!("ريح"))
        );
    }
    let sihah = json!({"name": "sihah", "title": "الصحاح تاج اللغة وصحاح العربية", "author": "أبو نصر الجوهري"});
    let ayn = json!({"name": "ayn", "title": "العين", "author": "الخليل بن أحمد الفراهيدي"});
    let (rwh_id, rih_id) = (keys::item_uuid(Some("root"), "روح"), keys::item_uuid(Some("root"), "ريح"));
    assert_eq!(
        proofs[..2],
        [
            json!({"form": "راح", "root": "روح", "root_id": rwh_id, "book": sihah, "page_id": 5_661_212,
                   "volume": "1", "page": "368", "quote": "راح", "end_page": 5_661_212, "start_b": 67, "end_b": 75}),
            json!({"form": "راح", "root": "ريح", "root_id": rih_id, "book": ayn, "page_id": 1_430_644,
                   "volume": "3", "page": "292", "quote": "راح", "end_page": 1_430_644, "start_b": 1_316,
                   "end_b": 1_324}),
        ]
    );
    for p in proofs {
        let root = p["root"].as_str().unwrap();
        assert_eq!(p["root_id"], item_in(&body, "root", root)["id"], "the id {root} carries in the lookup");
    }
    for (id, root) in [(rwh_id, "روح"), (rih_id, "ريح")] {
        let (status, opened) = get(app.clone(), &format!("/v1/items/{id}")).await;
        assert_eq!((status, opened["display"].as_str()), (StatusCode::OK, Some(root)));
    }
    opens_highlighted(&app, proofs).await;
    let (_, _, again) = send(app, Request::get(lookup_uri("راح")).body(Body::empty()).unwrap()).await;
    assert_eq!(bytes, again, "byte-stable");
    let spec = serde_json::to_value(sibawayh_api::openapi()).unwrap();
    let props = &spec["components"]["schemas"]["Exception"]["properties"];
    assert!(props["root"]["description"].as_str().is_some_and(|d| d.contains("items.display")), "{props}");
    assert!(props["root_id"]["description"].as_str().is_some_and(|d| d.contains("UUID")), "{props}");
    assert_eq!(props["root_id"]["format"], "uuid", "{props}");
    for field in ["end_page", "start_b", "end_b"] {
        assert!(props[field]["description"].is_string(), "{field}: {props}");
    }
    insta::assert_json_snapshot!("lookup_rah_exceptions", rwh);
}

// `lookup أبو` gives its variants, each with its books named by title (`sources`, in `books`' order) and
// where they write it so (`entries`, the item's own entries headed as the variant, each opening its page): ءبو in
// al-Miṣbāḥ «(ء ب و) :», أبا in its eight books. The fields are in the OpenAPI description. A snapshot
#[tokio::test]
async fn b5_lookup_abw_gives_its_variants_entries_and_sources() {
    let app = router(ready());
    let (status, body) = get(app.clone(), &lookup_uri("أبو")).await;
    assert_eq!(status, StatusCode::OK);
    let variants = item_in(&body, "root", "أبو")["variants"].as_array().unwrap();
    let misbah = json!({"name": "misbah", "title": "المصباح المنير في غريب الشرح الكبير", "author": "الفيومي"});
    assert_eq!(
        variants[0],
        json!({"spelling": "ءبو", "books": ["misbah"], "sources": [misbah],
               "entries": [{"book": misbah, "heading": "(ء ب و) :", "page_id": 3_757_799, "last_page": 3_757_799,
                            "volume": "1", "page": "2"}]})
    );
    let aba = &variants[1];
    assert_eq!((&aba["spelling"], len(&aba["books"]), len(&aba["entries"])), (&json!("أبا"), 8, 8));
    for v in variants {
        let names: Vec<&Value> = v["sources"].as_array().unwrap().iter().map(|b| &b["name"]).collect();
        assert_eq!(names, v["books"].as_array().unwrap().iter().collect::<Vec<_>>(), "{}", v["spelling"]);
        opens_its_page(&app, v["entries"].as_array().unwrap()).await;
    }
    let spec = serde_json::to_value(sibawayh_api::openapi()).unwrap();
    let variant = &spec["components"]["schemas"]["Variant"]["properties"];
    for field in ["sources", "entries"] {
        assert!(variant[field]["description"].is_string(), "{field}: {variant}");
    }
    insta::assert_json_snapshot!("lookup_abw_variants", variants);
}

// through the API: a word with no item as typed answers as the word without its leading attached
// particles would, `found_as` naming it: والمكتب and للمكتب as المكتب, وبالكتاب as الكتاب; found as typed, `found_as` is
// null (والد, وَإِذَا); found in no form, the books are searched for the word as typed
#[tokio::test]
async fn b9_a_word_typed_with_its_particles_through_the_api() {
    let app = router(ready());
    for (q, found) in [("والمكتب", "المكتب"), ("للمكتب", "المكتب"), ("وبالكتاب", "الكتاب")]
    {
        let (status, body) = get(app.clone(), &lookup_uri(q)).await;
        let (_, typed) = get(app.clone(), &lookup_uri(found)).await;
        assert_eq!(
            (status, body["query"].as_str(), body["found_as"].as_str(), body["stage"].as_str()),
            (StatusCode::OK, Some(q), Some(found), Some("lexicon")),
            "{q}"
        );
        assert_eq!((&body["items"], &typed["found_as"]), (&typed["items"], &Value::Null), "{q}: as {found} typed");
    }
    for q in ["والد", "وَإِذَا"] {
        let (_, body) = get(app.clone(), &lookup_uri(q)).await;
        assert_eq!((&body["found_as"], body["stage"].as_str()), (&Value::Null, Some("lexicon")), "{q}");
    }
    let (_, body) = get(app.clone(), &lookup_uri("وززززز")).await;
    assert_eq!(
        body,
        json!({"query": "وززززز", "folded": "وززززز", "found_as": null, "stage": "not_found", "items": [], "books": []})
    );
    // the field is in the OpenAPI description, with what it says
    let spec = serde_json::to_value(sibawayh_api::openapi()).unwrap();
    let doc = &spec["components"]["schemas"]["Lookup"]["properties"]["found_as"]["description"];
    assert!(doc.as_str().is_some_and(|d| d.contains("particles")), "{doc}");
}

// a lookup with no `q` is a bad request with the one error body; before the data is built, 503 building
#[tokio::test]
async fn b_lookup_without_q_or_data() {
    let (status, body) = get(router(ready()), "/v1/lookup").await;
    assert_eq!((status, body["error"].as_str()), (StatusCode::BAD_REQUEST, Some("bad_request")));
    let building = AppState::new(UserDb::open_in_memory().unwrap());
    let (status, body) = get(router(building), &lookup_uri("كتب")).await;
    assert_eq!((status, body["error"].as_str()), (StatusCode::SERVICE_UNAVAILABLE, Some("building")));
}

/// The test db's lexicon.db, read-only.
fn lexdb() -> rusqlite::Connection {
    rusqlite::Connection::open_with_flags(
        format!("file:{}?mode=ro&immutable=1", testdata().join("lexicon.db").display()),
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_URI,
    )
    .unwrap()
}

/// `/v1/items/{id}/words` of the root `root`: the raw bytes and the words.
async fn words_of(app: Router, root: &str) -> (Vec<u8>, Vec<Value>) {
    let uri = format!("/v1/items/{}/words", keys::item_uuid(Some("root"), root));
    let (status, _, bytes) = send(app, Request::get(uri).body(Body::empty()).unwrap()).await;
    assert_eq!(status, StatusCode::OK);
    let body: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(body["item"].as_str(), Some(keys::item_uuid(Some("root"), root).to_string().as_str()));
    (bytes, body["words"].as_array().unwrap().clone())
}

// opening the root is one call: its 412 words, each with its count of meanings and its UUID; 273 have none
// (greyed, they open to their attestations); a noun has no words; an unknown UUID is 404
#[tokio::test]
async fn c1_opening_a_root_lists_its_words_with_counts_and_uuids() {
    let app = router(ready());
    let (_, words) = words_of(app.clone(), "كتب").await;
    assert_eq!(words.len(), 412);
    assert_eq!(words.iter().filter(|w| w["meanings"] == 0).count(), 273);
    for w in &words {
        assert_eq!(
            w.as_object().unwrap().keys().collect::<Vec<_>>(),
            ["attestations", "correct", "form", "id", "links", "meanings", "misprint", "row"]
        );
        assert!(Uuid::parse_str(w["id"].as_str().unwrap()).is_ok());
    }
    let noun = format!("/v1/items/{}/words", keys::item_uuid(Some("noun"), "بصم"));
    assert_eq!(get(app.clone(), &noun).await.1["words"], json!([]));
    let none = format!("/v1/items/{}/words", keys::item_uuid(Some("root"), "ززز"));
    assert_eq!(get(app.clone(), &none).await.0, StatusCode::NOT_FOUND);
    assert_eq!(get(app, "/v1/items/9431/words").await.0, StatusCode::BAD_REQUEST);
}

// each word in the root's list counts its links as its row shows them in
// `GET /v1/words/{id}`; a word with no meaning but links (اكْتَتَبَه, with اسْتَمْلَاهُ) is the one that opens to them
#[tokio::test]
async fn c1_c5_each_word_counts_the_links_its_row_shows() {
    let app = router(ready());
    let mut rows_of: std::collections::BTreeMap<String, Value> = std::collections::BTreeMap::new();
    // أبو, روح and قول have later rows of a key with links
    for root in ["أبو", "روح", "قول"] {
        let (_, words) = words_of(app.clone(), root).await;
        for w in &words {
            let id = w["id"].as_str().unwrap().to_string();
            if !rows_of.contains_key(&id) {
                rows_of.insert(id.clone(), get(app.clone(), &format!("/v1/words/{id}")).await.1["rows"].clone());
            }
            let shown = rows_of[&id][w["row"].as_u64().unwrap() as usize]["links"].as_array().unwrap().len();
            assert_eq!(w["links"].as_u64(), Some(shown as u64), "{root} {} row {}", w["form"], w["row"]);
        }
    }
    let (_, words) = words_of(app.clone(), "كتب").await;
    for w in &words {
        let id = w["id"].as_str().unwrap().to_string();
        if !rows_of.contains_key(&id) {
            let (status, body) = get(app.clone(), &format!("/v1/words/{id}")).await;
            assert_eq!(status, StatusCode::OK);
            rows_of.insert(id.clone(), body["rows"].clone());
        }
        let shown = rows_of[&id][w["row"].as_u64().unwrap() as usize]["links"].as_array().unwrap().len();
        assert_eq!(w["links"].as_u64(), Some(shown as u64), "{}", w["form"]);
    }
    let with_links = words.iter().filter(|w| w["links"].as_u64() > Some(0)).count();
    assert!(with_links > 0 && with_links < words.len(), "{with_links}");
    let iktataba = words.iter().find(|w| w["form"] == "اكْتَتَبَه").unwrap();
    assert_eq!(iktataba["meanings"], 0);
    assert!(iktataba["links"].as_u64() >= Some(1), "{iktataba}");
}

// every row is a word, as written: كتب's words are its rows in ascending derivatives.id, each form byte for byte as
// in the db, its UUID its row key's; كتاب، كِتاب، كتابٌ، كِتابُ، الكتاب are five words (كتاب twice: two rows), كتب، كتبه،
// كتبها three; under أبو, أبوه، أباه، أبيه are their own, and the two rows يَأْبُوه both shown, one UUID; the same
// call twice gives the same bytes
#[tokio::test]
async fn c2_words_are_the_rows_as_written() {
    let app = router(ready());
    let (bytes, words) = words_of(app.clone(), "كتب").await;
    let db = lexdb();
    let mut st = db
        .prepare(
            "SELECT d.key, d.form FROM derivatives d JOIN items i ON i.id = d.item
              WHERE i.grp = 'root' AND i.display = ?1 ORDER BY d.id",
        )
        .unwrap();
    let mut rows = |root: &str| -> Vec<(String, String)> {
        st.query_map([root], |r| Ok((r.get(0)?, r.get(1)?))).unwrap().map(Result::unwrap).collect()
    };
    let expected = rows("كتب");
    let got: Vec<(String, String)> = words
        .iter()
        .map(|w| (w["id"].as_str().unwrap().to_string(), w["form"].as_str().unwrap().to_string()))
        .collect();
    let want: Vec<(String, String)> =
        expected.iter().map(|(k, f)| (keys::derivative_uuid(k).to_string(), f.clone())).collect();
    assert_eq!(got, want);
    let count = |ws: &[Value], form: &str| ws.iter().filter(|w| w["form"] == form).count();
    for (form, n) in
        [("كتاب", 2), ("كِتاب", 1), ("كتابٌ", 1), ("كِتابُ", 1), ("الكتاب", 1), ("كتب", 1), ("كتبه", 1), ("كتبها", 1)]
    {
        assert_eq!(count(&words, form), n, "{form}");
    }
    let (_, abw) = words_of(app.clone(), "أبو").await;
    assert_eq!(abw.len(), rows("أبو").len());
    for (form, n) in [("أبوه", 2), ("أباه", 1), ("أبيه", 1)] {
        assert_eq!(count(&abw, form), n, "{form}");
    }
    let twins: Vec<&Value> = abw.iter().filter(|w| w["form"] == "يَأْبُوه").collect();
    assert_eq!(twins.len(), 2);
    assert!(twins.iter().all(|w| w["meanings"] == 1) && twins[0]["id"] == twins[1]["id"]);
    assert_eq!(words_of(app, "كتب").await.0, bytes, "byte-stable");
}

// a misprint carries the flag and the db's correction beside its form as written: under كتب,
// «والكبة» corrected «والكتبة», in the words call and in the lookup's matched words; the other words carry neither
// a word's count is its distinct exact texts: الكتاب (row 667477) has nine meanings, eight texts
#[tokio::test]
async fn c2_a_misprint_and_c4_the_distinct_texts_through_the_api() {
    let app = router(ready());
    let (_, words) = words_of(app.clone(), "كتب").await;
    let flagged: Vec<&Value> = words.iter().filter(|w| w["misprint"] == true).collect();
    let misprint = flagged.iter().find(|w| w["form"] == "والكبة").unwrap();
    assert_eq!(misprint["correct"].as_str(), Some("والكتبة"));
    assert!(words.iter().filter(|w| w["misprint"] == false).all(|w| w["correct"].is_null()));
    let (_, body) = get(app.clone(), &lookup_uri("والكبة")).await;
    let ktb = body["items"].as_array().unwrap().iter().find(|i| i["display"] == "كتب").unwrap();
    let w = ktb["matched_words"].as_array().unwrap().iter().find(|w| w["form"] == "والكبة").unwrap();
    assert_eq!((&w["misprint"], w["correct"].as_str()), (&json!(true), Some("والكتبة")));
    let (_, body) = get(app.clone(), &lookup_uri("الكتاب")).await;
    let ktb = body["items"].as_array().unwrap().iter().find(|i| i["display"] == "كتب").unwrap();
    let w = ktb["matched_words"].as_array().unwrap().iter().find(|w| w["meanings"][0]["head"] == "معروف").unwrap();
    assert_eq!(w["meanings"].as_array().unwrap().len(), 8);
    assert_eq!((&w["misprint"], &w["correct"]), (&json!(false), &Value::Null));
    let listed = words.iter().find(|x| x["id"] == w["id"] && x["form"] == "الكتاب").unwrap();
    assert_eq!(listed["meanings"], 8, "the distinct texts, not the nine meanings");
    // the root's count is its words' counts and its own meanings
    let (_, body) = get(app, &lookup_uri("كتب")).await;
    let summed: u64 = words.iter().map(|w| w["meanings"].as_u64().unwrap()).sum();
    let own = body["items"][0]["root_meanings"].as_array().unwrap().len() as u64;
    assert_eq!(body["items"][0]["counts"]["meanings"].as_u64(), Some(summed + own));
}

// through the API: ك ت ب finds the root كتب as كتب does; کتب (Persian ک) finds كتب, ریح (Persian
// ی) finds ريح, and the answer's `query` is the word searched
#[tokio::test]
async fn b1_b3_spaced_letters_and_persian_letters_through_the_api() {
    let app = router(ready());
    let (_, joined) = get(app.clone(), &lookup_uri("كتب")).await;
    let (_, spaced) = get(app.clone(), &lookup_uri("ك ت ب")).await;
    assert_eq!(spaced["query"].as_str(), Some("ك ت ب"));
    assert_eq!(spaced["items"], joined["items"], "the same items, counts and words");
    for (q, arabic) in [("کتب", "كتب"), ("ریح", "ريح")] {
        let (_, body) = get(app.clone(), &lookup_uri(q)).await;
        assert_eq!(body["query"].as_str(), Some(arabic));
        assert!(body["items"].as_array().unwrap().iter().any(|i| i["kind"] == "root" && i["display"] == arabic), "{q}");
        assert_eq!(body, get(app.clone(), &lookup_uri(arabic)).await.1, "{q} answers as {arabic}");
    }
}

// through the API: the item spelled exactly as typed, harakat aside, comes first and the others
// keep their order; a query naming no item so keeps the db's order
#[tokio::test]
async fn b3_the_item_spelled_as_typed_comes_first_through_the_api() {
    let app = router(ready());
    for (q, want) in [
        ("ريح", &["ريح", "روح"][..]),
        ("رِيحٌ", &["ريح", "روح"]),
        ("ریح", &["ريح", "روح"]),
        ("قلت", &["قلت", "قول", "قلي"]),
        ("راح", &["روح", "ريح"]),
        ("ابي", &["أبو", "أبي"]),
    ] {
        let (status, body) = get(app.clone(), &lookup_uri(q)).await;
        let got: Vec<&str> = body["items"].as_array().unwrap().iter().map(|i| i["display"].as_str().unwrap()).collect();
        assert_eq!((status, got.as_slice()), (StatusCode::OK, want), "{q}");
    }
}

// through the API (the search follows the misprint rule): بوأ's misprint «أبي» (for أَبِئْ), whose
// letters أبو and أبي write, finds no بوأ in `lookup`; its row is still among بوأ's words with its flag and correction
#[tokio::test]
async fn b4_a_misprint_of_another_items_word_through_the_api() {
    let app = router(ready());
    let (_, body) = get(app.clone(), &lookup_uri("أبي")).await;
    let got: Vec<&str> = body["items"].as_array().unwrap().iter().map(|i| i["display"].as_str().unwrap()).collect();
    assert_eq!(got, ["أبي", "أبو"]);
    let (_, words) = words_of(app, "بوأ").await;
    let w = words.iter().find(|w| w["form"] == "أبي").unwrap();
    assert_eq!((&w["misprint"], w["correct"].as_str()), (&json!(true), Some("أَبِئْ")));
}

/// The item of `kind` shown as `display` in a lookup's answer.
fn item_in<'v>(body: &'v Value, kind: &str, display: &str) -> &'v Value {
    let items = body["items"].as_array().unwrap();
    items.iter().find(|i| i["kind"] == kind && i["display"] == display).unwrap_or_else(|| panic!("no {kind} {display}"))
}

/// The length of a JSON array.
fn len(v: &Value) -> usize {
    v.as_array().unwrap().len()
}

/// The UUID of the test db's derivative row `id`, from its key.
fn row_uuid(id: i64) -> String {
    let key: String = lexdb().query_row("SELECT key FROM derivatives WHERE id = ?1", [id], |r| r.get(0)).unwrap();
    keys::derivative_uuid(&key).to_string()
}

/// The rows of the item `kind` `display` in the test db, in `derivatives.id` order, each as (its UUID, its index
/// among the rows of that UUID): what a word's `id` and `row` name.
fn rows_in_db_order(kind: &str, display: &str) -> Vec<(String, u64)> {
    let db = lexdb();
    let mut st = db
        .prepare(
            "SELECT d.key FROM derivatives d JOIN items i ON i.id = d.item WHERE i.grp = ?1 AND i.display = ?2
              ORDER BY d.id",
        )
        .unwrap();
    let mut seen: BTreeMap<String, u64> = BTreeMap::new();
    st.query_map([kind, display], |r| r.get::<_, String>(0))
        .unwrap()
        .map(|key| {
            let key = key.unwrap();
            let next = seen.entry(key.clone()).or_default();
            *next += 1;
            (keys::derivative_uuid(&key).to_string(), *next - 1)
        })
        .collect()
}

// a lookup's first matched word is the one that opens. Bare, the first in the
// fan's order (the most meanings, equal counts in the db's order): الكتاب at الكِتابُ (667515, 9 meanings, before
// الكتاب's 8); القال at its row 1 (662132, 3 meanings), not at its row 0 (613125, none, the first by id); راح in روح at
// راحٌ (314031) and in ريح at راحٌ (315070), each a row with the most meanings of its own. With harakat, a row
// written exactly so, in the fan's order among them: القالُ at 662136 (2 meanings) before 652288 (1, the first by
// id), both before القال's row of 3, not written so; النُّور at its row 0 (806937) then its row 1 (807472), 2
// meanings each (the db's order); نُورٌ at its row 0 (807183: no meaning, no link, its 10 attestations, two of them
// its merged rows' ونُورٌ, which `GET /v1/words/{id}` gives). A word with no meaning but links: اكتتبه
// at اكْتَتَبَه (اسْتَمْلَاهُ; its 2 attestations, واكْتَتَبَه's merged in); with none of these: كثعاء at كَثْعَاءُ
// (1771)
#[tokio::test]
async fn b8_the_first_matched_word_is_the_one_the_search_opens() {
    let app = router(ready());
    let matched = |body: &Value, root: &str| item_in(body, "root", root)["matched_words"].as_array().unwrap().clone();
    let id_row_meanings =
        |w: &Value| (w["id"].as_str().unwrap().to_owned(), w["row"].as_u64().unwrap(), len(&w["meanings"]));
    let (_, body) = get(app.clone(), &lookup_uri("الكتاب")).await;
    let ws = matched(&body, "كتب");
    assert_eq!((ws[0]["form"].as_str(), id_row_meanings(&ws[0])), (Some("الكِتابُ"), (row_uuid(667_515), 0, 9)));
    assert!(ws[0]["meanings"].as_array().unwrap().iter().any(|b| b["head"] == "اسْمٌ لِمَا كُتب مَجْمُوعاً"), "{}", ws[0]);
    assert_eq!((ws[1]["form"].as_str(), id_row_meanings(&ws[1])), (Some("الكتاب"), (row_uuid(667_477), 0, 8)));
    let (_, body) = get(app.clone(), &lookup_uri("القال")).await;
    let ws = matched(&body, "قول");
    let qal = row_uuid(613_125);
    assert_eq!(qal, row_uuid(662_132), "one key, one UUID");
    assert_eq!((ws[0]["form"].as_str(), id_row_meanings(&ws[0])), (Some("القال"), (qal.clone(), 1, 3)));
    let none = ws.iter().find(|w| w["id"] == qal.as_str() && w["row"] == 0).unwrap();
    assert_eq!((none["form"].as_str(), len(&none["meanings"])), (Some("القال"), 0));
    let (_, body) = get(app.clone(), &lookup_uri("راح")).await;
    for (root, first) in [("روح", 314_031), ("ريح", 315_070)] {
        let ws = matched(&body, root);
        let most = ws.iter().map(|w| len(&w["meanings"])).max().unwrap();
        assert_eq!((ws[0]["form"].as_str(), id_row_meanings(&ws[0])), (Some("راحٌ"), (row_uuid(first), 0, most)));
        assert!(most > 0, "{root}");
    }
    let (_, body) = get(app.clone(), &lookup_uri("القالُ")).await;
    let ws = matched(&body, "قول");
    let first: Vec<(&str, (String, u64, usize))> =
        ws[..3].iter().map(|w| (w["form"].as_str().unwrap(), id_row_meanings(w))).collect();
    assert_eq!(
        first,
        [("القالُ", (row_uuid(662_136), 0, 2)), ("القالُ", (row_uuid(652_288), 0, 1)), ("القال", (qal, 1, 3))]
    );
    let (_, body) = get(app.clone(), &lookup_uri("النُّور")).await;
    let ws = matched(&body, "نور");
    let nur = row_uuid(806_937);
    assert_eq!(nur, row_uuid(807_472), "one key, one UUID");
    assert_eq!(ws[..2].iter().map(id_row_meanings).collect::<Vec<_>>(), [(nur.clone(), 0, 2), (nur, 1, 2)]);
    assert!(ws[..2].iter().all(|w| w["form"] == "النُّور"));
    // a word with no meaning: (the query, its root, its row, its form, its links, its attestations) as it opens
    for (q, root, id, form, links, pages) in [
        ("نُورٌ", "نور", 807_183, "نُورٌ", 0, 10),
        ("اكتتبه", "كتب", 667_463, "اكْتَتَبَه", 2, 2),
        ("كثعاء", "كثع", 1_771, "كَثْعَاءُ", 0, 0),
    ] {
        let (_, body) = get(app.clone(), &lookup_uri(q)).await;
        let w = &matched(&body, root)[0];
        assert_eq!((w["form"].as_str(), id_row_meanings(w)), (Some(form), (row_uuid(id), 0, 0)), "{q}");
        let (_, word) = get(app.clone(), &format!("/v1/words/{}", w["id"].as_str().unwrap())).await;
        let row = &word["rows"][0];
        assert_eq!((len(&row["links"]), len(&row["attestations"])), (links, pages), "{q}");
    }
}

// every matched word names a row of its item by (id, row), never by its form: a root's is
// the word of `GET /v1/items/{id}/words` with that id and row, its form and its count of meanings; any item's is
// `GET /v1/words/{id}`'s row `row`, its form and the very same meanings. And they come in the order the search opens
// them: with harakat the rows written exactly as typed first, then the most meanings first, equal counts in the db's
// order
#[tokio::test]
async fn b8_every_matched_word_is_a_row_of_its_item_in_the_order_the_search_opens_them() {
    let app = router(ready());
    let mut checked = 0;
    for q in [
        "كتب",
        "ك ت ب",
        "الكتاب",
        "كتاب",
        "كُتُبٌ",
        "كِتابُ",
        "القال",
        "والقال",
        "النُّور",
        "نُورٌ",
        "نور",
        "راح",
        "يَأْبُوه",
        "كثعاء",
        "إِذَا",
        "وَإِذَا",
        "إذا",
        "بصم",
    ] {
        let (_, body) = get(app.clone(), &lookup_uri(q)).await;
        let typed = body["query"].as_str().unwrap().to_owned();
        for item in body["items"].as_array().unwrap() {
            let (kind, display) = (item["kind"].as_str().unwrap(), item["display"].as_str().unwrap());
            let rows = rows_in_db_order(kind, display);
            let words = if kind == "root" { words_of(app.clone(), display).await.1 } else { Vec::new() };
            let mut order = Vec::new();
            for w in item["matched_words"].as_array().unwrap() {
                let (id, row) = (w["id"].as_str().unwrap(), w["row"].as_u64().unwrap());
                let (_, word) = get(app.clone(), &format!("/v1/words/{id}")).await;
                let shown = &word["rows"][usize::try_from(row).unwrap()];
                assert_eq!((&shown["form"], &shown["meanings"]), (&w["form"], &w["meanings"]), "{q}: {w}");
                assert_eq!(word["item"]["id"], item["id"], "{q}");
                if kind == "root" {
                    let listed = words.iter().find(|x| x["id"] == id && x["row"] == row).unwrap();
                    assert_eq!((&listed["form"], &listed["meanings"]), (&w["form"], &json!(len(&w["meanings"]))));
                }
                let at = rows.iter().position(|(i, r)| i == id && *r == row).unwrap();
                let exact = has_harakat(&typed) && w["form"] == typed.as_str();
                order.push((!exact, Reverse(len(&w["meanings"])), at));
                checked += 1;
            }
            assert!(order.windows(2).all(|p| p[0] < p[1]), "{q}, {display}: {order:?}");
        }
    }
    assert!(checked > 100, "{checked}");
}

// `named` says the query is the item's name typed bare, the item shown at its centre and no word
// opened: كتب, ك ت ب, نور, إذا (bare كتب finds كتب through its rows written so, `via` derivative: `via` cannot say
// it), and with a tatweel, which is no haraka: كـتب, ـكتب, كتبـ, نـور; typed with harakat, even the
// item's own letters, it is a word: نُورٌ, كَـتَبَ; a word of the item (الكتاب, راح) is not its name; an item opened by
// its UUID has no query
#[tokio::test]
async fn b8_named_says_the_query_is_the_items_name_typed_bare() {
    let app = router(ready());
    for (q, kind, display, named) in [
        ("كتب", "root", "كتب", true),
        ("ك ت ب", "root", "كتب", true),
        ("نور", "root", "نور", true),
        ("إذا", "particle", "إذا", true),
        ("كـتب", "root", "كتب", true),
        ("ـكتب", "root", "كتب", true),
        ("كتبـ", "root", "كتب", true),
        ("نـور", "root", "نور", true),
        ("نُورٌ", "root", "نور", false),
        ("كَـتَبَ", "root", "كتب", false),
        ("الكتاب", "root", "كتب", false),
        ("راح", "root", "روح", false),
    ] {
        let (_, body) = get(app.clone(), &lookup_uri(q)).await;
        assert_eq!(item_in(&body, kind, display)["named"], named, "{q}");
    }
    let (_, body) = get(app.clone(), &lookup_uri("كتب")).await;
    assert_eq!(item_in(&body, "root", "كتب")["via"], "derivative");
    let (_, item) = get(app, &format!("/v1/items/{}", keys::item_uuid(Some("root"), "كتب"))).await;
    assert_eq!(item["named"], false);
    // the fields `named` and `row` are in the OpenAPI description, each with what it says
    let spec = serde_json::to_value(sibawayh_api::openapi()).unwrap();
    for (schema, field) in [("Item", "named"), ("MatchedWord", "row")] {
        let doc = &spec["components"]["schemas"][schema]["properties"][field]["description"];
        assert!(doc.as_str().is_some_and(|d| !d.is_empty()), "{schema}.{field}: {doc}");
    }
}

// a noun or a particle with no meaning and no link gives its entries as its references: لا, its
// 22 entries in 9 books, each with its book, volume and page and opening its page; no meaning, no link, no word. The
// other nouns and particles, and the roots, give none: بصم, إذا, كتب
#[tokio::test]
async fn b6_a_particle_with_no_meaning_and_no_link_gives_its_entries() {
    let app = router(ready());
    let (_, body) = get(app.clone(), &lookup_uri("لا")).await;
    let la = item_in(&body, "particle", "لا");
    for field in ["root_meanings", "meanings", "links", "matched_words"] {
        assert_eq!(la[field], json!([]), "{field}");
    }
    assert_eq!((&la["has_words"], &la["counts"]), (&json!(false), &json!({"words": 0, "meanings": 0, "books": 9})));
    let entries = la["entries"].as_array().unwrap();
    assert_eq!(entries.len(), 22);
    for e in entries {
        assert!(e["volume"].is_string() && e["page"].is_string() && e["heading"].is_string(), "{e}");
        let uri = format!("/v1/books/{}/pages/{}", e["book"]["name"].as_str().unwrap(), e["page_id"]);
        let (status, page) = get(app.clone(), &uri).await;
        assert_eq!((status, &page["volume"], &page["page"]), (StatusCode::OK, &e["volume"], &e["page"]), "{e}");
    }
    for (q, kind, display) in [("بصم", "noun", "بصم"), ("إذا", "particle", "إذا"), ("كتب", "root", "كتب")]
    {
        let (_, body) = get(app.clone(), &lookup_uri(q)).await;
        assert_eq!(item_in(&body, kind, display)["entries"], json!([]), "{q}");
    }
}

// a particle found through a row of it: إِذَا gives إذا with its rows written so first among its
// matched words (12216, row 0, nine meanings; 12849, row 1, none: one key, one UUID), then the rows its search form
// matches; every matched word's meaning is a branch of the item's tree, by its very text
#[tokio::test]
async fn b6_a_particle_found_through_a_row_has_its_rows_meanings_in_its_tree() {
    let app = router(ready());
    let (_, body) = get(app.clone(), &lookup_uri("إِذَا")).await;
    let idha = item_in(&body, "particle", "إذا");
    assert_eq!(
        (&idha["named"], &idha["via"], &idha["exception"]),
        (&json!(false), &json!("word_roots"), &json!(false))
    );
    let ws = idha["matched_words"].as_array().unwrap();
    let written: Vec<(&str, u64, usize)> = ws
        .iter()
        .take_while(|w| w["form"] == "إِذَا")
        .map(|w| (w["id"].as_str().unwrap(), w["row"].as_u64().unwrap(), len(&w["meanings"])))
        .collect();
    let id = row_uuid(12_216);
    assert_eq!(id, row_uuid(12_849));
    assert_eq!(written, [(id.as_str(), 0, 9), (id.as_str(), 1, 0)]);
    assert!(ws.len() > written.len(), "the other rows its search form matches follow");
    let heads: BTreeSet<&str> =
        idha["meanings"].as_array().unwrap().iter().map(|b| b["head"].as_str().unwrap()).collect();
    let marked: Vec<&str> =
        ws.iter().flat_map(|w| w["meanings"].as_array().unwrap()).map(|b| b["head"].as_str().unwrap()).collect();
    assert!(!marked.is_empty() && marked.iter().all(|h| heads.contains(h)), "{marked:?}");
}

/// The UUID of the word written `form` among the words of the root `root`, as `/v1/items/{id}/words` gives it.
async fn word_id(app: Router, root: &str, form: &str) -> String {
    let (_, words) = words_of(app, root).await;
    let w = words.iter().find(|w| w["form"] == form).unwrap_or_else(|| panic!("no {form} under {root}"));
    w["id"].as_str().unwrap().to_string()
}

// by the word's UUID: اكْتَتَبَ under كتب, its meanings as branches and its synonyms أمْسَكَ (linked to none)
// and كَتَبَ (a word: its UUID opens it); the whole answer is a snapshot, byte-stable, with no row id (the only `id`s
// are UUIDs: the word's, its item's, and the targets')
#[tokio::test]
async fn c5_a_word_by_its_uuid_with_its_meanings_and_links() {
    let app = router(ready());
    let id = word_id(app.clone(), "كتب", "اكْتَتَبَ").await;
    let uri = format!("/v1/words/{id}");
    let (status, _, bytes) = send(app.clone(), Request::get(&uri).body(Body::empty()).unwrap()).await;
    assert_eq!(status, StatusCode::OK);
    let body: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(body["id"].as_str(), Some(id.as_str()));
    assert_eq!(body["item"]["display"], "كتب");
    let row = &body["rows"][0];
    assert_eq!((row["form"].as_str(), row["misprint"].as_bool()), (Some("اكْتَتَبَ"), Some(false)));
    assert!(row["meanings"][0]["head"].is_string() && row["meanings"][0]["weight"].is_u64());
    let links = row["links"].as_array().unwrap();
    let heads: Vec<(&str, &str)> =
        links.iter().map(|l| (l["kind"].as_str().unwrap(), l["head"].as_str().unwrap())).collect();
    assert_eq!(heads, [("synonym", "أمْسَكَ"), ("synonym", "كَتَبَ")]);
    assert!(links[0]["target"].is_null());
    assert_eq!(links[1]["target"]["kind"], "word");
    let target = links[1]["target"]["id"].as_str().unwrap();
    let (status, opened) = get(app.clone(), &format!("/v1/words/{target}")).await;
    assert_eq!((status, opened["rows"][0]["form"].as_str()), (StatusCode::OK, Some("كَتَبَ")));
    let mut keys = Vec::new();
    keys_of(&body, &mut keys);
    let targets = links.iter().filter(|l| !l["target"].is_null()).count();
    assert_eq!(keys.iter().filter(|k| *k == "id").count(), 2 + targets, "only UUIDs");
    let (_, _, again) = send(app, Request::get(&uri).body(Body::empty()).unwrap()).await;
    assert_eq!(bytes, again, "byte-stable");
    insta::assert_json_snapshot!("word_iktataba", body);
}

// each word of a root names its row by `row`, its index among the rows sharing its UUID, the same as
// `GET /v1/words/{id}`'s; so every word matches its row by (id, row), never by order: the same form, flags and count
// of meanings
#[tokio::test]
async fn c2_each_word_names_its_row_among_the_rows_sharing_its_uuid() {
    let app = router(ready());
    let mut shared = 0;
    for root in ["كتب", "قول", "روح", "فتح", "أبو", "حوج", "أثث"] {
        let (_, words) = words_of(app.clone(), root).await;
        let mut seen: BTreeMap<String, u64> = BTreeMap::new();
        for w in &words {
            let id = w["id"].as_str().unwrap().to_owned();
            let next = seen.entry(id.clone()).or_default();
            assert_eq!(w["row"], json!(*next), "{root} {w}: the rows of a UUID in order, from 0");
            *next += 1;
            let (_, word) = get(app.clone(), &format!("/v1/words/{id}")).await;
            let rows = word["rows"].as_array().unwrap();
            let row = rows.iter().find(|r| r["row"] == w["row"]).unwrap();
            for field in ["form", "misprint", "correct"] {
                assert_eq!(row[field], w[field], "{root} {w}");
            }
            assert_eq!(row["meanings"].as_array().unwrap().len(), w["meanings"].as_u64().unwrap() as usize, "{w}");
        }
        for (id, n) in seen {
            let (_, word) = get(app.clone(), &format!("/v1/words/{id}")).await;
            assert_eq!(word["rows"].as_array().unwrap().len() as u64, n, "{root}: every row of {id} is a word");
            shared += u64::from(n > 1);
        }
    }
    assert!(shared > 0, "some UUID is shared by rows");
}

// the two rows يَأْبُوه under أبو share a UUID; opening it gives both, each with its own meaning;
// a UUID no word has is 404, not a UUID 400; `/v1/items/{id}/words` keeps its shape
#[tokio::test]
async fn c2_a_uuid_shared_by_two_rows_opens_both() {
    let app = router(ready());
    let (_, words) = words_of(app.clone(), "أبو").await;
    let both: Vec<&Value> = words.iter().filter(|w| w["form"] == "يَأْبُوه").collect();
    assert_eq!(both.len(), 2);
    assert_eq!(both[0]["id"], both[1]["id"]);
    let mut fields: Vec<&String> = both[0].as_object().unwrap().keys().collect();
    fields.sort();
    assert_eq!(fields, ["attestations", "correct", "form", "id", "links", "meanings", "misprint", "row"]);
    assert_eq!((&both[0]["row"], &both[1]["row"]), (&json!(0), &json!(1)));
    let (status, body) = get(app.clone(), &format!("/v1/words/{}", both[0]["id"].as_str().unwrap())).await;
    assert_eq!(status, StatusCode::OK);
    let rows = body["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 2);
    for (row, head) in rows.iter().zip(["يَغْذوه ويُربِّيه", "يَغْذوه ويُرَبِّيه"]) {
        assert_eq!(row["form"], "يَأْبُوه");
        assert_eq!(row["meanings"][0]["head"], head);
    }
    let (status, body) = get(app.clone(), &format!("/v1/words/{}", Uuid::nil())).await;
    assert_eq!((status, body["error"].as_str()), (StatusCode::NOT_FOUND, Some("not_found")));
    let (status, body) = get(app, "/v1/words/x").await;
    assert_eq!((status, body["error"].as_str()), (StatusCode::BAD_REQUEST, Some("bad_request")));
}

// a reference opens its page: كتب's root meaning (Maqāyīs 5/158) with its quote's place, which slices
// the page's text to the quote; previous and next turn the book; a quote given in part, a place off the text, a
// page id that is not a number are 400; a book or a page books.db lacks is 404
#[tokio::test]
async fn d1_a_reference_opens_its_page_with_the_quote_in_place() {
    let app = router(ready());
    let (_, body) = get(app.clone(), &lookup_uri("كتب")).await;
    let q = &body["items"][0]["root_meanings"][0]["references"][0]["quote"];
    let (book, page_id) = (q["book"]["name"].as_str().unwrap(), q["page_id"].as_i64().unwrap());
    let place =
        format!("quote_page={}&start_b={}&end_page={}&end_b={}", q["page_id"], q["start_b"], q["end_page"], q["end_b"]);
    let uri = format!("/v1/books/{book}/pages/{page_id}?{place}");
    let (status, _, bytes) = send(app.clone(), Request::get(&uri).body(Body::empty()).unwrap()).await;
    assert_eq!(status, StatusCode::OK);
    let page: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!((page["volume"].as_str(), page["page"].as_str()), (q["volume"].as_str(), q["page"].as_str()));
    assert_eq!(page["book"]["name"], "maqayis");
    let text = page["text"].as_str().unwrap();
    let (s, e) = (page["highlight"]["start_b"].as_u64().unwrap(), page["highlight"]["end_b"].as_u64().unwrap());
    assert_eq!(Some(&text[s as usize..e as usize]), q["text"].as_str());
    let (_, _, again) = send(app.clone(), Request::get(&uri).body(Body::empty()).unwrap()).await;
    assert_eq!(bytes, again, "byte-stable");
    if let Some(next) = page["next"].as_i64() {
        let (status, n) = get(app.clone(), &format!("/v1/books/{book}/pages/{next}")).await;
        if status == StatusCode::OK {
            assert_eq!((n["prev"].as_i64(), n["highlight"].is_null()), (Some(page_id), true));
        }
    }
    for (uri, want) in [
        (format!("/v1/books/{book}/pages/{page_id}?quote_page={page_id}&start_b=0"), StatusCode::BAD_REQUEST),
        (
            format!("/v1/books/{book}/pages/{page_id}?quote_page={page_id}&start_b=1&end_page={page_id}&end_b=2"),
            StatusCode::BAD_REQUEST,
        ),
        (format!("/v1/books/{book}/pages/x"), StatusCode::BAD_REQUEST),
        (format!("/v1/books/{book}/pages/{page_id}?start_b=x"), StatusCode::BAD_REQUEST),
        (format!("/v1/books/nosuchbook/pages/{page_id}"), StatusCode::NOT_FOUND),
        (format!("/v1/books/{book}/pages/1"), StatusCode::NOT_FOUND),
    ] {
        let (status, body) = get(app.clone(), &uri).await;
        assert_eq!(status, want, "{uri}: {body}");
        assert!(body["error"].is_string() && body["message"].is_string(), "{uri}");
    }
}

/// `/v1/books/{book}/hits?q=<word>` and the rest of the query, the word percent-encoded.
fn hits_uri(book: &str, word: &str, rest: &str) -> String {
    format!("/v1/books/{book}/hits{}{rest}", &lookup_uri(word)["/v1/lookup".len()..])
}

// تحتاج is in no word of the lexicon: the lookup's stage two names its books, and each book's tab gives
// its hits, each with its context and its place on the page (the page's bytes there are the hit); a window of pages
// at a time; under 3 letters "too short"; the Lisān tab is a snapshot, byte-stable
#[tokio::test]
async fn d2_a_words_hits_by_book_through_the_api() {
    let app = router(ready());
    let (_, body) = get(app.clone(), &lookup_uri("تحتاج")).await;
    assert_eq!(body["stage"], "books");
    for b in body["books"].as_array().unwrap() {
        let name = b["book"].as_str().unwrap();
        let (status, w) = get(app.clone(), &hits_uri(name, "تحتاج", "&limit=100")).await;
        assert_eq!(status, StatusCode::OK, "{name}: {w}");
        assert_eq!((&w["pages"], &w["book"]["name"]), (&b["pages"], &b["book"]));
        let hits = w["hits"].as_array().unwrap();
        assert!(!hits.is_empty(), "{name}");
        for h in hits {
            let (_, p) = get(app.clone(), &format!("/v1/books/{name}/pages/{}", h["page_id"])).await;
            let text = p["text"].as_str().unwrap();
            let (s, e) =
                (h["span"]["start_b"].as_u64().unwrap() as usize, h["span"]["end_b"].as_u64().unwrap() as usize);
            assert_eq!(Some(&text[s..e]), h["text"].as_str());
            assert!(text[..s].ends_with(h["before"].as_str().unwrap()));
            assert!(text[e..].starts_with(h["after"].as_str().unwrap()));
        }
    }
    let uri = hits_uri("lisan", "تحتاج", "&offset=0&limit=2");
    let (status, _, bytes) = send(app.clone(), Request::get(&uri).body(Body::empty()).unwrap()).await;
    assert_eq!(status, StatusCode::OK);
    let w: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!((w["offset"].as_u64(), w["limit"].as_u64()), (Some(0), Some(2)));
    let (_, _, again) = send(app.clone(), Request::get(&uri).body(Body::empty()).unwrap()).await;
    assert_eq!(bytes, again, "byte-stable");
    insta::assert_json_snapshot!("hits_lisan_tahtaj", w);
    let (status, body) = get(app.clone(), &hits_uri("lisan", "تح", "")).await;
    assert_eq!((status, body["error"].as_str()), (StatusCode::BAD_REQUEST, Some("bad_request")));
    assert!(body["message"].as_str().unwrap().contains("too short"), "{body}");
    for (uri, want) in [
        (hits_uri("lisan", "تحتاج", "&limit=0"), StatusCode::BAD_REQUEST),
        (hits_uri("lisan", "تحتاج", "&limit=101"), StatusCode::BAD_REQUEST),
        (hits_uri("lisan", "تحتاج", "&offset=-1"), StatusCode::BAD_REQUEST),
        ("/v1/books/lisan/hits".to_string(), StatusCode::BAD_REQUEST),
        (hits_uri("nosuchbook", "تحتاج", ""), StatusCode::NOT_FOUND),
    ] {
        let (status, body) = get(app.clone(), &uri).await;
        assert_eq!(status, want, "{uri}: {body}");
    }
}

/// A state over the test db with user.db at `user` (a restart is another state over the same file).
fn ready_at(user: &Path) -> AppState {
    AppState::ready(UserDb::open(user).unwrap(), Lexicon::open_dir(&built().1).unwrap())
}

async fn post(app: Router, uri: &str, body: &Value) -> (StatusCode, Value) {
    let (status, _, b) = send(app, post_json(uri, body)).await;
    (status, serde_json::from_slice(&b).unwrap_or(Value::Null))
}

fn texts(v: &Value) -> Vec<(String, String)> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|t| (t["lang"].as_str().unwrap().into(), t["text"].as_str().unwrap().into()))
        .collect()
}

fn pairs(v: &[(&str, &str)]) -> Vec<(String, String)> {
    v.iter().map(|(a, b)| ((*a).into(), (*b).into())).collect()
}

// adding a translation to an item or a word is a POST, reading the node's is a GET; it is saved to
// user.db and read again after a restart; a UUID no node has, an empty text or a language that is not a code is
// refused; deleting is a POST
#[tokio::test]
async fn f1_translations_added_read_and_deleted_through_the_api() {
    let dir = tempfile::TempDir::new().unwrap();
    let user = dir.path().join("user.db");
    let app = router(ready_at(&user));
    let kitab = word_id(app.clone(), "كتب", "كِتاب").await;
    let ktb = keys::item_uuid(Some("root"), "كتب").to_string();
    let (status, added) =
        post(app.clone(), "/v1/translations", &json!({"target": kitab, "lang": "EN", "text": " a  book "})).await;
    assert_eq!(status, StatusCode::CREATED, "{added}");
    assert_eq!(
        added,
        json!({"target": kitab, "kind": "word", "label": "كِتاب", "lang": "en", "text": "a book", "found": true})
    );
    for (target, lang, text) in [(&kitab, "fr", "livre"), (&ktb, "en", "to write")] {
        let (status, _) =
            post(app.clone(), "/v1/translations", &json!({"target": target, "lang": lang, "text": text})).await;
        assert_eq!(status, StatusCode::CREATED);
    }
    assert_eq!(
        post(app.clone(), "/v1/translations", &json!({"target": ktb, "lang": "en", "text": "root"})).await.1["kind"],
        "item"
    );
    drop(app);
    let app = router(ready_at(&user));
    let (status, of_kitab) = get(app.clone(), &format!("/v1/translations?target={kitab}")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(texts(&of_kitab), pairs(&[("en", "a book"), ("fr", "livre")]));
    assert_eq!(
        texts(&get(app.clone(), &format!("/v1/translations?target={ktb}&lang=en")).await.1),
        pairs(&[("en", "to write"), ("en", "root")])
    );
    assert_eq!(get(app.clone(), "/v1/translations").await.1.as_array().unwrap().len(), 4);
    assert_eq!(get(app.clone(), "/v1/translations?lang=fr").await.1.as_array().unwrap().len(), 1);
    // refused
    let nobody = Uuid::nil();
    for (body, code) in [
        (json!({"target": nobody, "lang": "en", "text": "x"}), StatusCode::NOT_FOUND),
        (json!({"target": kitab, "lang": "en", "text": "  "}), StatusCode::BAD_REQUEST),
        (json!({"target": kitab, "lang": "e n", "text": "x"}), StatusCode::BAD_REQUEST),
        (json!({"target": "nope", "lang": "en", "text": "x"}), StatusCode::BAD_REQUEST),
        (json!({"target": kitab, "lang": "en"}), StatusCode::BAD_REQUEST),
        (json!({"target": kitab, "lang": "en", "text": "x", "id": 1}), StatusCode::BAD_REQUEST),
    ] {
        assert_eq!(post(app.clone(), "/v1/translations", &body).await.0, code, "{body}");
    }
    for bad in ["/v1/translations?target=nope", "/v1/translations?lang=e%20n"] {
        assert_eq!(get(app.clone(), bad).await.0, StatusCode::BAD_REQUEST, "{bad}");
    }
    // deleted by its text, as translations are compared
    let (status, gone) =
        post(app.clone(), "/v1/translations/delete", &json!({"target": kitab, "lang": "en", "text": "A Book"})).await;
    assert_eq!((status, gone["text"].as_str()), (StatusCode::OK, Some("a book")));
    let (status, e) =
        post(app.clone(), "/v1/translations/delete", &json!({"target": kitab, "lang": "en", "text": "a book"})).await;
    assert_eq!((status, e["error"].as_str()), (StatusCode::NOT_FOUND, Some("not_found")));
    assert_eq!(texts(&get(app, &format!("/v1/translations?target={kitab}")).await.1), pairs(&[("fr", "livre")]));
}

// "book" in English on كِتاب twice is refused, also as "Book" or " book "; "writing" too is accepted
#[tokio::test]
async fn f2_a_duplicate_translation_is_refused_a_variant_accepted() {
    let app = router(ready());
    let kitab = word_id(app.clone(), "كتب", "كِتاب").await;
    let add = |text: &str| json!({"target": kitab, "lang": "en", "text": text});
    assert_eq!(post(app.clone(), "/v1/translations", &add("book")).await.0, StatusCode::CREATED);
    for again in ["book", "Book", " book "] {
        let (status, e) = post(app.clone(), "/v1/translations", &add(again)).await;
        assert_eq!((status, e["error"].as_str()), (StatusCode::CONFLICT, Some("conflict")), "{again}");
    }
    assert_eq!(post(app.clone(), "/v1/translations", &add("writing")).await.0, StatusCode::CREATED);
    let (_, all) = get(app, &format!("/v1/translations?target={kitab}&lang=en")).await;
    assert_eq!(texts(&all), pairs(&[("en", "book"), ("en", "writing")]));
}

/// An export file of `translations` (target, lang, text) on the word كِتاب's UUID or another.
fn file(translations: &[(&str, &str, &str)]) -> Value {
    let ts: Vec<Value> = translations
        .iter()
        .map(|(target, lang, text)| json!({"target": target, "kind": "word", "label": "كِتاب", "lang": lang, "text": text}))
        .collect();
    json!({"format": "sibawayh-user-data", "version": 1, "translations": ts})
}

// a translation or a bookmark whose UUID the lexicon does not have (a new lexicon.db lost it) is kept and
// listed, `found` false, never deleted; it can still be deleted by the user
#[tokio::test]
async fn f3_a_translation_whose_uuid_is_not_found_is_listed_and_kept() {
    let app = router(ready());
    let kitab = word_id(app.clone(), "كتب", "كِتاب").await;
    let lost = Uuid::new_v5(&Uuid::NAMESPACE_URL, b"a word a new lexicon.db no longer has").to_string();
    let f = file(&[(&kitab, "en", "book"), (&lost, "en", "writing")]);
    let (status, report) = post(app.clone(), "/v1/import?translations=all", &f).await;
    assert_eq!((status, &report), (StatusCode::OK, &json!({"translations": {"added": 2, "skipped": 0}})));
    let (_, all) = get(app.clone(), "/v1/translations").await;
    let found: Vec<(&str, bool)> =
        all.as_array().unwrap().iter().map(|t| (t["text"].as_str().unwrap(), t["found"].as_bool().unwrap())).collect();
    let mut found = found;
    found.sort_unstable();
    assert_eq!(found, [("book", true), ("writing", false)]);
    let (_, of_lost) = get(app.clone(), &format!("/v1/translations?target={lost}")).await;
    assert_eq!(of_lost[0]["label"], "كِتاب", "named by its label");
    let bookmarks = json!({"format": "sibawayh-user-data", "version": 1,
        "bookmarks": [{"mark": {"kind": "word", "id": lost}, "label": "كِتاب", "at": "2026-01-01T00:00:00.000Z"}]});
    assert_eq!(
        post(app.clone(), "/v1/import?bookmarks=true", &bookmarks).await.1,
        json!({"bookmarks": {"added": 1, "skipped": 0}})
    );
    let (_, bs) = get(app.clone(), "/v1/bookmarks").await;
    assert_eq!((bs[0]["mark"]["id"].as_str(), bs[0]["found"].as_bool()), (Some(lost.as_str()), Some(false)));
    let (status, gone) =
        post(app.clone(), "/v1/translations/delete", &json!({"target": lost, "lang": "en", "text": "writing"})).await;
    assert_eq!((status, gone["found"].as_bool()), (StatusCode::OK, Some(false)));
}

// an export holds only the parts picked; importing translations into another user.db adds what is
// not there, skips what is, leaves its settings unchanged; picked, the settings are imported too; lexicon.db and
// books.db are unchanged
#[tokio::test]
async fn j1_export_and_import_whole_or_in_part_through_the_api() {
    let data = &built().1;
    let dbs = ["lexicon.db", "books.db"].map(|d| data.join(d));
    let before = dbs.clone().map(|d| sha256(&d));
    let from = router(ready());
    let kitab = word_id(from.clone(), "كتب", "كِتاب").await;
    for (lang, text) in [("en", "book"), ("en", "writing"), ("fr", "livre")] {
        post(from.clone(), "/v1/translations", &json!({"target": kitab, "lang": lang, "text": text})).await;
    }
    post(from.clone(), "/v1/bookmarks", &json!({"kind": "word", "id": kitab})).await;
    post(from.clone(), "/v1/history", &json!({"query": "كتب"})).await;
    post(from.clone(), "/v1/settings", &json!({"loopback": {"port": 28_470}})).await;
    // the reading theme, carried from the export to the import
    let theirs = json!({"language": "en", "font": "KacstNaskh", "font_size": 26, "theme": "reading", "view": "simple", "translation_language": "fr"});
    post(from.clone(), "/v1/settings", &json!({"interface": theirs})).await;

    let (status, en) = get(from.clone(), "/v1/export?translations=en").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(en.as_object().unwrap().keys().collect::<Vec<_>>(), ["format", "translations", "version"], "only that");
    assert_eq!(texts(&en["translations"]), pairs(&[("en", "book"), ("en", "writing")]));
    let (_, whole) = get(from.clone(), "/v1/export?translations=all&bookmarks=true&history=true&settings=true").await;
    assert_eq!(whole["settings"], json!({"interface": theirs}), "never the loopback's");
    assert_eq!((whole["bookmarks"].as_array().unwrap().len(), whole["history"][0]["query"].as_str()), (1, Some("كتب")));
    let (_, parts) = get(from.clone(), "/v1/export?bookmarks=true&settings=true").await;
    assert_eq!(parts.as_object().unwrap().keys().collect::<Vec<_>>(), ["bookmarks", "format", "settings", "version"]);

    // the whole file into another user.db, only its translations picked: its settings stay, nothing duplicated
    let to = router(ready());
    post(to.clone(), "/v1/translations", &json!({"target": kitab, "lang": "en", "text": "Book"})).await;
    let (_, settings) = get(to.clone(), "/v1/settings").await;
    let (status, report) = post(to.clone(), "/v1/import?translations=all", &whole).await;
    assert_eq!((status, report), (StatusCode::OK, json!({"translations": {"added": 2, "skipped": 1}})));
    assert_eq!(get(to.clone(), "/v1/settings").await.1, settings, "settings unchanged");
    assert_eq!(get(to.clone(), "/v1/bookmarks").await.1, json!([]));
    assert_eq!(get(to.clone(), "/v1/history").await.1, json!([]));
    let (_, again) = post(to.clone(), "/v1/import?translations=en,fr", &whole).await;
    assert_eq!(again, json!({"translations": {"added": 0, "skipped": 3}}));
    assert_eq!(get(to.clone(), "/v1/translations").await.1.as_array().unwrap().len(), 3);
    // the settings picked: imported, and in effect
    let (status, report) = post(to.clone(), "/v1/import?settings=true&history=true", &whole).await;
    assert_eq!(
        (status, report),
        (StatusCode::OK, json!({"history": {"added": 1, "skipped": 0}, "settings": {"added": 6, "skipped": 0}}))
    );
    let mut want = settings.clone();
    want["interface"] = theirs.clone();
    assert_eq!(get(to.clone(), "/v1/settings").await.1, want);
    // a file with some of the interface's settings sets only those; a value the settings do not take is
    // refused, nothing imported
    let some = json!({"format": "sibawayh-user-data", "version": 1, "settings": {"interface": {"theme": "light"}}});
    let (status, report) = post(to.clone(), "/v1/import?settings=true", &some).await;
    assert_eq!((status, report), (StatusCode::OK, json!({"settings": {"added": 1, "skipped": 0}})));
    want["interface"]["theme"] = json!("light");
    assert_eq!(get(to.clone(), "/v1/settings").await.1, want);
    for bad in [json!({"font_size": 99, "theme": "dark"}), json!({"font": "Arial"}), json!({"view": "expert"})] {
        let file = json!({"format": "sibawayh-user-data", "version": 1, "history": [], "settings": {"interface": bad}});
        let (status, e) = post(to.clone(), "/v1/import?settings=true&history=true", &file).await;
        assert_eq!((status, e["error"].as_str()), (StatusCode::BAD_REQUEST, Some("bad_request")), "{bad}");
    }
    assert_eq!(get(to.clone(), "/v1/settings").await.1, want, "nothing imported");
    assert_eq!(dbs.map(|d| sha256(&d)), before, "lexicon.db and books.db unchanged");
}

// the loopback server's setting is never exported nor imported: an export with the settings picked
// has no `loopback` key; an older file's `settings.loopback` (on, a port) is ignored, not counted, nothing listens,
// and its interface settings are still imported
#[tokio::test]
async fn j1_the_loopback_setting_is_never_exported_nor_imported() {
    let from = router(ready());
    post(from.clone(), "/v1/settings", &json!({"loopback": {"port": 28_471}})).await;
    let (status, file) = get(from, "/v1/export?settings=true").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(file["settings"].as_object().unwrap().keys().collect::<Vec<_>>(), ["interface"], "{file}");

    let state = ready();
    let app = router(state.clone());
    let (_, before) = get(app.clone(), "/v1/settings").await;
    let old = json!({"format": "sibawayh-user-data", "version": 1,
        "settings": {"loopback": {"enabled": true, "port": 28_472}, "interface": {"theme": "dark"}}});
    let (status, report) = post(app.clone(), "/v1/import?settings=true", &old).await;
    assert_eq!((status, report), (StatusCode::OK, json!({"settings": {"added": 1, "skipped": 0}})), "the theme only");
    assert_eq!(state.loopback().address().await, None, "nothing listens");
    let (_, after) = get(app, "/v1/settings").await;
    assert_eq!(after["loopback"], before["loopback"], "user.db's loopback unchanged");
    assert_eq!(after["interface"]["theme"], "dark", "the interface's still imported");
}

// nothing picked, a language that is not a code, a file that is not an export, or one with a translation that
// cannot be kept, is refused, and nothing is imported
#[tokio::test]
async fn j1_a_bad_pick_or_file_is_refused_and_imports_nothing() {
    let app = router(ready());
    let kitab = word_id(app.clone(), "كتب", "كِتاب").await;
    for uri in ["/v1/export", "/v1/export?translations=e%20n", "/v1/export?bookmarks=maybe"] {
        let (status, e) = get(app.clone(), uri).await;
        assert_eq!((status, e["error"].as_str()), (StatusCode::BAD_REQUEST, Some("bad_request")), "{uri}");
    }
    let good = file(&[(&kitab, "en", "book")]);
    let mut other = good.clone();
    other["format"] = json!("other");
    let mut later = good.clone();
    later["version"] = json!(2);
    let mut future = good.clone();
    future["history"] = json!([{"query": "قول", "at": "2999-01-01T00:00:00.000Z"}]);
    future["settings"] = json!({"loopback": {"enabled": true, "port": 8765}});
    for (uri, body) in [
        ("/v1/import", good.clone()),
        ("/v1/import?translations=all", other),
        ("/v1/import?translations=all", later),
        ("/v1/import?translations=all&history=true&settings=true", future),
        ("/v1/import?translations=all", file(&[(&kitab, "en", "book"), (&kitab, "en", " ")])),
        ("/v1/import?translations=all", json!({"format": "sibawayh-user-data"})),
    ] {
        let (status, e) = post(app.clone(), uri, &body).await;
        assert_eq!((status, e["error"].as_str()), (StatusCode::BAD_REQUEST, Some("bad_request")), "{uri} {body}");
    }
    assert_eq!(get(app.clone(), "/v1/translations").await.1, json!([]), "nothing imported");
    assert_eq!(get(app.clone(), "/v1/history").await.1, json!([]), "nothing imported");
    assert_eq!(get(app, "/v1/settings").await.1["loopback"]["enabled"], false);
}

// every lookup the app records goes into the history, kept across a restart, the latest first; a word,
// an item or a page is bookmarked, once, and its bookmark opens it; "clear history" empties the history and leaves
// the bookmarks, translations and settings
#[tokio::test]
async fn j2_history_and_bookmarks_through_the_api() {
    let dir = tempfile::TempDir::new().unwrap();
    let user = dir.path().join("user.db");
    let app = router(ready_at(&user));
    for q in ["كتب", " قول ", "كتب"] {
        let (status, h) = post(app.clone(), "/v1/history", &json!({"query": q})).await;
        assert_eq!((status, h["query"].as_str()), (StatusCode::OK, Some(q.trim())));
    }
    assert_eq!(post(app.clone(), "/v1/history", &json!({"query": " "})).await.0, StatusCode::BAD_REQUEST);
    let kitab = word_id(app.clone(), "كتب", "كِتاب").await;
    let ktb = keys::item_uuid(Some("root"), "كتب").to_string();
    let page = json!({"kind": "page", "book": "lisan", "page": 1_444_746});
    // a page's bookmark carries its book, printed volume and page, as books.db has them; a node's carries none
    let (_, shown) = get(app.clone(), "/v1/books/lisan/pages/1444746").await;
    let place = json!({"book": shown["book"], "volume": shown["volume"], "page": shown["page"]});
    assert!(shown["book"]["title"].as_str().is_some_and(|t| !t.is_empty()), "{shown}");
    for mark in [json!({"kind": "item", "id": ktb}), page.clone(), json!({"kind": "word", "id": kitab})] {
        let (status, b) = post(app.clone(), "/v1/bookmarks", &mark).await;
        assert_eq!((status, &b["mark"], b["found"].as_bool()), (StatusCode::CREATED, &mark, Some(true)));
        let want = if mark == page { &place } else { &Value::Null };
        assert_eq!(&b["place"], want, "{mark}");
    }
    let refused = [
        (json!({"kind": "word", "id": kitab}), StatusCode::CONFLICT),
        (json!({"kind": "item", "id": kitab}), StatusCode::NOT_FOUND),
        (json!({"kind": "word", "id": Uuid::nil()}), StatusCode::NOT_FOUND),
        (json!({"kind": "page", "book": "lisan", "page": 1}), StatusCode::NOT_FOUND),
        (json!({"kind": "page", "book": "nosuch", "page": 1_444_746}), StatusCode::NOT_FOUND),
        (json!({"kind": "page", "book": "lisan"}), StatusCode::BAD_REQUEST),
        (json!({"kind": "root", "id": ktb}), StatusCode::BAD_REQUEST),
    ];
    for (mark, code) in refused {
        assert_eq!(post(app.clone(), "/v1/bookmarks", &mark).await.0, code, "{mark}");
    }
    post(app.clone(), "/v1/translations", &json!({"target": kitab, "lang": "en", "text": "book"})).await;
    post(app.clone(), "/v1/settings", &json!({"loopback": {"port": 28_471}})).await;
    drop(app);
    let app = router(ready_at(&user));
    let (_, h) = get(app.clone(), "/v1/history").await;
    let queries: Vec<&str> = h.as_array().unwrap().iter().map(|h| h["query"].as_str().unwrap()).collect();
    assert_eq!(queries, ["كتب", "قول"]);
    // picking one looks it up again
    assert_eq!(get(app.clone(), &lookup_uri(queries[0])).await.1["stage"], "lexicon");
    let (_, bs) = get(app.clone(), "/v1/bookmarks").await;
    let marks: Vec<&Value> = bs.as_array().unwrap().iter().map(|b| &b["mark"]).collect();
    assert_eq!(marks, [&json!({"kind": "word", "id": kitab}), &page, &json!({"kind": "item", "id": ktb})]);
    assert_eq!((bs[0]["label"].as_str(), bs[1]["label"].as_str()), (Some("كِتاب"), None));
    assert_eq!((&bs[0]["place"], &bs[1]["place"], &bs[2]["place"]), (&Value::Null, &place, &Value::Null));
    // each bookmark opens its word, page or item
    assert_eq!(get(app.clone(), &format!("/v1/words/{kitab}")).await.0, StatusCode::OK);
    assert_eq!(get(app.clone(), "/v1/books/lisan/pages/1444746").await.0, StatusCode::OK);
    assert_eq!(get(app.clone(), &format!("/v1/items/{ktb}")).await.0, StatusCode::OK);
    // clear history: only the history
    assert_eq!(post(app.clone(), "/v1/history/clear", &json!({"all": true})).await.0, StatusCode::BAD_REQUEST);
    assert_eq!(post(app.clone(), "/v1/history/clear", &json!({})).await, (StatusCode::OK, json!({"cleared": 2})));
    assert_eq!(get(app.clone(), "/v1/history").await.1, json!([]));
    assert_eq!(get(app.clone(), "/v1/bookmarks").await.1.as_array().unwrap().len(), 3);
    assert_eq!(get(app.clone(), "/v1/translations").await.1.as_array().unwrap().len(), 1);
    assert_eq!(get(app.clone(), "/v1/settings").await.1["loopback"]["port"], 28_471);
    // a bookmark deleted by its mark
    let (status, gone) = post(app.clone(), "/v1/bookmarks/delete", &page).await;
    assert_eq!((status, &gone["mark"], &gone["place"]), (StatusCode::OK, &page, &place));
    assert_eq!(post(app.clone(), "/v1/bookmarks/delete", &page).await.0, StatusCode::NOT_FOUND);
    assert_eq!(get(app, "/v1/bookmarks").await.1.as_array().unwrap().len(), 2);
}

// a page is kept by its book and books.db's `page_id`, never by its volume and page, which repeat within a
// book: الصحاح's two pages printed 1/308 are two bookmarks, each opening its own page, and deleting one leaves the
// other; the history holds lookups, no page
#[tokio::test]
async fn j2_a_page_is_kept_by_its_book_and_page_id() {
    let dir = tempfile::TempDir::new().unwrap();
    let app = router(ready_at(&dir.path().join("user.db")));
    let marks = [5_661_092, 5_661_093].map(|page| json!({"kind": "page", "book": "sihah", "page": page}));
    for mark in &marks {
        let (status, b) = post(app.clone(), "/v1/bookmarks", mark).await;
        assert_eq!((status, &b["mark"]), (StatusCode::CREATED, mark));
        assert_eq!((b["place"]["volume"].as_str(), b["place"]["page"].as_str()), (Some("1"), Some("308")));
        let (_, page) = get(app.clone(), &format!("/v1/books/sihah/pages/{}", mark["page"])).await;
        assert_eq!(page["page_id"], mark["page"]);
    }
    let listed = |bs: Value| -> Vec<Value> { bs.as_array().unwrap().iter().map(|b| b["mark"].clone()).collect() };
    assert_eq!(listed(get(app.clone(), "/v1/bookmarks").await.1), [marks[1].clone(), marks[0].clone()]);
    assert_eq!(post(app.clone(), "/v1/bookmarks/delete", &marks[0]).await.0, StatusCode::OK);
    assert_eq!(listed(get(app.clone(), "/v1/bookmarks").await.1), [marks[1].clone()]);
    post(app.clone(), "/v1/history", &json!({"query": "كتب"})).await;
    let (_, h) = get(app.clone(), "/v1/history").await;
    let fields: Vec<&String> = h[0].as_object().unwrap().keys().collect();
    assert_eq!(fields, ["at", "query"]);
    // every book of books.db: a page of one the lexicon does not cite (a gharib book of the library) too
    let zajjaj = json!({"kind": "page", "book": "zajjaj-maani", "page": 842_178});
    let (status, b) = post(app, "/v1/bookmarks", &zajjaj).await;
    assert_eq!(
        (status, &b["place"]["book"]["author"], &b["place"]["volume"], &b["place"]["page"], &b["found"]),
        (StatusCode::CREATED, &json!("الزجاج"), &json!("1"), &json!("381"), &json!(true))
    );
}

// the user's lists wait for the lexicon like the lexicon's routes: while the first-run build runs, a 503, and
// nothing is deleted; the history, the export and the import need only user.db
#[tokio::test]
async fn j2_while_building_lists_wait_and_user_data_alone_works() {
    let app = router(AppState::new(UserDb::open_in_memory().unwrap()));
    for uri in ["/v1/translations", "/v1/bookmarks"] {
        assert_eq!(get(app.clone(), uri).await.0, StatusCode::SERVICE_UNAVAILABLE, "{uri}");
    }
    let mark = json!({"kind": "page", "book": "lisan", "page": 1});
    assert_eq!(post(app.clone(), "/v1/bookmarks/delete", &mark).await.0, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(post(app.clone(), "/v1/history", &json!({"query": "كتب"})).await.0, StatusCode::OK);
    assert_eq!(get(app.clone(), "/v1/export?history=true").await.1["history"][0]["query"], "كتب");
}

// an imported translation or bookmark whose kind the lexicon contradicts (a root's UUID as a
// word) is refused, nothing imported; one whose UUID the lexicon does not have keeps the file's kind
#[tokio::test]
async fn j1_an_import_the_lexicon_contradicts_is_refused() {
    let app = router(ready());
    let ktb = keys::item_uuid(Some("root"), "كتب").to_string();
    let as_word = json!({"format": "sibawayh-user-data", "version": 1,
        "translations": [{"target": ktb, "kind": "word", "label": "fake", "lang": "en", "text": "to write"}]});
    let (status, e) = post(app.clone(), "/v1/import?translations=all", &as_word).await;
    assert_eq!((status, e["error"].as_str()), (StatusCode::BAD_REQUEST, Some("bad_request")), "{e}");
    let mark = json!({"format": "sibawayh-user-data", "version": 1,
        "bookmarks": [{"mark": {"kind": "word", "id": ktb}, "label": "كتب", "at": "2026-11-24T10:00:00.000Z"}]});
    assert_eq!(post(app.clone(), "/v1/import?bookmarks=true", &mark).await.0, StatusCode::BAD_REQUEST);
    assert_eq!(get(app.clone(), "/v1/translations").await.1, json!([]));
    assert_eq!(get(app.clone(), "/v1/bookmarks").await.1, json!([]));
    let as_item = json!({"format": "sibawayh-user-data", "version": 1,
        "translations": [{"target": ktb, "kind": "item", "label": "كتب", "lang": "en", "text": "to write"}]});
    assert_eq!(
        post(app, "/v1/import?translations=all", &as_item).await.1,
        json!({"translations": {"added": 1, "skipped": 0}})
    );
}

/// GETs `uri`, its status and its bytes.
async fn get_bytes(app: Router, uri: &str) -> (StatusCode, Vec<u8>) {
    let (status, _, bytes) = send(app, Request::get(uri).body(Body::empty()).unwrap()).await;
    (status, bytes)
}

/// A reader's session on `app`: calls to the lexicon and the books (searches, branches opened, a page, a book's tab,
/// a UUID no longer found), with calls to user.db and to the app between them that the trail does not keep. Gives
/// each lexicon and books call with the bytes it answered, in order.
async fn session(app: Router) -> Vec<(String, Vec<u8>)> {
    // what the reader clicks on, found on another app (its own trail)
    let other = router(ready());
    let ktb = keys::item_uuid(Some("root"), "كتب");
    let kitab = word_id(other.clone(), "كتب", "كِتاب").await;
    let (_, body) = get(other, &lookup_uri("كتب")).await;
    let q = &body["items"][0]["root_meanings"][0]["references"][0]["quote"];
    let page = format!(
        "/v1/books/{}/pages/{}?quote_page={}&start_b={}&end_page={}&end_b={}",
        q["book"]["name"].as_str().unwrap(),
        q["page_id"],
        q["page_id"],
        q["start_b"],
        q["end_page"],
        q["end_b"]
    );
    let reads = [
        lookup_uri("كتب"),
        format!("/v1/items/{ktb}/words"),
        format!("/v1/words/{kitab}"),
        page,
        lookup_uri("تحتاج"),
        hits_uri("lisan", "تحتاج", ""),
        format!("/v1/items/{}", Uuid::from_u128(7)),
    ];
    let mut seen = Vec::new();
    for (i, uri) in reads.into_iter().enumerate() {
        seen.push((uri.clone(), get_bytes(app.clone(), &uri).await.1));
        if i == 2 {
            let note = json!({"target": kitab, "lang": "en", "text": "a private note"});
            assert_eq!(post(app.clone(), "/v1/translations", &note).await.0, StatusCode::CREATED);
            assert!(post(app.clone(), "/v1/history", &json!({"query": "سرّي"})).await.0.is_success());
            post(app.clone(), "/v1/bookmarks", &json!({"kind": "word", "id": kitab})).await;
            for uri in [
                "/v1/translations",
                "/v1/history",
                "/v1/bookmarks",
                "/v1/settings",
                "/v1/status",
                "/v1/export?history=true",
            ] {
                assert_eq!(get_bytes(app.clone(), uri).await.0, StatusCode::OK, "{uri}");
            }
        }
    }
    seen
}

// the trail holds the last calls to the lexicon and the books in order, with the app's version and the dbs'
// sha256s (data/SOURCE.md's, here the test db's), and nothing from user.db; it keeps the last TRAIL_LEN calls; while
// the data is being built it names no db and keeps no call that answered 503
#[tokio::test]
async fn h1_the_trail_holds_the_last_calls_the_version_and_the_dbs() {
    let app = router(ready());
    let ktb = keys::item_uuid(Some("root"), "كتب");
    let (status, empty) = get(app.clone(), "/v1/trail").await;
    assert_eq!((status, &empty["calls"]), (StatusCode::OK, &json!([])));
    let seen = session(app.clone()).await;
    let (_, trail) = get(app.clone(), "/v1/trail").await;
    let calls: Vec<&str> = seen.iter().map(|(uri, _)| uri.as_str()).collect();
    assert_eq!(trail["calls"], json!(calls));
    assert_eq!(trail["version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(
        trail["dbs"],
        json!([
            {"name": "lexicon.db", "sha256": sha256(&testdata().join("lexicon.db"))},
            {"name": "books.db", "sha256": sha256(&testdata().join("books.db"))},
        ])
    );
    let text = trail.to_string();
    for private in ["a private note", "سرّي", "/v1/translations", "/v1/history", "/v1/bookmarks", "/v1/settings"] {
        assert!(!text.contains(private), "{private} in the trail");
    }
    for n in 0..TRAIL_LEN + 5 {
        get(app.clone(), &format!("/v1/items/{}", Uuid::from_u128(n as u128))).await;
    }
    let (_, full) = get(app.clone(), "/v1/trail").await;
    let calls = full["calls"].as_array().unwrap();
    assert_eq!(calls.len(), TRAIL_LEN);
    assert_eq!(calls[0], format!("/v1/items/{}", Uuid::from_u128(5)), "the oldest dropped");
    assert_eq!(calls[TRAIL_LEN - 1], format!("/v1/items/{}", Uuid::from_u128(TRAIL_LEN as u128 + 4)));

    // through the app's custom scheme, the call is kept as its path and query
    let req = http::Request::get(format!("sibawayh://localhost/v1/items/{ktb}?x=1")).body(Vec::new()).unwrap();
    sibawayh_api::dispatch(Some(app.clone()), req).await;
    let (_, last) = get(app, "/v1/trail").await;
    assert_eq!(last["calls"][TRAIL_LEN - 1], format!("/v1/items/{ktb}?x=1"));

    let building = router(AppState::new(UserDb::open_in_memory().unwrap()));
    assert_eq!(get(building.clone(), &lookup_uri("كتب")).await.0, StatusCode::SERVICE_UNAVAILABLE);
    let (_, trail) = get(building, "/v1/trail").await;
    assert_eq!((&trail["dbs"], &trail["calls"]), (&json!([]), &json!([])));
}

// the maintainer replays a trail on an app of the same release (the same dbs, another user.db): each call
// answers the same bytes as the user saw
#[tokio::test]
async fn h2_replaying_a_trail_gives_the_same_responses_byte_for_byte() {
    let app = router(ready());
    let seen = session(app.clone()).await;
    let (_, trail) = get(app, "/v1/trail").await;
    let maintainer = router(ready());
    let calls = trail["calls"].as_array().unwrap();
    assert_eq!(calls.len(), seen.len());
    for (call, (uri, bytes)) in calls.iter().zip(&seen) {
        let call = call.as_str().unwrap();
        assert_eq!(call, uri);
        let (_, replayed) = get_bytes(maintainer.clone(), call).await;
        assert!(replayed == *bytes, "{call}: the replay differs");
    }
}

// the preferred translation language is a setting, none by default, kept across a restart; one
// call says which of the nodes shown are translated in it; the lexicon's responses stay the same, byte for byte,
// whatever the user's translations and settings
#[tokio::test]
async fn f4_the_nodes_translated_in_the_preferred_language() {
    let dir = tempfile::TempDir::new().unwrap();
    let user = dir.path().join("user.db");
    let app = router(ready_at(&user));
    let kitab = word_id(app.clone(), "كتب", "كِتاب").await;
    let ktb = keys::item_uuid(Some("root"), "كتب").to_string();
    let item_uri = format!("/v1/items/{ktb}");
    let (_, _, before) = send(app.clone(), Request::get(&item_uri).body(Body::empty()).unwrap()).await;
    let shown = json!({"ids": [ktb, kitab, Uuid::nil()]});
    let none = json!({"lang": "", "translated": []});
    assert_eq!(post(app.clone(), "/v1/translations/translated", &shown).await, (StatusCode::OK, none.clone()));
    for (target, lang, text) in [(&kitab, "en", "book"), (&kitab, "en", "writing"), (&ktb, "fr", "écrire")] {
        let t = json!({"target": target, "lang": lang, "text": text});
        assert_eq!(post(app.clone(), "/v1/translations", &t).await.0, StatusCode::CREATED);
    }
    assert_eq!(post(app.clone(), "/v1/translations/translated", &shown).await.1, none, "no language set");
    let (status, set) = post(app.clone(), "/v1/settings", &json!({"interface": {"translation_language": "EN"}})).await;
    assert_eq!((status, &set["interface"]["translation_language"]), (StatusCode::OK, &json!("en")));
    let want = json!({"lang": "en", "translated": [kitab]});
    assert_eq!(post(app.clone(), "/v1/translations/translated", &shown).await, (StatusCode::OK, want.clone()));
    assert_eq!(post(app.clone(), "/v1/translations/translated", &json!({"ids": []})).await.1["translated"], json!([]));
    let (_, _, after) = send(app.clone(), Request::get(&item_uri).body(Body::empty()).unwrap()).await;
    assert_eq!(before, after, "the item's response does not depend on user.db");
    let refused = [
        (json!({"interface": {"translation_language": "e n"}}), StatusCode::BAD_REQUEST),
        (json!({"interface": {"translation_language": 1}}), StatusCode::BAD_REQUEST),
    ];
    for (change, code) in refused {
        assert_eq!(post(app.clone(), "/v1/settings", &change).await.0, code, "{change}");
    }
    for bad in [json!({"ids": ["x"]}), json!({"ids": [ktb], "lang": "fr"}), json!({}), json!([ktb])] {
        assert_eq!(post(app.clone(), "/v1/translations/translated", &bad).await.0, StatusCode::BAD_REQUEST, "{bad}");
    }
    let plain = Request::post("/v1/translations/translated").body(Body::from(shown.to_string())).unwrap();
    assert_eq!(send(app.clone(), plain).await.0, StatusCode::UNSUPPORTED_MEDIA_TYPE);
    drop(app);
    let app = router(ready_at(&user));
    assert_eq!(post(app.clone(), "/v1/translations/translated", &shown).await.1, want, "kept across a restart");
    let (_, cleared) = post(app.clone(), "/v1/settings", &json!({"interface": {"translation_language": ""}})).await;
    assert_eq!(cleared["interface"]["translation_language"], "");
    assert_eq!(post(app.clone(), "/v1/translations/translated", &shown).await.1, none, "cleared");
    // several translated: in the UUIDs' order, whatever the order asked (byte-stable JSON)
    post(app.clone(), "/v1/settings", &json!({"interface": {"translation_language": "en"}})).await;
    post(app.clone(), "/v1/translations", &json!({"target": ktb, "lang": "en", "text": "to write"})).await;
    let mut sorted = vec![kitab.clone(), ktb.clone()];
    sorted.sort();
    for asked in [json!({"ids": [ktb, kitab]}), json!({"ids": [kitab, Uuid::nil(), ktb, kitab]})] {
        let (_, got) = post(app.clone(), "/v1/translations/translated", &asked).await;
        assert_eq!(got, json!({"lang": "en", "translated": sorted}), "{asked}");
    }
}

// the library lists books.db's 38 books, the lexicon's 27 marked, each with its first page, which opens and
// has no previous page (a gharib book's too)
#[tokio::test]
async fn library_lists_the_books_at_their_first_page() {
    let app = router(ready());
    let (status, body) = get(app.clone(), "/v1/books").await;
    assert_eq!(status, StatusCode::OK);
    let books = body.as_array().unwrap();
    assert_eq!(books.len(), 38);
    assert_eq!(books.iter().filter(|b| b["lexicon"] == true).count(), 27);
    let gharib = books.iter().find(|b| b["lexicon"] == false && b["first_page"].is_i64()).unwrap();
    assert_eq!(gharib["kind"], "quran-hadith");
    for b in [&books[0], gharib] {
        let first = b["first_page"].as_i64().unwrap();
        let uri = format!("/v1/books/{}/pages/{first}", b["book"]["name"].as_str().unwrap());
        let (status, p) = get(app.clone(), &uri).await;
        assert_eq!((status, p["prev"].is_null(), &p["book"]), (StatusCode::OK, true, &b["book"]), "{uri}");
    }
}

// each book of the library gives its author's year of death as books.db holds it; the field is in
// the OpenAPI description, an integer or null
#[tokio::test]
async fn d5_each_book_gives_its_authors_year_of_death() {
    let (status, body) = get(router(ready()), "/v1/books").await;
    assert_eq!(status, StatusCode::OK);
    years_of_death_as_stored(&body, &testdata().join("books.db"));
    let spec = serde_json::to_value(sibawayh_api::openapi()).unwrap();
    let death = &spec["components"]["schemas"]["LibraryBook"]["properties"]["death"];
    assert!(death["description"].as_str().is_some_and(|d| d.contains("year of death")), "{death}");
    assert_eq!(death["type"], json!(["integer", "null"]), "{death}");
}

// on the full data (the real dbs in ../../data; skipped with a message when they are absent)
#[tokio::test]
#[ignore = "full-data suite"]
async fn d5_full_data_each_book_gives_its_authors_year_of_death() {
    let data = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
    if !data.join("books.db").exists() {
        eprintln!("skipped: no {}/books.db", data.display());
        return;
    }
    let state = AppState::ready(UserDb::open_in_memory().unwrap(), Lexicon::open_dir(&data).unwrap());
    let (status, body) = get(router(state), "/v1/books").await;
    assert_eq!(status, StatusCode::OK);
    years_of_death_as_stored(&body, &data.join("books.db"));
}

/// `GET /v1/books`'s `body` gives each book's `death` as `books_db` holds it (`books.death`): books.db's integer, or
/// null, never left out; 37 of the 38 books have one (for example العين 170, لسان العرب 711;
/// تجديد الصحاح, by modern authors, none).
fn years_of_death_as_stored(body: &Value, books_db: &Path) {
    let db = rusqlite::Connection::open_with_flags(
        format!("file:{}?mode=ro&immutable=1", books_db.display()),
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_URI,
    )
    .unwrap();
    let stored: Vec<(String, Option<i64>)> = db
        .prepare("SELECT name, death FROM books ORDER BY id")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    let books = body.as_array().unwrap();
    for b in books {
        assert!(b["death"].is_i64() || b.get("death") == Some(&Value::Null), "{b}");
    }
    let served: Vec<(String, Option<i64>)> =
        books.iter().map(|b| (b["book"]["name"].as_str().unwrap().to_owned(), b["death"].as_i64())).collect();
    assert_eq!(served, stored);
    assert_eq!((served.len(), served.iter().filter(|(_, d)| d.is_some()).count()), (38, 37));
    let death = |name: &str| served.iter().find(|(n, _)| n == name).map(|(_, d)| *d);
    assert_eq!((death("ayn"), death("lisan"), death("tajdid")), (Some(Some(170)), Some(Some(711)), Some(None)));
}

// a word with no meaning opens to the pages where the db finds it (`attestations`, as stored):
// كتب's words count theirs, and each of اكْتَتَبَه's opens its page with its form at its place
#[tokio::test]
async fn c1_a_word_with_no_meaning_opens_to_its_attestations() {
    let app = router(ready());
    let (_, words) = words_of(app.clone(), "كتب").await;
    let w = words.iter().find(|w| w["form"] == "اكْتَتَبَه").unwrap();
    assert_eq!(w["meanings"], 0);
    let (_, word) = get(app.clone(), &format!("/v1/words/{}", w["id"].as_str().unwrap())).await;
    let atts = word["rows"][0]["attestations"].as_array().unwrap();
    assert_eq!(w["attestations"].as_u64(), Some(atts.len() as u64));
    assert!(!atts.is_empty());
    for a in atts {
        let uri = format!("/v1/books/{}/pages/{}", a["book"]["name"].as_str().unwrap(), a["page_id"]);
        let (status, p) = get(app.clone(), &uri).await;
        assert_eq!(status, StatusCode::OK, "{uri}");
        assert_eq!((&p["volume"], &p["page"]), (&a["volume"], &a["page"]));
        let (s, e) = (a["span"]["start_b"].as_u64().unwrap() as usize, a["span"]["end_b"].as_u64().unwrap() as usize);
        assert_eq!(p["text"].as_str().unwrap().get(s..e), a["form"].as_str());
    }
}
