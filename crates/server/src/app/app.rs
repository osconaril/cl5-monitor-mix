// CL5-Monitor-Mix - crates/server/src/app/app.rs

// ============================================================================================== //
// region: Imports
// ============================================================================================== //

use std::{collections::HashMap, sync::{Arc, Mutex}};

use chrono::Utc;
use rusqlite::{Connection, OptionalExtension, params};

use crate::{
	console::{
		ConsoleBridge::*,
		StagedSceneChange::*,
		StagedSceneStore::*,
		WitnessedSceneSink::*,
		WitnessedSceneSummary::*,
	},
	database::{
		db::*,
		migrate::*,
		staged_changes::*,
		witnessed_scenes::*,
	},
	devices::{
		AdminOverview::AdminOverview, Attempt::Attempt, LiveConnection::*, User::*,
	},
};

// endregion

// ============================================================================================== //
// region: struct App
// ============================================================================================== //

#[derive(Clone)]
pub struct App {
	pub db: Db,
	// Login attempts are deliberately process-local: only sessions need to
	// survive a routine server restart.
	pub attempts: Arc<Mutex<HashMap<String, Attempt>>>,
	pub bridge: ConsoleBridge,
	pub live_connections: Arc<LiveConnections>,
}

impl App {
	/// Records or updates a scene witnessed from the mixer (`sscurrent_ex`,
	/// `ssrecall_ex`, or `ssinfo_ex`). Preserves an existing `scene_name` if
	/// `name` is `None`.
	pub fn record_witnessed_scene(
		&self,
		scene_number: u16,
		name: Option<&str>,
	) -> rusqlite::Result<()> {
		let now = Utc::now().to_rfc3339();
		let conn = self.db.lock().unwrap();
		conn.execute(
			"INSERT INTO witnessed_scenes(scene_number, scene_name, last_witnessed_at)
			VALUES(?1, ?2, ?3)
			ON CONFLICT(scene_number) DO UPDATE SET
				scene_name = COALESCE(excluded.scene_name, witnessed_scenes.scene_name),
				last_witnessed_at = excluded.last_witnessed_at",
			params![i64::from(scene_number), name, now],
		)?;
		Ok(())
	}

	/// Saves or updates a single console parameter value for `scene_number`.
	pub fn upsert_scene_parameter(
		&self,
		scene_number: u16,
		param_key: &str,
		value: &str,
	) -> rusqlite::Result<()> {
		let now = Utc::now().to_rfc3339();
		let conn = self.db.lock().unwrap();
		conn.execute(
			"INSERT OR IGNORE INTO witnessed_scenes(scene_number, scene_name, last_witnessed_at)
			VALUES(?1, NULL, ?2)",
			params![i64::from(scene_number), now],
		)?;
		conn.execute(
			"INSERT INTO scene_parameters(scene_number, param_key, value, updated_at)
			VALUES(?1, ?2, ?3, ?4)
			ON CONFLICT(scene_number, param_key) DO UPDATE SET
				value = excluded.value,
				updated_at = excluded.updated_at",
			params![i64::from(scene_number), param_key, value, now],
		)?;
		Ok(())
	}

	/// Bulk-persists a snapshot map (`param_key -> value`) for `scene_number`
	/// inside a single transaction.
	pub fn save_scene_snapshot(
		&self,
		scene_number: u16,
		scene_name: Option<&str>,
		values: &HashMap<String, String>,
	) -> rusqlite::Result<()> {
		let now = Utc::now().to_rfc3339();
		let mut conn = self.db.lock().unwrap();
		let tx = conn.transaction()?;
		tx.execute(
			"INSERT INTO witnessed_scenes(scene_number, scene_name, last_witnessed_at)
			VALUES(?1, ?2, ?3)
			ON CONFLICT(scene_number) DO UPDATE SET
				scene_name = COALESCE(excluded.scene_name, witnessed_scenes.scene_name),
				last_witnessed_at = excluded.last_witnessed_at",
			params![i64::from(scene_number), scene_name, now],
		)?;
		for (param_key, value) in values {
			tx.execute(
				"INSERT INTO scene_parameters(scene_number, param_key, value, updated_at)
				VALUES(?1, ?2, ?3, ?4)
				ON CONFLICT(scene_number, param_key) DO UPDATE SET
					value = excluded.value,
					updated_at = excluded.updated_at",
				params![i64::from(scene_number), param_key, value, now],
			)?;
		}
		tx.commit()?;
		Ok(())
	}

