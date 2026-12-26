// CL5-Monitor-Mix - crates/server/src/console/ConnectionSession.rs

// ============================================================================================== //
// region: Imports
// ============================================================================================== //

use std::{collections::{HashMap, VecDeque}, sync::Arc};

use tokio::{
	io::AsyncWriteExt,
	net::tcp::OwnedWriteHalf,
	sync::{
		broadcast,
		mpsc,
		RwLock,
		watch
	},
};

use crate::{
	console::{
		apply_line::apply_line_with_sink,
		BridgeCommand::*,
		BridgeEvent::*,
		change_key::*,
		ConsoleState::*,
		constants::*,
		DeviceChange::*,
		group_levels::*,
		is_scene_recall::*,
		publish_solos::*,
		scene_number_reply::*,
		snapshot_commands::*,
		StagedSceneStore::*,
		stereo_mix::*,
		value_reply::*,
		WitnessedSceneSink::*,
	},
	solo::{Solos},
};

// endregion

// ============================================================================================== //
// region: struct ConnectionSession
// ============================================================================================== //

/// Mutable per-session protocol and queue state held across a single TCP link.
pub struct ConnectionSession<'a> {
	/// Half-duplex writer for outbound RCP commands over the active TCP stream.
	pub write: &'a mut OwnedWriteHalf,
	/// Shared console state holding parameter values, active scene info, and solo statuses.
	pub state: &'a Arc<RwLock<ConsoleState>>,
	/// Watch sender indicating whether the session has completed snapshot sync.
	pub connected: &'a watch::Sender<bool>,
	/// Broadcast sender publishing `BridgeEvent` updates to connected subscribers.
	pub events: &'a broadcast::Sender<BridgeEvent>,
	/// Per-mix solo tracking and reconnect restoration helper.
	pub solos: &'a mut Solos,
	/// Optional persistent store for reading and clearing scene-scoped staged edits.
	pub staged_store: Option<&'a StagedSceneStore>,
	/// Optional persistence sink for recording witnessed scenes and parameter values.
	pub scene_sink: Option<&'a WitnessedSceneSink>,
	/// FIFO queue of sent query/info commands awaiting `OK ` or `ERROR ` completion.
	pub sent_commands: VecDeque<String>,
	/// Outgoing `set` values queued per parameter key for quantization/reply tracking.
	pub in_flight: HashMap<String, VecDeque<String>>,
	/// Count of unacknowledged snapshot/query commands remaining in the current sync pass.
	pub outstanding: usize,
	/// Coalesced single-parameter edits waiting to be flushed over TCP.
	pub pending: HashMap<String, DeviceChange>,
}

impl<'a> ConnectionSession<'a> {
	/// Sends a newline-delimited RCP command and flushes immediately.
	pub async fn send_line_now(&mut self, command: &str) -> bool {
		self.write.write_all(command.as_bytes()).await.is_ok()
			&& self.write.write_all(b"\n").await.is_ok()
			&& self.write.flush().await.is_ok()
	}

	/// Sends a full snapshot query batch and tracks each command in `outstanding`.
	pub async fn enqueue_snapshot_batch(&mut self) -> bool {
		let snapshot = snapshot_commands();
		self.sent_commands.reserve(snapshot.len());
		for command in &snapshot {
			if self.write.write_all(command.as_bytes()).await.is_err()
				|| self.write.write_all(b"\n").await.is_err()
			{
				return false;
			}
			self.sent_commands.push_back(command.clone());
			self.outstanding += 1;
		}
		self.write.flush().await.is_ok()
	}

	/// Handles a single line received from the console socket.
	pub async fn handle_console_line(
		&mut self,
		line: String,
		writes: &mut mpsc::Receiver<BridgeCommand>,
	) -> bool {
		self.record_command_completion(&line);
		let restore_complete = line == "OK" && self.solos.acknowledge_restore();

		if !self.maybe_request_scene_info(&line).await {
			return false;
		}
		if !self.maybe_handle_scene_recall(&line, writes).await {
			return false;
		}

		self.process_value_line(&line);
		apply_line_with_sink(&line, self.state, self.events, self.scene_sink).await;

		if restore_complete {
			self.mark_connected_with_solo_notice("Sound desk reconnected — your full mix is back.").await;
		}

		self.maybe_finish_sync().await
	}

	/// Decrements `outstanding` on `OK ` or `ERROR ` lines and logs any errors.
	pub fn record_command_completion(&mut self, line: &str) {
		if line.starts_with("OK ") || line.starts_with("ERROR ") {
			let sent_cmd = self.sent_commands.pop_front();
			if line.starts_with("ERROR ") {
				eprintln!(
					"CONSOLE ERROR on {:?}: {} (outstanding before dec: {})",
					sent_cmd, line, self.outstanding
				);
			}
			self.outstanding = self.outstanding.saturating_sub(1);
		}
	}

