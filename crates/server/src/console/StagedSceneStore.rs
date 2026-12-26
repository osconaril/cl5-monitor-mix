// CL5-Monitor-Mix - crates/server/src/console/StagedSceneStore.rs

// ============================================================================================== //
// region: Imports
// ============================================================================================== //

use std::sync::{Arc};

use crate::console::DeviceChange::*;

// endregion

// ============================================================================================== //
// region: struct StagedSceneStore
// ============================================================================================== //

/// Callbacks that connect `serve_connection` to persistent per-scene staged
/// edits without coupling the TCP session loop directly to SQLite.
pub struct StagedSceneStore {
	/// Returns staged changes (`(param_key, DeviceChange)`) for `scene_number`.
	pub load_for_scene: Arc<dyn Fn(u16) -> Result<Vec<(String, DeviceChange)>, String> + Send + Sync>,
	/// Removes staged changes for `scene_number` after they are pushed/applied.
	pub clear_for_scene: Arc<dyn Fn(u16) -> Result<(), String> + Send + Sync>,
}

// endregion

// ============================================================================================== //