	/// Loads all stored parameters for a witnessed scene so performers can view
	/// or edit them when offline.
	pub fn load_scene_parameters(
		&self,
		scene_number: u16,
	) -> rusqlite::Result<HashMap<String, String>> {
		let conn = self.db.lock().unwrap();
		let mut stmt = conn.prepare(
			"SELECT param_key, value FROM scene_parameters WHERE scene_number = ?1",
		)?;
		let rows = stmt.query_map([i64::from(scene_number)], |row| {
			Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
		})?;
		let mut map = HashMap::new();
		for row in rows {
			let (k, v) = row?;
			map.insert(k, v);
		}
		Ok(map)
	}

	/// Lists witnessed scenes ordered by `scene_number` along with how many
	/// staged changes each scene currently has.
	pub fn list_witnessed_scenes(&self) -> rusqlite::Result<Vec<WitnessedSceneSummary>> {
		let conn = self.db.lock().unwrap();
		let mut stmt = conn.prepare(
			"SELECT
				w.scene_number,
				w.scene_name,
				w.last_witnessed_at,
				(SELECT COUNT(*) FROM staged_changes s WHERE s.scene_number = w.scene_number)
			FROM witnessed_scenes w
			ORDER BY w.scene_number ASC",
		)?;
		let rows = stmt.query_map([], |row| {
			let num: i64 = row.get(0)?;
			let staged_count: i64 = row.get(3)?;
			Ok(WitnessedSceneSummary {
				scene_number: u16::try_from(num).unwrap_or(0),
				scene_name: row.get(1)?,
				last_witnessed_at: row.get(2)?,
				staged_count: usize::try_from(staged_count).unwrap_or(0),
			})
		})?;
		rows.collect()
	}

