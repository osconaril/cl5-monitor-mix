// CL5-Monitor-Mix - crates/server/src/devices/AdminOverview.rs

// ============================================================================================== //
// region: Imports
// ============================================================================================== //

use axum::{
	Json,
	extract::State,
	http::{HeaderMap, StatusCode},
	response::{IntoResponse, Response}
};
use serde::Serialize;

use crate::{
	app::app::*,
	console::{
		ConsoleStatus::*,
	},
	devices::{
		HistoryRow::*,
		User::*,
	},
};

// endregion

// ============================================================================================== //
// region: struct AdminOverview
// ============================================================================================== //

#[derive(Serialize)]
pub struct AdminOverview {
	users: Vec<AdminUser>,
	history: Vec<HistoryRow>,
	console: ConsoleStatus,
	listen_address: String,
}

// endregion

// ============================================================================================== //
// region: fn admin_overview
// ============================================================================================== //

pub async fn admin_overview(State(a): State<App>, h: HeaderMap) -> Response {
	if let Err(status) = admin(&a, &h) {
		return (
			status,
			if status == StatusCode::FORBIDDEN {
				"Admins only."
			} else {
				"Sign in first."
			},
		)
			.into_response();
	}
	match a.admin_overview().await {
		Ok(overview) => Json(overview).into_response(),
		Err(_) => (
			StatusCode::INTERNAL_SERVER_ERROR,
			"Could not load admin data.",
		)
			.into_response(),
	}
}

// endregion

// ============================================================================================== //