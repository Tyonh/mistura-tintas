//! Gestão de projetos (pinturas e miniaturas), validação/redimensionamento seguro de imagens
//! e extração automática de cores essenciais dominantes em CIELAB.

use std::io::Cursor;
use std::path::{Path, PathBuf};

use image::{DynamicImage, ImageFormat, ImageReader, Limits, imageops::FilterType};
use serde::Serialize;
use sqlx::FromRow;
use tokio::sync::Semaphore;
use uuid::Uuid;

use crate::db::Database;
use crate::inventory;
use crate::mixer::{self, Lab, MixPaint, MixRecipe, Rgb};

pub const MAX_IMAGE_BYTES: usize = 10 * 1024 * 1024; // 10 MB
pub const MAX_IMAGE_SIDE: u32 = 800;
/// Limites antes de decodificar, contra "bombas" de imagem (arquivo pequeno, memória enorme).
pub const MAX_SOURCE_SIDE: u32 = 12_000;
pub const MAX_SOURCE_PIXELS: u64 = 50_000_000;
const MAX_DECODE_ALLOC: u64 = 256 * 1024 * 1024;
/// Decodificações simultâneas permitidas.
static IMAGE_SLOTS: Semaphore = Semaphore::const_new(2);
pub const DEFAULT_TOTAL_DROPS: u32 = 20;

#[derive(Debug, Clone)]
pub struct UploadDir(pub PathBuf);

impl UploadDir {
    pub fn path(&self) -> &Path {
        &self.0
    }
}

#[derive(Debug)]
pub enum ProjectError {
    InvalidName(&'static str),
    InvalidKind,
    MissingImage,
    ImageTooLarge,
    ImageDimensionsTooLarge,
    InvalidImageFormat,
    DecodeFailed,
    #[allow(dead_code)]
    StorageFailed(String),
    #[allow(dead_code)]
    Database(sqlx::Error),
}

impl ProjectError {
    pub fn message(&self) -> &'static str {
        match self {
            Self::InvalidName(msg) => msg,
            Self::InvalidKind => "Escolha a categoria Pintura ou Miniatura / Boneco.",
            Self::MissingImage => "Envie uma foto de referência (JPG, PNG ou WebP).",
            Self::ImageTooLarge => "A imagem ultrapassa o limite de 10 MB.",
            Self::ImageDimensionsTooLarge => "A imagem é grande demais. Use até 50 megapixels.",
            Self::InvalidImageFormat => "Formato não aceito. Envie apenas JPG, PNG ou WebP.",
            Self::DecodeFailed => {
                "Não foi possível ler esta imagem. Tente outro arquivo JPG, PNG ou WebP."
            }
            Self::StorageFailed(_) => "Falha ao salvar a imagem no servidor. Tente novamente.",
            Self::Database(_) => "Erro interno ao salvar o projeto. Tente novamente.",
        }
    }
}

