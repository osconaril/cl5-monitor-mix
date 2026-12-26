// CL5-Monitor-Mix - crates/server/src/layout/save.rs

// ============================================================================================== //
// region: Imports
// ============================================================================================== //

use axum::{Json, http::{HeaderMap, StatusCode}, response::{IntoResponse, Response}};
use rusqlite::params;

use crate::{
	App, State, layout::Layout::*, session,
};

// endregion

// ============================================================================================== //
// region: fn save
// ============================================================================================== //

pub async fn save(
	State(app): State<App>,
	headers: HeaderMap,
	Json(layout): Json<Layout>,
) -> Response {
	let Some(user) = session(&app, &headers) else {
		return (StatusCode::UNAUTHORIZED, "Sign in first.").into_response();
	};
	if let Err(message) = layout.validate() {
		return (StatusCode::BAD_REQUEST, message).into_response();
	}
	// A single statement replaces the complete layout atomically. The owner is
	// always the session user, never an identifier supplied by the browser.
	let result = app.db.lock().unwrap().execute(
		"INSERT INTO performer_layouts(user_name,layout_json) VALUES(?1,?2)
		ON CONFLICT(user_name) DO UPDATE SET layout_json=excluded.layout_json",
		params![
			user.name,
			serde_json::to_string(&layout).expect("serializable layout")
		],
	);
	match result {
		Ok(_) => Json(layout).into_response(),
		Err(_) => (
			StatusCode::INTERNAL_SERVER_ERROR,
			"Could not save your layout. Try again.",
		)
			.into_response(),
	}
}

// endregion

// ============================================================================================== //