// CL5-Monitor-Mix - crates/server/src/console/apply_line.rs

// ============================================================================================== //
// region: Imports
// ============================================================================================== //

use std::sync::Arc;

use tokio::sync::{
	RwLock,
	broadcast,
};

use crate::console::{
	BridgeEvent::*,
	ConsoleState::*,
	constants::*,
	value_reply::*,
	WitnessedSceneSink::*,
};

// endregion

// ============================================================================================== //
// region: fn apply_line
// ============================================================================================== //

/// Parses a single incoming RCP response or notification line from the console,
/// updates the shared `ConsoleState`, and broadcasts any resulting `BridgeEvent`
/// to connected subscribers without SQLite persistence.
pub async fn apply_line(
	line: &str,
	state: &Arc<RwLock<ConsoleState>>,
	events: &broadcast::Sender<BridgeEvent>,
) {
	apply_line_with_sink(line, state, events, None).await;
}

// endregion

// ============================================================================================== //
// region: fn apply_line_with_sink
// ============================================================================================== //

/// Parses a single incoming RCP response or notification line from the console,
/// updates `ConsoleState`, broadcasts `BridgeEvent` updates, and persists
/// witnessed scenes and parameter values to `sink` when provided.
pub async fn apply_line_with_sink(
	line: &str,
	state: &Arc<RwLock<ConsoleState>>,
	events: &broadcast::Sender<BridgeEvent>,
	sink: Option<&WitnessedSceneSink>,
) {
	// Strip RCP transport prefixes so both unsolicited pushes and command replies
	// are handled through the same body parser.
	let text = strip_rcp_prefix(line);

	if try_apply_value_reply(text, state, events, sink).await {
		return;
	}

	let words: Vec<_> = text.split_whitespace().collect();
	if words.len() < 3 || words[1].trim_matches('"') != SCENE {
		return;
	}

	match words[0] {
		"sscurrent_ex" | "ssrecall_ex" => {
			if let Ok(number) = words[2].trim_matches('"').parse::<u16>() {
				apply_scene_number(number, state, sink).await;
			}
		}
		"ssinfo_ex" if words.len() >= 4 => {
			if let Ok(number) = words[2].trim_matches('"').parse::<u16>() {
				let name = words[3..].join(" ").trim_matches('"').to_owned();
				apply_scene_info(number, name, state, events, sink).await;
			}
		}
		_ => {}
	}
}

// endregion

// ============================================================================================== //
// region: fn strip_rcp_prefix
// ============================================================================================== //

/// Strips leading `NOTIFY ` or `OK ` prefixes from an incoming RCP line.
fn strip_rcp_prefix(line: &str) -> &str {
	line.strip_prefix("NOTIFY ")
		.or_else(|| line.strip_prefix("OK "))
		.unwrap_or(line)
}

// endregion

// ============================================================================================== //
// region: fn try_apply_value_reply
// ============================================================================================== //

/// Applies a parameter value line to `ConsoleState`, broadcasts `BridgeEvent::Value`,
/// and persists it to the active witnessed scene in SQLite if known.
async fn try_apply_value_reply(
	text: &str,
	state: &Arc<RwLock<ConsoleState>>,
	events: &broadcast::Sender<BridgeEvent>,
	sink: Option<&WitnessedSceneSink>,
) -> bool {
	let Some((path, first, second, value)) = value_reply(text) else {
		return false;
	};

	let key = format!("{path} {first} {second}");
	let owned_value = value.to_owned();

	let active_scene = {
		let mut guard = state.write().await;
		guard.values.insert(key.clone(), owned_value.clone());
		guard.scene_number
	};

	let _ = events.send(BridgeEvent::Value {
		key: key.clone(),
		value: owned_value.clone(),
	});

	if let (Some(sink), Some(scene_number)) = (sink, active_scene) {
		if let Err(err) = (sink.upsert_parameter)(scene_number, &key, &owned_value) {
			eprintln!(
				"[apply_line] failed to persist parameter {key:?} for scene {scene_number}: {err}"
			);
		}
	}

	true
}

// endregion

// ============================================================================================== //
// region: fn apply_scene_number
// ============================================================================================== //

/// Records a witnessed scene number (`sscurrent_ex` / `ssrecall_ex`) in
/// `ConsoleState` and SQLite.
async fn apply_scene_number(
	number: u16,
	state: &Arc<RwLock<ConsoleState>>,
	sink: Option<&WitnessedSceneSink>,
) {
	state.write().await.scene_number = Some(number);

	if let Some(sink) = sink {
		if let Err(err) = (sink.record_scene)(number, None) {
			eprintln!("[apply_line] failed to record witnessed scene {number}: {err}");
		}
	}
}

// endregion

// ============================================================================================== //
// region: fn apply_scene_info
// ============================================================================================== //

/// Records a witnessed scene name (`ssinfo_ex`), updates `ConsoleState`,
/// persists to SQLite, and broadcasts `BridgeEvent::SceneRecalled`.
async fn apply_scene_info(
	number: u16,
	name: String,
	state: &Arc<RwLock<ConsoleState>>,
	events: &broadcast::Sender<BridgeEvent>,
	sink: Option<&WitnessedSceneSink>,
) {
	{
		let mut guard = state.write().await;
		guard.scene_number = Some(number);
		guard.scene_name = Some(name.clone());
	}

	if let Some(sink) = sink {
		if let Err(err) = (sink.record_scene)(number, Some(name.as_str())) {
			eprintln!(
				"[apply_line] failed to record witnessed scene {number} ({name:?}): {err}"
			);
		}
	}

	let _ = events.send(BridgeEvent::SceneRecalled {
		number,
		name: Some(name),
	});
}

// endregion

// ============================================================================================== //