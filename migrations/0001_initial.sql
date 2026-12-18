-- Esquema inicial do Mistura Tintas (SQLite WAL, portável para PostgreSQL)
PRAGMA foreign_keys = ON;

CREATE TABLE IF NOT EXISTS users (
    id TEXT PRIMARY KEY NOT NULL,
    email TEXT NOT NULL UNIQUE,
    password_hash TEXT NOT NULL,
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS sessions (
    token_hash BLOB PRIMARY KEY NOT NULL,
    user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    expires_at INTEGER NOT NULL,
    created_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_sessions_user_id ON sessions(user_id);

CREATE TABLE IF NOT EXISTS paints (
    id TEXT PRIMARY KEY NOT NULL,
    brand_line TEXT NOT NULL,
    code TEXT NOT NULL UNIQUE,
    name TEXT NOT NULL,
    family TEXT NOT NULL,
    hex TEXT NOT NULL,
    tint_strength REAL NOT NULL DEFAULT 1.0
);

CREATE TABLE IF NOT EXISTS user_paints (
    id TEXT PRIMARY KEY NOT NULL,
    user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    paint_id TEXT NOT NULL REFERENCES paints(id) ON DELETE RESTRICT,
    strength_override REAL,
    UNIQUE(user_id, paint_id)
);

CREATE INDEX IF NOT EXISTS idx_user_paints_user_id ON user_paints(user_id);

CREATE TABLE IF NOT EXISTS projects (
    id TEXT PRIMARY KEY NOT NULL,
    user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('pintura', 'miniatura')),
    image_path TEXT NOT NULL,
    created_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_projects_user_id ON projects(user_id);

CREATE TABLE IF NOT EXISTS project_colors (
    id TEXT PRIMARY KEY NOT NULL,
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    label TEXT NOT NULL,
    target_hex TEXT NOT NULL,
    recipe_json TEXT NOT NULL,
    total_drops INTEGER NOT NULL DEFAULT 20,
    match_score REAL NOT NULL DEFAULT 0.0
);

CREATE INDEX IF NOT EXISTS idx_project_colors_project_id ON project_colors(project_id);
