// CL5-Monitor-Mix - crates/server/src/console/BridgeEvent

// ============================================================================================== //
// region: Imports
// ============================================================================================== //

use std::collections::HashMap;

use serde::Serialize;

use crate::solo::*;

// endregion

// ============================================================================================== //
// region: enum BridgeEvent
// ============================================================================================== //

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub enum BridgeEvent {
	SoloChanged {
		solos: HashMap<u8, SoloStatus>,
		notice: Option<String>,
	},
	Connected,
	Disconnected,
	Value {
		key: String,
		value: String,
	},
	SceneRecalled {
		number: u16,
		name: Option<String>,
	},
}

// endregion

// ============================================================================================== //