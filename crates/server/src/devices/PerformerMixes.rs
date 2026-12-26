// CL5-Monitor-Mix - creates/server/src/devices/performer_mixes.rs

// ============================================================================================== //
// Imports
// ============================================================================================== //



// endregion

// ============================================================================================== //
// region: struct PerformerMixes
// ============================================================================================== //

#[derive(Serialize)]
pub struct PerformerMixes {
	mixes: Vec<String>,
}

// endregion

// ============================================================================================== //
// region: fn performer_mixes
// ============================================================================================== //

pub async fn performer_mixes(State(a): State<App>, h: HeaderMap) -> Response {
	match session(&a, &h) {
		Some(user) => match a.user_mixes(&user.name) {
			Ok(mixes) => Json(PerformerMixes { mixes }).into_response(),
			Err(_) => (
				StatusCode::INTERNAL_SERVER_ERROR,
				"Could not load mix assignments.",
			)
				.into_response(),
		},
		None => (StatusCode::UNAUTHORIZED, "Sign in first.").into_response(),
	}
}

// endregion

// ============================================================================================== //