// CL5-Monitor-Mix - crates/server/src/console/ConsoleBridge.rs

// ============================================================================================== //
// region: Imports
// ============================================================================================== //

use std::collections::BTreeSet;
use std::sync::Arc;

use tokio::sync::{
	broadcast,
	RwLock,
	mpsc,
	oneshot,
	watch,
};

use crate::console::{
	BridgeCommand::*,
	BridgeEvent::*,
	ConsoleState::*,
	constants::*,
	DeviceChange::*,
	run_bridge::*,
	StagedSceneStore::*,
	stereo_mix::*,
	WitnessedSceneSink::*,
};

// endregion

// ============================================================================================== //
// region: struct ConsoleBridge
// ============================================================================================== //

/// One server-owned RCP connection. It is deliberately independent from the
/// HTTP layer so WebSockets and future routes can only subscribe or submit a
/// validated `DeviceChange`; neither receives a TCP stream.
#[derive(Clone)]
pub struct ConsoleBridge {
	/// Shared thread-safe snapshot of current console parameters, scene state,
	/// and solo statuses.
	state: Arc<RwLock<ConsoleState>>,
	/// Watch receiver tracking whether the bridge currently has a live,
	/// synchronized TCP session with the mixer.
	connected: watch::Receiver<bool>,
	/// Broadcast sender used to fan out `BridgeEvent` updates (state changes,
	/// solo updates, connection transitions) to subscribers.
	events: broadcast::Sender<BridgeEvent>,
	/// Bounded channel sender used to enqueue outgoing `BridgeCommand` requests
	/// for the background connection worker.
	writes: mpsc::Sender<BridgeCommand>,
}

impl ConsoleBridge {
	/// A bridge used before the server's TCP worker has been configured. It
	/// remains safely disconnected so no live TCP writes occur without a real
	/// console connection.
	pub fn offline() -> Self {
		let state = Arc::new(RwLock::new(ConsoleState::default()));
		let (_connected_tx, connected) = watch::channel(false);
		let (events, _) = broadcast::channel(512);
		let (writes, _receiver) = mpsc::channel(1);
		Self {
			state,
			connected,
			events,
			writes,
		}
	}

	/// Starts a `ConsoleBridge` targeting `address` using the default event
	/// broadcast capacity (`512`) and no SQLite scene persistence stores.
	pub fn start(address: impl Into<String>) -> Self {
		Self::start_with_event_capacity(address.into(), 512, None, None)
	}

	/// Starts a `ConsoleBridge` targeting `address` with SQLite callbacks for
	/// pushing scene-matched staged changes and recording witnessed scenes.
	pub fn start_with_stores(
		address: impl Into<String>,
		staged_store: Option<StagedSceneStore>,
		scene_sink: Option<WitnessedSceneSink>,
	) -> Self {
		Self::start_with_event_capacity(address.into(), 512, staged_store, scene_sink)
	}

	/// Initializes bridge channels and spawns the background bridge loop for
	/// `address` with a custom broadcast `event_capacity` and optional stores.
	fn start_with_event_capacity(
		address: String,
		event_capacity: usize,
		staged_store: Option<StagedSceneStore>,
		scene_sink: Option<WitnessedSceneSink>,
	) -> Self {
		let state = Arc::new(RwLock::new(ConsoleState::default()));
		let (connected_tx, connected) = watch::channel(false);
		let (events, _) = broadcast::channel(event_capacity);
		let (writes, receiver) = mpsc::channel(512);
		tokio::spawn(run_bridge_with_staged_store(
			address,
			state.clone(),
			connected_tx,
			events.clone(),
			receiver,
			staged_store,
			scene_sink,
		));
		Self {
			state,
			connected,
			events,
			writes,
		}
	}

	/// Starts a `ConsoleBridge` with a small event buffer (`4`) so tests can
	/// deterministically exercise slow-subscriber lag handling.
	#[cfg(test)]
	pub fn start_for_lag_test(address: impl Into<String>) -> Self {
		Self::start_with_event_capacity(address.into(), 4, None, None)
	}

	/// Returns `true` when the bridge currently has an active, synchronized
	/// connection to the console.
	pub fn is_connected(&self) -> bool {
		*self.connected.borrow()
	}

	/// Creates a new `BridgeEvent` receiver subscribed to live bridge updates.
	pub fn subscribe(&self) -> broadcast::Receiver<BridgeEvent> {
		self.events.subscribe()
	}

	/// Returns a cloned snapshot of the current `ConsoleState`.
	pub async fn state(&self) -> ConsoleState {
		self.state.read().await.clone()
	}

	/// Sets or updates solo state for `owner` across `channels` on `mix`.
	pub async fn solo(
		&self,
		mix: u8,
		owner: String,
		channels: BTreeSet<u8>,
	) -> Result<(), &'static str> {
		self.request_solo(mix, owner, channels, false).await
	}

	/// Called only after the HTTP handler authenticates an administrator.
	pub async fn clear_solo(&self, mix: u8) -> Result<(), &'static str> {
		self.request_solo(mix, String::new(), BTreeSet::new(), true)
			.await
	}

	/// Sends a `BridgeCommand::Solo` request to the connection worker and
	/// awaits its oneshot completion result.
	async fn request_solo(
		&self,
		mix: u8,
		owner: String,
		channels: BTreeSet<u8>,
		admin_clear: bool,
	) -> Result<(), &'static str> {
		if !self.is_connected() {
			return Err("Console disconnected — reconnecting.");
		}
		let (reply, result) = oneshot::channel();
		self.writes
			.send(BridgeCommand::Solo {
				mix,
				owner,
				channels,
				admin_clear,
				reply,
			})
			.await
			.map_err(|_| "Console disconnected — reconnecting.")?;
		result
			.await
			.map_err(|_| "Console disconnected — reconnecting.")?
	}

	/// Applies a relative `delta` level adjustment across `channels` on `mix`
	/// and awaits the worker's completion result.
	pub async fn group(&self, mix: u8, channels: Vec<u8>, delta: i16) -> Result<(), &'static str> {
		if !self.is_connected() {
			return Err("Console disconnected — reconnecting.");
		}
		let (reply, result) = oneshot::channel();
		self.writes
			.send(BridgeCommand::Group {
				mix,
				channels,
				delta,
				reply,
			})
			.await
			.map_err(|_| "Console disconnected — reconnecting.")?;
		result
			.await
			.map_err(|_| "Console disconnected — reconnecting.")?
	}

	/// Validates `change` and stereo-mix pan eligibility, then enqueues the
	/// command even when the console is offline so it can be staged for the
	/// active/selected scene and pushed once connected on that scene.
	pub async fn change(&self, change: DeviceChange) -> Result<(), &'static str> {
		change.validate()?;
		if change.path == PAN && !stereo_mix(&self.state.read().await.values, change.mix) {
			return Err("Pan is available only on a stereo-linked mix.");
		}
		self.writes
			.send(BridgeCommand::Change(change))
			.await
			.map_err(|_| "Bridge command channel closed.")
	}
}

// endregion

// ============================================================================================== //