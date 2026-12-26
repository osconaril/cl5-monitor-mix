// CL5-Montor-Mix - crates/server/src/console/snapshot_commands.rs

// ============================================================================================== //
// region: Imports
// ============================================================================================== //

use crate::console::constants::*;

// endregion

// ============================================================================================== //
// region: fn snapshot_commands
// ============================================================================================== //

pub fn snapshot_commands() -> Vec<String> {
	let mut commands = Vec::with_capacity(5_812);
	for input in 0..TOTAL_CHANNELS {
		for mix in 0..24 {
			for path in [LEVEL, ON, PAN] {
				commands.push(format!("get {path} {input} {mix}"));
			}
		}
		for path in [INPUT_NAME, INPUT_COLOR] {
			commands.push(format!("get {path} {input} 0"));
		}
	}
	for mix in 0..24 {
		for path in [MIX_NAME, MIX_BUS_TYPE, MIX_ROLE] {
			commands.push(format!("get {path} {mix} 0"));
		}
	}
	let command = format!("sscurrent_ex {SCENE}");
	println!("{}", command);

	commands.push(command);
	
	commands
}

// endregion

// ============================================================================================== //