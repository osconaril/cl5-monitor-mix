// CL5-Monitor-Mix - crates/server/src/layout/Group.rs

// ============================================================================================== //
// region: Imports
// ============================================================================================== //

use serde::{Deserialize, Serialize};

// endregion

// ============================================================================================== //
// region: struct Group
// ============================================================================================== //

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Group {
	pub id: String,
	pub name: String,
	pub channels: Vec<u8>,
}

// endregion

// ============================================================================================== //