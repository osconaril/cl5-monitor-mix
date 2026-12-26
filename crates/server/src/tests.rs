// CL5-Monitor-Mix - crates/server/tests.rs

// ============================================================================================== //
// #region: Tests
// ============================================================================================== //

#[cfg(test)]
pub mod tests {

	use std::{
		sync::Arc,
		time::Duration,
	};

	use axum::{
        body::{Body, to_bytes}, http::{Request, StatusCode, header}, response::Response,
    };
    use futures_util::StreamExt;
    use rusqlite::Connection;
use tokio::{net::TcpListener, time::timeout};
    use tokio_tungstenite::{connect_async, tungstenite::client::IntoClientRequest};
    use tower::ServiceExt;

    use crate::{
		App, NewUser, User, apply_migration, console::{
			ConsoleBridge::*,
			DeviceChange::*,
			constants::*,
		}, login, may_change_mix, routes, setup_instruction, valid,
	};

    pub(super) async fn response_text(response: Response) -> String {
        String::from_utf8(
            to_bytes(response.into_body(), usize::MAX)
                .await
                .unwrap()
                .to_vec(),
        )
        .unwrap()
    }

    pub(super) async fn call(app: &App, request: Request<Body>) -> Response {
        routes(app.clone()).oneshot(request).await.unwrap()
    }

    async fn next_websocket_text<S>(socket: &mut tokio_tungstenite::WebSocketStream<S>) -> String
    where
        S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin,
    {
        timeout(Duration::from_secs(15), async {
            loop {
                match socket.next().await {
                    Some(Ok(tokio_tungstenite::tungstenite::Message::Text(text))) => {
                        break text.to_string()
                    }
                    Some(Ok(_)) => continue,
                    Some(Err(error)) => panic!("websocket read failed: {error}"),
                    None => panic!("websocket closed"),
                }
            }
        })
        .await
        .expect("websocket response arrives")
    }

