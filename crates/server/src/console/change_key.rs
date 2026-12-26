// CL5-Monitor-Mix - crates/server/src/console/change_key

// ============================================================================================== //
// region: Imports
// ============================================================================================== //

use crate::console::DeviceChange::DeviceChange;

// ============================================================================================== //
// region: fn change_key
// ============================================================================================== //

/// Builds the canonical parameter key (`"<path> <input> <mix>"`) used to
/// coalesce pending changes and match incoming console state/replies.
pub fn change_key(change: &DeviceChange) -> String {
	format!("{} {} {}", change.path, change.input, change.mix)
}

// endregion

// ============================================================================================== //