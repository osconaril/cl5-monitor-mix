// CL5-Monitor-Mix - crates/server/src/devices/LiveConnections.rs

// ============================================================================================== //
// region: Imports
// ============================================================================================== //

use std::{
	collections::HashMap,
	sync::{
		Mutex,
		atomic::{
			AtomicU64,
			AtomicUsize,
			Ordering,
		},
	},
};

use tokio::sync::broadcast;

// endregion

// ============================================================================================== //
// region: Types
// ============================================================================================== //

/// Represents a single active WebSocket/live client connection tracked under a
/// session token, along with a shutdown broadcast sender used to close it on
/// sign-out or session revocation.
pub struct LiveConnection {
	/// Monotonically increasing identifier unique to this connection instance.
	pub id: u64,
	/// Authenticated user name associated with this connection.
	pub user_name: String,
	/// Broadcast sender triggered when this specific connection must close.
	pub shutdown: broadcast::Sender<()>,
}

/// Thread-safe registry of active live client connections indexed by session
/// token, supporting per-connection, per-user, and per-token teardown.
#[derive(Default)]
pub struct LiveConnections {
	/// Counter used to assign unique IDs to newly registered connections.
	next_id: AtomicU64,
	/// Current count of active connections across all tokens.
	active: AtomicUsize,
	/// Active connections grouped by session token.
	entries: Mutex<HashMap<String, Vec<LiveConnection>>>,
}

// endregion

// ============================================================================================== //
// region: impl LiveConnections
// ============================================================================================== //

impl LiveConnections {
	/// Registers a new live connection under `token` for `user_name`, returning
	/// its assigned connection `id` and a `shutdown` receiver that fires if the
	/// session or user is disconnected.
	pub fn connect(
		&self,
		token: String,
		user_name: String,
	) -> (u64, broadcast::Receiver<()>) {
		let id = self.next_id.fetch_add(1, Ordering::Relaxed);
		let (shutdown, receiver) = broadcast::channel(1);
		self.entries
			.lock()
			.unwrap()
			.entry(token)
			.or_default()
			.push(LiveConnection {
				id,
				user_name,
				shutdown,
			});
		self.active.fetch_add(1, Ordering::Relaxed);
		(id, receiver)
	}

	/// Removes a single connection matching `(token, id)` when its stream closes
	/// normally, decrementing the active connection counter if found.
	pub fn disconnect(&self, token: &str, id: u64) {
		let removed = {
			let mut entries = self.entries.lock().unwrap();
			let Some(connections) = entries.get_mut(token) else {
				return;
			};
			let before = connections.len();
			connections.retain(|connection| connection.id != id);
			let removed = before != connections.len();
			if connections.is_empty() {
				entries.remove(token);
			}
			removed
		};
		if removed {
			self.active.fetch_sub(1, Ordering::Relaxed);
		}
	}

	/// Disconnects and signals shutdown for every active connection belonging to
	/// `user_name` across all session tokens.
	pub fn disconnect_user(&self, user_name: &str) {
		let shutdown = {
			let mut entries = self.entries.lock().unwrap();
			let mut shutdown = Vec::new();
			for connections in entries.values_mut() {
				connections.retain(|connection| {
					if connection.user_name == user_name {
						shutdown.push(connection.shutdown.clone());
						false
					} else {
						true
					}
				});
			}
			entries.retain(|_, connections| !connections.is_empty());
			shutdown
		};
		if !shutdown.is_empty() {
			self.active.fetch_sub(shutdown.len(), Ordering::Relaxed);
			for connection in shutdown {
				let _ = connection.send(());
			}
		}
	}

	/// Disconnects and signals shutdown for all connections registered under
	/// `token`.
	pub fn disconnect_token(&self, token: &str) {
		let shutdown = self
			.entries
			.lock()
			.unwrap()
			.remove(token)
			.unwrap_or_default();
		if !shutdown.is_empty() {
			self.active.fetch_sub(shutdown.len(), Ordering::Relaxed);
			for connection in shutdown {
				let _ = connection.shutdown.send(());
			}
		}
	}

	/// Returns the total number of currently active live connections.
	pub fn count(&self) -> usize {
		self.active.load(Ordering::Relaxed)
	}
}

// endregion

// ============================================================================================== //