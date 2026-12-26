// CL5-Montor-Mix - crates/server/src/devices/admin.rs

// ============================================================================================== //
// region: Imports
// ============================================================================================== //

use crate::{
	devices::{
		User::*,
	},
};

// endregion

// ============================================================================================== //
// region: fn admin
// ============================================================================================== //

pub fn admin(a: &App, h: &HeaderMap) -> Result<User, StatusCode> {
	match session(a, h) {
		Some(u) if u.role == "admin" => Ok(u),
		Some(_) => Err(StatusCode::FORBIDDEN),
		None => Err(StatusCode::UNAUTHORIZED),
	}
}

// endregion

// ============================================================================================== //
// region: fn admin_ping
// ============================================================================================== //

pub async fn admin_ping(State(a): State<App>, h: HeaderMap) -> Response {
	match session(&a, &h) {
		Some(u) if u.role == "admin" => (StatusCode::OK, "Admin access confirmed.").into_response(),
		Some(_) => (StatusCode::FORBIDDEN, "Admins only. Sign in as an admin.").into_response(),
		None => (StatusCode::UNAUTHORIZED, "Sign in first.").into_response(),
	}
}

// endregion

// ============================================================================================== //