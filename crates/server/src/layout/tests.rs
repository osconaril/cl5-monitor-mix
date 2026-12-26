// CL5-Monitor-Mix - crates/server/src/layout/tests.rs

// ============================================================================================== //
// region: mod tests
// ============================================================================================== //

#[cfg(test)]
mod tests {
	use axum::{
		body::Body, http::{Request, Response, StatusCode, header},
	};
	use tower::ServiceExt;

	use crate::{
		App,
		layout::{
			Group::*,
			Layout::*,
		},
		login, routes,
	};

	async fn call(app: &App, request: Request<Body>) -> Response<Body> {
		routes(app.clone()).oneshot(request).await.unwrap()
	}

	async fn response_text(response: Response<Body>) -> String {
		String::from_utf8(
			axum::body::to_bytes(response.into_body(), usize::MAX)
				.await
				.unwrap()
				.to_vec(),
		)
		.unwrap()
	}

	fn cookie(app: &App, name: &str) -> String {
		login(app, app.user(name, "1234").unwrap().unwrap()).headers()[header::SET_COOKIE]
			.to_str()
			.unwrap()
			.split(';')
			.next()
			.unwrap()
			.to_owned()
	}

	fn request(cookie: &str, layout: Option<&Layout>) -> Request<Body> {
		let builder = Request::builder()
			.uri("/api/performer/layout")
			.header(header::COOKIE, cookie)
			.header(header::CONTENT_TYPE, "application/json");
		match layout {
			Some(layout) => builder
				.method("PUT")
				.body(Body::from(serde_json::to_vec(layout).unwrap()))
				.unwrap(),
			None => builder.body(Body::empty()).unwrap(),
		}
	}

	fn customized() -> Layout {
		let mut layout = Layout::default();
		layout.order.swap(0, 39);
		layout.hidden = vec![2, 79];
		layout.groups = vec![Group {
			id: "drums".into(),
			name: "Drums".into(),
			channels: vec![0, 1, 2],
		}];
		layout
	}

	#[tokio::test]
	async fn group_moves_require_own_saved_group_session_and_current_assignment() {
		let app = App::memory().unwrap();
		app.add_user("Singer", "1234", "performer").unwrap();
		app.add_user("Drummer", "1234", "performer").unwrap();
		app.assign_mixes("Admin", "Singer", &["1".into()]).unwrap();
		app.assign_mixes("Admin", "Drummer", &["1".into()]).unwrap();
		let singer = cookie(&app, "Singer");
		call(&app, request(&singer, Some(&customized()))).await;
		async fn send(app: &App, cookie: &str, body: &str) -> Response<Body> {
			call(
				app,
				Request::post("/api/performer/group")
					.header(header::COOKIE, cookie)
					.header(header::CONTENT_TYPE, "application/json")
					.body(Body::from(body.to_owned()))
					.unwrap(),
			)
			.await
		}
		let body = r#"{"mix":0,"group":"drums","delta":2}"#;
		assert_eq!(
			send(&app, "", body).await.status(),
			StatusCode::UNAUTHORIZED
		);
		let response = send(&app, &singer, body).await;
		assert_eq!(response.status(), StatusCode::BAD_REQUEST);
		assert!(response_text(response)
			.await
			.contains("Console disconnected"));
		let response = send(&app, &cookie(&app, "Drummer"), body).await;
		assert!(response_text(response)
			.await
			.contains("saved group is not available"));
		for invalid in [
			r#"{"mix":0,"group":"drums","delta":0.5}"#,
			r#"{"mix":0,"group":"drums","delta":2,"channels":[79]}"#,
			r#"{"mix":0,"group":"drums","delta":2,"owner":"Drummer"}"#,
		] {
			assert_eq!(
				send(&app, &singer, invalid).await.status(),
				StatusCode::UNPROCESSABLE_ENTITY
			);
		}
		app.assign_mixes("Admin", "Singer", &[]).unwrap();
		let response = send(&app, &singer, body).await;
		assert_eq!(response.status(), StatusCode::FORBIDDEN);
		assert!(response_text(response).await.contains("not assigned"));
		app.reset_passcode("Admin", "Singer", "5678").unwrap();
		assert_eq!(
			send(&app, &singer, body).await.status(),
			StatusCode::UNAUTHORIZED
		);
	}

