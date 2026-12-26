// CL5-Monitor-Mix - crates/server/src/console/ConsoleState

// ============================================================================================== //
// Imports
// ============================================================================================== //

use std::collections::HashMap;

use serde::Serialize;

use crate::solo::*;

// endregion

// ============================================================================================== //
// regoin: struct ConsoleState
// ============================================================================================== //

/// The complete read-only picture used by the screens. Values intentionally
/// retain Yamaha's wire representation: engineer-set fractional levels must
/// arrive in browsers unchanged.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct ConsoleState {
	pub values: HashMap<String, String>,
	pub scene_number: Option<u16>,
	pub scene_name: Option<String>,
	pub solos: HashMap<u8, SoloStatus>,
	pub solo_notice: Option<String>,
}

// endregion

// ============================================================================================== //