    #[tokio::test]
    async fn websocket_resynchronizes_after_scene_recall_and_stays_live() {
        use fake_console::FakeConsole;

        let fake = Arc::new(FakeConsole::new());
        let console_address = fake.clone().listen("127.0.0.1:0").await.unwrap();
        let bridge = ConsoleBridge::start_for_lag_test(console_address.to_string());
        let app = App::memory().unwrap().with_bridge(bridge.clone());
        app.add_user("Admin", "1234", "admin").unwrap();
        timeout(Duration::from_secs(15), async {
            while !bridge.is_connected() {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .expect("bridge connects to fake console");

        let login_response = login(&app, app.user("Admin", "1234").unwrap().unwrap());
        let cookie = login_response.headers()[header::SET_COOKIE]
            .to_str()
            .unwrap()
            .split(';')
            .next()
            .unwrap()
            .to_owned();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server = tokio::spawn(async move { axum::serve(listener, routes(app)).await });

        let mut request = format!("ws://{address}/api/console")
            .into_client_request()
            .unwrap();
        request
            .headers_mut()
            .insert(header::COOKIE, cookie.parse().unwrap());
        let (mut socket, _) = connect_async(request).await.unwrap();
        assert!(next_websocket_text(&mut socket)
            .await
            .contains("\"kind\":\"snapshot\""));

        fake.recall_scene(2).await.unwrap();
        let resynchronized = timeout(Duration::from_secs(5), async {
            loop {
                if next_websocket_text(&mut socket)
                    .await
                    .contains("\"kind\":\"snapshot\"")
                {
                    break;
                }
            }
        })
        .await;
        assert!(
            resynchronized.is_ok(),
            "scene recall resynchronizes the WebSocket"
        );

        timeout(Duration::from_secs(15), async {
            while !bridge.is_connected() {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .expect("bridge rehydrates before accepting the later device change");

        bridge
            .change(DeviceChange {
                path: LEVEL.into(),
                input: 0,
                mix: 0,
                value: "-2".into(),
            })
            .await
            .unwrap();
        let later_change = timeout(Duration::from_secs(5), async {
            loop {
                if next_websocket_text(&mut socket)
                    .await
                    .contains("\"value\":\"-200\"")
                {
                    break;
                }
            }
        })
        .await;
        server.abort();
        assert!(
            later_change.is_ok(),
            "the same WebSocket receives later console changes"
        );
    }

    #[test]
    fn database_migrates_and_accepts_admin() {
        let a = App::memory().unwrap();
        assert!(!a.has_admin().unwrap());
        a.add_user("Corey", "1234", "admin").unwrap();
        assert!(a.has_admin().unwrap());
        assert_eq!(a.user("Corey", "1234").unwrap().unwrap().role, "admin");
    }

    #[test]
    fn migration_ledger_skips_an_already_applied_migration() {
        let mut connection = Connection::open_in_memory().unwrap();
        connection
			.execute_batch(
				"CREATE TABLE schema_migrations (version TEXT PRIMARY KEY, applied_at TEXT NOT NULL);",
			)
			.unwrap();
        apply_migration(
            &mut connection,
            "test_once",
            "CREATE TABLE migration_runs (value TEXT NOT NULL);",
        )
        .unwrap();

        // A restarted process must consult the version ledger before attempting
        // the SQL again. This SQL would fail if it were replayed.
        apply_migration(&mut connection, "test_once", "THIS IS NOT VALID SQL").unwrap();
        let runs: i64 = connection
            .query_row(
                "SELECT COUNT(*) FROM schema_migrations WHERE version='test_once'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(runs, 1);
    }

	#[test]
    fn passcodes_are_four_digits() {
        assert!(valid("a", "1234").is_ok());
        assert!(valid("a", "123").is_err());
        assert!(valid("a", "abcd").is_err());
    }

    #[test]
    fn performers_are_denied_unassigned_mixes_while_admins_can_operate_any_mix() {
        let app = App::memory().unwrap();
        app.add_user("Performer", "1234", "performer").unwrap();
        app.assign_mixes("Admin", "Performer", &["1".into(), "24".into()])
            .unwrap();
        let performer = User {
            name: "Performer".into(),
            role: "performer".into(),
            updated_at: "now".into(),
        };
        let admin = User {
            name: "Admin".into(),
            role: "admin".into(),
            updated_at: "now".into(),
        };
        assert!(
            may_change_mix(&app, &performer, 0),
            "Mix 1 is protocol index 0"
        );
        assert!(!may_change_mix(&app, &performer, 1));
        assert!(
            may_change_mix(&app, &performer, 23),
            "Mix 24 is protocol index 23"
        );
        assert!(may_change_mix(&app, &admin, 23));
    }

    #[tokio::test]
    async fn solo_requests_require_current_assignment_and_session() {
        let app = App::memory().unwrap();
        app.add_user("Singer", "1234", "performer").unwrap();
        app.assign_mixes("Admin", "Singer", &["1".into()]).unwrap();
        let login_response = login(&app, app.user("Singer", "1234").unwrap().unwrap());
        let cookie = login_response.headers()[header::SET_COOKIE]
            .to_str()
            .unwrap()
            .to_owned();
        async fn solo_request(app: &App, cookie: &str, body: &str) -> Response {
            call(
                app,
                Request::post("/api/performer/solo")
                    .header(header::COOKIE, cookie)
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(body.to_owned()))
                    .unwrap(),
            )
            .await
        }
        let body = r#"{"mix":0,"channels":[0]}"#;
        assert_eq!(
            solo_request(&app, "", body).await.status(),
            StatusCode::UNAUTHORIZED
        );
        let response = solo_request(&app, &cookie, body).await;
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        assert!(response_text(response)
            .await
            .contains("Console disconnected"));
        let response = solo_request(&app, &cookie, r#"{"mix":1,"channels":[0]}"#).await;
        assert_eq!(response.status(), StatusCode::FORBIDDEN);
        assert_eq!(
            response_text(response).await,
            "That mix is not assigned to you."
        );
        assert_eq!(
            solo_request(&app, &cookie, r#"{"mix":0,"channels":[0],"owner":"Admin"}"#)
                .await
                .status(),
            StatusCode::UNPROCESSABLE_ENTITY
        );
        app.assign_mixes("Admin", "Singer", &[]).unwrap();
        assert_eq!(
            solo_request(&app, &cookie, body).await.status(),
            StatusCode::FORBIDDEN
        );
        assert!(app.bridge.state().await.solos.is_empty());
    }

    #[tokio::test]
    async fn assignment_checkboxes_accept_multiple_one_and_no_mixes_over_http() {
        let app = App::memory().unwrap();
        app.add_user("Admin", "1234", "admin").unwrap();
        app.add_user("Singer", "5678", "performer").unwrap();
        let response = login(&app, app.user("Admin", "1234").unwrap().unwrap());
        let cookie = response.headers()[header::SET_COOKIE]
            .to_str()
            .unwrap()
            .split(';')
            .next()
            .unwrap()
            .to_owned();
        for (body, expected) in [
            ("mixes=1&mixes=24", vec!["Mix 1", "Mix 24"]),
            ("mixes=2", vec!["Mix 2"]),
            ("", vec![]),
        ] {
            let response = call(
                &app,
                Request::post("/api/admin/users/Singer/mixes")
                    .header(header::COOKIE, &cookie)
                    .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
                    .body(Body::from(body))
                    .unwrap(),
            )
            .await;
            assert_eq!(response.status(), StatusCode::SEE_OTHER);
            assert_eq!(app.user_mixes("Singer").unwrap(), expected);
        }
    }

    #[tokio::test]
    async fn reserved_characters_in_user_names_reach_admin_actions() {
        let app = App::memory().unwrap();
        app.add_user("Admin", "1234", "admin").unwrap();
        app.add_user("A/B#?", "5678", "performer").unwrap();
        let login_response = login(&app, app.user("Admin", "1234").unwrap().unwrap());
        let cookie = login_response.headers()[header::SET_COOKIE]
            .to_str()
            .unwrap()
            .split(';')
            .next()
            .unwrap()
            .to_owned();

        let response = call(
            &app,
            Request::post("/api/admin/users/A%2FB%23%3F/passcode")
                .header(header::COOKIE, cookie)
                .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
                .body(Body::from("passcode=4321"))
                .unwrap(),
        )
        .await;
        assert_eq!(response.status(), StatusCode::SEE_OTHER);
        assert!(app.user("A/B#?", "4321").unwrap().is_some());
    }

    #[tokio::test]
    async fn resetting_a_user_closes_their_open_console_socket() {
        let app = App::memory().unwrap();
        app.add_user("Admin", "1234", "admin").unwrap();
        app.add_user("Performer", "5678", "performer").unwrap();
        let login_response = login(&app, app.user("Performer", "5678").unwrap().unwrap());
        let cookie = login_response.headers()[header::SET_COOKIE]
            .to_str()
            .unwrap()
            .split(';')
            .next()
            .unwrap()
            .to_owned();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server_app = app.clone();
        let server = tokio::spawn(async move { axum::serve(listener, routes(server_app)).await });

        let mut request = format!("ws://{address}/api/console")
            .into_client_request()
            .unwrap();
        request
            .headers_mut()
            .insert(header::COOKIE, cookie.parse().unwrap());
        let (mut socket, _) = connect_async(request).await.unwrap();
        assert!(next_websocket_text(&mut socket)
            .await
            .contains("\"kind\":\"snapshot\""));
        assert_eq!(app.live_connections.count(), 1);

        app.reset_passcode("Admin", "Performer", "9999").unwrap();
        let closed = timeout(Duration::from_secs(5), socket.next()).await;
        server.abort();
        assert!(matches!(
            closed,
            Ok(None)
				| Ok(Some(Ok(tokio_tungstenite::tungstenite::Message::Close(_))))
				// Axum drops a server-side socket without a close frame here;
				// tungstenite reports that peer closure as a protocol error.
				// Axum drops a server-side socket without a close frame here;
				// tungstenite reports that peer closure as a protocol error.
				| Ok(Some(Err(_)))
        ));
        assert_eq!(app.live_connections.count(), 0);
    }

    #[test]
    fn first_run_instruction_is_a_complete_lan_url() {
        assert_eq!(
            setup_instruction("192.168.1.42".parse().unwrap(), 8080),
            "First-run setup: open http://192.168.1.42:8080/setup from the stage network."
        );
    }

    #[tokio::test]
    async fn first_admin_setup_only_works_once() {
        let app = App::memory().unwrap();
        let setup = call(&app, Request::get("/setup").body(Body::empty()).unwrap()).await;
        assert_eq!(setup.status(), StatusCode::OK);
        assert!(response_text(setup).await.contains("data-trunk"));

        let created = call(
            &app,
            Request::post("/setup")
                .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
                .body(Body::from("name=Corey&passcode=1234"))
                .unwrap(),
        )
        .await;
        assert_eq!(created.status(), StatusCode::SEE_OTHER);
        assert!(created.headers().contains_key(header::SET_COOKIE));

        let again = call(&app, Request::get("/setup").body(Body::empty()).unwrap()).await;
        assert_eq!(again.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn first_admin_setup_accepts_a_code_with_surrounding_spaces() {
        // CL5-13 review: POST /setup panicked looking up the spaced code it had just stored trimmed.
        let app = App::memory().unwrap();
        let created = call(
            &app,
            Request::post("/setup")
                .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
                .body(Body::from("name=Corey&passcode=+1234+"))
                .unwrap(),
        )
        .await;
        assert_eq!(created.status(), StatusCode::SEE_OTHER);
        assert!(created.headers().contains_key(header::SET_COOKIE));

        let signed_in = call(
            &app,
            Request::post("/signin")
                .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
                .body(Body::from("name=Corey&passcode=1234"))
                .unwrap(),
        )
        .await;
        assert!(signed_in.headers().contains_key(header::SET_COOKIE));
    }

    #[test]
    fn passcodes_are_stored_without_surrounding_spaces() {
        // CL5-13 review: a code typed as " 1234 " must sign in later as "1234".
        let app = App::memory().unwrap();
        assert!(app.add_first_admin("Corey", " 1234 ").is_ok());
        assert!(app.user("Corey", "1234").unwrap().is_some());
        assert!(app.add_user("Denrey", " 5678", "performer").is_ok());
        assert!(app.user("Denrey", "5678").unwrap().is_some());
    }

    #[test]
    fn first_admin_creation_is_atomic() {
        let app = App::memory().unwrap();
        assert!(app.add_first_admin("Corey", "1234").is_ok());
        assert!(app.add_first_admin("Second", "5678").is_err());
        let count: i64 = app
            .db
            .lock()
            .unwrap()
            .query_row("SELECT COUNT(*) FROM users WHERE role='admin'", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(count, 1);
    }

    #[tokio::test]
    async fn sign_in_lockout_and_admin_authorization_are_http_checked() {
        let app = App::memory().unwrap();
        app.add_user("Admin", "1234", "admin").unwrap();
        app.add_user("Performer", "5678", "performer").unwrap();
        for attempt in 1..=5 {
            let response = call(
                &app,
                Request::post("/signin")
                    .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
                    .body(Body::from("name=Performer&passcode=0000"))
                    .unwrap(),
            )
            .await;
            assert_eq!(response.status(), StatusCode::SEE_OTHER);
            if attempt == 5 {
                let location = response
                    .headers()
                    .get(header::LOCATION)
                    .unwrap()
                    .to_str()
                    .unwrap();
                assert!(location.starts_with("/?error=locked&seconds="));
                let seconds: u64 = location.rsplit('=').next().unwrap().parse().unwrap();
                assert!((299..=300).contains(&seconds));
            }
        }
        let locked = call(
            &app,
            Request::post("/signin")
                .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
                .body(Body::from("name=Performer&passcode=5678"))
                .unwrap(),
        )
        .await;
        assert_eq!(locked.status(), StatusCode::SEE_OTHER);
        let location = locked
            .headers()
            .get(header::LOCATION)
            .unwrap()
            .to_str()
            .unwrap();
        assert!(location.starts_with("/?error=locked&seconds="));
        let seconds: u64 = location.rsplit('=').next().unwrap().parse().unwrap();
        assert!((1..=300).contains(&seconds));

        let admin = call(
            &app,
            Request::post("/signin")
                .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
                .body(Body::from("name=Admin&passcode=1234"))
                .unwrap(),
        )
        .await;
        let cookie = admin
            .headers()
            .get(header::SET_COOKIE)
            .unwrap()
            .to_str()
            .unwrap()
            .split(';')
            .next()
            .unwrap()
            .to_owned();
        let permitted = call(
            &app,
            Request::get("/api/admin/ping")
                .header(header::COOKIE, cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await;
        assert_eq!(permitted.status(), StatusCode::OK);

        let performer = app.user("Performer", "5678").unwrap();
        assert!(performer.is_some());
        let performer_login = login(&app, performer.unwrap());
        let performer_cookie = performer_login
            .headers()
            .get(header::SET_COOKIE)
            .unwrap()
            .to_str()
            .unwrap()
            .split(';')
            .next()
            .unwrap()
            .to_owned();
        let forbidden = call(
            &app,
            Request::get("/api/admin/ping")
                .header(header::COOKIE, performer_cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await;
        assert_eq!(forbidden.status(), StatusCode::FORBIDDEN);
        assert!(response_text(forbidden)
            .await
            .contains("Sign in as an admin"));
    }

    #[tokio::test]
    async fn deleting_or_resetting_a_user_invalidates_its_session() {
        let app = App::memory().unwrap();
        app.add_user("Performer", "5678", "performer").unwrap();
        let response = login(&app, app.user("Performer", "5678").unwrap().unwrap());
        let cookie = response
            .headers()
            .get(header::SET_COOKIE)
            .unwrap()
            .to_str()
            .unwrap()
            .split(';')
            .next()
            .unwrap()
            .to_owned();
        app.db
            .lock()
            .unwrap()
            .execute("DELETE FROM users WHERE name=?1", ["Performer"])
            .unwrap();
        let signed_out = call(
            &app,
            Request::get("/api/bootstrap")
                .header(header::COOKIE, cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await;
        assert_eq!(signed_out.status(), StatusCode::OK);
        assert!(response_text(signed_out).await.contains("\"user\":null"));
    }

    #[tokio::test]
    async fn session_survives_a_server_restart() {
        let path = std::env::temp_dir().join(format!(
            "cl5-session-restart-{}-{}.sqlite",
            std::process::id(),
            rand::random::<u64>()
        ));
        let app = App::open(path.to_str().unwrap()).unwrap();
        app.add_user("Performer", "5678", "performer").unwrap();
        let response = login(&app, app.user("Performer", "5678").unwrap().unwrap());
        let cookie = response
            .headers()
            .get(header::SET_COOKIE)
            .unwrap()
            .to_str()
            .unwrap()
            .split(';')
            .next()
            .unwrap()
            .to_owned();
        drop(app);

        let restarted = App::open(path.to_str().unwrap()).unwrap();
        let home = call(
            &restarted,
            Request::get("/api/bootstrap")
                .header(header::COOKIE, cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await;
        assert_eq!(home.status(), StatusCode::OK);
        assert!(response_text(home).await.contains("\"name\":\"Performer\""));
        drop(restarted);
        std::fs::remove_file(path).unwrap();
    }

    #[tokio::test]
    async fn signed_in_display_name_is_returned_as_json_data() {
        let app = App::memory().unwrap();
        let name = "<svg onload=alert(1)>";
        app.add_user(name, "1234", "admin").unwrap();
        let login_response = login(&app, app.user(name, "1234").unwrap().unwrap());
        let cookie = login_response
            .headers()
            .get(header::SET_COOKIE)
            .unwrap()
            .to_str()
            .unwrap()
            .split(';')
            .next()
            .unwrap()
            .to_owned();
        let home = call(
            &app,
            Request::get("/api/bootstrap")
                .header(header::COOKIE, cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await;
        assert_eq!(
            home.headers().get(header::CONTENT_TYPE).unwrap(),
            "application/json"
        );
        let body = response_text(home).await;
        assert!(body.contains("<svg onload=alert(1)>"));
    }

    #[tokio::test]
    async fn bootstrap_offers_existing_names_for_sign_in() {
        let app = App::memory().unwrap();
        app.add_user("Zoe", "1234", "performer").unwrap();
        app.add_user("Alex", "5678", "performer").unwrap();

        let response = call(
            &app,
            Request::get("/api/bootstrap").body(Body::empty()).unwrap(),
        )
        .await;

        assert!(response_text(response)
            .await
            .contains("\"users\":[\"Alex\",\"Zoe\"]"));
    }

    #[tokio::test]
    async fn admin_user_actions_audit_and_invalidate_sessions() {
        let app = App::memory().unwrap();
        app.add_user("Corey", "1234", "admin").unwrap();
        let created = app
            .create_user(
                "Corey",
                &NewUser {
                    name: "Sam".into(),
                    role: "performer".into(),
                    passcode: "Generate".into(),
                },
            )
            .unwrap();
        assert!(created.bytes().all(|byte| byte.is_ascii_digit()));
        assert_eq!(created.len(), 4);
        assert!(app
            .create_user(
                "Corey",
                &NewUser {
                    name: "Sam".into(),
                    role: "performer".into(),
                    passcode: "1234".into(),
                },
            )
            .unwrap_err()
            .contains("already"));
        app.assign_mixes("Corey", "Sam", &["1".into(), "2".into()])
            .unwrap();
        let login_response = login(&app, app.user("Sam", &created).unwrap().unwrap());
        let cookie = login_response
            .headers()
            .get(header::SET_COOKIE)
            .unwrap()
            .to_str()
            .unwrap()
            .split(';')
            .next()
            .unwrap()
            .to_owned();
        let reset = app.reset_passcode("Corey", "Sam", "4321").unwrap();
        assert_eq!(reset, "4321");
        let signed_out = call(
            &app,
            Request::get("/api/bootstrap")
                .header(header::COOKIE, cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await;
        assert!(response_text(signed_out).await.contains("\"user\":null"));
        let overview = app.admin_overview().await.unwrap();
        let sam = overview
            .users
            .iter()
            .find(|user| user.name == "Sam")
            .unwrap();
        assert_eq!(sam.mixes, ["Mix 1", "Mix 2"]);
        assert!(app.assign_mixes("Corey", "Sam", &["25".into()]).is_err());
        assert!(overview
            .history
            .iter()
            .any(|row| row.what.contains("Reset")));
        app.delete_user("Corey", "Sam").unwrap();
        assert!(app.user("Sam", "4321").unwrap().is_none());
        assert!(app
            .delete_user("Corey", "Corey")
            .unwrap_err()
            .contains("yourself"));
    }
}

/* #endregion */

// ============================================================================================== //