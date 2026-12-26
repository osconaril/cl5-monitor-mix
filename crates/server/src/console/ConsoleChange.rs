// CL5-Montor-Mix - crates/server/src/console/ConsoleChange.rs

// ============================================================================================== //
// region: Imports
// ============================================================================================== //

use axum::{Json, extract::State, http::{HeaderMap, StatusCode}, response::{IntoResponse, Response}};
use serde::Deserialize;

use crate::{
	app::app::*,
	console::{DeviceChange::DeviceChange, constants::*, stereo_mix::*},
};

// endregion

// ============================================================================================== //
// region: struct ConsoleChange
// ============================================================================================== //

#[derive(Deserialize)]
pub struct ConsoleChange {
	path: String,
	input: u8,
	mix: u8,
	value: String,
}

// endregion

// ============================================================================================== //
// region: fn console_change
// ============================================================================================== //

/// Handles performer parameter adjustments (`POST /api/console`).
///
/// Validates session, mix permission, and `DeviceChange` invariants, stages the
/// edit in SQLite for the target scene so offline edits survive restarts, and
/// enqueues the command on `ConsoleBridge`.
pub async fn console_change(
	State(a): State<App>,
	headers: HeaderMap,
	Json(change): Json<ConsoleChange>,
) -> Response {
	let Some(user) = session(&a, &headers) else {
		return (StatusCode::UNAUTHORIZED, "Sign in first.").into_response();
	};
	if !may_change_mix(&a, &user, change.mix) {
		return (StatusCode::FORBIDDEN, "That mix is not assigned to you.").into_response();
	}

	let device_change = DeviceChange {
		path: change.path,
		input: change.input,
		mix: change.mix,
		value: change.value,
	};

	if let Err(message) = device_change.validate() {
		return (StatusCode::BAD_REQUEST, message).into_response();
	}

	let snapshot = a.bridge.state().await;
	if device_change.path == PAN
		&& !stereo_mix(&snapshot.values, device_change.mix)
	{
		return (
			StatusCode::BAD_REQUEST,
			"Pan is available only on a stereo-linked mix.",
		)
			.into_response();
	}

	// Stage against the active/last-witnessed scene when known so the edit is
	// durable across restarts and pushed once that scene is active on the console.
	if let Some(scene_number) = snapshot.scene_number {
		let param_key = format!(
			"{} {} {}",
			device_change.path, device_change.input, device_change.mix
		);
		if let Err(err) = a.upsert_staged_change(
			scene_number,
			&param_key,
			&device_change.path,
			device_change.input,
			device_change.mix,
			&device_change.value,
		) {
			eprintln!("[console_change] failed to stage change in SQLite: {err}");
			return (
				StatusCode::INTERNAL_SERVER_ERROR,
				"Could not save staged change.",
			)
				.into_response();
		}
	}

	match a.bridge.change(device_change).await {
		Ok(()) => StatusCode::ACCEPTED.into_response(),
		Err(message) => (StatusCode::BAD_REQUEST, message).into_response(),
	}
}

// endreigon

// ============================================================================================== //