impl From<sqlx::Error> for ProjectError {
    fn from(err: sqlx::Error) -> Self {
        Self::Database(err)
    }
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct Project {
    pub id: String,
    pub user_id: String,
    pub name: String,
    pub kind: String,
    pub image_path: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct ProjectColorRow {
    pub id: String,
    pub project_id: String,
    pub label: String,
    pub target_hex: String,
    pub recipe_json: String,
    pub total_drops: i64,
    pub match_score: f64,
}

#[derive(Debug, Clone)]
pub struct ProjectColorView {
    #[allow(dead_code)]
    pub id: String,
    pub label: String,
    pub target_hex: String,
    pub total_drops: u32,
    #[allow(dead_code)]
    pub match_score: f64,
    pub recipe: Option<MixRecipe>,
}

#[derive(Debug, Clone)]
pub struct ProjectSummary {
    pub project: Project,
    pub color_count: usize,
    pub preview_hexes: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct ProjectDetail {
    pub project: Project,
    pub colors: Vec<ProjectColorView>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtractedColor {
    pub label: String,
    pub hex: String,
}

/// Valida tamanho, formato real (magic bytes: JPG, PNG ou WebP), decodifica
/// e redimensiona para lado máximo de 800px preservando a proporção.
pub fn validate_and_resize_image(bytes: &[u8]) -> Result<DynamicImage, ProjectError> {
    if bytes.is_empty() {
        return Err(ProjectError::MissingImage);
    }
    if bytes.len() > MAX_IMAGE_BYTES {
        return Err(ProjectError::ImageTooLarge);
    }

    let format = image::guess_format(bytes).map_err(|_| ProjectError::InvalidImageFormat)?;
    if !matches!(
        format,
        ImageFormat::Jpeg | ImageFormat::Png | ImageFormat::WebP
    ) {
        return Err(ProjectError::InvalidImageFormat);
    }

    let (width, height) = ImageReader::with_format(Cursor::new(bytes), format)
        .into_dimensions()
        .map_err(|_| ProjectError::DecodeFailed)?;
    if width > MAX_SOURCE_SIDE
        || height > MAX_SOURCE_SIDE
        || u64::from(width) * u64::from(height) > MAX_SOURCE_PIXELS
    {
        return Err(ProjectError::ImageDimensionsTooLarge);
    }

    let mut reader = ImageReader::with_format(Cursor::new(bytes), format);
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_SOURCE_SIDE);
    limits.max_image_height = Some(MAX_SOURCE_SIDE);
    limits.max_alloc = Some(MAX_DECODE_ALLOC);
    reader.limits(limits);
    let img = reader.decode().map_err(|_| ProjectError::DecodeFailed)?;

    if img.width() == 0 || img.height() == 0 {
        return Err(ProjectError::DecodeFailed);
    }

    let resized = if img.width() > MAX_IMAGE_SIDE || img.height() > MAX_IMAGE_SIDE {
        img.resize(MAX_IMAGE_SIDE, MAX_IMAGE_SIDE, FilterType::Triangle)
    } else {
        img
    };

    Ok(resized)
}

/// Extrai de 4 a 8 cores essenciais dominantes da imagem em espaço perceptual CIELAB
/// (imagens sintéticas com menos de 4 cores distintas retornam todas as cores distintas encontradas).
pub fn extract_essential_colors(img: &DynamicImage) -> Vec<ExtractedColor> {
    // Reduz para no máximo 120px de lado para agrupamento rápido e consistente
    let sample = if img.width() > 120 || img.height() > 120 {
        img.resize(120, 120, FilterType::Triangle)
    } else {
        img.clone()
    };
    let rgba = sample.to_rgba8();
    let (w, h) = rgba.dimensions();

    // Detecta cor de borda quase uniforme para reduzir peso de fundo neutro sem descartá-lo totalmente
    let mut border_labs: Vec<Lab> = Vec::new();
    for x in 0..w {
        for y in [0, h.saturating_sub(1)] {
            let p = rgba.get_pixel(x, y);
            if p[3] >= 128 {
                border_labs.push(
                    Rgb {
                        r: p[0],
                        g: p[1],
                        b: p[2],
                    }
                    .to_lab(),
                );
            }
        }
    }
    let border_bg = detect_uniform_border(&border_labs);

    let mut samples: Vec<(Lab, f64)> = Vec::with_capacity((w * h) as usize);
    for p in rgba.pixels() {
        if p[3] < 128 {
            continue;
        }
        let lab = Rgb {
            r: p[0],
            g: p[1],
            b: p[2],
        }
        .to_lab();
        let mut weight = 1.0_f64;
        if let Some(bg) = border_bg
            && mixer::delta_e_2000(lab, bg) < 8.0
        {
            weight = 0.20;
        }
        samples.push((lab, weight));
    }

    if samples.is_empty() {
        return vec![ExtractedColor {
            label: "Cor 1".to_string(),
            hex: "#808080".to_string(),
        }];
    }

    // Inicialização determinística tipo k-means++ em CIELAB para k = 8
    let target_k = 8_usize.min(samples.len());
    let mut centroids: Vec<Lab> = Vec::with_capacity(target_k);

    // 1º centroide: pixel mais saturado ou primeiro pixel se imagem for neutra
    let first_idx = samples
        .iter()
        .enumerate()
        .max_by(|(_, (a, wa)), (_, (b, wb))| {
            let sa = (a.a * a.a + a.b * a.b).sqrt() * wa;
            let sb = (b.a * b.a + b.b * b.b).sqrt() * wb;
            sa.partial_cmp(&sb).unwrap_or(std::cmp::Ordering::Equal)
        })
        .map(|(i, _)| i)
        .unwrap_or(0);
    centroids.push(samples[first_idx].0);

    while centroids.len() < target_k {
        let mut best_idx = None;
        let mut best_dist = 0.0_f64;
        for (idx, (lab, w)) in samples.iter().enumerate() {
            let min_d = centroids
                .iter()
                .map(|c| lab_dist_sq(*lab, *c))
                .fold(f64::INFINITY, f64::min);
            let score = min_d * (*w);
            if score > best_dist {
                best_dist = score;
                best_idx = Some(idx);
            }
        }
        let Some(idx) = best_idx else {
            break;
        };
        if best_dist < 18.0 {
            break;
        }
        centroids.push(samples[idx].0);
    }

    // 10 iterações de k-means ponderado em CIELAB
    let mut cluster_weights = vec![0.0_f64; centroids.len()];
    for _ in 0..10 {
        let k = centroids.len();
        let mut sum_l = vec![0.0_f64; k];
        let mut sum_a = vec![0.0_f64; k];
        let mut sum_b = vec![0.0_f64; k];
        let mut sum_w = vec![0.0_f64; k];

        for &(lab, w) in &samples {
            let mut best_c = 0;
            let mut best_d = f64::INFINITY;
            for (ci, c) in centroids.iter().enumerate() {
                let d = lab_dist_sq(lab, *c);
                if d < best_d {
                    best_d = d;
                    best_c = ci;
                }
            }
            sum_l[best_c] += lab.l * w;
            sum_a[best_c] += lab.a * w;
            sum_b[best_c] += lab.b * w;
            sum_w[best_c] += w;
        }

        for ci in 0..k {
            if sum_w[ci] > 0.0 {
                centroids[ci] = Lab {
                    l: sum_l[ci] / sum_w[ci],
                    a: sum_a[ci] / sum_w[ci],
                    b: sum_b[ci] / sum_w[ci],
                };
            }
        }
        cluster_weights = sum_w;
    }

    // Ordena por dominância e funde clusters perceptualmente próximos (Delta-E < 11.0)
    let mut ranked: Vec<(Lab, f64)> = centroids
        .into_iter()
        .zip(cluster_weights)
        .filter(|(_, w)| *w > 0.0)
        .collect();
    ranked.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));

    let mut merged: Vec<(Lab, f64)> = Vec::new();
    for (lab, w) in ranked {
        if let Some(existing) = merged
            .iter_mut()
            .find(|(m_lab, _)| mixer::delta_e_2000(*m_lab, lab) < 11.0)
        {
            let total = existing.1 + w;
            existing.0 = Lab {
                l: (existing.0.l * existing.1 + lab.l * w) / total,
                a: (existing.0.a * existing.1 + lab.a * w) / total,
                b: (existing.0.b * existing.1 + lab.b * w) / total,
            };
            existing.1 = total;
        } else if merged.len() < 8 {
            merged.push((lab, w));
        }
    }

    merged.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));

    // Converte centróides CIELAB para hex sRGB e atribui nomes descritivos em português
    let mut name_counts: std::collections::HashMap<String, usize> =
        std::collections::HashMap::new();
    merged
        .into_iter()
        .map(|(lab, _)| {
            let rgb = lab_to_rgb(lab);
            let base = describe_lab_pt(lab);
            let count = name_counts.entry(base.clone()).or_insert(0);
            *count += 1;
            let label = if *count == 1 {
                base
            } else {
                format!("{base} {}", *count)
            };
            ExtractedColor {
                label,
                hex: rgb.to_hex(),
            }
        })
        .collect()
}

