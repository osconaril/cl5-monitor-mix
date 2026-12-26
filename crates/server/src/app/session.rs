// CL5-Monitor-Mix - crates/server/src/app/session.rs

// ============================================================================================== //
// region: Imports
// ============================================================================================== //



// endregion

// ============================================================================================== //
// region: fn session
// ============================================================================================== //

pub fn session(a: &App, h: &HeaderMap) -> Option<User> {
	let token = cookie(h)?;
	a.db
		.lock()
		.unwrap()
		.query_row(
			"SELECT u.name,u.role,u.updated_at FROM sessions s JOIN users u ON u.name=s.user_name WHERE s.token=?1 AND s.user_updated_at=u.updated_at",
			[token],
			|r| Ok(User { name: r.get(0)?, role: r.get(1)?, updated_at: r.get(2)? }),
		)
		.optional()
		.ok()?
}

// endregion

// ============================================================================================== //