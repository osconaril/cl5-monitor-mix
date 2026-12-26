// CL5-Monitor-Mix - crates/server/src/devices/Bootstrap.rs

// ============================================================================================== //
// region: Imports
// ============================================================================================== //

use axum::{Json, extract::State, http::HeaderMap};
use serde::Serialize;

use crate::{
	app::{
		app::*,
		session::*,
	},
	devices::User::*,
};

// endregion

// ============================================================================================== //
// region: struct Bootstrap
// ============================================================================================== //

#[derive(Serialize)]
pub struct Bootstrap {
	has_admin: bool,
	user: Option<BootstrapUser>,
	users: Vec<String>,
}

// endregion

// ============================================================================================== //
// region: fn bootstrap
// ============================================================================================== //

pub async fn bootstrap(State(a): State<App>, headers: HeaderMap) -> Json<Bootstrap> {
	let user = session(&a, &headers).map(|user| BootstrapUser {
		name: user.name,
		role: user.role,
	});
	Json(Bootstrap {
		has_admin: a.has_admin().unwrap_or(true),
		user,
		users: a.user_names().unwrap_or_default(),
	})
}

// endregion

// ============================================================================================== //