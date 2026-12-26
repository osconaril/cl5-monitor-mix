// CL5-Monitor-Mix - crates/server/src/database/staged_changes.rs

// ============================================================================================== //
// region: Imports
// ============================================================================================== //

use crate::{
	console::DeviceChange::*,
	database::db::*,
};

// endregion

// ============================================================================================== //
// region: fn load_staged_changes_db
// ============================================================================================== //

/// Loads staged changes for `scene_number` as `(param_key, DeviceChange)` pairs
/// for `StagedSceneStore`.
pub fn load_staged_changes_db(
	db: &Db,
	scene_number: u16,
) -> rusqlite::Result<Vec<(String, DeviceChange)>> {
	let conn = db.lock().unwrap();
	let mut stmt = conn.prepare(
		"SELECT param_key, path, input, mix, value
		 FROM staged_changes
		 WHERE scene_number = ?1
		 ORDER BY updated_at ASC",
	)?;
	let rows = stmt.query_map([i64::from(scene_number)], |row| {
		let param_key: String = row.get(0)?;
		let path: String = row.get(1)?;
		let input: i64 = row.get(2)?;
		let mix: i64 = row.get(3)?;
		let value: String = row.get(4)?;
		Ok((
			param_key,
			DeviceChange {
				path,
				input: u8::try_from(input).unwrap_or(0),
				mix: u8::try_from(mix).unwrap_or(0),
				value,
			},
		))
	})?;
	rows.collect()
}

// endregion

// ============================================================================================== //
// region: fn clear_staged_changes_db
// ============================================================================================== //

/// Deletes all staged changes for `scene_number` after they are pushed.
pub fn clear_staged_changes_db(db: &Db, scene_number: u16) -> rusqlite::Result<()> {
	let conn = db.lock().unwrap();
	conn.execute(
		"DELETE FROM staged_changes WHERE scene_number = ?1",
		[i64::from(scene_number)],
	)?;
	Ok(())
}

// endregion

// ============================================================================================== //