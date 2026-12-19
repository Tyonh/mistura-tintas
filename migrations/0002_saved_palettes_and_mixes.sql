-- Biblioteca pessoal de paletas e misturas reutilizáveis entre projetos
CREATE TABLE IF NOT EXISTS saved_mixes (
    id TEXT PRIMARY KEY NOT NULL,
    user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    target_hex TEXT NOT NULL,
    recipe_json TEXT NOT NULL,
    total_drops INTEGER NOT NULL DEFAULT 20,
    match_score REAL NOT NULL DEFAULT 0.0,
    created_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_saved_mixes_user_id ON saved_mixes(user_id);

CREATE TABLE IF NOT EXISTS saved_palettes (
    id TEXT PRIMARY KEY NOT NULL,
    user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    created_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_saved_palettes_user_id ON saved_palettes(user_id);

CREATE TABLE IF NOT EXISTS saved_palette_items (
    id TEXT PRIMARY KEY NOT NULL,
    palette_id TEXT NOT NULL REFERENCES saved_palettes(id) ON DELETE CASCADE,
    sort_order INTEGER NOT NULL DEFAULT 0,
    label TEXT NOT NULL,
    target_hex TEXT NOT NULL,
    recipe_json TEXT NOT NULL,
    total_drops INTEGER NOT NULL DEFAULT 20,
    match_score REAL NOT NULL DEFAULT 0.0
);

CREATE INDEX IF NOT EXISTS idx_saved_palette_items_palette_id ON saved_palette_items(palette_id);
