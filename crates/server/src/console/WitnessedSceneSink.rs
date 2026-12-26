// CL5-Monitor-Mix - crates/server/src/console/WitnessedSceneSink.rs

// ============================================================================================== //
// region: Imports

use std::sync::Arc;

// endregion

// ============================================================================================== //
// region: struct WitnessedSceneSink
// ============================================================================================== //

/// Callbacks that persist witnessed scene metadata and parameter snapshots into
/// SQLite (`cl5-monitor-mix.sqlite`) as console lines arrive.
#[derive(Clone)]
pub struct WitnessedSceneSink {
	/// Records or updates a witnessed scene (`scene_number`, optional `scene_name`).
	pub record_scene:
		Arc<dyn Fn(u16, Option<&str>) -> Result<(), String> + Send + Sync>,
	/// Persists a single `(scene_number, param_key, value)` entry for a witnessed scene.
	pub upsert_parameter:
		Arc<dyn Fn(u16, &str, &str) -> Result<(), String> + Send + Sync>,
}

// endregion

// ============================================================================================== //