	#[tokio::test]
	async fn layout_is_per_user_and_returns_on_another_sign_in() {
		let app = App::memory().unwrap();
		for name in ["Singer", "Drummer"] {
			app.add_user(name, "1234", "performer").unwrap();
		}
		let layout = customized();
		let saved = call(&app, request(&cookie(&app, "Singer"), Some(&layout))).await;
		assert_eq!(saved.status(), StatusCode::OK);
		let saved_text = response_text(saved).await.to_owned();
		assert_eq!(
			serde_json::from_str::<serde_json::Value>(&saved_text).unwrap(),
			serde_json::to_value(&layout).unwrap()
		);
		let second_device = call(&app, request(&cookie(&app, "Singer"), None)).await;
		let second_device_text = response_text(second_device).await.to_owned();
		assert_eq!(
			serde_json::from_str::<serde_json::Value>(&second_device_text).unwrap(),
			serde_json::to_value(&layout).unwrap()
		);
		let other = call(&app, request(&cookie(&app, "Drummer"), None)).await;
		let other_text = response_text(other).await.to_owned();
		assert_eq!(
			serde_json::from_str::<serde_json::Value>(&other_text).unwrap(),
			serde_json::to_value(Layout::default()).unwrap()
		);

		let mut edited = layout.clone();
		edited.groups[0].name = "Band".into();
		edited.hidden.clear();
		assert_eq!(
			call(&app, request(&cookie(&app, "Singer"), Some(&edited)))
				.await
				.status(),
			StatusCode::OK
		);
		let readback = call(&app, request(&cookie(&app, "Singer"), None)).await;
		let readback_text = response_text(readback).await.to_owned();
		assert_eq!(
			serde_json::from_str::<serde_json::Value>(&readback_text).unwrap(),
			serde_json::to_value(&edited).unwrap()
		);
		edited.groups.clear();
		assert_eq!(
			call(&app, request(&cookie(&app, "Singer"), Some(&edited)))
				.await
				.status(),
			StatusCode::OK
		);
		let readback = call(&app, request(&cookie(&app, "Singer"), None)).await;
		let readback_text = response_text(readback).await.to_owned();
		assert_eq!(
			serde_json::from_str::<serde_json::Value>(&readback_text).unwrap(),
			serde_json::to_value(&edited).unwrap()
		);
		assert!(
			!app.bridge.is_connected(),
			"layout edits work without any console writes"
		);
	}

	#[tokio::test]
	async fn layout_requires_a_session_and_invalid_updates_preserve_saved_data() {
		let app = App::memory().unwrap();
		let layout = customized();
		assert_eq!(
			call(&app, request("", None)).await.status(),
			StatusCode::UNAUTHORIZED
		);
		assert_eq!(
			call(&app, request("", Some(&layout))).await.status(),
			StatusCode::UNAUTHORIZED
		);
		app.add_user("Singer", "1234", "performer").unwrap();
		let cookie = cookie(&app, "Singer");
		assert_eq!(
			call(&app, request(&cookie, Some(&layout))).await.status(),
			StatusCode::OK
		);
		let mut invalid = layout.clone();
		invalid.order[0] = invalid.order[1];
		let response = call(&app, request(&cookie, Some(&invalid))).await;
		assert_eq!(response.status(), StatusCode::BAD_REQUEST);
		assert!(response_text(response)
			.await
			.contains("every channel exactly once"));
		let readback = call(&app, request(&cookie, None)).await;
		let readback_text = response_text(readback).await.to_owned();
		assert_eq!(
			serde_json::from_str::<serde_json::Value>(&readback_text).unwrap(),
			serde_json::to_value(&layout).unwrap()
		);
		let mut spoofed = serde_json::to_value(&layout).unwrap();
		spoofed["user_name"] = "Someone else".into();
		let response = call(
			&app,
			Request::put("/api/performer/layout")
				.header(header::COOKIE, &cookie)
				.header(header::CONTENT_TYPE, "application/json")
				.body(Body::from(spoofed.to_string()))
				.unwrap(),
		)
		.await;
		assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
		app.reset_passcode("Admin", "Singer", "5678").unwrap();
		assert_eq!(
			call(&app, request(&cookie, None)).await.status(),
			StatusCode::UNAUTHORIZED
		);
		assert_eq!(
			call(&app, request(&cookie, Some(&layout))).await.status(),
			StatusCode::UNAUTHORIZED
		);
	}

