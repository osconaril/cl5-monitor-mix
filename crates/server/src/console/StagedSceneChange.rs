// CL5-Monitor-Mix - crates/server/src/console/StagedSceneChange.rs

// ============================================================================================== //
// region: Imports
// ============================================================================================== //

use serde::{
	Deserialize,
	Serialize,
};

// endregion

// ============================================================================================== //
// region: struct StagedSceneChange
// ============================================================================================== //

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct StagedSceneChange {
	pub scene_number: u16,
	pub param_key: String,
	pub path: String,
	pub input: u8,
	pub mix: u8,
	pub value: String,
	pub updated_at: String,
}

// endregion

// ============================================================================================== //