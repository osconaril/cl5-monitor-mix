// CL5-Monitor-Mix - crates/server/src/devices/Passcode.rs

// ============================================================================================== //
// region: Imports
// ============================================================================================== //

use axum::{
	Form,
	extract::{Path, State},
	http::{HeaderMap, StatusCode},
	response::{IntoResponse, Redirect, Response},
};
use serde::Deserialize;

use crate::{
	app::app::*,
	devices::admin::*,
};

// endregion

// ============================================================================================== //
// region: struct Passcode
// ============================================================================================== //

#[derive(Deserialize)]
struct Passcode {
	passcode: String,
}

// endregion

// ============================================================================================== //
// region: fn reset_passcode
// ============================================================================================== //

async fn reset_passcode(
	State(a): State<App>,
	h: HeaderMap,
	Path(name): Path<String>,
	Form(f): Form<Passcode>,
) -> Response {
	let actor = match admin(&a, &h) {
		Ok(actor) => actor,
		Err(status) => return status.into_response(),
	};
	match a.reset_passcode(&actor.name, &name, &f.passcode) {
		Ok(_) => Redirect::to("/").into_response(),
		Err(message) => (StatusCode::BAD_REQUEST, message).into_response(),
	}
}

// endregion

// ============================================================================================== //
// region: fn valid
// ============================================================================================== //

pub fn valid(n: &str, p: &str) -> Result<(), String> {
	let trimmed_name = n.trim();
	let trimmed_passcode = p.trim();

	if trimmed_name.is_empty() {
		Err("Enter your name.".into())
	} else if trimmed_passcode.chars().count() != 4
		|| !trimmed_passcode.bytes().all(|c| c.is_ascii_digit())
	{
		Err("Passcode must be exactly 4 digits.".into())
	} else {
		Ok(())
	}
}

// endregion

// ============================================================================================== //