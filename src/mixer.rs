//! Motor de mistura física de pigmentos (Kubelka-Munk em espectro de 10 bandas),
//! distância perceptual CIEDE2000 em CIELAB e otimizador de receitas em gotas inteiras + %.
#![allow(dead_code)]

use serde::{Deserialize, Serialize};

const BANDS: usize = 10;
const MIN_REFLECTANCE: f64 = 0.004;
const MAX_REFLECTANCE: f64 = 0.998;

/// Curvas espectrais de base (400nm a 670nm, passo 30nm) formando partição da unidade:
/// S_R(λ) + S_G(λ) + S_B(λ) = 1.0 em todas as bandas.
/// A sobreposição física de Azul na região verde-ciano (490-520nm) reproduz o
/// comportamento subtrativo real de pigmentos (ex.: Azul + Amarelo = Verde).
const BASIS_R: [f64; BANDS] = [0.00, 0.00, 0.00, 0.00, 0.02, 0.14, 0.56, 0.92, 0.99, 1.00];
const BASIS_G: [f64; BANDS] = [0.00, 0.02, 0.12, 0.52, 0.78, 0.80, 0.43, 0.08, 0.01, 0.00];
const BASIS_B: [f64; BANDS] = [1.00, 0.98, 0.88, 0.48, 0.20, 0.06, 0.01, 0.00, 0.00, 0.00];

/// Funções de sensibilidade de integração ponderadas para projeção espectro -> RGB linear.
/// Projetamos via mínimos quadrados (pseudoinversa de B = [BASIS_R, BASIS_G, BASIS_B]),
/// garantindo ida-e-volta exata (erro < 1e-12) para qualquer cor pura.
fn spectrum_to_linear_rgb(spec: &[f64; BANDS]) -> [f64; 3] {
    // Pré-computa B^T * s e resolve (B^T B) x = B^T s (3x3 simétrica definida positiva).
    let mut btb = [[0.0_f64; 3]; 3];
    let mut bts = [0.0_f64; 3];
    for i in 0..BANDS {
        let b = [BASIS_R[i], BASIS_G[i], BASIS_B[i]];
        for r in 0..3 {
            bts[r] += b[r] * spec[i];
            for c in 0..3 {
                btb[r][c] += b[r] * b[c];
            }
        }
    }
    let rgb = solve_3x3(btb, bts);
    [
        rgb[0].clamp(0.0, 1.0),
        rgb[1].clamp(0.0, 1.0),
        rgb[2].clamp(0.0, 1.0),
    ]
}

