// CL5-Monitor-Mix - crates/server/src/app/routes.rs

// ============================================================================================== //
// region: Imports
// ============================================================================================== //



// endregion

// ============================================================================================== //
// region: fn routes
// ============================================================================================== //

pub fn routes(app: App) -> Router {
	Router::new()
		.route("/", axum_get(web_app))
		.route("/setup", axum_get(web_app).post(setup))
		.route("/signin", post(signin))
		.route("/signout", post(signout))
		.route("/api/admin/ping", axum_get(admin_ping))
		.route("/api/admin/overview", axum_get(admin_overview))
		.route("/api/admin/users", post(create_user))
		.route("/api/admin/users/{name}/passcode", post(reset_passcode))
		.route("/api/admin/users/{name}/mixes", post(assign_mixes))
		.route("/api/performer/mixes", axum_get(performer_mixes))
		.route("/api/performer/layout", axum_get(get).put(save))
		.route(
			"/api/admin/users/{name}",
			post(delete_user).delete(delete_user),
		)
		.route("/api/bootstrap", axum_get(bootstrap))
		.route("/api/console", axum_get(console_socket).post(console_change))
		.route("/api/performer/solo", post(performer_solo))
		.route("/api/performer/group", post(move_group))
		.with_state(app)
		.fallback_service(ServeDir::new(web_dist()))
}

// endregion

// ============================================================================================== //