fn detect_uniform_border(border_labs: &[Lab]) -> Option<Lab> {
    if border_labs.len() < 8 {
        return None;
    }
    let n = border_labs.len() as f64;
    let avg = Lab {
        l: border_labs.iter().map(|c| c.l).sum::<f64>() / n,
        a: border_labs.iter().map(|c| c.a).sum::<f64>() / n,
        b: border_labs.iter().map(|c| c.b).sum::<f64>() / n,
    };
    let close = border_labs
        .iter()
        .filter(|c| lab_dist_sq(**c, avg) < 64.0)
        .count();
    if close * 100 / border_labs.len() >= 75 {
        Some(avg)
    } else {
        None
    }
}

fn lab_dist_sq(a: Lab, b: Lab) -> f64 {
    let dl = a.l - b.l;
    let da = a.a - b.a;
    let db = a.b - b.b;
    dl * dl + da * da + db * db
}

fn lab_to_rgb(lab: Lab) -> Rgb {
    let fy = (lab.l + 16.0) / 116.0;
    let fx = lab.a / 500.0 + fy;
    let fz = fy - lab.b / 200.0;

    let inv_f = |t: f64| {
        const DELTA: f64 = 6.0 / 29.0;
        if t > DELTA {
            t * t * t
        } else {
            3.0 * DELTA * DELTA * (t - 4.0 / 29.0)
        }
    };

    let x = 0.95047 * inv_f(fx);
    let y = 1.00000 * inv_f(fy);
    let z = 1.08883 * inv_f(fz);

    let r = 3.2404542 * x - 1.5371385 * y - 0.4985314 * z;
    let g = -0.9692660 * x + 1.8760108 * y + 0.0415560 * z;
    let b = 0.0556434 * x - 0.2040259 * y + 1.0572252 * z;

    Rgb::from_linear([r, g, b])
}

