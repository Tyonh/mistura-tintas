//! Biblioteca pessoal de paletas e misturas salvas para reutilização entre projetos.

use serde::Serialize;
use sqlx::FromRow;
use uuid::Uuid;

use crate::db::Database;
use crate::mixer::MixRecipe;
use crate::projects::{ProjectColorRow, ProjectColorView};

#[derive(Debug, Clone, Serialize, FromRow)]
struct SavedMixRow {
    id: String,
    user_id: String,
    name: String,
    target_hex: String,
    recipe_json: String,
    total_drops: i64,
    match_score: f64,
    created_at: String,
}

#[derive(Debug, Clone)]
pub struct SavedMixView {
    pub id: String,
    pub name: String,
    pub target_hex: String,
    pub total_drops: u32,
    #[allow(dead_code)]
    pub match_score: f64,
    pub recipe: Option<MixRecipe>,
    #[allow(dead_code)]
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, FromRow)]
struct SavedPaletteRow {
    id: String,
    user_id: String,
    name: String,
    created_at: String,
}

#[derive(Debug, Clone, Serialize, FromRow)]
struct SavedPaletteItemRow {
    id: String,
    palette_id: String,
    sort_order: i64,
    label: String,
    target_hex: String,
    recipe_json: String,
    total_drops: i64,
    match_score: f64,
}

#[derive(Debug, Clone)]
pub struct SavedPaletteItemView {
    #[allow(dead_code)]
    pub id: String,
    pub label: String,
    pub target_hex: String,
    #[allow(dead_code)]
    pub total_drops: u32,
    #[allow(dead_code)]
    pub match_score: f64,
    #[allow(dead_code)]
    pub recipe: Option<MixRecipe>,
}

#[derive(Debug, Clone)]
pub struct SavedPaletteView {
    pub id: String,
    pub name: String,
    #[allow(dead_code)]
    pub created_at: String,
    pub items: Vec<SavedPaletteItemView>,
}

fn sanitize_name(raw: &str, fallback: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        fallback.to_string()
    } else {
        trimmed.chars().take(80).collect()
    }
}

fn now_iso() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format!("{secs}")
}

/// Salva uma cor/mistura de um projeto do usuário na biblioteca de misturas reutilizáveis.
pub async fn save_mix_from_project_color(
    db: &Database,
    user_id: &str,
    project_id: &str,
    color_id: &str,
    custom_name: Option<&str>,
) -> Result<Option<SavedMixView>, sqlx::Error> {
    let row = sqlx::query_as::<_, ProjectColorRow>(
        "SELECT pc.id, pc.project_id, pc.label, pc.target_hex, pc.recipe_json, pc.total_drops, pc.match_score
         FROM project_colors pc
         INNER JOIN projects p ON p.id = pc.project_id
         WHERE pc.id = ?1 AND pc.project_id = ?2 AND p.user_id = ?3",
    )
    .bind(color_id)
    .bind(project_id)
    .bind(user_id)
    .fetch_optional(db.pool())
    .await?;

    let Some(color) = row else {
        return Ok(None);
    };

    let mix_id = Uuid::new_v4().to_string();
    let name = custom_name
        .map(|n| sanitize_name(n, &color.label))
        .unwrap_or_else(|| sanitize_name(&color.label, "Mistura salva"));
    let created_at = now_iso();

    sqlx::query(
        "INSERT INTO saved_mixes (id, user_id, name, target_hex, recipe_json, total_drops, match_score, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
    )
    .bind(&mix_id)
    .bind(user_id)
    .bind(&name)
    .bind(&color.target_hex)
    .bind(&color.recipe_json)
    .bind(color.total_drops)
    .bind(color.match_score)
    .bind(&created_at)
    .execute(db.pool())
    .await?;

    let recipe = serde_json::from_str::<MixRecipe>(&color.recipe_json).ok();
    Ok(Some(SavedMixView {
        id: mix_id,
        name,
        target_hex: color.target_hex,
        total_drops: color.total_drops.max(1) as u32,
        match_score: color.match_score,
        recipe,
        created_at,
    }))
}

