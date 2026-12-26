// CL5-Monitor-Mix - crates/server/src/devices/User.rs

// ============================================================================================== //
// region: Imports
// ============================================================================================== //

use axum::{
	Form, extract::{Path, State}, http::{HeaderMap, StatusCode}, response::{IntoResponse, Redirect, Response},
};
use serde::{
	Deserialize,
	Serialize,
};

use crate::{
	app::app::*,
	devices::admin::*,
};

// endregion

// ============================================================================================== //
// region: struct User
// ============================================================================================== //

#[derive(Clone)]
pub struct User {
	pub name: String,
	pub role: String,
	pub updated_at: String,
}

// endregion

// ============================================================================================== //
// region: struct NewUser
// ============================================================================================== //

#[derive(Deserialize)]
pub struct NewUser {
	pub name: String,
	pub role: String,
	pub passcode: String,
}

// endregion

// ============================================================================================== //
// region: struct AdminUser
// ============================================================================================== //

#[derive(Serialize)]
pub struct AdminUser {
	pub name: String,
	pub role: String,
	pub passcode: String,
	pub mixes: Vec<String>,
	pub last_sign_in: Option<String>,
}

// endregion

// ============================================================================================== //
// region: fn create_user
// ============================================================================================== //

pub async fn create_user(State(a): State<App>, h: HeaderMap, Form(f): Form<NewUser>) -> Response {
	let actor = match admin(&a, &h) {
		Ok(actor) => actor,
		Err(status) => return status.into_response(),
	};
	match a.create_user(&actor.name, &f) {
		Ok(_) => Redirect::to("/").into_response(),
		Err(message) => (StatusCode::BAD_REQUEST, message).into_response(),
	}
}

// endregion

// ============================================================================================== //
// region: fn delete_user
// ============================================================================================== //

pub async fn delete_user(State(a): State<App>, h: HeaderMap, Path(name): Path<String>) -> Response {
	let actor = match admin(&a, &h) {
		Ok(actor) => actor,
		Err(status) => return status.into_response(),
	};
	match a.delete_user(&actor.name, &name) {
		Ok(()) => Redirect::to("/").into_response(),
		Err(message) => (StatusCode::BAD_REQUEST, message).into_response(),
	}
}

// endregion

// ============================================================================================== //
// region: struct BootstrapUser
// ============================================================================================== //

#[derive(Serialize)]
pub struct BootstrapUser {
	pub name: String,
	pub role: String,
}

// endregion

// ============================================================================================== //