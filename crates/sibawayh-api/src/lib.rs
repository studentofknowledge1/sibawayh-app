//! Sibawayh's `/v1` API: axum routes over the dbs, described by OpenAPI (utoipa) with a Swagger page at
//! `/docs` whose assets are in the binary. The app serves it in memory through its custom URI scheme ([`dispatch`]),
//! and on 127.0.0.1 when the user turns that on ([`LoopbackServer`], behind [`guard::guarded`]).
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

mod error;
pub mod guard;
mod loopback;
pub mod routes;
mod state;

use axum::body::Body;
use axum::extract::DefaultBodyLimit;
use axum::http::{Method, Uri};
use axum::middleware;
use axum::Router;
use http_body_util::BodyExt;
use tower::ServiceExt;
use utoipa::OpenApi;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;
use utoipa_swagger_ui::{Config, SwaggerUi};

pub use error::{ApiError, ErrorBody};
pub use loopback::LoopbackServer;
pub use state::{AppState, Data, TRAIL_LEN};

/// Where the OpenAPI description is served.
pub const OPENAPI_PATH: &str = "/v1/openapi.json";
/// Where the Swagger page is.
pub const DOCS_PATH: &str = "/docs";
/// The largest request body: an import file of a dictionary builder's translations (axum's default is 2 MB).
pub const MAX_BODY: usize = 64 * 1024 * 1024;

#[derive(OpenApi)]
#[openapi(
    info(
        title = "Sibawayh",
        description = "The API of the Sibawayh app: the lexicon and the books read-only (GET), the user's own data \
                       (POST, user.db). Ids are UUIDs (v5 of the content keys), never row numbers. On 127.0.0.1 a \
                       request must carry `Host: 127.0.0.1:<port>` or `localhost:<port>`, and a write \
                       `Content-Type: application/json`."
    ),
    tags(
        (name = "app", description = "The app and its data"),
        (name = "lexicon", description = "The lexicon, read-only"),
        (name = "books", description = "The books' pages, read-only"),
        (name = "settings", description = "The user's settings, in user.db"),
        (name = "translations", description = "The user's translations of items and words, in user.db"),
        (name = "history", description = "The user's history of lookups and bookmarks, in user.db"),
        (name = "user data", description = "Export and import of user.db, whole or in part"),
    )
)]
struct ApiDoc;

/// Every route; with `trail`, the calls to the lexicon and the books are kept in its trail.
fn api(trail: Option<&AppState>) -> OpenApiRouter<AppState> {
    let reads = OpenApiRouter::new()
        .routes(routes!(routes::items::get))
        .routes(routes!(routes::items::words))
        .routes(routes!(routes::words::get))
        .routes(routes!(routes::books::library))
        .routes(routes!(routes::books::page))
        .routes(routes!(routes::books::hits))
        .routes(routes!(routes::lookup::get));
    let reads = match trail {
        Some(state) => reads.route_layer(middleware::from_fn_with_state(state.clone(), routes::trail::record)),
        None => reads,
    };
    OpenApiRouter::with_openapi(ApiDoc::openapi())
        .merge(reads)
        .routes(routes!(routes::status::get))
        .routes(routes!(routes::trail::get))
        .routes(routes!(routes::settings::get, routes::settings::post))
        .routes(routes!(routes::translations::list, routes::translations::add))
        .routes(routes!(routes::translations::delete))
        .routes(routes!(routes::translations::translated))
        .routes(routes!(routes::history::list, routes::history::add))
        .routes(routes!(routes::history::clear))
        .routes(routes!(routes::bookmarks::list, routes::bookmarks::add))
        .routes(routes!(routes::bookmarks::delete))
        .routes(routes!(routes::transfer::export))
        .routes(routes!(routes::transfer::import))
}

/// The OpenAPI description of every route.
pub fn openapi() -> utoipa::openapi::OpenApi {
    api(None).into_openapi()
}

/// The whole API: the `/v1` routes, the OpenAPI description and the Swagger page, with no guard (in memory, the
/// app's own webview); the loopback server puts the guards around it.
pub fn router(state: AppState) -> Router {
    let (api, spec) = api(Some(&state)).split_for_parts();
    // the validator badge would call validator.swagger.io: the page makes no network call
    let docs = SwaggerUi::new(DOCS_PATH).url(OPENAPI_PATH, spec).config(Config::default().validator_url("none"));
    // every failure has the one error body, an unknown route or a wrong method too
    api.with_state(state)
        .merge(docs)
        .fallback(no_route)
        .method_not_allowed_fallback(wrong_method)
        .layer(DefaultBodyLimit::max(MAX_BODY))
}

async fn no_route(method: Method, uri: Uri) -> ApiError {
    ApiError::NotFound(format!("no route {method} {}", uri.path()))
}

async fn wrong_method(method: Method, uri: Uri) -> ApiError {
    ApiError::MethodNotAllowed(format!("{} does not take {method}", uri.path()))
}

/// One request through the router, as the app's custom URI scheme hands it over; with no router yet
/// (the app is setting it up), a 503 `starting`.
pub async fn dispatch(router: Option<Router>, req: http::Request<Vec<u8>>) -> http::Response<Vec<u8>> {
    let Some(router) = router else { return ApiError::Starting.into_http() };
    let res = match router.oneshot(req.map(Body::from)).await {
        Ok(res) => res,
        Err(never) => match never {},
    };
    let (parts, body) = res.into_parts();
    match body.collect().await {
        Ok(b) => http::Response::from_parts(parts, b.to_bytes().to_vec()),
        Err(e) => ApiError::Internal(e.to_string()).into_http(),
    }
}