fn describe_lab_pt(lab: Lab) -> String {
    let chroma = (lab.a * lab.a + lab.b * lab.b).sqrt();
    if chroma < 9.0 {
        return if lab.l >= 88.0 {
            "Branco / Claro".to_string()
        } else if lab.l >= 60.0 {
            "Cinza claro".to_string()
        } else if lab.l >= 30.0 {
            "Cinza médio".to_string()
        } else {
            "Preto / Sombra".to_string()
        };
    }

    let mut hue = lab.b.atan2(lab.a).to_degrees();
    if hue < 0.0 {
        hue += 360.0;
    }

    let base = if !(22.0..340.0).contains(&hue) {
        if lab.l > 68.0 { "Rosa" } else { "Vermelho" }
    } else if hue < 55.0 {
        if chroma >= 45.0 && hue < 38.0 {
            "Vermelho"
        } else if lab.l < 48.0 || chroma < 32.0 {
            "Marrom"
        } else {
            "Laranja"
        }
    } else if hue < 105.0 {
        if chroma < 32.0 && lab.l >= 48.0 {
            "Bege / Cáqui"
        } else if lab.l < 48.0 {
            "Ocre / Oliva"
        } else {
            "Amarelo"
        }
    } else if hue < 175.0 {
        "Verde"
    } else if hue < 215.0 {
        "Turquesa"
    } else if hue < 275.0 {
        "Azul"
    } else {
        "Roxo"
    };

    if lab.l < 32.0 {
        format!("{base} escuro")
    } else if lab.l > 76.0 && base != "Rosa" && base != "Amarelo" {
        format!("{base} claro")
    } else {
        base.to_string()
    }
}

pub fn bench_to_mix_paints(bench: &[inventory::BenchPaint]) -> Vec<MixPaint> {
    bench
        .iter()
        .map(|p| MixPaint {
            id: p.id.clone(),
            code: p.code.clone(),
            name: p.name.clone(),
            family: p.family.clone(),
            hex: p.hex.clone(),
            tint_strength: p.effective_strength(),
        })
        .collect()
}

