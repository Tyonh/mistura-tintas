use serde::Serialize;
use sqlx::FromRow;
use uuid::Uuid;

use crate::db::Database;

/// Códigos oficiais Acrilex Acrílica Fosca do kit básico (Branco, Preto e primárias).
const STARTER_KIT_CODES: &[&str] = &["519", "520", "504", "541", "503"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StrengthLevel {
    Fraca,
    Padrao,
    Forte,
}

impl StrengthLevel {
    pub fn from_str_param(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "fraca" => Some(Self::Fraca),
            "padrao" | "padrão" | "default" => Some(Self::Padrao),
            "forte" => Some(Self::Forte),
            _ => None,
        }
    }

    pub fn override_for(self, base_strength: f64) -> Option<f64> {
        match self {
            Self::Fraca => Some(((base_strength * 0.70) * 100.0).round() / 100.0),
            Self::Padrao => None,
            Self::Forte => Some(((base_strength * 1.35) * 100.0).round() / 100.0),
        }
    }

    pub fn classify(base_strength: f64, override_val: Option<f64>) -> Self {
        let Some(v) = override_val else {
            return Self::Padrao;
        };
        if v < base_strength * 0.90 {
            Self::Fraca
        } else if v > base_strength * 1.10 {
            Self::Forte
        } else {
            Self::Padrao
        }
    }
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct BenchPaint {
    pub id: String,
    pub brand_line: String,
    pub code: String,
    pub name: String,
    pub family: String,
    pub hex: String,
    pub tint_strength: f64,
    pub owned: bool,
    pub strength_override: Option<f64>,
}

impl BenchPaint {
    #[allow(dead_code)]
    pub fn effective_strength(&self) -> f64 {
        self.strength_override.unwrap_or(self.tint_strength)
    }

    pub fn strength_level(&self) -> StrengthLevel {
        StrengthLevel::classify(self.tint_strength, self.strength_override)
    }
}

#[derive(Debug, Clone, Default)]
pub struct BenchFilter {
    pub query: String,
    pub family: String,
    pub only_owned: bool,
}

pub async fn list_families(db: &Database) -> Result<Vec<String>, sqlx::Error> {
    let rows: Vec<(String,)> =
        sqlx::query_as("SELECT DISTINCT family FROM paints ORDER BY family ASC")
            .fetch_all(db.pool())
            .await?;
    Ok(rows.into_iter().map(|(f,)| f).collect())
}

pub async fn count_user_paints(db: &Database, user_id: &str) -> Result<i64, sqlx::Error> {
    let (count,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM user_paints WHERE user_id = ?")
        .bind(user_id)
        .fetch_one(db.pool())
        .await?;
    Ok(count)
}

pub async fn list_user_bench(
    db: &Database,
    user_id: &str,
    filter: &BenchFilter,
) -> Result<Vec<BenchPaint>, sqlx::Error> {
    let all: Vec<BenchPaint> = sqlx::query_as::<_, BenchPaint>(
        "SELECT
            p.id,
            p.brand_line,
            p.code,
            p.name,
            p.family,
            p.hex,
            p.tint_strength,
            CASE WHEN up.id IS NOT NULL THEN 1 ELSE 0 END AS owned,
            up.strength_override
         FROM paints p
         LEFT JOIN user_paints up
           ON up.paint_id = p.id AND up.user_id = ?
         ORDER BY p.family ASC, p.name ASC",
    )
    .bind(user_id)
    .fetch_all(db.pool())
    .await?;

    let q_norm = normalize_search(&filter.query);
    let fam_filter = filter.family.trim();
    let has_fam = !fam_filter.is_empty() && !fam_filter.eq_ignore_ascii_case("todas");

    let filtered = all
        .into_iter()
        .filter(|paint| {
            if filter.only_owned && !paint.owned {
                return false;
            }
            if has_fam && paint.family != fam_filter {
                return false;
            }
            if !q_norm.is_empty() {
                let name_norm = normalize_search(&paint.name);
                let code_norm = normalize_search(&paint.code);
                let fam_norm = normalize_search(&paint.family);
                if !name_norm.contains(&q_norm)
                    && !code_norm.contains(&q_norm)
                    && !fam_norm.contains(&q_norm)
                {
                    return false;
                }
            }
            true
        })
        .collect();

    Ok(filtered)
}

#[allow(dead_code)]
pub async fn list_owned_paints(
    db: &Database,
    user_id: &str,
) -> Result<Vec<BenchPaint>, sqlx::Error> {
    sqlx::query_as::<_, BenchPaint>(
        "SELECT
            p.id,
            p.brand_line,
            p.code,
            p.name,
            p.family,
            p.hex,
            p.tint_strength,
            1 AS owned,
            up.strength_override
         FROM paints p
         INNER JOIN user_paints up
           ON up.paint_id = p.id AND up.user_id = ?
         ORDER BY p.family ASC, p.name ASC",
    )
    .bind(user_id)
    .fetch_all(db.pool())
    .await
}

/// Marca ou desmarca uma tinta na bancada do usuário.
/// Retorna `Ok(false)` se `paint_id` não existir no catálogo.
pub async fn set_paint_owned(
    db: &Database,
    user_id: &str,
    paint_id: &str,
    owned: bool,
) -> Result<bool, sqlx::Error> {
    let exists: Option<(String,)> = sqlx::query_as("SELECT id FROM paints WHERE id = ?")
        .bind(paint_id)
        .fetch_optional(db.pool())
        .await?;
    if exists.is_none() {
        return Ok(false);
    }

    if owned {
        let id = Uuid::new_v4().to_string();
        sqlx::query(
            "INSERT INTO user_paints (id, user_id, paint_id, strength_override)
             VALUES (?, ?, ?, NULL)
             ON CONFLICT(user_id, paint_id) DO NOTHING",
        )
        .bind(&id)
        .bind(user_id)
        .bind(paint_id)
        .execute(db.pool())
        .await?;
    } else {
        sqlx::query("DELETE FROM user_paints WHERE user_id = ? AND paint_id = ?")
            .bind(user_id)
            .bind(paint_id)
            .execute(db.pool())
            .await?;
    }

    Ok(true)
}

/// Ajusta a força de tingimento opcional de uma tinta já marcada pelo usuário.
/// Retorna `Ok(false)` se o usuário não possuir essa tinta na bancada.
pub async fn set_paint_strength(
    db: &Database,
    user_id: &str,
    paint_id: &str,
    level: StrengthLevel,
) -> Result<bool, sqlx::Error> {
    let row: Option<(f64,)> = sqlx::query_as(
        "SELECT p.tint_strength
         FROM paints p
         INNER JOIN user_paints up
           ON up.paint_id = p.id AND up.user_id = ?
         WHERE p.id = ?",
    )
    .bind(user_id)
    .bind(paint_id)
    .fetch_optional(db.pool())
    .await?;

    let Some((base_strength,)) = row else {
        return Ok(false);
    };

    let override_val = level.override_for(base_strength);
    sqlx::query("UPDATE user_paints SET strength_override = ? WHERE user_id = ? AND paint_id = ?")
        .bind(override_val)
        .bind(user_id)
        .bind(paint_id)
        .execute(db.pool())
        .await?;

    Ok(true)
}

/// Adiciona o kit básico (Branco, Preto e primárias) à bancada do usuário de forma idempotente.
pub async fn add_starter_kit(db: &Database, user_id: &str) -> Result<usize, sqlx::Error> {
    let mut added = 0usize;
    let mut tx = db.pool().begin().await?;
    for code in STARTER_KIT_CODES {
        let paint: Option<(String,)> = sqlx::query_as("SELECT id FROM paints WHERE code = ?")
            .bind(code)
            .fetch_optional(&mut *tx)
            .await?;
        if let Some((paint_id,)) = paint {
            let id = Uuid::new_v4().to_string();
            let res = sqlx::query(
                "INSERT INTO user_paints (id, user_id, paint_id, strength_override)
                 VALUES (?, ?, ?, NULL)
                 ON CONFLICT(user_id, paint_id) DO NOTHING",
            )
            .bind(&id)
            .bind(user_id)
            .bind(&paint_id)
            .execute(&mut *tx)
            .await?;
            if res.rows_affected() > 0 {
                added += 1;
            }
        }
    }
    tx.commit().await?;
    Ok(added)
}

/// Normaliza texto em português para busca tolerante a maiúsculas e acentos.
fn normalize_search(input: &str) -> String {
    input
        .trim()
        .to_lowercase()
        .chars()
        .map(|c| match c {
            'á' | 'à' | 'ã' | 'â' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'õ' | 'ô' | 'ö' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            other => other,
        })
        .collect()
}