	/// Requests scene metadata (`ssinfo_ex`) when a scene number reply arrives.
	pub async fn maybe_request_scene_info(&mut self, line: &str) -> bool {
		let Some(number) = scene_number_reply(line) else {
			return true;
		};
		let cmd = format!("ssinfo_ex {SCENE} {number}");
		if !self.send_line_now(&cmd).await {
			return false;
		}
		self.sent_commands.push_back(cmd);
		self.outstanding += 1;
		true
	}

	/// Resets per-scene transient state on scene recall and re-snapshots the mixer.
	pub async fn maybe_handle_scene_recall(
		&mut self,
		line: &str,
		writes: &mut mpsc::Receiver<BridgeCommand>,
	) -> bool {
		if !is_scene_recall(line) {
			return true;
		}
		self.pending.clear();
		self.in_flight.clear();
		while writes.try_recv().is_ok() {}

		let had_solo = !self.solos.statuses().is_empty();
		*self.solos = Solos::default();
		publish_solos(
			self.solos,
			had_solo.then(|| "Scene changed — solo cleared".into()),
			self.state,
			self.events,
		)
		.await;
		let _ = self.connected.send(false);

		self.enqueue_snapshot_batch().await
	}

	/// Reconciles incoming parameter values against `in_flight` and solo state.
	pub fn process_value_line(&mut self, line: &str) {
		let body = line
			.strip_prefix("NOTIFY ")
			.or_else(|| line.strip_prefix("OK "))
			.unwrap_or(line);
		let Some((path, input, mix, value)) = value_reply(body) else {
			return;
		};

		let key = format!("{path} {input} {mix}");
		let wire_val = value.split_whitespace().next().unwrap_or(value);

		if body.starts_with("set ") {
			if let Some(queue) = self.in_flight.get_mut(&key) {
				if let Some(popped) = queue.pop_front() {
					if popped != wire_val {
						eprintln!(
							"[serve_connection] QUANTIZED/ADJUSTED key={key:?}: sent={popped:?}, console={wire_val:?}"
						);
					}
				}
			}
		}

		if path == LEVEL && *self.connected.borrow() {
			if let (Ok(input), Ok(mix), Ok(parsed_val)) = (
				input.parse::<u8>(),
				mix.parse::<u8>(),
				wire_val.parse::<i16>(),
			) {
				if input < TOTAL_CHANNELS && mix < 24 {
					self.solos.observe(input, mix, parsed_val);
				}
			}
		}
	}

	/// Completes solo restoration, marks the session connected, and pushes any
	/// staged changes matching the active scene.
	pub async fn maybe_finish_sync(&mut self) -> bool {
		if self.outstanding != 0 || *self.connected.borrow() || self.solos.restoring() {
			return true;
		}

		if !self.solos.statuses().is_empty() && !self.restore_solos_after_sync().await {
			return false;
		}

		if !self.solos.restoring() {
			let _ = self.connected.send(true);
			let _ = self.events.send(BridgeEvent::Connected);
			if !self.push_staged_changes_for_active_scene().await {
				return false;
			}
		}

		true
	}

	/// Restores saved solos or clears them if the scene changed while offline.
	pub async fn restore_solos_after_sync(&mut self) -> bool {
		let state_snapshot = self.state.read().await.clone();
		let (restore, scene_changed) = self
			.solos
			.restore_after_reconnect(&state_snapshot.values, state_snapshot.scene_number);

		for (input, mix, value) in restore {
			let command = format!("set {LEVEL} {input} {mix} {value}\n");
			if self.write.write_all(command.as_bytes()).await.is_err() {
				return false;
			}
		}
		if self.write.flush().await.is_err() {
			return false;
		}

		if scene_changed || !self.solos.restoring() {
			if !scene_changed {
				self.solos.complete_restore_without_writes();
			}
			let notice = if scene_changed {
				"Scene changed — solo cleared"
			} else {
				"Sound desk reconnected — your full mix is back."
			};
			publish_solos(self.solos, Some(notice.into()), self.state, self.events).await;
		}

		true
	}

	/// Publishes a solo status message and marks the bridge connected.
	pub async fn mark_connected_with_solo_notice(&mut self, notice: &str) {
		publish_solos(self.solos, Some(notice.into()), self.state, self.events).await;
		let _ = self.connected.send(true);
		let _ = self.events.send(BridgeEvent::Connected);
	}

	/// Pushes staged changes from SQLite when the console is active on that
	/// scene, then clears the pushed rows for that scene.
	pub async fn push_staged_changes_for_active_scene(&mut self) -> bool {
		let Some(store) = self.staged_store else {
			return true;
		};
		let Some(scene_number) = self.state.read().await.scene_number else {
			return true;
		};

		let staged_items = match (store.load_for_scene)(scene_number) {
			Ok(items) if !items.is_empty() => items,
			Ok(_) => return true,
			Err(err) => {
				eprintln!(
					"[serve_connection] failed to load staged changes for scene {scene_number}: {err}"
				);
				return true;
			}
		};

		let current_values = self.state.read().await.values.clone();
		let mut pushed_any = false;

		for (param_key, change) in staged_items {
			if change.path == PAN && !stereo_mix(&current_values, change.mix) {
				continue;
			}
			let Ok(command) = change.rcp() else { continue };
			let wire_val = command.rsplit(' ').next().expect("command value").to_owned();
			self.in_flight.entry(param_key).or_default().push_back(wire_val);

			if self.write.write_all(command.as_bytes()).await.is_err()
				|| self.write.write_all(b"\n").await.is_err()
			{
				return false;
			}
			pushed_any = true;
		}

		if pushed_any {
			if self.write.flush().await.is_err() {
				return false;
			}
			if let Err(err) = (store.clear_for_scene)(scene_number) {
				eprintln!(
					"[serve_connection] failed to clear staged changes for scene {scene_number}: {err}"
				);
			}
		}

		true
	}