pub async fn create_project(
    db: &Database,
    upload_dir: &UploadDir,
    user_id: &str,
    name: &str,
    kind: &str,
    image_bytes: &[u8],
) -> Result<ProjectDetail, ProjectError> {
    let clean_name = name.trim();
    if clean_name.len() < 2 {
        return Err(ProjectError::InvalidName(
            "Informe um nome para o projeto (mínimo 2 caracteres).",
        ));
    }
    if clean_name.len() > 100 {
        return Err(ProjectError::InvalidName(
            "O nome do projeto deve ter no máximo 100 caracteres.",
        ));
    }

    let clean_kind = match kind.trim() {
        "pintura" => "pintura",
        "miniatura" => "miniatura",
        _ => return Err(ProjectError::InvalidKind),
    };

    // Valida formato real e redimensiona ANTES de tocar no disco ou no banco
    // Trabalho pesado de CPU: fora das threads do servidor e com concorrência limitada.
    let slot = IMAGE_SLOTS
        .acquire()
        .await
        .map_err(|e| ProjectError::StorageFailed(e.to_string()))?;
    let owned_bytes = image_bytes.to_vec();
    let (resized, extracted) = tokio::task::spawn_blocking(move || {
        let resized = validate_and_resize_image(&owned_bytes)?;
        let extracted = extract_essential_colors(&resized);
        Ok::<_, ProjectError>((resized, extracted))
    })
    .await
    .map_err(|e| ProjectError::StorageFailed(e.to_string()))??;
    drop(slot);

    let project_id = Uuid::new_v4().to_string();
    let filename = format!("{project_id}.png");
    let full_path = upload_dir.path().join(&filename);

    std::fs::create_dir_all(upload_dir.path())
        .map_err(|e| ProjectError::StorageFailed(e.to_string()))?;
    resized
        .save_with_format(&full_path, ImageFormat::Png)
        .map_err(|e| ProjectError::StorageFailed(e.to_string()))?;

    // Busca inventário do usuário para já calcular as receitas iniciais (se houver >= 2 tintas)
    let owned = inventory::list_owned_paints(db, user_id).await?;
    let mix_paints = bench_to_mix_paints(&owned);
    let can_mix = mix_paints.len() >= 2;

    // Calcula antes da transação: o SQLite só aceita um escritor por vez.
    let recipes: Vec<_> = extracted
        .iter()
        .map(|color| {
            can_mix
                .then(|| mixer::calculate_recipe(&color.hex, &mix_paints, DEFAULT_TOTAL_DROPS))
                .flatten()
        })
        .collect();

    let mut tx = db.pool().begin().await?;
    let insert_res: Result<(), sqlx::Error> = async {
        sqlx::query(
            "INSERT INTO projects (id, user_id, name, kind, image_path, created_at)
             VALUES (?, ?, ?, ?, ?, datetime('now'))",
        )
        .bind(&project_id)
        .bind(user_id)
        .bind(clean_name)
        .bind(clean_kind)
        .bind(&filename)
        .execute(&mut *tx)
        .await?;

        for (color, recipe) in extracted.iter().zip(&recipes) {
            let color_id = Uuid::new_v4().to_string();
            let (recipe_json, match_score) = match &recipe {
                Some(r) => (
                    serde_json::to_string(r).unwrap_or_else(|_| "{}".to_string()),
                    r.match_score,
                ),
                None => ("{}".to_string(), 0.0),
            };

            sqlx::query(
                "INSERT INTO project_colors (id, project_id, label, target_hex, recipe_json, total_drops, match_score)
                 VALUES (?, ?, ?, ?, ?, ?, ?)",
            )
            .bind(&color_id)
            .bind(&project_id)
            .bind(&color.label)
            .bind(&color.hex)
            .bind(&recipe_json)
            .bind(i64::from(DEFAULT_TOTAL_DROPS))
            .bind(match_score)
            .execute(&mut *tx)
            .await?;
        }
        Ok(())
    }
    .await;

    if let Err(err) = insert_res {
        let _ = std::fs::remove_file(&full_path);
        return Err(ProjectError::Database(err));
    }

    tx.commit().await?;

    get_user_project(db, user_id, &project_id)
        .await?
        .ok_or_else(|| ProjectError::StorageFailed("Projeto criado não encontrado".to_string()))
}

pub async fn list_user_projects(
    db: &Database,
    user_id: &str,
) -> Result<Vec<ProjectSummary>, sqlx::Error> {
    let projects: Vec<Project> = sqlx::query_as::<_, Project>(
        "SELECT id, user_id, name, kind, image_path, created_at
         FROM projects
         WHERE user_id = ?
         ORDER BY created_at DESC, rowid DESC",
    )
    .bind(user_id)
    .fetch_all(db.pool())
    .await?;

    let mut summaries = Vec::with_capacity(projects.len());
    for project in projects {
        let rows: Vec<(String,)> = sqlx::query_as(
            "SELECT target_hex FROM project_colors WHERE project_id = ? ORDER BY rowid ASC",
        )
        .bind(&project.id)
        .fetch_all(db.pool())
        .await?;
        let hexes: Vec<String> = rows.into_iter().map(|(h,)| h).collect();
        summaries.push(ProjectSummary {
            color_count: hexes.len(),
            preview_hexes: hexes,
            project,
        });
    }
    Ok(summaries)
}

