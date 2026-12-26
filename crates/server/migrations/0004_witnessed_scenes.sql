-- Stores each scene witnessed from the Yamaha CL5 mixer so performers can
-- inspect and edit scene parameters even when the console is offline.
CREATE TABLE IF NOT EXISTS witnessed_scenes (
	scene_number INTEGER PRIMARY KEY,
	scene_name TEXT,
	last_witnessed_at TEXT NOT NULL
);

-- Stores the last-known parameter snapshot for each witnessed scene,
-- keyed by "<path> <input> <mix>" (matching change_key / state.values).
CREATE TABLE IF NOT EXISTS scene_parameters (
	scene_number INTEGER NOT NULL REFERENCES witnessed_scenes(scene_number) ON DELETE CASCADE,
	param_key TEXT NOT NULL,
	value TEXT NOT NULL,
	updated_at TEXT NOT NULL,
	PRIMARY KEY (scene_number, param_key)
);

-- Stores performer edits staged for a specific scene while disconnected or
-- waiting for the console to recall that scene.
CREATE TABLE IF NOT EXISTS staged_changes (
	scene_number INTEGER NOT NULL,
	param_key TEXT NOT NULL,
	path TEXT NOT NULL,
	input INTEGER NOT NULL,
	mix INTEGER NOT NULL,
	value TEXT NOT NULL,
	updated_at TEXT NOT NULL,
	PRIMARY KEY (scene_number, param_key)
);

CREATE INDEX IF NOT EXISTS idx_scene_parameters_scene
	ON scene_parameters(scene_number);

CREATE INDEX IF NOT EXISTS idx_staged_changes_scene
	ON staged_changes(scene_number);