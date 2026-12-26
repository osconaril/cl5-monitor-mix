// CL5-Monitor-Mix - crates/server/src/console/is_scene_recall.rs

// ============================================================================================== //
// region: Imports
// ============================================================================================== //

use crate::console::constants::SCENE;

// endregion

// ============================================================================================== //
// region: fn is_scene_recall
// ============================================================================================== //

pub fn is_scene_recall(line: &str) -> bool {
	let Some(rest) = line.strip_prefix("NOTIFY ssrecall_ex ") else {
		return false;
	};
	rest.split_whitespace()
		.next()
		.is_some_and(|path| path.trim_matches('"') == SCENE)
}

// endregion

// ============================================================================================== //