// CL5-Monitor-Mix - crates/server/src/database/witnessed_scenes.rs

// ============================================================================================== //
// region: Imports
// ============================================================================================== //

use chrono::Utc;
use rusqlite::params;

use crate::database::db::*;

// endregion

// ============================================================================================== //
// region: fn record_witnessed_scene_db
// ============================================================================================== //

/// Records or updates a scene witnessed from the console in `witnessed_scenes`.
pub fn record_witnessed_scene_db(
	db: &Db,
	scene_number: u16,
	name: Option<&str>,
) -> rusqlite::Result<()> {
	let now = Utc::now().to_rfc3339();
	let conn = db.lock().unwrap();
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

// region: fn upsert_scene_parameter_db
// ============================================================================================== //

/// Persists a single parameter value for `scene_number` in `scene_parameters`,
/// ensuring the parent row exists in `witnessed_scenes`.
pub fn upsert_scene_parameter_db(
	db: &Db,
	scene_number: u16,
	param_key: &str,
	value: &str,
) -> rusqlite::Result<()> {
	let now = Utc::now().to_rfc3339();
	let conn = db.lock().unwrap();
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

// endregion

// ============================================================================================== //