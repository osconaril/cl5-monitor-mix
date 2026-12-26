// CL5-Montor-Mix - crates/server/src/database/migrate.rs

// ============================================================================================== //
// region: Imports
// ============================================================================================== //

use rusqlite::Connection;

use crate::{
	database::apply_migration::*,
};

// endregion

// ============================================================================================== //
// region: fn migrate
// ============================================================================================== //

pub fn migrate(c: &mut Connection) -> rusqlite::Result<()> {
	c.execute_batch(
		"CREATE TABLE IF NOT EXISTS schema_migrations (version TEXT PRIMARY KEY, applied_at TEXT NOT NULL);",
	)?;

	apply_migration(
		c,
		"0001_users",
		include_str!("../../migrations/0001_users.sql"),
	)?;

	apply_migration(
		c,
		"0002_admin_portal",
		include_str!("../../migrations/0002_admin_portal.sql"),
	)?;
	apply_migration(
		c,
		"0003_performer_layouts",
		include_str!("../../migrations/0003_performer_layouts.sql"),
	)?;
	apply_migration(
		c,
		"0004_witnessed_scenes",
		include_str!("../../migrations/0004_witnessed_scenes.sql"),
	)?;
	Ok(())
}

// endregion

// ============================================================================================== //