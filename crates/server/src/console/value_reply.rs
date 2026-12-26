// CL5-Monitor-Mix - crates/server/src/console/value_reply.rs

// ============================================================================================== //
// region: fn value_reply
// ============================================================================================== //

/// Parses an RCP get/set reply while preserving the complete wire value.  Label
/// values are quoted and may contain spaces, so treating the reply as exactly
/// five whitespace-delimited words would silently discard them.
pub fn value_reply(text: &str) -> Option<(&str, &str, &str, &str)> {
	fn next_word(text: &str) -> Option<(&str, &str)> {
		let text = text.trim_start();
		let end = text.find(char::is_whitespace).unwrap_or(text.len());
		(!text[..end].is_empty()).then_some((&text[..end], &text[end..]))
	}

	let (operation, text) = next_word(text)?;
	if !matches!(operation, "set" | "get") {
		return None;
	}
	let (path, text) = next_word(text)?;
	let (first, text) = next_word(text)?;
	let (second, value) = next_word(text)?;
	let value = value.trim_start();
	(!value.is_empty()).then_some((path, first, second, value))
}

// endregion

// ============================================================================================== //