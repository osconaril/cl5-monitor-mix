// CL5-Monitor-Mix - crates/server/src/console/ConsoleStatus.rs

// ============================================================================================== //
// region: Imports
// ============================================================================================== //

use serde::Serialize;

// endregion

// ============================================================================================== //
// region: struct ConsoleStatus
// ============================================================================================== //

#[derive(Serialize)]
pub struct ConsoleStatus {
	connected: bool,
	address: String,
	scene_number: Option<u16>,
	scene_name: Option<String>,
	mix_labels: Vec<String>,
	devices_connected: usize,
}

// endregion

// ============================================================================================== //