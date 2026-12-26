// CL5-Monitor-Mix - crates/server/src/console/group_levels.rs

// ============================================================================================== //
// region: Imports
// ============================================================================================== //

use std::collections::{BTreeSet, HashMap};

use crate::console::constants::*;

// endregion

// ============================================================================================== //
// region: fn group_levels
// ============================================================================================== //

/// Apply a whole-dB delta to console readback, preserving fractional offsets.
/// Off is negative infinity, so adding a delta leaves it Off. Saturation at
/// either endpoint is the only case where the members' balance can change.
pub fn group_levels(
	mix: u8,
	channels: &[u8],
	delta: i16,
	values: &HashMap<String, String>,
) -> Result<Vec<(u8, i16)>, &'static str> {
	if mix >= 24
		|| channels.is_empty()
		|| channels.iter().any(|input| *input >= TOTAL_CHANNELS)
		|| channels.iter().collect::<BTreeSet<_>>().len() != channels.len()
	{
		return Err("That group or mix is not available.");
	}
	if !(-149..=149).contains(&delta) {
		return Err("Group movement must be a whole dB from -149 to 149.");
	}
	let mut changes = Vec::new();
	for &input in channels {
		let old = values
			.get(&format!("{LEVEL} {input} {mix}"))
			.and_then(|value| value.parse::<i16>().ok())
			.filter(|value| *value == crate::solo::OFF || (-13800..=1000).contains(value))
			.ok_or("Group levels are unavailable. Wait for the console to reconnect.")?;
		let shifted = i32::from(old) + i32::from(delta) * 100;
		let value = if old == crate::solo::OFF || shifted < -13800 {
			crate::solo::OFF
		} else {
			shifted.min(1000) as i16
		};
		if value != old {
			changes.push((input, value));
		}
	}
	Ok(changes)
}

// endregion

// ============================================================================================== //