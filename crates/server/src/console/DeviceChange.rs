// CL5-Monitor-Mix - crates/server/src/console/device_change.rs

// ============================================================================================== //
// region: Imports
// ============================================================================================== //

use serde::{Deserialize, Serialize};

use crate::console::constants::*;

// endregion

// ============================================================================================== //
// region: struct DeviceChange
// ============================================================================================== //

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct DeviceChange {
	pub path: String,
	pub input: u8,
	pub mix: u8,
	pub value: String,
}

impl DeviceChange {
	/// Validates both the protocol allow-list and the performer-safe value
	/// domain before anything is placed on the console write queue.
	pub fn validate(&self) -> Result<(), &'static str> {
		if !matches!(self.path.as_str(), LEVEL | ON | PAN) {
			return Err("That control is not available from Monitor Mix.");
		}
		if self.input >= TOTAL_CHANNELS || self.mix >= 24 {
			return Err("That channel or mix is not available.");
		}
		match self.path.as_str() {
			LEVEL if self.value == "Off" => Ok(()),
			LEVEL => {
				let db = self
					.value
					.parse::<i16>()
					.map_err(|_| "Send level must be a whole dB value or Off.")?;
				if (-138..=10).contains(&db) && self.value == db.to_string() {
					Ok(())
				} else {
					Err("Send level must be a whole dB value or Off.")
				}
			}
			ON if matches!(self.value.as_str(), "0" | "1") => Ok(()),
			PAN if self
				.value
				.parse::<i16>()
				.is_ok_and(|v| (-63..=63).contains(&v) && self.value == v.to_string()) =>
			{
				Ok(())
			}
			_ => Err("That value is not valid for this control."),
		}
	}

	/// Produces only an allow-listed RCP `set` command. `Off` is the protocol's
	/// -infinity sentinel; the browser never gets to select it directly.
	pub fn rcp(&self) -> Result<String, &'static str> {
		self.validate()?;
		let value = if self.path == LEVEL && self.value == "Off" {
			"-32768".to_owned()
		} else if self.path == LEVEL {
			(self.value.parse::<i16>().expect("validated whole dB") * 100).to_string()
		} else {
			self.value.clone()
		};
		Ok(format!(
			"set {} {} {} {value}",
			self.path, self.input, self.mix
		))
	}
}

// endregion

// ============================================================================================== //