	#[test]
	fn upgrade_preserves_existing_users_and_assignments_and_is_repeatable() {
		let mut connection = rusqlite::Connection::open_in_memory().unwrap();
		connection
			.execute_batch(include_str!("../../migrations/0001_users.sql"))
			.unwrap();
		connection
			.execute_batch(include_str!("../../migrations/0002_admin_portal.sql"))
			.unwrap();
		connection.execute_batch(
			"INSERT INTO schema_migrations VALUES('0001_users','before'),('0002_admin_portal','before');
			INSERT INTO users(name,passcode,role,created_at,updated_at) VALUES('Singer','1234','performer','before','before');
			INSERT INTO user_mixes VALUES('Singer','Mix 3');"
		).unwrap();
		crate::migrate(&mut connection).unwrap();
		crate::migrate(&mut connection).unwrap();
		assert_eq!(
			connection
				.query_row(
					"SELECT mix_name FROM user_mixes WHERE user_name='Singer'",
					[],
					|row| row.get::<_, String>(0)
				)
				.unwrap(),
			"Mix 3"
		);
		connection
			.execute(
				"INSERT INTO performer_layouts VALUES('Singer',?1)",
				[serde_json::to_string(&customized()).unwrap()],
			)
			.unwrap();
		assert_eq!(
			connection
				.query_row(
					"SELECT COUNT(*) FROM schema_migrations WHERE version='0003_performer_layouts'",
					[],
					|row| row.get::<_, u32>(0)
				)
				.unwrap(),
			1
		);
	}

	#[test]
	fn rejects_invalid_channel_sets_and_groups() {
		let mut layout = customized();
		layout.hidden = vec![80];
		assert!(layout.validate().is_err());
		layout.hidden = vec![1, 1];
		assert!(layout.validate().is_err());
		layout.hidden.clear();
		layout.groups[0].channels = vec![80];
		assert!(layout.validate().is_err());
		layout.groups[0].channels = vec![1, 1];
		assert!(layout.validate().is_err());
		layout.groups[0].channels.clear();
		assert!(layout.validate().is_err());
		layout.groups[0].channels = vec![1];
		layout.groups[0].name = "  ".into();
		assert!(layout.validate().is_err());
		layout.groups[0].name = "Drums".into();
		layout.groups.push(layout.groups[0].clone());
		assert!(layout.validate().is_err());
	}

	#[tokio::test]
	async fn layout_survives_database_reopen_but_not_user_deletion() {
		let path =
			std::env::temp_dir().join(format!("cl5-layout-{}.sqlite", rand::random::<u64>()));
		let layout = customized();
		{
			let app = App::open(path.to_str().unwrap()).unwrap();
			app.add_user("Admin", "1234", "admin").unwrap();
			app.add_user("Singer", "1234", "performer").unwrap();
			assert_eq!(
				call(&app, request(&cookie(&app, "Singer"), Some(&layout)))
					.await
					.status(),
				StatusCode::OK
			);
		}
		{
			let app = App::open(path.to_str().unwrap()).unwrap();
			let response = routes(app.clone())
				.oneshot(request(&cookie(&app, "Singer"), None))
				.await
				.unwrap();
			let response_body = response_text(response).await.to_owned();
			assert_eq!(
				serde_json::from_str::<serde_json::Value>(&response_body).unwrap(),
				serde_json::to_value(&layout).unwrap()
			);
			app.delete_user("Admin", "Singer").unwrap();
			app.add_user("Singer", "1234", "performer").unwrap();
			let response = call(&app, request(&cookie(&app, "Singer"), None)).await;
			let response_body = response_text(response).await.to_owned();
			assert_eq!(
				serde_json::from_str::<serde_json::Value>(&response_body).unwrap(),
				serde_json::to_value(Layout::default()).unwrap()
			);
		}
		std::fs::remove_file(path).unwrap();
	}
}

// endregion

// ============================================================================================== //