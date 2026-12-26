// CL5-Monitor-Mix - crates/server/src/layout/move_groups.rs

// ============================================================================================== //
// Imports
// ============================================================================================== //

use axum::{Json, http::{HeaderMap, StatusCode}, response::{IntoResponse, Response}};
use rusqlite::OptionalExtension;

use crate::{
	App, State, layout::{GroupMove::*, Layout::*}, session,
};

// endregion

// ============================================================================================== //
// region: fn move_group
// ============================================================================================== //

pub async fn move_group(
    State(app): State<App>,
    headers: HeaderMap,
    Json(request): Json<GroupMove>,
) -> Response {
    let Some(user) = session(&app, &headers) else {
        return (StatusCode::UNAUTHORIZED, "Sign in first.").into_response();
    };
    if !crate::may_change_mix(&app, &user, request.mix) {
        return (StatusCode::FORBIDDEN, "That mix is not assigned to you.").into_response();
    }
    // Resolve membership from this user's saved layout, never browser-supplied
    // members, levels or owner. Drop the SQLite guard before awaiting the bridge.
    let channels = app
        .db
        .lock()
        .unwrap()
        .query_row(
            "SELECT layout_json FROM performer_layouts WHERE user_name=?1",
            [&user.name],
            |row| row.get::<_, String>(0),
        )
        .optional()
        .map(|json| {
            json.and_then(|json| serde_json::from_str::<Layout>(&json).ok())
                .and_then(|layout| layout.groups.into_iter().find(|g| g.id == request.group))
                .map(|group| group.channels)
        });
    let channels = match channels {
        Ok(Some(channels)) => channels,
        Ok(None) => {
            return (
                StatusCode::BAD_REQUEST,
                "That saved group is not available. Reload your layout.",
            )
                .into_response()
        }
        Err(_) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                "Could not load your saved group.",
            )
                .into_response()
        }
    };
    match app.bridge.group(request.mix, channels, request.delta).await {
        Ok(()) => StatusCode::ACCEPTED.into_response(),
        Err(message) => (StatusCode::BAD_REQUEST, message).into_response(),
    }
}

// endregion

// ============================================================================================== //