	/// Inserts or replaces a staged performer change for `scene_number` and
	/// `param_key`.
	pub fn upsert_staged_change(
		&self,
		scene_number: u16,
		param_key: &str,
		path: &str,
		input: u8,
		mix: u8,
		value: &str,
	) -> rusqlite::Result<()> {
		let now = Utc::now().to_rfc3339();
		let conn = self.db.lock().unwrap();
		conn.execute(
			"INSERT INTO staged_changes(
				scene_number, param_key, path, input, mix, value, updated_at
			) VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7)
			ON CONFLICT(scene_number, param_key) DO UPDATE SET
				path = excluded.path,
				input = excluded.input,
				mix = excluded.mix,
				value = excluded.value,
				updated_at = excluded.updated_at",
			params![
				i64::from(scene_number),
				param_key,
				path,
				i64::from(input),
				i64::from(mix),
				value,
				now,
			],
		)?;
		Ok(())
	}

	/// Retrieves all staged changes for `scene_number` to push when the
	/// console is connected and on that scene.
	pub fn staged_changes_for_scene(
		&self,
		scene_number: u16,
	) -> rusqlite::Result<Vec<StagedSceneChange>> {
		let conn = self.db.lock().unwrap();
		let mut stmt = conn.prepare(
			"SELECT scene_number, param_key, path, input, mix, value, updated_at
			FROM staged_changes
			WHERE scene_number = ?1
			ORDER BY updated_at ASC",
		)?;
		let rows = stmt.query_map([i64::from(scene_number)], |row| {
			let scene: i64 = row.get(0)?;
			let input: i64 = row.get(3)?;
			let mix: i64 = row.get(4)?;
			Ok(StagedSceneChange {
				scene_number: u16::try_from(scene).unwrap_or(0),
				param_key: row.get(1)?,
				path: row.get(2)?,
				input: u8::try_from(input).unwrap_or(0),
				mix: u8::try_from(mix).unwrap_or(0),
				value: row.get(5)?,
				updated_at: row.get(6)?,
			})
		})?;
		rows.collect()
	}

	/// Clears a single staged change once applied/acknowledged on the console.
	pub fn clear_staged_change(&self, scene_number: u16, param_key: &str) -> rusqlite::Result<()> {
		let conn = self.db.lock().unwrap();
		conn.execute(
			"DELETE FROM staged_changes WHERE scene_number = ?1 AND param_key = ?2",
			params![i64::from(scene_number), param_key],
		)?;
		Ok(())
	}

	/// Clears all staged changes for `scene_number` after a full scene sync.
	pub fn clear_staged_changes_for_scene(&self, scene_number: u16) -> rusqlite::Result<()> {
		let conn = self.db.lock().unwrap();
		conn.execute(
			"DELETE FROM staged_changes WHERE scene_number = ?1",
			[i64::from(scene_number)],
		)?;
		Ok(())
	}

	/// Builds a [`console::apply_line::WitnessedSceneSink`] backed by this
	/// `App`'s SQLite connection so incoming console lines persist witnessed
	/// scenes and parameter values.
	pub fn witnessed_scene_sink(&self) -> WitnessedSceneSink {
		let db_for_scene = self.db.clone();
		let db_for_param = self.db.clone();

		WitnessedSceneSink {
			record_scene: Arc::new(move |scene_number, name| {
				record_witnessed_scene_db(&db_for_scene, scene_number, name)
					.map_err(|err| err.to_string())
			}),
			upsert_parameter: Arc::new(move |scene_number, param_key, value| {
				upsert_scene_parameter_db(&db_for_param, scene_number, param_key, value)
					.map_err(|err| err.to_string())
			}),
		}
	}

	/// Builds a [`console::serve_connection::StagedSceneStore`] backed by this
	/// `App`'s SQLite connection so matching scene edits can be loaded and
	/// cleared when the console connects/recalls that scene.
	pub fn staged_scene_store(&self) -> StagedSceneStore {
		let db_for_load = self.db.clone();
		let db_for_clear = self.db.clone();

		StagedSceneStore {
			load_for_scene: Arc::new(move |scene_number| {
				load_staged_changes_db(&db_for_load, scene_number)
					.map_err(|err| err.to_string())
			}),
			clear_for_scene: Arc::new(move |scene_number| {
				clear_staged_changes_db(&db_for_clear, scene_number)
					.map_err(|err| err.to_string())
			}),
		}
	}
	
	// Open the SQLite database at the given path, applying any necessary migrations.
	pub fn open(path: &str) -> rusqlite::Result<Self> {
		let mut c = Connection::open(path)?;

		migrate(&mut c)?;

		Ok(Self {
			db: Arc::new(Mutex::new(c)),
			attempts: Default::default(),
			bridge: ConsoleBridge::offline(),
			live_connections: Arc::new(Default::default()),
		})
	}

	// Open an in-memory SQLite database for testing, applying any necessary migrations.
	#[cfg(test)]
	pub fn memory() -> rusqlite::Result<Self> {
    use rusqlite::Connection;

		let mut c = Connection::open_in_memory()?;
		migrate(&mut c)?;
		Ok(Self {
			db: Arc::new(Mutex::new(c)),
			attempts: Default::default(),
			bridge: ConsoleBridge::offline(),
			live_connections: Arc::new(Default::default()),
		})
	}
	
	pub fn with_console(mut self, address: String) -> Self {
		self.bridge = ConsoleBridge::start_with_stores(
			address,
			Some(self.staged_scene_store()),
			Some(self.witnessed_scene_sink()),
		);
		self
	}

	// Replace the console bridge with a test double.
	#[cfg(test)]
	pub fn with_bridge(mut self, bridge: ConsoleBridge) -> Self {
		self.bridge = bridge;
		self
	}

	// Check if an admin user exists in the database.
	pub fn has_admin(&self) -> rusqlite::Result<bool> {
		Ok(self.db.lock().unwrap().query_row(
			"SELECT EXISTS(SELECT 1 FROM users WHERE role='admin')",
			[],
			|r| r.get::<_, i64>(0),
		)? != 0)
	}

	// Add a user to the database with the given name, passcode, and role.
	#[cfg(test)]
	pub fn add_user(&self, n: &str, p: &str, role: &str) -> Result<(), String> {
		// Validate the name and passcode before attempting to insert the new user.
		valid(n, p)?;

		// Get the current UTC time in RFC 3339 format for the created_at and updated_at fields
		let now = Utc::now().to_rfc3339();

		// Insert the new user into the database. If the name is already in use, return an error.
		self.db
			.lock()
			.unwrap()
			.execute(
				"INSERT INTO users(name,passcode,role,created_at,updated_at) VALUES(?1,?2,?3,?4,?4)",
				params![n.trim(), p.trim(), role, now]
			)
			.map(|_|())
			.map_err(|_|"That name is already in use.".into())
	}

	// Add the first admin user to the database with the given name and passcode.
	pub fn add_first_admin(&self, n: &str, p: &str) -> Result<(), String> {
		// Validate the name and passcode before attempting to insert the first admin.
		valid(n, p)?;

		// Use a transaction to ensure that the check for existing admins and the insertion of the
		// new admin are atomic.
		let mut connection = self.db.lock().unwrap();
		let transaction = connection
			.transaction()
			.map_err(|_| "Could not create the first admin. Try again.".to_string())?;

		// Check if an admin already exists
		let has_admin: i64 = transaction
			.query_row(
				"SELECT EXISTS(SELECT 1 FROM users WHERE role='admin')",
				[],
				|row| row.get(0),
			)
			.map_err(|_| "Could not create the first admin. Try again.".to_string())?;
		if has_admin != 0 {
			return Err("An administrator already exists. Sign in instead.".into());
		}

		// Get the current UTC time in RFC 3339 format for the created_at and updated_at fields
		let now = Utc::now().to_rfc3339();

		// Insert the first admin user
		transaction
			.execute(
				"INSERT INTO users(name,passcode,role,created_at,updated_at) VALUES(?1,?2,'admin',?3,?3)",
				params![n.trim(), p.trim(), now],
			)
			.map_err(|_| "That name is already in use. Try another name.".to_string())?;
		transaction
			.commit()
			.map_err(|_| "Could not create the first admin. Try again.".to_string())
	}

	// This function retrieves a user from the database based on their name and passcode.
	pub fn user(&self, n: &str, p: &str) -> rusqlite::Result<Option<User>> {
		self.db
			.lock()
			.unwrap()
			.query_row(
				"SELECT name,role,updated_at FROM users WHERE name=?1 AND passcode=?2",
				params![n.trim(), p.trim()],
				|r| {
					Ok(User {
						name: r.get(0)?,
						role: r.get(1)?,
						updated_at: r.get(2)?,
					})
				},
			)
			.optional()
	}

	// This function retrieves a list of all user names from the database, ordered alphabetically
	// (case-insensitive).
	pub fn user_names(&self) -> rusqlite::Result<Vec<String>> {
		let connection = self.db.lock().unwrap();
		let mut statement =
			connection.prepare("SELECT name FROM users ORDER BY name COLLATE NOCASE")?;
		let names = statement.query_map([], |row| row.get(0))?.collect();

		names
	}

	// This function retrieves an overview of the admin panel.
	pub async fn admin_overview(&self) -> rusqlite::Result<AdminOverview> {
		let (users, history, devices_connected) = {
			let c = self.db.lock().unwrap();
			let mut statement = c.prepare(
				"SELECT name, role, passcode, last_sign_in FROM users ORDER BY name COLLATE NOCASE",
			)?;
			let users = statement
				.query_map([], |r| {
					let name: String = r.get(0)?;
					let mixes = c
						.prepare(
							"SELECT mix_name FROM user_mixes WHERE user_name=?1 ORDER BY mix_name",
						)?
						.query_map([&name], |m| m.get(0))?
						.collect::<rusqlite::Result<Vec<String>>>()?;
					Ok(AdminUser {
						name,
						role: r.get(1)?,
						passcode: r.get(2)?,
						mixes,
						last_sign_in: r.get(3)?,
					})
				})?
				.collect::<rusqlite::Result<Vec<_>>>()?;
			let mut history_statement = c.prepare(
				"SELECT who, what, happened_at FROM admin_history ORDER BY id DESC LIMIT 20",
			)?;
			let history = history_statement
				.query_map([], |r| {
					Ok(HistoryRow {
						who: r.get(0)?,
						what: r.get(1)?,
						when: r.get(2)?,
					})
				})?
				.collect::<rusqlite::Result<Vec<_>>>()?;
			let devices_connected = self.live_connections.count();
			(users, history, devices_connected)
		};
		let state = self.bridge.state().await;
		let mix_labels = (0..24)
			.map(|mix| {
				let key = format!("MIXER:Current/Mix/Label/Name {mix} 0");
				state
					.values
					.get(&key)
					.filter(|label| !label.is_empty())
					.cloned()
					.unwrap_or_else(|| format!("Mix {}", mix + 1))
			})
			.collect();
		Ok(AdminOverview {
			users,
			history,
			console: ConsoleStatus {
				connected: self.bridge.is_connected(),
				address: env::var("CL5_CONSOLE_ADDRESS")
					.unwrap_or_else(|_| "Not configured".into()),
				scene_number: state.scene_number,
				scene_name: state.scene_name,
				mix_labels,
				devices_connected,
			},
			// Surface the exact address main() printed at startup so the admin
			// panel can mirror "CL5 Monitor Mix listening on http://{address}".
			listen_address: env::var("CL5_LISTEN").unwrap_or_else(|_| "0.0.0.0:8080".into()),
		})
	}

	// This function records an administrative action in the admin_history table of the database.
	pub fn audit(&self, who: &str, what: &str) -> rusqlite::Result<()> {
		self.db.lock().unwrap().execute(
			"INSERT INTO admin_history(who,what,happened_at) VALUES(?1,?2,?3)",
			params![who, what, Utc::now().to_rfc3339()],
		)?;
		Ok(())
	}

	// This function retrieves the list of mixes assigned to a specific user from the database.
	pub fn user_mixes(&self, name: &str) -> rusqlite::Result<Vec<String>> {
		let c = self.db.lock().unwrap();
		let mixes = c
			.prepare("SELECT mix_name FROM user_mixes WHERE user_name=?1 ORDER BY mix_name")?
			.query_map([name], |row| row.get(0))?
			.collect();
		mixes
	}

	// This function creates a new user in the database.
	pub fn create_user(&self, actor: &str, f: &NewUser) -> Result<String, String> {
		// If the passcode is "Generate", generate a new random passcode; otherwise, use the
		// provided passcode.
		let passcode = if f.passcode.trim() == "Generate" {
			generate_passcode()
		} else {
			f.passcode.trim().to_string()
		};

		// Validate the name and passcode before attempting to insert the new user.
		valid(&f.name, &passcode)?;

		// Validate the role to ensure it's either "admin" or "performer".
		if !matches!(f.role.as_str(), "admin" | "performer") {
			return Err("Choose admin or performer.".into());
		}

		// Get the current UTC time in RFC 3339 format for the created_at and updated_at fields
		let now = Utc::now().to_rfc3339();

		// Insert the new user into the database. If the name is already in use, return an error.
		self.db
			.lock()
			.unwrap()
			.execute(
				"INSERT INTO users(name,passcode,role,created_at,updated_at) VALUES(?1,?2,?3,?4,?4)",
				params![f.name.trim(), passcode, f.role, now]
			)
			.map_err(|_| "That name is already in use.".to_string())?;

		// Record the action in the admin_history table.
		self.audit(actor, &format!("Added {} ({})", f.name.trim(), f.role))
			.map_err(|_| "Could not save history.".to_string())?;

		// Return the passcode of the newly created user.
		Ok(passcode)
	}

	// This function resets the passcode for a specific user in the database.
	pub fn reset_passcode(&self, actor: &str, name: &str, requested: &str) -> Result<String, String> {
		// If the requested passcode is "Generate", generate a new random passcode; otherwise, use the
		// provided passcode.
		let passcode = if requested.trim() == "Generate" {
			generate_passcode()
		} else {
			requested.trim().into()
		};

		// Validate the name and passcode before attempting to reset the user's passcode.
		valid(name, &passcode)?;

		// Get the current UTC time in RFC 3339 format for the updated_at field
		let now = Utc::now().to_rfc3339();

		// Update the user's passcode in the database. If the user does not exist, return an error.
		let changed = self
			.db
			.lock()
			.unwrap()
			.execute(
				"UPDATE users SET passcode=?1,updated_at=?2 WHERE name=?3",
				params![passcode, now, name],
			)
			.map_err(|_| "Could not reset passcode.".to_string())?;
		if changed == 0 {
			return Err("That user no longer exists.".into());
		}

		// Disconnect the user from any live connections after resetting their passcode.
		self.live_connections.disconnect_user(name);

		// Record the action in the admin_history table.
		self.audit(actor, &format!("Reset passcode for {name}"))
			.map_err(|_| "Could not save history.".to_string())?;

		// Return the new passcode of the user.
		Ok(passcode)
	}

	pub fn delete_user(&self, actor: &str, name: &str) -> Result<(), String> {
		if actor == name {
			return Err("You cannot delete yourself.".into());
		}
		let c = self.db.lock().unwrap();
		let role: Option<String> = c
			.query_row("SELECT role FROM users WHERE name=?1", [name], |r| r.get(0))
			.optional()
			.map_err(|_| "Could not find that user.".to_string())?;
		if role.as_deref() == Some("admin")
			&& c.query_row("SELECT COUNT(*) FROM users WHERE role='admin'", [], |r| {
				r.get::<_, i64>(0)
			})
			.unwrap_or(0)
				<= 1
		{
			return Err("The last admin cannot be deleted.".into());
		}
		c.execute("DELETE FROM user_mixes WHERE user_name=?1", [name])
			.map_err(|_| "Could not delete saved settings.".to_string())?;
		c.execute("DELETE FROM performer_layouts WHERE user_name=?1", [name])
			.map_err(|_| "Could not delete saved layout.".to_string())?;
		c.execute("DELETE FROM sessions WHERE user_name=?1", [name])
			.map_err(|_| "Could not sign out that user.".to_string())?;
		if c.execute("DELETE FROM users WHERE name=?1", [name])
			.map_err(|_| "Could not delete that user.".to_string())?
			== 0
		{
			return Err("That user no longer exists.".into());
		}
		drop(c);
		self.live_connections.disconnect_user(name);
		self.audit(actor, &format!("Deleted {name} and their saved settings"))
			.map_err(|_| "Could not save history.".to_string())
	}

	pub fn assign_mixes(&self, actor: &str, name: &str, mixes: &[String]) -> Result<(), String> {
		let c = self.db.lock().unwrap();
		if c.query_row(
			"SELECT EXISTS(SELECT 1 FROM users WHERE name=?1)",
			[name],
			|r| r.get::<_, i64>(0),
		)
		.unwrap_or(0)
			== 0
		{
			return Err("That user no longer exists.".into());
		}
		let tx = c
			.unchecked_transaction()
			.map_err(|_| "Could not save mix assignments.".to_string())?;
		tx.execute("DELETE FROM user_mixes WHERE user_name=?1", [name])
			.map_err(|_| "Could not save mix assignments.".to_string())?;
		for mix in canonical_mix_numbers(mixes)? {
			tx.execute(
				"INSERT INTO user_mixes(user_name,mix_name) VALUES(?1,?2)",
				params![name, mix],
			)
			.map_err(|_| "Could not save mix assignments.".to_string())?;
		}
		tx.commit()
			.map_err(|_| "Could not save mix assignments.".to_string())?;
		drop(c);
		self.audit(actor, &format!("Changed mix assignments for {name}"))
			.map_err(|_| "Could not save history.".to_string())
	}
}