pub async fn get_user_project(
    db: &Database,
    user_id: &str,
    project_id: &str,
) -> Result<Option<ProjectDetail>, sqlx::Error> {
    let project: Option<Project> = sqlx::query_as::<_, Project>(
        "SELECT id, user_id, name, kind, image_path, created_at
         FROM projects
         WHERE id = ? AND user_id = ?",
    )
    .bind(project_id)
    .bind(user_id)
    .fetch_optional(db.pool())
    .await?;

    let Some(project) = project else {
        return Ok(None);
    };

    let rows: Vec<ProjectColorRow> = sqlx::query_as::<_, ProjectColorRow>(
        "SELECT id, project_id, label, target_hex, recipe_json, total_drops, match_score
         FROM project_colors
         WHERE project_id = ?
         ORDER BY rowid ASC",
    )
    .bind(&project.id)
    .fetch_all(db.pool())
    .await?;

    let colors = rows
        .into_iter()
        .map(|row| {
            let recipe = serde_json::from_str::<MixRecipe>(&row.recipe_json).ok();
            ProjectColorView {
                id: row.id,
                label: row.label,
                target_hex: row.target_hex,
                total_drops: u32::try_from(row.total_drops).unwrap_or(DEFAULT_TOTAL_DROPS),
                match_score: row.match_score,
                recipe,
            }
        })
        .collect();

    Ok(Some(ProjectDetail { project, colors }))
}

pub async fn get_user_project_image_path(
    db: &Database,
    upload_dir: &UploadDir,
    user_id: &str,
    project_id: &str,
) -> Result<Option<PathBuf>, sqlx::Error> {
    let row: Option<(String,)> =
        sqlx::query_as("SELECT image_path FROM projects WHERE id = ? AND user_id = ?")
            .bind(project_id)
            .bind(user_id)
            .fetch_optional(db.pool())
            .await?;

    Ok(row.map(|(file,)| upload_dir.path().join(file)))
}

pub async fn delete_user_project(
    db: &Database,
    upload_dir: &UploadDir,
    user_id: &str,
    project_id: &str,
) -> Result<bool, sqlx::Error> {
    let row: Option<(String,)> =
        sqlx::query_as("SELECT image_path FROM projects WHERE id = ? AND user_id = ?")
            .bind(project_id)
            .bind(user_id)
            .fetch_optional(db.pool())
            .await?;

    let Some((image_file,)) = row else {
        return Ok(false);
    };

    sqlx::query("DELETE FROM projects WHERE id = ? AND user_id = ?")
        .bind(project_id)
        .bind(user_id)
        .execute(db.pool())
        .await?;

    let full_path = upload_dir.path().join(image_file);
    let _ = std::fs::remove_file(full_path);

    Ok(true)
}

