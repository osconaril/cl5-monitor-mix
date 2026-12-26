// CL5-Monitor-Mix - crates/server/src/console/scene_number_reply.rs

// ============================================================================================== //
// region: Imports
// ============================================================================================== //

use crate::console::constants::*;

// ============================================================================================== //
// region: fn scene_number_reply
// ============================================================================================== //

pub fn scene_number_reply(line: &str) -> Option<u16> {
	let rest = line.strip_prefix("OK sscurrent_ex ")?;
	let (path, num) = rest.split_once(' ')?;
	(path.trim_matches('"') == SCENE)
		.then(|| num.trim().parse().ok())
		.flatten()
}

// endregion

// ============================================================================================== //