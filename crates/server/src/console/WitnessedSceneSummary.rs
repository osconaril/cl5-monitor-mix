// CL5-Monitor-Mix - crates/server/src/console/WitnessedSceneSummary.rs

// ============================================================================================== //
// region: Imports
// ============================================================================================== //

use serde::{Deserialize, Serialize};

// ============================================================================================== //
// region: struct WitnessedSceneSummary
// ============================================================================================== //

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct WitnessedSceneSummary {
	pub scene_number: u16,
	pub scene_name: Option<String>,
	pub last_witnessed_at: String,
	pub staged_count: usize,
}

// endregion

// ============================================================================================== //