/// Adiciona uma cor essencial ao projeto (ex.: pescada pelo conta-gotas na imagem),
/// já calculando e salvando a receita com as tintas da bancada do usuário.
pub async fn add_project_color(
    db: &Database,
    user_id: &str,
    project_id: &str,
    raw_label: &str,
    target_hex: &str,
    total_drops: u32,
) -> Result<Option<ProjectColorView>, sqlx::Error> {
    let owns_project: Option<(String,)> =
        sqlx::query_as("SELECT id FROM projects WHERE id = ? AND user_id = ?")
            .bind(project_id)
            .bind(user_id)
            .fetch_optional(db.pool())
            .await?;
    if owns_project.is_none() {
        return Ok(None);
    }

    let Some(rgb) = Rgb::from_hex(target_hex) else {
        return Ok(None);
    };
    let clean_hex = rgb.to_hex();
    let trimmed = raw_label.trim();
    let label = if trimmed.is_empty() {
        describe_lab_pt(rgb.to_lab())
    } else {
        trimmed.chars().take(60).collect()
    };

    let drops = match total_drops {
        10 | 20 | 40 => total_drops,
        _ => DEFAULT_TOTAL_DROPS,
    };

    let owned = inventory::list_owned_paints(db, user_id).await?;
    let mix_paints = bench_to_mix_paints(&owned);
    let recipe = if mix_paints.len() >= 2 {
        mixer::calculate_recipe(&clean_hex, &mix_paints, drops)
    } else {
        None
    };

    let (recipe_json, match_score) = match &recipe {
        Some(r) => (
            serde_json::to_string(r).unwrap_or_else(|_| "{}".to_string()),
            r.match_score,
        ),
        None => ("{}".to_string(), 0.0),
    };

    let color_id = Uuid::new_v4().to_string();
    sqlx::query(
        "INSERT INTO project_colors (id, project_id, label, target_hex, recipe_json, total_drops, match_score)
         VALUES (?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(&color_id)
    .bind(project_id)
    .bind(&label)
    .bind(&clean_hex)
    .bind(&recipe_json)
    .bind(i64::from(drops))
    .bind(match_score)
    .execute(db.pool())
    .await?;

    Ok(Some(ProjectColorView {
        id: color_id,
        label,
        target_hex: clean_hex,
        total_drops: drops,
        match_score,
        recipe,
    }))
}

/// Renomeia uma cor essencial de um projeto pertencente ao usuário.
pub async fn rename_project_color(
    db: &Database,
    user_id: &str,
    project_id: &str,
    color_id: &str,
    new_label: &str,
) -> Result<bool, sqlx::Error> {
    let clean: String = new_label.trim().chars().take(60).collect();
    if clean.is_empty() {
        return Ok(false);
    }

    let res = sqlx::query(
        "UPDATE project_colors
         SET label = ?
         WHERE id = ?
           AND project_id = ?
           AND EXISTS (SELECT 1 FROM projects WHERE id = ? AND user_id = ?)",
    )
    .bind(&clean)
    .bind(color_id)
    .bind(project_id)
    .bind(project_id)
    .bind(user_id)
    .execute(db.pool())
    .await?;

    Ok(res.rows_affected() > 0)
}

/// Remove uma cor essencial de um projeto pertencente ao usuário.
pub async fn delete_project_color(
    db: &Database,
    user_id: &str,
    project_id: &str,
    color_id: &str,
) -> Result<bool, sqlx::Error> {
    let res = sqlx::query(
        "DELETE FROM project_colors
         WHERE id = ?
           AND project_id = ?
           AND EXISTS (SELECT 1 FROM projects WHERE id = ? AND user_id = ?)",
    )
    .bind(color_id)
    .bind(project_id)
    .bind(project_id)
    .bind(user_id)
    .execute(db.pool())
    .await?;

    Ok(res.rows_affected() > 0)
}

/// Recalcula todas as receitas de um projeto usando a bancada atual do usuário.
pub async fn recalculate_project_recipes(
    db: &Database,
    user_id: &str,
    project_id: &str,
) -> Result<usize, sqlx::Error> {
    let Some(detail) = get_user_project(db, user_id, project_id).await? else {
        return Ok(0);
    };
    let owned = inventory::list_owned_paints(db, user_id).await?;
    let mix_paints = bench_to_mix_paints(&owned);
    if mix_paints.len() < 2 {
        return Ok(0);
    }

    let mut updated = 0usize;
    let recipes: Vec<_> = detail
        .colors
        .iter()
        .map(|c| mixer::calculate_recipe(&c.target_hex, &mix_paints, c.total_drops))
        .collect();
    let mut tx = db.pool().begin().await?;
    for (color, recipe) in detail.colors.iter().zip(recipes) {
        if let Some(recipe) = recipe {
            let json = serde_json::to_string(&recipe).unwrap_or_else(|_| "{}".to_string());
            sqlx::query(
                "UPDATE project_colors
                 SET recipe_json = ?, match_score = ?
                 WHERE id = ? AND project_id = ?",
            )
            .bind(&json)
            .bind(recipe.match_score)
            .bind(&color.id)
            .bind(project_id)
            .execute(&mut *tx)
            .await?;
            updated += 1;
        }
    }
    tx.commit().await?;
    Ok(updated)
}

/// Recalcula e salva a receita de uma única cor para um novo lote (`10`, `20` ou `40` gotas).
pub async fn recalculate_color_batch(
    db: &Database,
    user_id: &str,
    project_id: &str,
    color_id: &str,
    total_drops: u32,
) -> Result<Option<MixRecipe>, sqlx::Error> {
    let drops = match total_drops {
        10 | 20 | 40 => total_drops,
        _ => DEFAULT_TOTAL_DROPS,
    };

    let row: Option<(String,)> = sqlx::query_as(
        "SELECT pc.target_hex
         FROM project_colors pc
         INNER JOIN projects p ON p.id = pc.project_id
         WHERE pc.id = ? AND pc.project_id = ? AND p.user_id = ?",
    )
    .bind(color_id)
    .bind(project_id)
    .bind(user_id)
    .fetch_optional(db.pool())
    .await?;

    let Some((target_hex,)) = row else {
        return Ok(None);
    };

    let owned = inventory::list_owned_paints(db, user_id).await?;
    let mix_paints = bench_to_mix_paints(&owned);
    if mix_paints.len() < 2 {
        return Ok(None);
    }

    let Some(recipe) = mixer::calculate_recipe(&target_hex, &mix_paints, drops) else {
        return Ok(None);
    };

    let json = serde_json::to_string(&recipe).unwrap_or_else(|_| "{}".to_string());
    sqlx::query(
        "UPDATE project_colors
         SET recipe_json = ?, total_drops = ?, match_score = ?
         WHERE id = ? AND project_id = ?",
    )
    .bind(&json)
    .bind(i64::from(recipe.total_drops))
    .bind(recipe.match_score)
    .bind(color_id)
    .bind(project_id)
    .execute(db.pool())
    .await?;

    Ok(Some(recipe))
}

/// Salva uma receita customizada ajustada no prato interativo (`+1 / -1` gotas),
/// validando que todas as tintas pertencem à bancada do usuário e recalculando
/// cor resultante, fidelidade e porcentagens no servidor.
pub async fn save_custom_color_recipe(
    db: &Database,
    user_id: &str,
    project_id: &str,
    color_id: &str,
    drops_by_paint: &[(String, u32)],
) -> Result<Option<MixRecipe>, sqlx::Error> {
    let row: Option<(String,)> = sqlx::query_as(
        "SELECT pc.target_hex
         FROM project_colors pc
         INNER JOIN projects p ON p.id = pc.project_id
         WHERE pc.id = ? AND pc.project_id = ? AND p.user_id = ?",
    )
    .bind(color_id)
    .bind(project_id)
    .bind(user_id)
    .fetch_optional(db.pool())
    .await?;

    let Some((target_hex,)) = row else {
        return Ok(None);
    };

    let owned = inventory::list_owned_paints(db, user_id).await?;
    let mix_paints = bench_to_mix_paints(&owned);
    let Some(recipe) = mixer::evaluate_custom_recipe(&target_hex, &mix_paints, drops_by_paint)
    else {
        return Ok(None);
    };

    let json = serde_json::to_string(&recipe).unwrap_or_else(|_| "{}".to_string());
    sqlx::query(
        "UPDATE project_colors
         SET recipe_json = ?, total_drops = ?, match_score = ?
         WHERE id = ? AND project_id = ?",
    )
    .bind(&json)
    .bind(i64::from(recipe.total_drops))
    .bind(recipe.match_score)
    .bind(color_id)
    .bind(project_id)
    .execute(db.pool())
    .await?;

    Ok(Some(recipe))
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageBuffer, Rgba};

    fn make_quadrant_png(width: u32, height: u32) -> Vec<u8> {
        let mut img: ImageBuffer<Rgba<u8>, Vec<u8>> = ImageBuffer::new(width, height);
        for (x, y, px) in img.enumerate_pixels_mut() {
            *px = match (x < width / 2, y < height / 2) {
                (true, true) => Rgba([220, 40, 40, 255]),    // Vermelho
                (false, true) => Rgba([40, 140, 60, 255]),   // Verde
                (true, false) => Rgba([35, 85, 195, 255]),   // Azul
                (false, false) => Rgba([245, 210, 45, 255]), // Amarelo
            };
        }
        let mut buf = Cursor::new(Vec::new());
        DynamicImage::ImageRgba8(img)
            .write_to(&mut buf, ImageFormat::Png)
            .unwrap();
        buf.into_inner()
    }

    #[test]
    fn extracts_distinct_essential_colors_from_image() {
        let png = make_quadrant_png(120, 120);
        let img = validate_and_resize_image(&png).expect("png válido");
        let colors = extract_essential_colors(&img);

        assert!(
            (4..=8).contains(&colors.len()),
            "esperava entre 4 e 8 cores, obtido {}: {:?}",
            colors.len(),
            colors
        );
    }

    #[test]
    fn resizes_large_image_to_max_800px_preserving_aspect() {
        let png = make_quadrant_png(1200, 600);
        let img = validate_and_resize_image(&png).expect("redimensionado");
        assert_eq!(img.width(), 800);
        assert_eq!(img.height(), 400);
    }

    #[test]
    fn rejects_invalid_format_and_oversized_bytes() {
        let err = validate_and_resize_image(b"nao e uma imagem valida").unwrap_err();
        assert!(matches!(err, ProjectError::InvalidImageFormat));

        let big = vec![0_u8; MAX_IMAGE_BYTES + 1];
        let err = validate_and_resize_image(&big).unwrap_err();
        assert!(matches!(err, ProjectError::ImageTooLarge));
    }
}