	/// Dispatches an incoming `BridgeCommand` from `ConsoleBridge`.
	pub async fn handle_bridge_command(&mut self, cmd: BridgeCommand) -> bool {
		match cmd {
			BridgeCommand::Change(change) => {
				self.pending.insert(change_key(&change), change);
				true
			}
			BridgeCommand::Group { mix, channels, delta, reply } => {
				self.handle_group_command(mix, channels, delta, reply).await
			}
			BridgeCommand::Solo { mix, owner, channels, admin_clear, reply } => {
				self.handle_solo_command(mix, owner, channels, admin_clear, reply).await
			}
		}
	}

	/// Applies a group relative delta across `channels` on `mix`.
	pub async fn handle_group_command(
		&mut self,
		mix: u8,
		channels: Vec<u8>,
		delta: i16,
		reply: tokio::sync::oneshot::Sender<Result<(), &'static str>>,
	) -> bool {
		if !*self.connected.borrow() {
			let _ = reply.send(Err("Console disconnected — reconnecting."));
			return true;
		}
		if !self.pending.is_empty()
			|| self.in_flight.values().any(|queue| !queue.is_empty())
			|| self.solos.pending(mix)
		{
			let _ = reply.send(Err("Mix levels are still updating. Try again in a moment."));
			return true;
		}

		let values = self.state.read().await.values.clone();
		match group_levels(mix, &channels, delta, &values) {
			Err(error) => {
				let _ = reply.send(Err(error));
				true
			}
			Ok(changes) => {
				for (input, value) in changes {
					let key = format!("{LEVEL} {input} {mix}");
					self.in_flight.entry(key).or_default().push_back(value.to_string());
					let command = format!("set {LEVEL} {input} {mix} {value}\n");
					if self.write.write_all(command.as_bytes()).await.is_err() {
						return false;
					}
				}
				if self.write.flush().await.is_err() {
					return false;
				}
				let _ = reply.send(Ok(()));
				true
			}
		}
	}

	/// Sets or clears solo state on `mix` and sends resulting level updates.
	pub async fn handle_solo_command(
		&mut self,
		mix: u8,
		owner: String,
		channels: std::collections::BTreeSet<u8>,
		admin_clear: bool,
		reply: tokio::sync::oneshot::Sender<Result<(), &'static str>>,
	) -> bool {
		if !*self.connected.borrow() {
			let _ = reply.send(Err("Console disconnected — reconnecting."));
			return true;
		}
		if !self.pending.is_empty() || self.in_flight.values().any(|queue| !queue.is_empty()) {
			let _ = reply.send(Err("Mix levels are still updating. Try again in a moment."));
			return true;
		}

		let state_snapshot = self.state.read().await.clone();
		let owner = if admin_clear {
			self.solos
				.statuses()
				.get(&mix)
				.map(|s| s.owner.clone())
				.unwrap_or(owner)
		} else {
			owner
		};

		match self
			.solos
			.set(mix, &owner, channels, &state_snapshot.values, state_snapshot.scene_number)
		{
			Err(error) => {
				let _ = reply.send(Err(error));
				true
			}
			Ok(changes) => {
				for (input, value) in changes {
					let command = format!("set {LEVEL} {input} {mix} {value}\n");
					if self.write.write_all(command.as_bytes()).await.is_err() {
						return false;
					}
				}
				if self.write.flush().await.is_err() {
					return false;
				}
				publish_solos(self.solos, None, self.state, self.events).await;
				let _ = reply.send(Ok(()));
				true
			}
		}
	}

	/// Drains coalesced `pending` changes over the TCP socket and records each
	/// sent value in `in_flight`.
	pub async fn flush_pending_changes(&mut self) -> bool {
		let mut wrote_any = false;
		let current_values = self.state.read().await.values.clone();

		for (_, change) in std::mem::take(&mut self.pending) {
			if change.path == PAN && !stereo_mix(&current_values, change.mix) {
				continue;
			}
			let Ok(command) = change.rcp() else { continue };
			let wire_val = command.rsplit(' ').next().expect("command value").to_owned();
			self.in_flight
				.entry(change_key(&change))
				.or_default()
				.push_back(wire_val);

			if self.write.write_all(command.as_bytes()).await.is_err()
				|| self.write.write_all(b"\n").await.is_err()
			{
				return false;
			}
			wrote_any = true;
		}

		!wrote_any || self.write.flush().await.is_ok()
	}
}

// endregion

// ============================================================================================== //