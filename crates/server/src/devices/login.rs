// CL5-Monitor-Mix - crates/server/src/devices/login.rs

// ============================================================================================== //
// region: Imports
// ============================================================================================== //

use axum::{Form, extract::State, http::{HeaderMap, StatusCode, header}, response::{IntoResponse, Redirect, Response}};
use chrono::Utc;
use rand::{Rng, distr::Alphanumeric};
use rusqlite::params;
use tokio::time::Instant;

use crate::{
	devices::{
		User::*,
	},
};

// endregion

// ============================================================================================== //
// region: fn login
// ============================================================================================== //

fn login(a: &App, u: User) -> Response {
	let t: String = rand::rng()
		.sample_iter(&Alphanumeric)
		.take(32)
		.map(char::from)
		.collect();
	a.db.lock()
		.unwrap()
		.execute(
			"INSERT INTO sessions(token,user_name,user_updated_at,created_at) VALUES(?1,?2,?3,?4)",
			params![&t, &u.name, &u.updated_at, Utc::now().to_rfc3339()],
		)
		.expect("store session");
	let _ = a.db.lock().unwrap().execute(
		"UPDATE users SET last_sign_in=?1 WHERE name=?2",
		params![Utc::now().to_rfc3339(), &u.name],
	);
	(
		[
			(
				header::SET_COOKIE,
				format!("cl5_session={t}; HttpOnly; SameSite=Strict; Path=/"),
			),
			(header::LOCATION, "/".to_string()),
		],
		StatusCode::SEE_OTHER,
	)
		.into_response()
}

// endregion

// ============================================================================================== //
// region: fn locked_redirect
// ============================================================================================== //

fn locked_redirect(until: Instant) -> Redirect {
	let seconds = until
		.saturating_duration_since(Instant::now())
		.as_secs()
		.max(1);
	Redirect::to(&format!("/?error=locked&seconds={seconds}"))
}

// endregion

// ============================================================================================== //
// region: fn signin
// ============================================================================================== //

pub async fn signin(State(a): State<App>, Form(f): Form<Credentials>) -> Response {
	let name = f.name.trim();
	let passcode = f.passcode.trim();

	// Track failed sign-in attempts and lock out after 5 failures for 5 minutes.
	let mut attempts = a.attempts.lock().unwrap();
	let entry = attempts.entry(name.into()).or_insert(Attempt {
		failures: 0,
		locked_until: None,
	});
	if let Some(until) = entry.locked_until {
		if until > Instant::now() {
			return locked_redirect(until).into_response();
		}
		entry.failures = 0;
		entry.locked_until = None
	}
	drop(attempts);

	// Attempt to authenticate the user with the provided credentials.
	match a.user(name, passcode).unwrap_or(None) {
		Some(u) => {
			a.attempts.lock().unwrap().remove(name);
			login(&a, u)
		}
		None => {
			let mut m = a.attempts.lock().unwrap();
			let e = m.entry(name.into()).or_insert(Attempt {
				failures: 0,
				locked_until: None,
			});
			e.failures += 1;
			if e.failures >= 5 {
				let until = Instant::now() + Duration::from_secs(300);
				e.locked_until = Some(until);
				return locked_redirect(until).into_response();
			}
			Redirect::to("/?error=wrong").into_response()
		}
	}
}

// endregion

// ============================================================================================== //
// region: fn signout
// ============================================================================================== //

pub async fn signout(State(a): State<App>, h: HeaderMap) -> Response {
	if let Some(t) = cookie(&h) {
		let _ =
			a.db.lock()
				.unwrap()
				.execute("DELETE FROM sessions WHERE token=?1", [t]);
		a.live_connections.disconnect_token(t);
	}
	Redirect::to("/").into_response()
}

// endregion

// ============================================================================================== //