/// Salva todas as cores/receitas de um projeto como uma paleta reutilizável.
pub async fn save_palette_from_project(
    db: &Database,
    user_id: &str,
    project_id: &str,
    custom_name: Option<&str>,
) -> Result<Option<SavedPaletteView>, sqlx::Error> {
    let project_name: Option<String> =
        sqlx::query_scalar("SELECT name FROM projects WHERE id = ?1 AND user_id = ?2")
            .bind(project_id)
            .bind(user_id)
            .fetch_optional(db.pool())
            .await?;

    let Some(project_name) = project_name else {
        return Ok(None);
    };

    let colors = sqlx::query_as::<_, ProjectColorRow>(
        "SELECT id, project_id, label, target_hex, recipe_json, total_drops, match_score
         FROM project_colors
         WHERE project_id = ?1
         ORDER BY rowid ASC",
    )
    .bind(project_id)
    .fetch_all(db.pool())
    .await?;

    if colors.is_empty() {
        return Ok(None);
    }

    let palette_id = Uuid::new_v4().to_string();
    let name = custom_name
        .map(|n| sanitize_name(n, &project_name))
        .unwrap_or_else(|| sanitize_name(&project_name, "Paleta salva"));
    let created_at = now_iso();

    let mut tx = db.pool().begin().await?;
    sqlx::query(
        "INSERT INTO saved_palettes (id, user_id, name, created_at) VALUES (?1, ?2, ?3, ?4)",
    )
    .bind(&palette_id)
    .bind(user_id)
    .bind(&name)
    .bind(&created_at)
    .execute(&mut *tx)
    .await?;

    let mut items = Vec::with_capacity(colors.len());
    for (idx, c) in colors.into_iter().enumerate() {
        let item_id = Uuid::new_v4().to_string();
        sqlx::query(
            "INSERT INTO saved_palette_items (id, palette_id, sort_order, label, target_hex, recipe_json, total_drops, match_score)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        )
        .bind(&item_id)
        .bind(&palette_id)
        .bind(idx as i64)
        .bind(&c.label)
        .bind(&c.target_hex)
        .bind(&c.recipe_json)
        .bind(c.total_drops)
        .bind(c.match_score)
        .execute(&mut *tx)
        .await?;

        let recipe = serde_json::from_str::<MixRecipe>(&c.recipe_json).ok();
        items.push(SavedPaletteItemView {
            id: item_id,
            label: c.label,
            target_hex: c.target_hex,
            total_drops: c.total_drops.max(1) as u32,
            match_score: c.match_score,
            recipe,
        });
    }

    tx.commit().await?;

    Ok(Some(SavedPaletteView {
        id: palette_id,
        name,
        created_at,
        items,
    }))
}

/// Lista todas as misturas individuais salvas pelo usuário (mais recentes primeiro).
pub async fn list_saved_mixes(
    db: &Database,
    user_id: &str,
) -> Result<Vec<SavedMixView>, sqlx::Error> {
    let rows = sqlx::query_as::<_, SavedMixRow>(
        "SELECT id, user_id, name, target_hex, recipe_json, total_drops, match_score, created_at
         FROM saved_mixes
         WHERE user_id = ?1
         ORDER BY rowid DESC",
    )
    .bind(user_id)
    .fetch_all(db.pool())
    .await?;

    Ok(rows
        .into_iter()
        .map(|r| {
            let recipe = serde_json::from_str::<MixRecipe>(&r.recipe_json).ok();
            SavedMixView {
                id: r.id,
                name: r.name,
                target_hex: r.target_hex,
                total_drops: r.total_drops.max(1) as u32,
                match_score: r.match_score,
                recipe,
                created_at: r.created_at,
            }
        })
        .collect())
}

/// Lista todas as paletas salvas pelo usuário com seus itens (mais recentes primeiro).
pub async fn list_saved_palettes(
    db: &Database,
    user_id: &str,
) -> Result<Vec<SavedPaletteView>, sqlx::Error> {
    let palettes = sqlx::query_as::<_, SavedPaletteRow>(
        "SELECT id, user_id, name, created_at
         FROM saved_palettes
         WHERE user_id = ?1
         ORDER BY rowid DESC",
    )
    .bind(user_id)
    .fetch_all(db.pool())
    .await?;

    let mut out = Vec::with_capacity(palettes.len());
    for p in palettes {
        let rows = sqlx::query_as::<_, SavedPaletteItemRow>(
            "SELECT id, palette_id, sort_order, label, target_hex, recipe_json, total_drops, match_score
             FROM saved_palette_items
             WHERE palette_id = ?1
             ORDER BY sort_order ASC, rowid ASC",
        )
        .bind(&p.id)
        .fetch_all(db.pool())
        .await?;

        let items = rows
            .into_iter()
            .map(|r| {
                let recipe = serde_json::from_str::<MixRecipe>(&r.recipe_json).ok();
                SavedPaletteItemView {
                    id: r.id,
                    label: r.label,
                    target_hex: r.target_hex,
                    total_drops: r.total_drops.max(1) as u32,
                    match_score: r.match_score,
                    recipe,
                }
            })
            .collect();

        out.push(SavedPaletteView {
            id: p.id,
            name: p.name,
            created_at: p.created_at,
            items,
        });
    }

    Ok(out)
}

/// Aplica uma mistura salva em um projeto do usuário preservando a receita exata salva.
pub async fn apply_mix_to_project(
    db: &Database,
    user_id: &str,
    project_id: &str,
    mix_id: &str,
) -> Result<Option<ProjectColorView>, sqlx::Error> {
    let owns_project: Option<String> =
        sqlx::query_scalar("SELECT id FROM projects WHERE id = ?1 AND user_id = ?2")
            .bind(project_id)
            .bind(user_id)
            .fetch_optional(db.pool())
            .await?;

    if owns_project.is_none() {
        return Ok(None);
    }

    let mix = sqlx::query_as::<_, SavedMixRow>(
        "SELECT id, user_id, name, target_hex, recipe_json, total_drops, match_score, created_at
         FROM saved_mixes
         WHERE id = ?1 AND user_id = ?2",
    )
    .bind(mix_id)
    .bind(user_id)
    .fetch_optional(db.pool())
    .await?;

    let Some(mix) = mix else {
        return Ok(None);
    };

    let color_id = Uuid::new_v4().to_string();
    sqlx::query(
        "INSERT INTO project_colors (id, project_id, label, target_hex, recipe_json, total_drops, match_score)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
    )
    .bind(&color_id)
    .bind(project_id)
    .bind(&mix.name)
    .bind(&mix.target_hex)
    .bind(&mix.recipe_json)
    .bind(mix.total_drops)
    .bind(mix.match_score)
    .execute(db.pool())
    .await?;

    let recipe = serde_json::from_str::<MixRecipe>(&mix.recipe_json).ok();
    Ok(Some(ProjectColorView {
        id: color_id,
        label: mix.name,
        target_hex: mix.target_hex,
        total_drops: mix.total_drops.max(1) as u32,
        match_score: mix.match_score,
        recipe,
    }))
}

/// Aplica todas as cores/misturas de uma paleta salva em um projeto do usuário.
pub async fn apply_palette_to_project(
    db: &Database,
    user_id: &str,
    project_id: &str,
    palette_id: &str,
) -> Result<usize, sqlx::Error> {
    let owns_project: Option<String> =
        sqlx::query_scalar("SELECT id FROM projects WHERE id = ?1 AND user_id = ?2")
            .bind(project_id)
            .bind(user_id)
            .fetch_optional(db.pool())
            .await?;

    if owns_project.is_none() {
        return Ok(0);
    }

    let owns_palette: Option<String> =
        sqlx::query_scalar("SELECT id FROM saved_palettes WHERE id = ?1 AND user_id = ?2")
            .bind(palette_id)
            .bind(user_id)
            .fetch_optional(db.pool())
            .await?;

    if owns_palette.is_none() {
        return Ok(0);
    }

    let items = sqlx::query_as::<_, SavedPaletteItemRow>(
        "SELECT id, palette_id, sort_order, label, target_hex, recipe_json, total_drops, match_score
         FROM saved_palette_items
         WHERE palette_id = ?1
         ORDER BY sort_order ASC, rowid ASC",
    )
    .bind(palette_id)
    .fetch_all(db.pool())
    .await?;

    if items.is_empty() {
        return Ok(0);
    }

    let mut tx = db.pool().begin().await?;
    let count = items.len();
    for item in items {
        let color_id = Uuid::new_v4().to_string();
        sqlx::query(
            "INSERT INTO project_colors (id, project_id, label, target_hex, recipe_json, total_drops, match_score)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        )
        .bind(&color_id)
        .bind(project_id)
        .bind(&item.label)
        .bind(&item.target_hex)
        .bind(&item.recipe_json)
        .bind(item.total_drops)
        .bind(item.match_score)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;

    Ok(count)
}

pub async fn delete_saved_mix(
    db: &Database,
    user_id: &str,
    mix_id: &str,
) -> Result<bool, sqlx::Error> {
    let res = sqlx::query("DELETE FROM saved_mixes WHERE id = ?1 AND user_id = ?2")
        .bind(mix_id)
        .bind(user_id)
        .execute(db.pool())
        .await?;
    Ok(res.rows_affected() > 0)
}

pub async fn delete_saved_palette(
    db: &Database,
    user_id: &str,
    palette_id: &str,
) -> Result<bool, sqlx::Error> {
    let res = sqlx::query("DELETE FROM saved_palettes WHERE id = ?1 AND user_id = ?2")
        .bind(palette_id)
        .bind(user_id)
        .execute(db.pool())
        .await?;
    Ok(res.rows_affected() > 0)
}
