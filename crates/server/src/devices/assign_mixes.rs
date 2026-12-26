// CL5-Monitor-Mix - crates/server/src/devices/assign_mixes.rs

// ============================================================================================== //
// region: Imports
// ============================================================================================== //

use std::collections::HashSet;

use axum::{
	Form,
	extract::{Path, State},
	http::{HeaderMap, StatusCode},
	response::{IntoResponse, Redirect, Response},
};

use crate::devices::User::*;

// endregion

// ============================================================================================== //
// region: fn assign_mixes
// ============================================================================================== //

pub async fn assign_mixes(
	State(a): State<App>,
	h: HeaderMap,
	Path(name): Path<String>,
	Form(fields): Form<Vec<(String, String)>>,
) -> Response {
	let actor = match admin(&a, &h) {
		Ok(actor) => actor,
		Err(status) => return status.into_response(),
	};
	// HTML checkboxes repeat the same key. Deserialize the form as pairs:
	// serde_urlencoded does not decode repeated keys into a struct Vec field.
	let mixes: Vec<_> = fields
		.into_iter()
		.filter_map(|(key, value)| (key == "mixes").then_some(value))
		.collect();
	match a.assign_mixes(&actor.name, &name, &mixes) {
		Ok(()) => Redirect::to("/").into_response(),
		Err(message) => (StatusCode::BAD_REQUEST, message).into_response(),
	}
}

// endregion

// ============================================================================================== //
// region: fn assigned_mixes
// ============================================================================================== //

pub fn assigned_mixes(a: &App, user_name: &str) -> HashSet<u8> {
	a.user_mixes(user_name)
		.unwrap_or_default()
		.into_iter()
		// The UI stores the one-based display number, while Yamaha's protocol
		// uses zero-based mix indices. Keep that conversion at this boundary.
		.filter_map(|mix| mix.strip_prefix("Mix ")?.parse::<u8>().ok()?.checked_sub(1))
		.collect()
}

// endregion

// ============================================================================================== //
// region: fn may_change_mix
// ============================================================================================== //

/// Performers are limited to the mix numbers recorded by the admin portal;
/// admins retain emergency control of every mix.
pub fn may_change_mix(a: &App, user: &User, mix: u8) -> bool {
	user.role == "admin" || assigned_mixes(a, &user.name).contains(&mix)
}

// endregion

// ============================================================================================== //