// CL5-Monitor-Mix - crates/server/src/layout/get.rs

// ============================================================================================== //
// region: Imports
// ============================================================================================== //

use axum::{
	Json,
	extract::State,
	http::{
		HeaderMap,
		StatusCode
	},
	response::{
		IntoResponse,
		Response
	},
};
use rusqlite::OptionalExtension;

use crate::{
	App,
	layout::{
		Layout::*,
	},
	session,
};

// endregion

// ============================================================================================== //
// region: fn get
// ============================================================================================== //

pub async fn get(State(app): State<App>, headers: HeaderMap) -> Response {
	let Some(user) = session(&app, &headers) else {
		return (StatusCode::UNAUTHORIZED, "Sign in first.").into_response();
	};
	let result = app
		.db
		.lock()
		.unwrap()
		.query_row(
			"SELECT layout_json FROM performer_layouts WHERE user_name=?1",
			[&user.name],
			|row| row.get::<_, String>(0),
		)
		.optional();
	match result {
		Ok(None) => Json::<Layout>(Layout::default()).into_response(),
		Ok(Some(json)) => match serde_json::from_str::<Layout>(&json) {
			Ok(layout) => Json(layout).into_response(),
			Err(_) => (
				StatusCode::INTERNAL_SERVER_ERROR,
				"Could not load your saved layout.",
			)
				.into_response(),
		},
		Err(_) => (
			StatusCode::INTERNAL_SERVER_ERROR,
			"Could not load your saved layout.",
		)
			.into_response(),
	}
}

// endregion

// ============================================================================================== //