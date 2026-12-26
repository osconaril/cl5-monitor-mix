// CL5-Monitor-Mix - crates/server/src/console/BridgeCommand.rs

// ============================================================================================== //
// region: Imports
// ============================================================================================== //

use std::collections::BTreeSet;
use tokio::sync::oneshot;

use crate::console::DeviceChange::*;

// endregion

// ============================================================================================== //
// region: enum BridgeCommand
// ============================================================================================== //

/// Outgoing commands sent from HTTP/API handlers and `ConsoleBridge` methods
/// to the background `serve_connection` TCP writer loop.
pub enum BridgeCommand {
	/// A single validated parameter change (level, on/off, or pan) queued for
	/// batched/coalesced RCP transmission.
	Change(DeviceChange),
	/// Applies a relative whole-dB `delta` across a set of input `channels` on
	/// a target `mix` bus, returning the outcome over `reply`.
	Group {
		/// Target mix bus index (`0..24`).
		mix: u8,
		/// Input channel indices included in the group level adjustment.
		channels: Vec<u8>,
		/// Relative level change in whole dB applied to each channel.
		delta: i16,
		/// Oneshot channel used to report success or a user-facing error back
		/// to the caller.
		reply: oneshot::Sender<Result<(), &'static str>>,
	},
	/// Updates or clears solo state for `owner` across `channels` on `mix`,
	/// returning the outcome over `reply`.
	Solo {
		/// Target mix bus index (`0..24`).
		mix: u8,
		/// Performer/user identifier owning the solo on `mix`.
		owner: String,
		/// Set of soloed input channel indices (empty when clearing solo).
		channels: BTreeSet<u8>,
		/// Whether an administrator requested clearing an existing solo on `mix`.
		admin_clear: bool,
		/// Oneshot channel used to report success or a user-facing error back
		/// to the caller.
		reply: oneshot::Sender<Result<(), &'static str>>,
	},
}

// endregion

// ============================================================================================== //