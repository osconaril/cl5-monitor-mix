// CL5-Monitor-Mix - crates/server/src/console/run_bridge.rs

// ============================================================================================== //
// region: Imports
// ============================================================================================== //

use std::{
	sync::Arc,
	time::Duration
};

use tokio::{
	net::TcpStream,
	sync::{
		RwLock,
		mpsc,
		watch,
	},
	time::sleep
};

use crate::{
	console::{
		BridgeCommand::*,
		BridgeEvent::*,
		ConsoleState::*,
		publish_solos::*,
		serve_connection::*,
		StagedSceneStore::*,
		WitnessedSceneSink::*,
	},
	solo::*,
};

// endregion

// ============================================================================================== //
// region: fn run_bridge
// ============================================================================================== //

/// Runs the background console connection and exponential-backoff reconnect loop
/// for `address` without a persistent [`StagedSceneStore`].
pub async fn run_bridge(
	address: String,
	state: Arc<RwLock<ConsoleState>>,
	connected: watch::Sender<bool>,
	events: tokio::sync::broadcast::Sender<BridgeEvent>,
	writes: mpsc::Receiver<BridgeCommand>,
	scene_sink: Option<WitnessedSceneSink>,
) {
	run_bridge_with_staged_store(
		address, state, connected, events, writes, None, scene_sink
	).await;
}

/// Runs the background console connection and reconnect loop for `address`,
/// passing an optional [`StagedSceneStore`] into each active TCP session so
/// offline edits staged for the active scene can be pushed once synced.
pub async fn run_bridge_with_staged_store(
	address: String,
	state: Arc<RwLock<ConsoleState>>,
	connected: watch::Sender<bool>,
	events: tokio::sync::broadcast::Sender<BridgeEvent>,
	mut writes: mpsc::Receiver<BridgeCommand>,
	staged_store: Option<StagedSceneStore>,
	scene_sink: Option<WitnessedSceneSink>,
) {
	// Start at a short 100 ms backoff and double up to 5 seconds between attempts.
	let mut retry = Duration::from_millis(100);
	let mut solos = Solos::default();

	loop {
		let _ = connected.send(false);

		// Notify subscribers if active solos were interrupted while disconnected.
		if !solos.statuses().is_empty() {
			publish_solos(
				&solos,
				Some("Console disconnected — reconnecting. Your full mix will return when the sound desk reconnects.".into()),
				&state,
				&events,
			)
			.await;
		}

		// Drain stale commands from the prior session; durable offline edits
		// are persisted in SQLite (`staged_changes`) and pushed on scene match.
		while writes.try_recv().is_ok() {}
		let _ = events.send(BridgeEvent::Disconnected);

		if let Ok(stream) = TcpStream::connect(&address).await {
			retry = Duration::from_millis(100);
			let clean = serve_connection_with_staged_store(
				stream,
				&state,
				&connected,
				&events,
				&mut writes,
				&mut solos,
				staged_store.as_ref(),
				scene_sink.as_ref(),
			)
			.await;

			// Mark solos for post-sync recovery and reset connection status on drop.
			solos.reconnect_after_drop();
			let _ = connected.send(false);
			if clean {
				let _ = events.send(BridgeEvent::Disconnected);
			}
		}

		sleep(retry).await;
		retry = (retry * 2).min(Duration::from_secs(5));
	}
}

// endregion

// ============================================================================================== //