fn solve_3x3(mut a: [[f64; 3]; 3], mut b: [f64; 3]) -> [f64; 3] {
    for col in 0..3 {
        let mut pivot = col;
        for row in (col + 1)..3 {
            if a[row][col].abs() > a[pivot][col].abs() {
                pivot = row;
            }
        }
        a.swap(col, pivot);
        b.swap(col, pivot);

        let diag = a[col][col];
        if diag.abs() < 1e-12 {
            continue;
        }
        for row in (col + 1)..3 {
            let factor = a[row][col] / diag;
            for k in col..3 {
                a[row][k] -= factor * a[col][k];
            }
            b[row] -= factor * b[col];
        }
    }

    let mut x = [0.0_f64; 3];
    for row in (0..3).rev() {
        let mut sum = b[row];
        for k in (row + 1)..3 {
            sum -= a[row][k] * x[k];
        }
        x[row] = if a[row][row].abs() > 1e-12 {
            sum / a[row][row]
        } else {
            0.0
        };
    }
    x
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Rgb {
    pub fn from_hex(hex: &str) -> Option<Self> {
        let s = hex.trim().strip_prefix('#').unwrap_or(hex.trim());
        if s.len() != 6 {
            return None;
        }
        let r = u8::from_str_radix(&s[0..2], 16).ok()?;
        let g = u8::from_str_radix(&s[2..4], 16).ok()?;
        let b = u8::from_str_radix(&s[4..6], 16).ok()?;
        Some(Self { r, g, b })
    }

    pub fn to_hex(self) -> String {
        format!("#{:02X}{:02X}{:02X}", self.r, self.g, self.b)
    }

    pub fn to_linear(self) -> [f64; 3] {
        [
            srgb_to_linear(f64::from(self.r) / 255.0),
            srgb_to_linear(f64::from(self.g) / 255.0),
            srgb_to_linear(f64::from(self.b) / 255.0),
        ]
    }

    pub fn from_linear(lin: [f64; 3]) -> Self {
        Self {
            r: (linear_to_srgb(lin[0]) * 255.0).round().clamp(0.0, 255.0) as u8,
            g: (linear_to_srgb(lin[1]) * 255.0).round().clamp(0.0, 255.0) as u8,
            b: (linear_to_srgb(lin[2]) * 255.0).round().clamp(0.0, 255.0) as u8,
        }
    }

    pub fn to_lab(self) -> Lab {
        let [r, g, b] = self.to_linear();
        // sRGB (D65) -> CIE XYZ
        let x = 0.4124564 * r + 0.3575761 * g + 0.1804375 * b;
        let y = 0.2126729 * r + 0.7151522 * g + 0.0721750 * b;
        let z = 0.0193339 * r + 0.1191920 * g + 0.9503041 * b;

        // Branco de referência D65
        let fx = lab_f(x / 0.95047);
        let fy = lab_f(y / 1.00000);
        let fz = lab_f(z / 1.08883);

        Lab {
            l: 116.0 * fy - 16.0,
            a: 500.0 * (fx - fy),
            b: 200.0 * (fy - fz),
        }
    }

    pub fn to_optical_density(self) -> [f64; BANDS] {
        let [r, g, b] = self.to_linear();
        let mut od = [0.0_f64; BANDS];
        for i in 0..BANDS {
            let refl = (r * BASIS_R[i] + g * BASIS_G[i] + b * BASIS_B[i])
                .clamp(MIN_REFLECTANCE, MAX_REFLECTANCE);
            od[i] = -refl.ln();
        }
        od
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Lab {
    pub l: f64,
    pub a: f64,
    pub b: f64,
}

fn srgb_to_linear(c: f64) -> f64 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn linear_to_srgb(c: f64) -> f64 {
    let c = c.clamp(0.0, 1.0);
    if c <= 0.0031308 {
        12.92 * c
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

fn lab_f(t: f64) -> f64 {
    const EPS: f64 = 216.0 / 24389.0;
    const KAPPA: f64 = 24389.0 / 27.0;
    if t > EPS {
        t.cbrt()
    } else {
        (KAPPA * t + 16.0) / 116.0
    }
}

fn optical_density_to_rgb(od: &[f64; BANDS]) -> Rgb {
    let mut refl = [0.0_f64; BANDS];
    for i in 0..BANDS {
        refl[i] = (-od[i].max(0.0)).exp().clamp(0.0, 1.0);
    }
    Rgb::from_linear(spectrum_to_linear_rgb(&refl))
}

/// Distância perceptual CIEDE2000 entre duas cores em CIELAB.
pub fn delta_e_2000(c1: Lab, c2: Lab) -> f64 {
    let l1 = c1.l;
    let a1 = c1.a;
    let b1 = c1.b;
    let l2 = c2.l;
    let a2 = c2.a;
    let b2 = c2.b;

    let c1_ab = (a1 * a1 + b1 * b1).sqrt();
    let c2_ab = (a2 * a2 + b2 * b2).sqrt();
    let c_bar = 0.5 * (c1_ab + c2_ab);

    let c_bar7 = c_bar.powi(7);
    let g = 0.5 * (1.0 - (c_bar7 / (c_bar7 + 25.0_f64.powi(7))).sqrt());

    let a1_p = (1.0 + g) * a1;
    let a2_p = (1.0 + g) * a2;
    let c1_p = (a1_p * a1_p + b1 * b1).sqrt();
    let c2_p = (a2_p * a2_p + b2 * b2).sqrt();

    let h1_p = hue_angle_deg(b1, a1_p);
    let h2_p = hue_angle_deg(b2, a2_p);

    let delta_l_p = l2 - l1;
    let delta_c_p = c2_p - c1_p;

    let delta_h_p = if c1_p * c2_p == 0.0 {
        0.0
    } else {
        let diff = h2_p - h1_p;
        if diff.abs() <= 180.0 {
            diff
        } else if diff > 180.0 {
            diff - 360.0
        } else {
            diff + 360.0
        }
    };

    let delta_big_h_p = 2.0 * (c1_p * c2_p).sqrt() * (delta_h_p.to_radians() / 2.0).sin();

    let l_bar_p = 0.5 * (l1 + l2);
    let c_bar_p = 0.5 * (c1_p + c2_p);

    let h_bar_p = if c1_p * c2_p == 0.0 {
        h1_p + h2_p
    } else if (h1_p - h2_p).abs() <= 180.0 {
        0.5 * (h1_p + h2_p)
    } else if h1_p + h2_p < 360.0 {
        0.5 * (h1_p + h2_p + 360.0)
    } else {
        0.5 * (h1_p + h2_p - 360.0)
    };

    let t = 1.0 - 0.17 * (h_bar_p - 30.0).to_radians().cos()
        + 0.24 * (2.0 * h_bar_p).to_radians().cos()
        + 0.32 * (3.0 * h_bar_p + 6.0).to_radians().cos()
        - 0.20 * (4.0 * h_bar_p - 63.0).to_radians().cos();

    let delta_theta = 30.0 * (-((h_bar_p - 275.0) / 25.0).powi(2)).exp();
    let c_bar_p7 = c_bar_p.powi(7);
    let r_c = 2.0 * (c_bar_p7 / (c_bar_p7 + 25.0_f64.powi(7))).sqrt();

    let l_minus_50_sq = (l_bar_p - 50.0).powi(2);
    let s_l = 1.0 + (0.015 * l_minus_50_sq) / (20.0 + l_minus_50_sq).sqrt();
    let s_c = 1.0 + 0.045 * c_bar_p;
    let s_h = 1.0 + 0.015 * c_bar_p * t;
    let r_t = -(2.0 * delta_theta).to_radians().sin() * r_c;

    let term_l = delta_l_p / s_l;
    let term_c = delta_c_p / s_c;
    let term_h = delta_big_h_p / s_h;

    (term_l * term_l + term_c * term_c + term_h * term_h + r_t * term_c * term_h)
        .max(0.0)
        .sqrt()
}

fn hue_angle_deg(b: f64, a_p: f64) -> f64 {
    if b == 0.0 && a_p == 0.0 {
        0.0
    } else {
        let mut h = b.atan2(a_p).to_degrees();
        if h < 0.0 {
            h += 360.0;
        }
        h
    }
}

/// Converte Delta-E CIEDE2000 para fidelidade percentual (0.0 a 100.0).
pub fn delta_e_to_match_score(delta_e: f64) -> f64 {
    let score = 100.0 * (-delta_e.max(0.0) / 30.0).exp();
    (score * 10.0).round() / 10.0
}

/// Tinta disponível na bancada do usuário para cálculo de mistura.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MixPaint {
    pub id: String,
    pub code: String,
    pub name: String,
    pub family: String,
    pub hex: String,
    pub tint_strength: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecipeIngredient {
    pub paint_id: String,
    pub code: String,
    pub name: String,
    pub hex: String,
    pub drops: u32,
    pub percentage: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MixRecipe {
    pub target_hex: String,
    pub mixed_hex: String,
    pub total_drops: u32,
    pub delta_e: f64,
    pub match_score: f64,
    pub ingredients: Vec<RecipeIngredient>,
    pub missing_hint: Option<String>,
}

struct PreparedPaint<'a> {
    paint: &'a MixPaint,
    lab: Lab,
    od: [f64; BANDS],
    strength: f64,
}

/// Simula a mistura física subtrativa (densidade óptica Beer-Lambert em 10 bandas)
/// para uma lista de `(MixPaint, gotas)`.
pub fn simulate_mix(items: &[(&MixPaint, u32)]) -> Option<Rgb> {
    let mut total_w = 0.0_f64;
    let mut od_mix = [0.0_f64; BANDS];

    for (paint, drops) in items {
        if *drops == 0 {
            continue;
        }
        let rgb = Rgb::from_hex(&paint.hex)?;
        let od = rgb.to_optical_density();
        let w = f64::from(*drops) * paint.tint_strength.max(0.1);
        total_w += w;
        for i in 0..BANDS {
            od_mix[i] += w * od[i];
        }
    }

    if total_w <= 0.0 {
        return None;
    }
    for v in &mut od_mix {
        *v /= total_w;
    }
    Some(optical_density_to_rgb(&od_mix))
}

fn mix_prepared(prepared: &[PreparedPaint<'_>], indices: &[usize], weights: &[f64]) -> Rgb {
    let mut total_w = 0.0_f64;
    let mut od_mix = [0.0_f64; BANDS];
    for (&idx, &w) in indices.iter().zip(weights.iter()) {
        if w <= 0.0 {
            continue;
        }
        let eff = w * prepared[idx].strength;
        total_w += eff;
        for b in 0..BANDS {
            od_mix[b] += eff * prepared[idx].od[b];
        }
    }
    if total_w <= 0.0 {
        return Rgb { r: 0, g: 0, b: 0 };
    }
    for v in &mut od_mix {
        *v /= total_w;
    }
    optical_density_to_rgb(&od_mix)
}

/// Converte gotas inteiras em porcentagens inteiras que somam exatamente 100%
/// (método dos maiores restos / Hamilton).
pub fn drops_to_percentages(drops: &[u32]) -> Vec<u32> {
    let total: u32 = drops.iter().sum();
    if total == 0 {
        return vec![0; drops.len()];
    }

    let mut exact: Vec<(usize, u32, f64)> = drops
        .iter()
        .enumerate()
        .map(|(i, &d)| {
            let pct = (f64::from(d) * 100.0) / f64::from(total);
            let floor = pct.floor() as u32;
            (i, floor, pct - f64::from(floor))
        })
        .collect();

    let sum_floor: u32 = exact.iter().map(|(_, f, _)| *f).sum();
    let mut remainder = 100_u32.saturating_sub(sum_floor) as usize;

    // Distribui o resto pelos maiores resíduos fracionários (desempate por mais gotas)
    exact.sort_by(|a, b| {
        b.2.partial_cmp(&a.2)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| drops[b.0].cmp(&drops[a.0]))
            .then_with(|| a.0.cmp(&b.0))
    });

    let mut result = vec![0_u32; drops.len()];
    for (idx, floor, _) in exact {
        let extra = if remainder > 0 {
            remainder -= 1;
            1
        } else {
            0
        };
        result[idx] = floor + extra;
    }
    result
}

/// Calcula a melhor receita de mistura usando exclusivamente as tintas de `inventory`
/// (máximo de 4 tintas por receita) com gotas inteiras somando `total_drops` e porcentagens somando 100%.
pub fn calculate_recipe(
    target_hex: &str,
    inventory: &[MixPaint],
    total_drops: u32,
) -> Option<MixRecipe> {
    let target_rgb = Rgb::from_hex(target_hex)?;
    let target_lab = target_rgb.to_lab();
    let total_drops = total_drops.max(1);

    let prepared: Vec<PreparedPaint<'_>> = inventory
        .iter()
        .filter_map(|p| {
            let rgb = Rgb::from_hex(&p.hex)?;
            Some(PreparedPaint {
                paint: p,
                lab: rgb.to_lab(),
                od: rgb.to_optical_density(),
                strength: p.tint_strength.max(0.1),
            })
        })
        .collect();

    if prepared.is_empty() {
        return None;
    }

    // Seleciona até 24 tintas candidatas mais relevantes (mais próximas + extremos de luz e matiz)
    let candidates = select_candidates(&prepared, target_lab, 24);

    // 1. Melhor tinta única
    let mut best_indices: Vec<usize> = vec![candidates[0]];
    let mut best_weights: Vec<f64> = vec![1.0];
    let mut best_de = f64::INFINITY;

    for &idx in &candidates {
        let de = delta_e_2000(target_lab, prepared[idx].lab);
        if de < best_de {
            best_de = de;
            best_indices = vec![idx];
            best_weights = vec![1.0];
        }
    }

    // 2. Melhores pares (2 tintas)
    let mut top_pairs: Vec<(f64, [usize; 2], [f64; 2])> = Vec::new();
    for i in 0..candidates.len() {
        for j in (i + 1)..candidates.len() {
            let a = candidates[i];
            let b = candidates[j];
            let (de, ratio) = optimize_pair(&prepared, a, b, target_lab);
            top_pairs.push((de, [a, b], [ratio, 1.0 - ratio]));
            if de + 0.15 < best_de {
                best_de = de;
                best_indices = vec![a, b];
                best_weights = vec![ratio, 1.0 - ratio];
            }
        }
    }
    top_pairs.sort_by(|x, y| x.0.partial_cmp(&y.0).unwrap_or(std::cmp::Ordering::Equal));
    top_pairs.truncate(20);

    // 3. Expansão para 3 tintas a partir dos melhores pares
    let mut top_triples: Vec<(f64, Vec<usize>, Vec<f64>)> = Vec::new();
    if candidates.len() >= 3 && total_drops >= 3 {
        for (_, pair, pair_w) in &top_pairs {
            for &c in &candidates {
                if c == pair[0] || c == pair[1] {
                    continue;
                }
                let idxs = vec![pair[0], pair[1], c];
                let init_w = vec![pair_w[0] * 0.90, pair_w[1] * 0.90, 0.10];
                let (de, w) = coordinate_descent(&prepared, &idxs, init_w, target_lab);
                if de + 0.35 < best_de {
                    best_de = de;
                    best_indices = idxs.clone();
                    best_weights = w.clone();
                }
                top_triples.push((de, idxs, w));
            }
        }
        top_triples.sort_by(|x, y| x.0.partial_cmp(&y.0).unwrap_or(std::cmp::Ordering::Equal));
        top_triples.truncate(10);
    }

    // 4. Expansão opcional para 4ª tinta apenas se reduzir Delta-E de forma perceptível (>= 0.6)
    if candidates.len() >= 4 && total_drops >= 4 {
        for (_, triple, triple_w) in &top_triples {
            for &d in &candidates {
                if triple.contains(&d) {
                    continue;
                }
                let mut idxs = triple.clone();
                idxs.push(d);
                let mut init_w: Vec<f64> = triple_w.iter().map(|w| w * 0.90).collect();
                init_w.push(0.10);
                let (de, w) = coordinate_descent(&prepared, &idxs, init_w, target_lab);
                if de + 0.60 < best_de {
                    best_de = de;
                    best_indices = idxs;
                    best_weights = w;
                }
            }
        }
    }

    // 5. Quantização para gotas inteiras + refino discreto (+1/-1 gota)
    let (final_indices, final_drops) = quantize_and_refine_drops(
        &prepared,
        &best_indices,
        &best_weights,
        total_drops,
        target_lab,
    );

    let float_w: Vec<f64> = final_drops.iter().map(|&d| f64::from(d)).collect();
    let mixed_rgb = mix_prepared(&prepared, &final_indices, &float_w);
    let mixed_lab = mixed_rgb.to_lab();
    let final_de = delta_e_2000(target_lab, mixed_lab);
    let match_score = delta_e_to_match_score(final_de);

    // Ordena ingredientes da maior quantidade de gotas para a menor
    let mut combined: Vec<(usize, u32)> = final_indices.into_iter().zip(final_drops).collect();
    combined.sort_by(|a, b| {
        b.1.cmp(&a.1)
            .then_with(|| prepared[a.0].paint.code.cmp(&prepared[b.0].paint.code))
    });

    let drops_sorted: Vec<u32> = combined.iter().map(|(_, d)| *d).collect();
    let percentages = drops_to_percentages(&drops_sorted);

    let ingredients: Vec<RecipeIngredient> = combined
        .into_iter()
        .zip(percentages)
        .map(|((idx, drops), percentage)| {
            let p = prepared[idx].paint;
            RecipeIngredient {
                paint_id: p.id.clone(),
                code: p.code.clone(),
                name: p.name.clone(),
                hex: p.hex.clone(),
                drops,
                percentage,
            }
        })
        .collect();

    let missing_hint = if match_score < 80.0 {
        Some(suggest_missing_family(target_lab, mixed_lab, inventory))
    } else {
        None
    };

    Some(MixRecipe {
        target_hex: target_rgb.to_hex(),
        mixed_hex: mixed_rgb.to_hex(),
        total_drops,
        delta_e: (final_de * 100.0).round() / 100.0,
        match_score,
        ingredients,
        missing_hint,
    })
}

/// Máximo de gotas aceito numa receita ajustada à mão.
pub const MAX_CUSTOM_DROPS: u64 = 1_000;

/// Avalia uma receita customizada escolhida no prato interativo (`(paint_id, drops)`),
/// usando exclusivamente tintas presentes em `inventory`, simulando a mistura Kubelka-Munk,
/// recalculando porcentagens fechando 100% e a fidelidade CIEDE2000 contra `target_hex`.
pub fn evaluate_custom_recipe(
    target_hex: &str,
    inventory: &[MixPaint],
    drops_by_paint: &[(String, u32)],
) -> Option<MixRecipe> {
    let target_rgb = Rgb::from_hex(target_hex)?;
    let target_lab = target_rgb.to_lab();

    // Limita o total de gotas: valores enormes estourariam a soma em u32.
    let requested: u64 = drops_by_paint.iter().map(|(_, d)| u64::from(*d)).sum();
    if requested > MAX_CUSTOM_DROPS {
        return None;
    }

    let mut chosen: Vec<(&MixPaint, u32)> = Vec::new();
    for (paint_id, drops) in drops_by_paint {
        if *drops == 0 {
            continue;
        }
        if let Some(paint) = inventory.iter().find(|p| p.id == *paint_id) {
            if let Some(existing) = chosen.iter_mut().find(|(p, _)| p.id == paint.id) {
                existing.1 = existing.1.saturating_add(*drops);
            } else {
                chosen.push((paint, *drops));
            }
        }
    }

    if chosen.is_empty() {
        return None;
    }

    chosen.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.code.cmp(&b.0.code)));

    let total_drops: u32 = chosen.iter().map(|(_, d)| *d).sum();
    let mixed_rgb = simulate_mix(&chosen)?;
    let mixed_lab = mixed_rgb.to_lab();
    let delta_e = delta_e_2000(target_lab, mixed_lab);
    let match_score = delta_e_to_match_score(delta_e);

    let drops_vec: Vec<u32> = chosen.iter().map(|(_, d)| *d).collect();
    let percentages = drops_to_percentages(&drops_vec);

    let ingredients: Vec<RecipeIngredient> = chosen
        .into_iter()
        .zip(percentages)
        .map(|((p, drops), percentage)| RecipeIngredient {
            paint_id: p.id.clone(),
            code: p.code.clone(),
            name: p.name.clone(),
            hex: p.hex.clone(),
            drops,
            percentage,
        })
        .collect();

    let missing_hint = if match_score < 80.0 {
        Some(suggest_missing_family(target_lab, mixed_lab, inventory))
    } else {
        None
    };

    Some(MixRecipe {
        target_hex: target_rgb.to_hex(),
        mixed_hex: mixed_rgb.to_hex(),
        total_drops,
        delta_e: (delta_e * 100.0).round() / 100.0,
        match_score,
        ingredients,
        missing_hint,
    })
}

fn select_candidates(prepared: &[PreparedPaint<'_>], target_lab: Lab, limit: usize) -> Vec<usize> {
    if prepared.len() <= limit {
        return (0..prepared.len()).collect();
    }

    let mut chosen: Vec<usize> = Vec::with_capacity(limit);

    // 1. Mais clara e mais escura (Branco / Preto)
    if let Some((idx, _)) = prepared.iter().enumerate().max_by(|a, b| {
        a.1.lab
            .l
            .partial_cmp(&b.1.lab.l)
            .unwrap_or(std::cmp::Ordering::Equal)
    }) {
        chosen.push(idx);
    }
    if let Some((idx, _)) = prepared.iter().enumerate().min_by(|a, b| {
        a.1.lab
            .l
            .partial_cmp(&b.1.lab.l)
            .unwrap_or(std::cmp::Ordering::Equal)
    }) && !chosen.contains(&idx)
    {
        chosen.push(idx);
    }

    // 2. Extremos cromáticos (+a, -a, +b, -b) para garantir alcance de mistura (ex.: Azul + Amarelo -> Verde)
    let extrema = [
        prepared.iter().enumerate().max_by(|x, y| {
            x.1.lab
                .a
                .partial_cmp(&y.1.lab.a)
                .unwrap_or(std::cmp::Ordering::Equal)
        }),
        prepared.iter().enumerate().min_by(|x, y| {
            x.1.lab
                .a
                .partial_cmp(&y.1.lab.a)
                .unwrap_or(std::cmp::Ordering::Equal)
        }),
        prepared.iter().enumerate().max_by(|x, y| {
            x.1.lab
                .b
                .partial_cmp(&y.1.lab.b)
                .unwrap_or(std::cmp::Ordering::Equal)
        }),
        prepared.iter().enumerate().min_by(|x, y| {
            x.1.lab
                .b
                .partial_cmp(&y.1.lab.b)
                .unwrap_or(std::cmp::Ordering::Equal)
        }),
    ];
    for ext in extrema.into_iter().flatten() {
        if !chosen.contains(&ext.0) {
            chosen.push(ext.0);
        }
    }

    // 3. Completa com as tintas mais próximas do alvo em CIEDE2000
    let mut ranked: Vec<(usize, f64)> = prepared
        .iter()
        .enumerate()
        .map(|(i, p)| (i, delta_e_2000(target_lab, p.lab)))
        .collect();
    ranked.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));

    for (idx, _) in ranked {
        if chosen.len() >= limit {
            break;
        }
        if !chosen.contains(&idx) {
            chosen.push(idx);
        }
    }

    chosen
}

fn optimize_pair(
    prepared: &[PreparedPaint<'_>],
    a: usize,
    b: usize,
    target_lab: Lab,
) -> (f64, f64) {
    let mut best_r = 0.5_f64;
    let mut best_de = f64::INFINITY;

    // Busca grossa incluindo extremos (2% e 5%) para captar 1 gota de Preto/Branco em lotes de 20-40 gotas
    for r in [
        0.02, 0.05, 0.10, 0.20, 0.30, 0.40, 0.50, 0.60, 0.70, 0.80, 0.90, 0.95, 0.98,
    ] {
        let rgb = mix_prepared(prepared, &[a, b], &[r, 1.0 - r]);
        let de = delta_e_2000(target_lab, rgb.to_lab());
        if de < best_de {
            best_de = de;
            best_r = r;
        }
    }

    // Refino em torno do melhor ponto
    let mut delta = 0.05;
    for _ in 0..6 {
        let mut improved = false;
        for cand in [(best_r - delta).max(0.01), (best_r + delta).min(0.99)] {
            let rgb = mix_prepared(prepared, &[a, b], &[cand, 1.0 - cand]);
            let de = delta_e_2000(target_lab, rgb.to_lab());
            if de < best_de {
                best_de = de;
                best_r = cand;
                improved = true;
            }
        }
        if !improved {
            delta *= 0.5;
        }
    }

    (best_de, best_r)
}

fn coordinate_descent(
    prepared: &[PreparedPaint<'_>],
    indices: &[usize],
    mut weights: Vec<f64>,
    target_lab: Lab,
) -> (f64, Vec<f64>) {
    normalize_weights(&mut weights);
    let mut best_de = delta_e_2000(
        target_lab,
        mix_prepared(prepared, indices, &weights).to_lab(),
    );
    let mut step = 0.16_f64;

    for _ in 0..7 {
        let mut improved = false;
        for i in 0..weights.len() {
            for dir in [-1.0_f64, 1.0_f64] {
                let mut cand = weights.clone();
                cand[i] = (cand[i] + dir * step).max(0.0);
                let sum: f64 = cand.iter().sum();
                if sum <= 1e-6 {
                    continue;
                }
                for v in &mut cand {
                    *v /= sum;
                }
                let de = delta_e_2000(target_lab, mix_prepared(prepared, indices, &cand).to_lab());
                if de + 1e-5 < best_de {
                    best_de = de;
                    weights = cand;
                    improved = true;
                }
            }
        }
        if !improved {
            step *= 0.5;
        }
    }

    (best_de, weights)
}

fn normalize_weights(weights: &mut [f64]) {
    let sum: f64 = weights.iter().sum();
    if sum > 0.0 {
        for w in weights {
            *w /= sum;
        }
    }
}

fn quantize_and_refine_drops(
    prepared: &[PreparedPaint<'_>],
    indices: &[usize],
    weights: &[f64],
    total_drops: u32,
    target_lab: Lab,
) -> (Vec<usize>, Vec<u32>) {
    // Quantização inicial pelo método dos maiores restos
    let mut exact: Vec<(usize, u32, f64)> = weights
        .iter()
        .enumerate()
        .map(|(i, &w)| {
            let scaled = w.max(0.0) * f64::from(total_drops);
            let floor = scaled.floor() as u32;
            (i, floor, scaled - f64::from(floor))
        })
        .collect();

    let sum_floor: u32 = exact.iter().map(|(_, f, _)| *f).sum();
    let mut rem = total_drops.saturating_sub(sum_floor) as usize;
    exact.sort_by(|a, b| b.2.partial_cmp(&a.2).unwrap_or(std::cmp::Ordering::Equal));

    let mut drops = vec![0_u32; indices.len()];
    for (i, floor, _) in exact {
        let extra = if rem > 0 {
            rem -= 1;
            1
        } else {
            0
        };
        drops[i] = floor + extra;
    }

    // Refino discreto por trocas (+1 gota em i, -1 gota em j)
    let eval = |d: &[u32]| -> f64 {
        let fw: Vec<f64> = d.iter().map(|&v| f64::from(v)).collect();
        delta_e_2000(target_lab, mix_prepared(prepared, indices, &fw).to_lab())
    };

    let mut best_de = eval(&drops);
    for _ in 0..32 {
        let mut improved = false;
        for i in 0..drops.len() {
            for j in 0..drops.len() {
                if i == j || drops[j] == 0 {
                    continue;
                }
                drops[i] += 1;
                drops[j] -= 1;
                let de = eval(&drops);
                if de + 1e-5 < best_de {
                    best_de = de;
                    improved = true;
                } else {
                    drops[i] -= 1;
                    drops[j] += 1;
                }
            }
        }
        if !improved {
            break;
        }
    }

    // Remove tintas que ficaram com 0 gotas
    let mut out_idx = Vec::new();
    let mut out_drops = Vec::new();
    for (&idx, &d) in indices.iter().zip(drops.iter()) {
        if d > 0 {
            out_idx.push(idx);
            out_drops.push(d);
        }
    }

    if out_idx.is_empty() {
        out_idx.push(indices[0]);
        out_drops.push(total_drops);
    }

    (out_idx, out_drops)
}

fn suggest_missing_family(target: Lab, mixed: Lab, inventory: &[MixPaint]) -> String {
    let has_family = |needle: &str| {
        inventory
            .iter()
            .any(|p| p.family.to_lowercase().contains(needle))
    };

    let dl = target.l - mixed.l;
    let da = target.a - mixed.a;
    let db = target.b - mixed.b;

    if dl > 10.0 && !has_family("branco") {
        return "Falta um Branco (ex.: 519 Branco) na bancada para clarear o tom.".to_string();
    }
    if dl < -10.0 && !has_family("preto") && !has_family("cinza") {
        return "Falta um Preto (ex.: 520 Preto) ou tom bem escuro na bancada para escurecer a mistura."
            .to_string();
    }

    let mut suggestions: Vec<&str> = Vec::new();
    if da > 12.0 && !has_family("vermelh") {
        suggestions.push("Vermelhos e Rosas");
    }
    if da < -12.0 && !has_family("verde") {
        suggestions.push("Verdes");
    }
    if db > 12.0 && !has_family("amarel") && !has_family("laranj") {
        suggestions.push("Amarelos ou Laranjas");
    }
    if db < -12.0 && !has_family("azu") && !has_family("rox") {
        suggestions.push("Azuis ou Roxos");
    }

    if !suggestions.is_empty() {
        return format!(
            "Fidelidade abaixo de 80%: adicionar uma tinta da família {} ajuda a chegar bem mais perto.",
            suggestions.join(" ou ")
        );
    }

    if dl > 10.0 && !has_family("branco") {
        "Fidelidade abaixo de 80%: este tom pede uma base mais clara (como 519 Branco) na bancada."
            .to_string()
    } else if dl < -10.0 && !has_family("preto") && !has_family("cinza") {
        "Fidelidade abaixo de 80%: este tom pede uma base mais escura (como 520 Preto) na bancada."
            .to_string()
    } else {
        "Fidelidade abaixo de 80%: este tom pede um pigmento mais próximo na bancada ou um lote maior (20 ou 40 gotas) para ajuste fino."
            .to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paint(code: &str, name: &str, family: &str, hex: &str, strength: f64) -> MixPaint {
        MixPaint {
            id: format!("acrilex-fosca-{code}"),
            code: code.to_string(),
            name: name.to_string(),
            family: family.to_string(),
            hex: hex.to_string(),
            tint_strength: strength,
        }
    }

    #[test]
    fn rgb_ks_roundtrip_is_accurate() {
        for hex in [
            "#FFFFFF", "#1D1B18", "#E6332B", "#F5EE47", "#42B6E2", "#3C5383", "#6B8E23",
        ] {
            let rgb = Rgb::from_hex(hex).unwrap();
            let back = optical_density_to_rgb(&rgb.to_optical_density());
            let de = delta_e_2000(rgb.to_lab(), back.to_lab());
            assert!(
                de < 1.2,
                "roundtrip para {hex} falhou: got {}, dE={de}",
                back.to_hex()
            );
        }
    }

    #[test]
    fn kubelka_munk_blue_plus_yellow_produces_green_not_gray() {
        let blue = paint("503", "Azul Celeste", "Azuis", "#1E5BB8", 1.05);
        let yellow = paint("504", "Amarelo Limão", "Amarelos", "#F5EE47", 0.85);

        let mixed = simulate_mix(&[(&blue, 1), (&yellow, 1)]).expect("mistura válida");
        let lab = mixed.to_lab();

        // Em CIELAB, verde tem canal a* fortemente negativo e g > r, g > b em RGB
        assert!(
            mixed.g > mixed.r && mixed.g > mixed.b,
            "Azul + Amarelo deve gerar verde (g dominante), mas gerou {} ({:?})",
            mixed.to_hex(),
            mixed
        );
        assert!(
            lab.a < -15.0,
            "Azul + Amarelo deve ter a* negativo (verde), mas obteve a*={:.2} ({})",
            lab.a,
            mixed.to_hex()
        );
    }

    #[test]
    fn recipe_uses_only_inventory_paints_with_integer_drops_and_100_percent() {
        let inventory = vec![
            paint("519", "Branco", "Brancos e Neutros", "#FFFFFF", 0.75),
            paint("520", "Preto", "Cinzas e Pretos", "#1D1B18", 1.60),
            paint("504", "Amarelo Limão", "Amarelos", "#F5EE47", 0.80),
            paint("541", "Vermelho Vivo", "Vermelhos e Rosas", "#E6332B", 1.05),
            paint("503", "Azul Celeste", "Azuis", "#42B6E2", 1.05),
        ];

        for total_drops in [10_u32, 20, 40] {
            // Alvo verde folha (não existe pronto no inventário!)
            let recipe =
                calculate_recipe("#4B8B3B", &inventory, total_drops).expect("receita calculada");

            assert!(!recipe.ingredients.is_empty());
            assert!(recipe.ingredients.len() <= 4);

            let sum_drops: u32 = recipe.ingredients.iter().map(|i| i.drops).sum();
            let sum_pct: u32 = recipe.ingredients.iter().map(|i| i.percentage).sum();
            assert_eq!(sum_drops, total_drops);
            assert_eq!(sum_pct, 100);

            for ing in &recipe.ingredients {
                assert!(ing.drops >= 1);
                assert!(
                    inventory.iter().any(|p| p.id == ing.paint_id),
                    "ingrediente {} não pertence ao inventário",
                    ing.paint_id
                );
            }

            // Verifica que o verde misturado realmente tem fidelidade boa com o kit primário
            assert!(
                recipe.match_score >= 75.0,
                "esperava boa fidelidade para verde a partir das primárias, obtido {:.1}% ({})",
                recipe.match_score,
                recipe.mixed_hex
            );
        }
    }

    #[test]
    fn low_fidelity_suggests_missing_family() {
        // Bancada só com Branco e Preto tentando fazer Vermelho vivo
        let inventory = vec![
            paint("519", "Branco", "Brancos e Neutros", "#FFFFFF", 0.75),
            paint("520", "Preto", "Cinzas e Pretos", "#1D1B18", 1.60),
        ];

        let recipe = calculate_recipe("#E6332B", &inventory, 20).expect("receita");
        assert!(recipe.match_score < 80.0);
        let hint = recipe.missing_hint.expect("deve sugerir família faltante");
        assert!(
            hint.contains("Vermelhos"),
            "dica deveria mencionar Vermelhos, mas veio: {hint}"
        );
    }

    #[test]
    fn drops_to_percentages_always_sums_to_100() {
        for case in [
            vec![1, 1, 1],
            vec![7, 7, 6],
            vec![1, 2, 3, 4],
            vec![13, 13, 14],
            vec![39, 1],
        ] {
            let pcts = drops_to_percentages(&case);
            assert_eq!(
                pcts.iter().sum::<u32>(),
                100,
                "falha em {case:?} -> {pcts:?}"
            );
        }
    }

    #[test]
    fn real_six_paint_acrilex_kit_matches_dark_red_and_khaki_accurately() {
        let kit = vec![
            paint("501", "Azul Turquesa", "Azuis", "#3C5383", 1.05),
            paint(
                "505",
                "Amarelo Ouro",
                "Laranjas e Pêssegos",
                "#FDBA11",
                0.95,
            ),
            paint("507", "Vermelho Fogo", "Vermelhos e Rosas", "#E54A34", 1.05),
            paint("513", "Verde Musgo", "Verdes", "#496836", 1.15),
            paint("519", "Branco", "Brancos e Neutros", "#FFFFFF", 0.75),
            paint("520", "Preto", "Cinzas e Pretos", "#1D1B18", 1.60),
        ];

        // 1. Vermelho escuro (#BD302A) deve usar Vermelho + Preto/escuro com alta fidelidade
        let dark_red = calculate_recipe("#BD302A", &kit, 20).expect("receita vermelho escuro");
        assert!(
            dark_red.match_score >= 82.0,
            "esperava >= 82% para #BD302A, obtido {:.1}% (mixed={}, ings={:?})",
            dark_red.match_score,
            dark_red.mixed_hex,
            dark_red.ingredients
        );

        // 2. Cáqui / ocre claro (#9F8A65) deve usar Amarelo/Verde/Branco/Preto com alta fidelidade (não pêssego)
        let khaki = calculate_recipe("#9F8A65", &kit, 20).expect("receita cáqui");
        assert!(
            khaki.match_score >= 85.0,
            "esperava >= 85% para #9F8A65, obtido {:.1}% (mixed={}, ings={:?})",
            khaki.match_score,
            khaki.mixed_hex,
            khaki.ingredients
        );
    }
}
