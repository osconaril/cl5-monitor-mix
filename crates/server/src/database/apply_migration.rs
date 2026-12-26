// CL5-Montor-Mix - crates/server/src/database/apply_migration.rs

// ============================================================================================== //
// region: Imports
// ============================================================================================== //

use chrono::Utc;
use rusqlite::{Connection, params};

// endregion

// ============================================================================================== //
// region: fn apply_migration
// ============================================================================================== //

pub fn apply_migration(c: &mut Connection, version: &str, sql: &str) -> rusqlite::Result<()> {
	let transaction = c.transaction()?;
	let applied = transaction.query_row(
		"SELECT EXISTS(SELECT 1 FROM schema_migrations WHERE version=?1)",
		[version],
		|row| row.get::<_, i64>(0),
	)?;
	if applied == 0 {
		transaction.execute_batch(sql)?;
		transaction.execute(
			"INSERT INTO schema_migrations(version, applied_at) VALUES(?1, ?2)",
			params![version, Utc::now().to_rfc3339()],
		)?;
	}
	transaction.commit()?;
	Ok(())
}

// endregion

// ============================================================================================== //