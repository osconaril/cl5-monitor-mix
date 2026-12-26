// CL5-Monitor-Mix - crates/server/src/devices/performer_solo.rs

// ============================================================================================== //
// Imports

use axum::{Json, extract::State, http::{HeaderMap, StatusCode}, response::{IntoResponse, Response}};

use crate::{
	app::{
		app::*,
		session::*,
	},
	devices::assign_mixes::may_change_mix,
	solo::*,
};

// endregion

// ============================================================================================== //
// region: fn performer_slo
// ============================================================================================== //

pub async fn performer_solo(
	State(a): State<App>,
	headers: HeaderMap,
	Json(request): Json<SoloRequest>,
) -> Response {
	let Some(user) = session(&a, &headers) else {
		return (StatusCode::UNAUTHORIZED, "Sign in first.").into_response();
	};
	if !may_change_mix(&a, &user, request.mix) {
		return (StatusCode::FORBIDDEN, "That mix is not assigned to you.").into_response();
	}
	let result = if user.role == "admin" && request.channels.is_empty() {
		a.bridge.clear_solo(request.mix).await
	} else {
		a.bridge
			.solo(request.mix, user.name, request.channels)
			.await
	};
	match result {
		Ok(()) => StatusCode::ACCEPTED.into_response(),
		Err(message) => (StatusCode::BAD_REQUEST, message).into_response(),
	}
}

// endregion

// ============================================================================================== //