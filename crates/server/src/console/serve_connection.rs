// CL5-Monitor-Mix - crates/server/src/console/serve_connection.rs

// ============================================================================================== //
// region: Imports
// ============================================================================================== //

use std::{collections::{HashMap, VecDeque}, sync::Arc, time::Duration};

use tokio::{
	io::{
		AsyncBufReadExt,
		BufReader,
	},
	net::TcpStream,
	sync::{
		RwLock,
		broadcast,
		mpsc,
		watch,
	},
	time::interval,
};

use crate::{
	console::{
		BridgeCommand::*,
		BridgeEvent::*,
		ConnectionSession::*,
		ConsoleState::*,
		StagedSceneStore::*,
		WitnessedSceneSink::*,
	},
	solo::*,
};

// endregion

// ============================================================================================== //
// region: Connection Loop
// ============================================================================================== //

/// Runs the active RCP session over a single connected `TcpStream` until the
/// peer disconnects, an I/O error occurs, or the command channel closes.
///
/// Returns `true` when `run_bridge` should reconnect, or `false` on shutdown
/// or unrecoverable socket write failure.
pub async fn serve_connection(
	stream: TcpStream,
	state: &Arc<RwLock<ConsoleState>>,
	connected: &watch::Sender<bool>,
	events: &broadcast::Sender<BridgeEvent>,
	writes: &mut mpsc::Receiver<BridgeCommand>,
	solos: &mut Solos,
) -> bool {
	serve_connection_with_staged_store(stream, state, connected, events, writes, solos, None, None).await
}

/// Same as [`serve_connection`], with an optional [`StagedSceneStore`] used to
/// push staged edits once connected on a matching scene, and an optional
/// [`WitnessedSceneSink`] used to persist witnessed scenes and parameters.
pub async fn serve_connection_with_staged_store(
	stream: TcpStream,
	state: &Arc<RwLock<ConsoleState>>,
	connected: &watch::Sender<bool>,
	events: &broadcast::Sender<BridgeEvent>,
	writes: &mut mpsc::Receiver<BridgeCommand>,
	solos: &mut Solos,
	staged_store: Option<&StagedSceneStore>,
	scene_sink: Option<&WitnessedSceneSink>,
) -> bool {
	let (read, mut write) = stream.into_split();
	let mut lines = BufReader::new(read).lines();

	let mut session = ConnectionSession {
		write: &mut write,
		state,
		connected,
		events,
		solos,
		staged_store,
		scene_sink,
		sent_commands: VecDeque::new(),
		in_flight: HashMap::new(),
		outstanding: 0,
		pending: HashMap::new(),
	};

	if !session.enqueue_snapshot_batch().await {
		return false;
	}

	let mut flush = interval(Duration::from_millis(50));

	loop {
		tokio::select! {
			line = lines.next_line() => match line {
				Ok(Some(line)) => {
					if !session.handle_console_line(line, writes).await {
						return false;
					}
				}
				other => {
					eprintln!(
						"CONSOLE STREAM ENDED (outstanding={}): {:?}",
						session.outstanding, other
					);
					return true;
				}
			},
			cmd = writes.recv() => match cmd {
				Some(cmd) => {
					if !session.handle_bridge_command(cmd).await {
						return false;
					}
				}
				None => return false,
			},
			_ = flush.tick(), if *session.connected.borrow() && session.outstanding == 0 && !session.pending.is_empty() => {
				if !session.flush_pending_changes().await {
					return false;
				}
			}
		}
	}
}

// endregion

// ============================================================================================== //