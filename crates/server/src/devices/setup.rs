// CL5-Monitor-Mix - crates/server/src/devices/setup.rs

// ============================================================================================== //
// Imports
// ============================================================================================== //

use axum::{Form, extract::State, response::Response};

use crate::{
	app::app::*,
	devices::{
		Credentials::*,
	},

};

// endregion

// ============================================================================================== //
// region: fn setup
// ============================================================================================== //

pub async fn setup(State(a): State<App>, Form(f): Form<Credentials>) -> Response {
	match a.add_first_admin(&f.name, &f.passcode) {
		Ok(()) => login(&a, a.user(&f.name, &f.passcode).unwrap().unwrap()),
		Err(_) => Redirect::to("/setup?error=setup").into_response(),
	}
}

// endregion

// ============================================================================================== //