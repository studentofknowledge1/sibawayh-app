//! `GET` and `POST /v1/settings`: the user's settings in user.db: the loopback server's, which takes
//! effect at once, the interface's, and whether the welcome was seen.

use axum::extract::rejection::JsonRejection;
use axum::extract::State;
use axum::Json;
use serde::{Deserialize, Serialize};
use sibawayh_db::{Interface, InterfaceChange, Loopback};
use utoipa::ToSchema;

use crate::error::{ApiError, ErrorBody};
use crate::state::AppState;

/// The user's settings.
#[derive(Debug, Serialize, ToSchema)]
pub struct Settings {
    /// the API on 127.0.0.1 for other programs
    pub loopback: LoopbackSetting,
    /// the interface's: its language, Arabic font, font size, theme and view
    pub interface: Interface,
    /// whether the reader has seen the welcome; false on a new user.db; never exported
    pub welcomed: bool,
}

/// The API on 127.0.0.1 for other programs: off by default, on a port the user can change.
#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
pub struct LoopbackSetting {
    /// whether it listens
    pub enabled: bool,
    /// on which port of 127.0.0.1 (28461 by default)
    pub port: u16,
}

/// A change of settings: what is left out stays.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct SettingsChange {
    /// the loopback server's
    pub loopback: Option<LoopbackChange>,
    /// the interface's
    pub interface: Option<InterfaceChange>,
    /// whether the reader has seen the welcome
    pub welcomed: Option<bool>,
}

/// A change of the loopback server's setting: what is left out stays.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct LoopbackChange {
    /// on or off
    pub enabled: Option<bool>,
    /// the port, 1 to 65535
    pub port: Option<u16>,
}

fn settings(l: Loopback, interface: Interface, welcomed: bool) -> Settings {
    Settings { loopback: LoopbackSetting { enabled: l.enabled, port: l.port }, interface, welcomed }
}

/// The user's settings.
#[utoipa::path(get, path = "/v1/settings", operation_id = "get_settings", tag = "settings", responses(
    (status = 200, description = "The settings", body = Settings),
))]
pub async fn get(State(state): State<AppState>) -> Result<Json<Settings>, ApiError> {
    let (l, i, w) = state
        .with_user(|u| {
            let db = sibawayh_db::Error::from;
            Ok((u.loopback().map_err(db)?, u.interface()?, u.welcomed().map_err(db)?))
        })
        .await?;
    Ok(Json(settings(l, i, w)))
}

/// Changes the user's settings (written to user.db); what the change leaves out stays. A change of the loopback
/// server takes effect at once, even when sent through the loopback server itself: saved, the old port closed, the
/// new one listening, then the answer. A value the settings do not take (a font size out of 12 to 32, a font not
/// bundled, a language, theme or view not among the choices) is a 400, and nothing changes.
#[utoipa::path(post, path = "/v1/settings", operation_id = "set_settings", tag = "settings",
    request_body = SettingsChange, responses(
    (status = 200, description = "The settings as changed", body = Settings),
    (status = 400, description = "Not a change of settings, or a value the settings do not take", body = ErrorBody),
    (status = 409, description = "The port cannot be listened on; nothing changed", body = ErrorBody),
    (status = 415, description = "Not Content-Type: application/json", body = ErrorBody),
))]
pub async fn post(
    State(state): State<AppState>,
    change: Result<Json<SettingsChange>, JsonRejection>,
) -> Result<Json<Settings>, ApiError> {
    let change = crate::routes::body(change)?;
    if change.loopback.as_ref().is_some_and(|l| l.port == Some(0)) {
        return Err(ApiError::BadRequest("the port is 1 to 65535".into()));
    }
    // both checked before either is applied; the loopback first, as its port may be refused (409, nothing changed);
    // only a failure to write user.db after it could leave the loopback changed behind a 500
    let interface = change.interface.map(InterfaceChange::checked).transpose()?;
    // read, merged, saved and applied under one lock; the server never waits on this request
    let setting = state
        .loopback()
        .update(&state, |mut setting| {
            if let Some(l) = change.loopback {
                setting.enabled = l.enabled.unwrap_or(setting.enabled);
                setting.port = l.port.unwrap_or(setting.port);
            }
            Ok(setting)
        })
        .await?;
    let welcomed = change.welcomed;
    let (interface, welcomed) = state
        .with_user(move |u| {
            let db = sibawayh_db::Error::from;
            if let Some(w) = welcomed {
                u.set_welcomed(w).map_err(db)?;
            }
            Ok((u.set_interface(interface.unwrap_or_default())?, u.welcomed().map_err(db)?))
        })
        .await?;
    Ok(Json(settings(setting, interface, welcomed)))
}
