// CL5-Monitor-Mix - crates/server/src/console/ConsoleSnapshot.rs

// ============================================================================================== //
// region: Imports
// ============================================================================================== //

use serde::Serialize;

use crate::console::ConsoleState::*;

// endregion

// ============================================================================================== //
// region: struct ConsoleSnapshot
// ============================================================================================== //

#[derive(Serialize)]
pub struct ConsoleSnapshot {
    kind: &'static str,
    connected: bool,
    state: ConsoleState,
}

// endregion

// ============================================================================================== //