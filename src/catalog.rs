use serde::{Deserialize, Serialize};
use sqlx::FromRow;

use crate::db::Database;

const ACRILEX_FOSCA_JSON: &str = include_str!("../data/acrilex_acrilica_fosca.json");

#[derive(Debug, Clone, Deserialize)]
struct SeedPaint {
    brand_line: String,
    code: String,
    name: String,
    family: String,
    hex: String,
    tint_strength: f64,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct Paint {
    pub id: String,
    pub brand_line: String,
    pub code: String,
    pub name: String,
    pub family: String,
    pub hex: String,
    pub tint_strength: f64,
}

/// Carrega de forma idempotente o catálogo oficial da Acrilex Acrílica Fosca.
pub async fn seed_acrilex_catalog(db: &Database) -> Result<usize, sqlx::Error> {
    let items: Vec<SeedPaint> = serde_json::from_str(ACRILEX_FOSCA_JSON)
        .expect("JSON embutido da cartela Acrilex Acrílica Fosca deve ser válido");

    let mut tx = db.pool().begin().await?;
    for item in &items {
        let stable_id = format!("acrilex-fosca-{}", item.code);
        sqlx::query(
            "INSERT INTO paints (id, brand_line, code, name, family, hex, tint_strength)
             VALUES (?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT(code) DO UPDATE SET
               brand_line = excluded.brand_line,
               name = excluded.name,
               family = excluded.family,
               hex = excluded.hex,
               tint_strength = excluded.tint_strength",
        )
        .bind(&stable_id)
        .bind(&item.brand_line)
        .bind(&item.code)
        .bind(&item.name)
        .bind(&item.family)
        .bind(&item.hex)
        .bind(item.tint_strength)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;

    Ok(items.len())
}

pub async fn count_paints(db: &Database) -> Result<i64, sqlx::Error> {
    let (count,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM paints")
        .fetch_one(db.pool())
        .await?;
    Ok(count)
}

#[allow(dead_code)]
pub async fn list_paints(db: &Database) -> Result<Vec<Paint>, sqlx::Error> {
    sqlx::query_as::<_, Paint>(
        "SELECT id, brand_line, code, name, family, hex, tint_strength
         FROM paints
         ORDER BY family ASC, name ASC",
    )
    .fetch_all(db.pool())
    .await
}
