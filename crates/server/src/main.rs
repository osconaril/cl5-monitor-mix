//! Offline LAN sign-in server and the shared CL5 console bridge.

#![allow(non_snake_case)]

// ============================================================================================== //
// region: Imports
// ============================================================================================== //

use std::{
	env,
	net::SocketAddr,
	path::PathBuf,
	sync::Arc,
};

use axum::{
	extract::{
		ws::{Message, WebSocket, WebSocketUpgrade}, State,
	},
	http::{header, HeaderMap, StatusCode},
	response::{IntoResponse, Response},
	routing::{get as axum_get, post},
	Json, Router,
};

use serde::{Deserialize, Serialize};
use tower_http::services::ServeDir;

mod app;
mod console;
mod database;
mod devices;
mod layout;
mod solo;
mod tests;

use app::app::*;
use console::{
	ConsoleBridge::*,
	ConsoleSnapshot::*,
};
use devices::{
	LiveConnection::*,
	User::*,
};
use layout::{
	get::*,
	move_group::*,
	save::*,
};

#[tokio::main]
async fn main() {
	let path = env::var("CL5_DATABASE_PATH").unwrap_or_else(|_| "cl5-monitor-mix.sqlite".into());
	let address: SocketAddr = env::var("CL5_LISTEN")
		.unwrap_or_else(|_| "0.0.0.0:8080".into())
		.parse()
		.expect("CL5_LISTEN must be host:port");
	let console_address =
		env::var("CL5_CONSOLE_ADDRESS").unwrap_or_else(|_| "127.0.0.1:49280".into());
	let app = App::open(&path)
		.expect("open SQLite database")
		.with_console(console_address);
	if !app.has_admin().expect("read users") {
		let lan_address =
			local_ip_address::local_ip().expect("find a reachable LAN address for first-run setup");
		println!("{}", setup_instruction(lan_address, address.port()));
	}
	let listener = tokio::net::TcpListener::bind(address)
		.await
		.expect("bind CL5_LISTEN");
	println!("CL5 Monitor Mix listening on http://{address}");
	axum::serve(listener, routes(app))
		.await
		.expect("serve HTTP");
}

fn setup_instruction(lan_address: std::net::IpAddr, port: u16) -> String {
	format!("First-run setup: open http://{lan_address}:{port}/setup from the stage network.")
}

fn canonical_mix_numbers(mixes: &[String]) -> Result<Vec<String>, String> {
	let mut result = Vec::new();
	for value in mixes {
		let number = value
			.trim()
			.parse::<u8>()
			.map_err(|_| "Choose mix numbers from 1 through 24.".to_string())?;
		if !(1..=24).contains(&number) {
			return Err("Choose mix numbers from 1 through 24.".into());
		}
		let mix = format!("Mix {number}");
		if !result.contains(&mix) {
			result.push(mix);
		}
	}
	Ok(result)
}

fn web_dist() -> PathBuf {
	env::var_os("CL5_WEB_DIST")
		.map(PathBuf::from)
		.unwrap_or_else(|| PathBuf::from("crates/web/dist"))
}

async fn web_app() -> Response {
	let index = std::fs::read_to_string(web_dist().join("index.html"))
		.unwrap_or_else(|_| include_str!("../../web/index.html").to_owned());
	([(header::CONTENT_TYPE, "text/html; charset=utf-8")], index).into_response()
}

async fn console_socket(
	ws: WebSocketUpgrade,
	State(a): State<App>,
	headers: HeaderMap,
) -> Response {
	let Some(token) = cookie(&headers).map(str::to_owned) else {
		return (StatusCode::UNAUTHORIZED, "Sign in first.").into_response();
	};
	let Some(user) = session(&a, &headers) else {
		return (StatusCode::UNAUTHORIZED, "Sign in first.").into_response();
	};
	ws.on_upgrade(move |socket| {
		stream_console(socket, a.bridge, a.live_connections, token, user.name)
	})
	.into_response()
}

async fn stream_console(
	mut socket: WebSocket,
	bridge: ConsoleBridge,
	live_connections: Arc<LiveConnections>,
	token: String,
	user_name: String,
) {
	let (connection_id, mut shutdown) = live_connections.connect(token.clone(), user_name);
	if send_console_snapshot(&mut socket, &bridge).await.is_err() {
		live_connections.disconnect(&token, connection_id);
		return;
	}
	let mut events = bridge.subscribe();
	loop {
		let event = tokio::select! {
			_ = shutdown.recv() => break,
			event = events.recv() => event,
		};
		match event {
			Ok(event) => {
				if send_socket(&mut socket, &event).await.is_err() {
					break;
				}
			}
			// A scene rehydration deliberately emits more individual values
			// than a slow browser's event buffer can hold. The bridge state is
			// authoritative, so replace the missed delta with one fresh
			// snapshot and continue listening for later changes.
			Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {
				if send_console_snapshot(&mut socket, &bridge).await.is_err() {
					break;
				}
			}
			Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
		}
	}
	live_connections.disconnect(&token, connection_id);
}

async fn send_console_snapshot(
	socket: &mut WebSocket,
	bridge: &ConsoleBridge,
) -> Result<(), ()> {
	send_socket(
		socket,
		&ConsoleSnapshot {
			kind: "snapshot",
			connected: bridge.is_connected(),
			state: bridge.state().await,
		},
	)
	.await
}

async fn send_socket<T: Serialize>(socket: &mut WebSocket, message: &T) -> Result<(), ()> {
	let json = serde_json::to_string(message).map_err(|_| ())?;
	socket
		.send(Message::Text(json.into()))
		.await
		.map_err(|_| ())
}