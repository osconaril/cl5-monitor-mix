// CL5-Monitor-Mix - crates/server/src/console/stereo_mix.rs

// ============================================================================================== //
// region: Imports
// ============================================================================================== //

use std::collections::HashMap;

use crate::console::constants::*;

// endregion

// ============================================================================================== //
// region: fn stereo_mix
// ============================================================================================== //

pub fn stereo_mix(values: &HashMap<String, String>, mix: u8) -> bool {
	values
		.get(&format!("{MIX_ROLE} {mix} 0"))
		.is_some_and(|role| matches!(role.trim_matches('"'), "StereoL" | "StereoR"))
}

// endregion

// ============================================================================================== //