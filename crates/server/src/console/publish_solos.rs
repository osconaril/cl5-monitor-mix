// CL5-Monitor-Mix - crates/server/src/console/publish_solos.rs

// ============================================================================================== //
// region: Imports

use std::sync::Arc;

use tokio::sync::{RwLock, broadcast};

use crate::console::{
	BridgeEvent::*,
	ConsoleState::*,
};
use crate::solo::*;

// endregion

// ============================================================================================== //
// region: fn publish_solos
// ============================================================================================== //

pub async fn publish_solos(
	solos: &Solos,
	notice: Option<String>,
	state: &Arc<RwLock<ConsoleState>>,
	events: &broadcast::Sender<BridgeEvent>,
) {
	let statuses = solos.statuses();
	let mut state = state.write().await;
	state.solos = statuses.clone();
	state.solo_notice = notice.clone();
	let _ = events.send(BridgeEvent::SoloChanged {
		solos: statuses,
		notice,
	});
}

// endregion

// ============================================================================================== //