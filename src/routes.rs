use serde::{Deserialize, Serialize};
use topcoat::{
    Result,
    context::{Cx, context},
    icon::icon,
    router::{
        BodyLimit, HeaderValue, StatusCode,
        content::{Form, Json, multipart::Multipart},
        error::see_other,
        header, page, parse_query_params, raw_path_params,
        response::{IntoResponse, Response},
        route,
    },
    view::{View, ViewExt, view},
};

async fn render_html(cx: &Cx, status: StatusCode, v: impl View) -> Result<Response> {
    let rendered = v.single().await?.render_response(cx);
    let mut resp = (status, rendered.html).into_response(cx)?;
    resp.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/html; charset=utf-8"),
    );
    Ok(resp)
}

use crate::auth::{self, User};
use crate::catalog;
use crate::db::Database;
use crate::inventory::{self, BenchFilter, StrengthLevel};
use crate::library;
use crate::projects::{self, UploadDir};
use crate::ui::{
    ICON_ALERT, ICON_ARROW_LEFT, ICON_BOOKMARK, ICON_BOOKMARK_PLUS, ICON_CHECK, ICON_DROPLET,
    ICON_IMAGE, ICON_LAYERS, ICON_PIPETTE, ICON_PLUS, ICON_REFRESH, ICON_SAVE, ICON_SEARCH,
    ICON_SLIDERS, ICON_SPARKLES, ICON_TRASH, ICON_UPLOAD, shell,
};

const APP_CSS: &str = include_str!(concat!(env!("OUT_DIR"), "/tailwind.css"));
const APP_JS: &str = include_str!("../assets/app.js");
const HERO_MINIATURE_PNG: &[u8] = include_bytes!("../assets/hero-miniature.png");
const HERO_MINIATURE_PAINTED_PNG: &[u8] = include_bytes!("../assets/hero-miniature-painted.png");

#[derive(Deserialize)]
pub struct LoginForm {
    email: String,
    password: String,
}

#[derive(Deserialize)]
pub struct RegisterForm {
    email: String,
    password: String,
    confirm_password: String,
}

#[derive(Deserialize, Default)]
pub struct BancadaQuery {
    #[serde(default)]
    q: String,
    #[serde(default)]
    familia: String,
    #[serde(default)]
    somente: String,
    #[serde(default)]
    erro: String,
}

#[derive(Deserialize)]
pub struct TogglePaintForm {
    paint_id: String,
    action: String,
    #[serde(default)]
    q: String,
    #[serde(default)]
    familia: String,
    #[serde(default)]
    somente: String,
}

#[derive(Deserialize)]
pub struct StrengthPaintForm {
    paint_id: String,
    nivel: String,
    #[serde(default)]
    q: String,
    #[serde(default)]
    familia: String,
    #[serde(default)]
    somente: String,
}

fn percent_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for byte in input.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char);
            }
            b' ' => out.push('+'),
            other => {
                use std::fmt::Write as _;
                let _ = write!(&mut out, "%{other:02X}");
            }
        }
    }
    out
}

fn build_bancada_url(q: &str, familia: &str, somente: &str, erro: Option<&str>) -> String {
    let mut params: Vec<String> = Vec::new();
    let q_trim = q.trim();
    if !q_trim.is_empty() {
        params.push(format!("q={}", percent_encode(q_trim)));
    }
    let fam_trim = familia.trim();
    if !fam_trim.is_empty() && !fam_trim.eq_ignore_ascii_case("todas") {
        params.push(format!("familia={}", percent_encode(fam_trim)));
    }
    if somente == "minhas" {
        params.push("somente=minhas".to_string());
    }
    if let Some(err) = erro
        && !err.is_empty()
    {
        params.push(format!("erro={}", percent_encode(err)));
    }
    if params.is_empty() {
        "/bancada".to_string()
    } else {
        format!("/bancada?{}", params.join("&"))
    }
}

#[route(GET "/assets/app.css")]
pub async fn app_css(cx: &Cx) -> Result<Response> {
    let mut resp = APP_CSS.into_response(cx)?;
    resp.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/css; charset=utf-8"),
    );
    resp.headers_mut().insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("no-cache"),
    );
    Ok(resp)
}

#[route(GET "/assets/app.js")]
pub async fn app_js(cx: &Cx) -> Result<Response> {
    let mut resp = APP_JS.into_response(cx)?;
    resp.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/javascript; charset=utf-8"),
    );
    resp.headers_mut().insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("no-cache"),
    );
    Ok(resp)
}

#[route(GET "/assets/hero-miniature.png")]
pub async fn hero_miniature_png(cx: &Cx) -> Result<Response> {
    let mut resp = HERO_MINIATURE_PNG.to_vec().into_response(cx)?;
    resp.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("image/png"),
    );
    resp.headers_mut().insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("no-cache"),
    );
    Ok(resp)
}

#[route(GET "/assets/hero-miniature-painted.png")]
pub async fn hero_miniature_painted_png(cx: &Cx) -> Result<Response> {
    let mut resp = HERO_MINIATURE_PAINTED_PNG.to_vec().into_response(cx)?;
    resp.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("image/png"),
    );
    resp.headers_mut().insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("no-cache"),
    );
    Ok(resp)
}

#[route(GET "/health")]
pub async fn health(cx: &Cx) -> Result<Response> {
    let db = context::<Database>(cx);
    match db.health_check().await {
        Ok(()) => {
            let mut resp = r#"{"status":"ok","database":"connected"}"#.into_response(cx)?;
            resp.headers_mut().insert(
                header::CONTENT_TYPE,
                HeaderValue::from_static("application/json"),
            );
            Ok(resp)
        }
        Err(_) => {
            let mut resp = (
                StatusCode::SERVICE_UNAVAILABLE,
                r#"{"status":"error","database":"unavailable"}"#,
            )
                .into_response(cx)?;
            resp.headers_mut().insert(
                header::CONTENT_TYPE,
                HeaderValue::from_static("application/json"),
            );
            Ok(resp)
        }
    }
}

#[page("/")]
pub async fn home(cx: &Cx) -> Result<impl View> {
    let db = context::<Database>(cx);
    let user_email = auth::current_user(cx, db).await?.map(|u| u.email);
    let total_paints = catalog::count_paints(db).await.unwrap_or(0);

    Ok(view! {
        shell(title: "Início", user_email: user_email,
            <section class="studio-hero relative left-1/2 right-1/2 -ml-[50vw] -mr-[50vw] -mt-6 w-screen overflow-hidden border-b border-rule text-[#f2eee6] sm:-mt-8">
                <div class="mx-auto flex max-w-[1440px] flex-wrap items-center justify-between gap-2 border-b border-white/10 px-5 py-3 font-mono text-[10px] uppercase tracking-[0.22em] text-white/55 sm:px-8">
                    <span class="inline-flex items-center gap-2">
                        <span class="inline-block h-2 w-2 bg-[#E54A34]"></span>
                        "PRANCHA 01 · ATELIÊ DE MISTURA FÍSICA"
                    </span>
                    <span>(total_paints) " CORES ACRILEX · BEER-LAMBERT 10 BANDAS"</span>
                </div>

                <div class="relative mx-auto grid min-h-[78vh] max-w-[1440px] items-center gap-6 px-5 py-8 sm:px-8 lg:grid-cols-12 lg:py-10">
                    <div class="relative z-10 order-2 flex flex-col justify-center lg:order-1 lg:col-span-4">
                        <p class="inline-flex w-fit items-center gap-2 border border-white/20 bg-white/5 px-3 py-1 font-mono text-[10px] uppercase tracking-[0.16em] text-white/80">
                            icon(data: ICON_SPARKLES)
                            "Do cinza do primer à cor exata"
                        </p>
                        <h1 class="mt-5 font-editorial text-5xl leading-[0.94] tracking-tight text-[#f2eee6] sm:text-6xl lg:text-[4.4rem]">
                            "Pinte com as tintas da sua "
                            <span class="brush-accent italic text-[#f2eee6]">"bancada"</span>
                            "."
                        </h1>
                        <p class="mt-5 max-w-sm text-sm leading-relaxed text-white/70">
                            "Marque os potes Acrilex que você já tem, suba a foto da sua miniatura ou pintura e receba receitas exatas em gotas inteiras, com prato ao vivo e paletas reutilizáveis."
                        </p>
                    </div>

                    <div class="relative order-1 flex flex-col items-center justify-center lg:order-2 lg:col-span-4" data-hero-tilt=(true)>
                        <div
                            class="hero-model-stage hero-paint-stage relative flex w-full cursor-crosshair select-none items-center justify-center"
                            data-hero-tilt-card=(true)
                            data-hero-paint-stage=(true)
                            data-painted="false"
                            role="button"
                            tabindex="0"
                            aria-label="Interaja com a miniatura para revelar a versão pintada"
                        >
                            <div class="relative inline-grid max-h-[70vh] max-w-[115%] place-items-center">
                                <img
                                    src="/assets/hero-miniature.png"
                                    alt="Miniatura Sanguinary Guard sem pintura em primer cinza recortada sobre a textura do ateliê"
                                    draggable="false"
                                    class="hero-primer-layer col-start-1 row-start-1 block max-h-[70vh] w-auto max-w-full object-contain drop-shadow-[0_26px_42px_rgba(0,0,0,0.85)]"
                                >
                                <img
                                    src="/assets/hero-miniature-painted.png"
                                    alt="Miniatura Sanguinary Guard pintada em dourado, asas peroladas e vermelho Blood Angels"
                                    draggable="false"
                                    class="hero-painted-layer pointer-events-none col-start-1 row-start-1 block max-h-[70vh] w-auto max-w-full object-contain drop-shadow-[0_26px_42px_rgba(0,0,0,0.85)]"
                                >
                            </div>
                        </div>
                        <div class="mt-3 flex w-full max-w-[260px] flex-col items-center gap-1.5">
                            <span
                                class="font-mono text-[10px] uppercase tracking-[0.18em] text-white/55 transition-colors"
                                data-hero-paint-label=(true)
                            >
                                "Passe o cursor ou clique para pintar"
                            </span>
                            <div class="h-[2px] w-full bg-white/10">
                                <div
                                    class="h-full w-0 bg-accent transition-[width] duration-150 ease-out"
                                    data-hero-paint-bar=(true)
                                ></div>
                            </div>
                        </div>
                    </div>

                    <div class="relative z-10 order-3 flex flex-col justify-center gap-6 lg:col-span-4 lg:items-end lg:text-right">
                        <div class="flex w-full max-w-xs flex-col gap-2.5">
                            <a
                                href="/bancada"
                                class="inline-flex min-h-[48px] w-full items-center justify-between border border-accent bg-accent px-5 py-2.5 text-sm font-medium text-white transition hover:bg-accent-hover"
                            >
                                <span class="inline-flex items-center gap-2">
                                    icon(data: ICON_LAYERS)
                                    "Montar Minha Bancada"
                                </span>
                                <span class="font-mono text-xs">"→"</span>
                            </a>
                            <a
                                href="/projetos"
                                class="inline-flex min-h-[48px] w-full items-center justify-between border border-white/25 bg-white/5 px-5 py-2.5 text-sm font-medium text-[#f2eee6] transition hover:border-white/50 hover:bg-white/10"
                            >
                                <span class="inline-flex items-center gap-2">
                                    icon(data: ICON_PIPETTE)
                                    "Abrir Projetos"
                                </span>
                                <span class="font-mono text-xs text-white/60">"→"</span>
                            </a>
                            <a
                                href="/paletas"
                                class="inline-flex min-h-[48px] w-full items-center justify-between border border-white/15 px-5 py-2.5 text-sm font-medium text-white/80 transition hover:border-white/35 hover:text-white"
                            >
                                <span class="inline-flex items-center gap-2">
                                    icon(data: ICON_BOOKMARK)
                                    "Paletas Salvas"
                                </span>
                                <span class="font-mono text-xs text-white/50">"→"</span>
                            </a>
                        </div>

                        <div class="w-full max-w-xs border-t border-white/10 pt-4 text-left">
                            <p class="font-mono text-[10px] uppercase tracking-[0.18em] text-white/45">
                                "Pigmentos Acrilex · Kit exemplo"
                            </p>
                            <div class="mt-2.5 grid grid-cols-2 gap-1.5">
                                for (code, name, hex) in [
                                    ("507", "Vermelho Fogo", "#E54A34"),
                                    ("505", "Amarelo Ouro", "#FDBA11"),
                                    ("501", "Azul Turquesa", "#3C5383"),
                                    ("513", "Verde Musgo", "#496836"),
                                    ("519", "Branco", "#FFFFFF"),
                                    ("520", "Preto", "#1D1B18"),
                                ] {
                                    <span class="swatch-chip inline-flex items-center gap-1.5 border border-white/15 bg-white/5 px-2 py-1 font-mono text-[10px] text-white/85">
                                        <span
                                            class="h-2.5 w-2.5 shrink-0 border border-white/30"
                                            style=(format!("background-color: {hex}"))
                                        ></span>
                                        <span class="truncate">"#" (code) " " (name)</span>
                                    </span>
                                }
                            </div>
                        </div>
                    </div>
                </div>
            </section>

            <section class="mt-10 grid gap-5 sm:grid-cols-3">
                <article class="sketch-card border border-rule p-6">
                    <div class="flex items-center justify-between">
                        <div class="flex h-10 w-10 items-center justify-center border border-rule bg-paper text-accent">
                            icon(data: ICON_LAYERS)
                        </div>
                        <span class="font-mono text-xs text-muted">"01 / BANCADA"</span>
                    </div>
                    <h2 class="mt-4 font-editorial text-3xl text-ink">"Suas tintas reais"</h2>
                    <p class="mt-2 text-sm leading-relaxed text-muted">
                        "Marque só os potes Acrilex que você tem na mesa. Nenhuma receita pede tinta que falta na sua estante."
                    </p>
                </article>

                <article class="sketch-card border border-rule p-6">
                    <div class="flex items-center justify-between">
                        <div class="flex h-10 w-10 items-center justify-center border border-rule bg-paper text-accent">
                            icon(data: ICON_PIPETTE)
                        </div>
                        <span class="font-mono text-xs text-muted">"02 / REFERÊNCIA"</span>
                    </div>
                    <h2 class="mt-4 font-editorial text-3xl text-ink">"Foto + conta-gotas"</h2>
                    <p class="mt-2 text-sm leading-relaxed text-muted">
                        "Suba a referência da miniatura ou quadro, extraia a paleta essencial ou clique em qualquer detalhe com o conta-gotas."
                    </p>
                </article>

                <article class="sketch-card border border-rule p-6">
                    <div class="flex items-center justify-between">
                        <div class="flex h-10 w-10 items-center justify-center border border-rule bg-paper text-accent">
                            icon(data: ICON_DROPLET)
                        </div>
                        <span class="font-mono text-xs text-muted">"03 / PRATO & PALETAS"</span>
                    </div>
                    <h2 class="mt-4 font-editorial text-3xl text-ink">"Gotas, % e reuso"</h2>
                    <p class="mt-2 text-sm leading-relaxed text-muted">
                        "Ajuste gota a gota no prato ao vivo e salve suas paletas e misturas favoritas para aplicar em novos projetos."
                    </p>
                </article>
            </section>
        )
    })
}

async fn render_login_view(cx: &Cx, email_value: &str, error_msg: Option<&str>) -> Result<Response> {
    let status = if error_msg.is_some() {
        StatusCode::UNPROCESSABLE_ENTITY
    } else {
        StatusCode::OK
    };
    let page = view! {
        shell(title: "Entrar",
            <div class="mx-auto max-w-md rounded-xl border border-rule bg-white p-6 sm:p-8">
                <p class="font-mono text-xs uppercase tracking-[0.16em] text-muted">"Acesso à conta"</p>
                <h1 class="mt-1 font-editorial text-3xl text-ink">"Entrar no Mistura Tintas"</h1>
                <p class="mt-1 text-sm text-muted">"Acesse sua bancada Acrilex e os seus projetos salvos."</p>

                if let Some(msg) = error_msg {
                    <div role="alert" class="mt-4 flex items-start gap-2 rounded-lg border border-danger/30 bg-danger/5 px-3.5 py-3 text-sm text-danger">
                        <span class="mt-0.5 shrink-0">icon(data: ICON_ALERT)</span>
                        <span>(msg)</span>
                    </div>
                }

                <form method="post" action="/entrar" class="mt-5 space-y-4">
                    <div>
                        <label for="email" class="block text-sm font-medium text-ink">"E-mail"</label>
                        <input
                            id="email"
                            name="email"
                            type="email"
                            required=(true)
                            autocomplete="email"
                            value=(email_value)
                            placeholder="voce@exemplo.com"
                            class="mt-1.5 block w-full min-h-[44px] rounded-lg border border-rule bg-paper px-3.5 py-2 text-sm text-ink focus:border-accent focus:outline-none"
                        >
                    </div>
                    <div>
                        <label for="password" class="block text-sm font-medium text-ink">"Senha"</label>
                        <input
                            id="password"
                            name="password"
                            type="password"
                            required=(true)
                            autocomplete="current-password"
                            class="mt-1.5 block w-full min-h-[44px] rounded-lg border border-rule bg-paper px-3.5 py-2 text-sm text-ink focus:border-accent focus:outline-none"
                        >
                    </div>
                    <button
                        type="submit"
                        class="w-full min-h-[44px] rounded-lg bg-accent px-4 py-2.5 text-sm font-medium text-white transition hover:bg-accent-hover"
                    >
                        "Entrar"
                    </button>
                </form>

                <p class="mt-5 text-center text-sm text-muted">
                    "Ainda não tem conta? "
                    <a href="/cadastro" class="font-medium text-link hover:underline">"Criar conta"</a>
                </p>
            </div>
        )
    };
    render_html(cx, status, page).await
}

async fn render_register_view(
    cx: &Cx,
    email_value: &str,
    error_msg: Option<&str>,
) -> Result<Response> {
    let status = if error_msg.is_some() {
        StatusCode::UNPROCESSABLE_ENTITY
    } else {
        StatusCode::OK
    };
    let page = view! {
        shell(title: "Criar conta",
            <div class="mx-auto max-w-md rounded-xl border border-rule bg-white p-6 sm:p-8">
                <p class="font-mono text-xs uppercase tracking-[0.16em] text-muted">"Nova conta"</p>
                <h1 class="mt-1 font-editorial text-3xl text-ink">"Criar conta"</h1>
                <p class="mt-1 text-sm text-muted">"Salve os potes da sua bancada e monte receitas para cada projeto."</p>

                if let Some(msg) = error_msg {
                    <div role="alert" class="mt-4 flex items-start gap-2 rounded-lg border border-danger/30 bg-danger/5 px-3.5 py-3 text-sm text-danger">
                        <span class="mt-0.5 shrink-0">icon(data: ICON_ALERT)</span>
                        <span>(msg)</span>
                    </div>
                }

                <form method="post" action="/cadastro" class="mt-5 space-y-4">
                    <div>
                        <label for="email" class="block text-sm font-medium text-ink">"E-mail"</label>
                        <input
                            id="email"
                            name="email"
                            type="email"
                            required=(true)
                            autocomplete="email"
                            value=(email_value)
                            placeholder="voce@exemplo.com"
                            class="mt-1.5 block w-full min-h-[44px] rounded-lg border border-rule bg-paper px-3.5 py-2 text-sm text-ink focus:border-accent focus:outline-none"
                        >
                    </div>
                    <div>
                        <label for="password" class="block text-sm font-medium text-ink">"Senha (mínimo 6 caracteres)"</label>
                        <input
                            id="password"
                            name="password"
                            type="password"
                            required=(true)
                            minlength="6"
                            autocomplete="new-password"
                            class="mt-1.5 block w-full min-h-[44px] rounded-lg border border-rule bg-paper px-3.5 py-2 text-sm text-ink focus:border-accent focus:outline-none"
                        >
                    </div>
                    <div>
                        <label for="confirm_password" class="block text-sm font-medium text-ink">"Confirmar senha"</label>
                        <input
                            id="confirm_password"
                            name="confirm_password"
                            type="password"
                            required=(true)
                            minlength="6"
                            autocomplete="new-password"
                            class="mt-1.5 block w-full min-h-[44px] rounded-lg border border-rule bg-paper px-3.5 py-2 text-sm text-ink focus:border-accent focus:outline-none"
                        >
                    </div>
                    <button
                        type="submit"
                        class="w-full min-h-[44px] rounded-lg bg-accent px-4 py-2.5 text-sm font-medium text-white transition hover:bg-accent-hover"
                    >
                        "Criar conta"
                    </button>
                </form>

                <p class="mt-5 text-center text-sm text-muted">
                    "Já tem conta? "
                    <a href="/entrar" class="font-medium text-link hover:underline">"Entrar"</a>
                </p>
            </div>
        )
    };
    render_html(cx, status, page).await
}

#[route(GET "/entrar")]
pub async fn login_get(cx: &Cx) -> Result<Response> {
    let db = context::<Database>(cx);
    if auth::current_user(cx, db).await?.is_some() {
        return see_other("/bancada").into_response(cx);
    }
    render_login_view(cx, "", None).await
}

#[route(POST "/entrar")]
pub async fn login_post(cx: &Cx, Form(form): Form<LoginForm>) -> Result<Response> {
    let db = context::<Database>(cx);
    match auth::authenticate_user(db, &form.email, &form.password).await {
        Ok(user) => {
            auth::create_session(cx, db, &user.id).await?;
            see_other("/bancada").into_response(cx)
        }
        Err(err) => render_login_view(cx, &form.email, Some(err.message())).await,
    }
}

#[route(GET "/cadastro")]
pub async fn register_get(cx: &Cx) -> Result<Response> {
    let db = context::<Database>(cx);
    if auth::current_user(cx, db).await?.is_some() {
        return see_other("/bancada").into_response(cx);
    }
    render_register_view(cx, "", None).await
}

#[route(POST "/cadastro")]
pub async fn register_post(cx: &Cx, Form(form): Form<RegisterForm>) -> Result<Response> {
    let db = context::<Database>(cx);
    match auth::register_user(db, &form.email, &form.password, &form.confirm_password).await {
        Ok(user) => {
            auth::create_session(cx, db, &user.id).await?;
            see_other("/bancada").into_response(cx)
        }
        Err(err) => render_register_view(cx, &form.email, Some(err.message())).await,
    }
}

#[route(POST "/sair")]
pub async fn logout_post(cx: &Cx) -> Result<Response> {
    let db = context::<Database>(cx);
    auth::destroy_session(cx, db).await?;
    see_other("/entrar").into_response(cx)
}

async fn require_user(cx: &Cx) -> Result<std::result::Result<User, Response>> {
    let db = context::<Database>(cx);
    match auth::current_user(cx, db).await? {
        Some(user) => Ok(Ok(user)),
        None => Ok(Err(see_other("/entrar").into_response(cx)?)),
    }
}

#[route(GET "/bancada")]
pub async fn bancada(cx: &Cx) -> Result<Response> {
    let user = match require_user(cx).await? {
        Ok(u) => u,
        Err(redirect) => return Ok(redirect),
    };
    let db = context::<Database>(cx);
    let query = parse_query_params::<BancadaQuery>(cx).unwrap_or_default();
    let only_owned = query.somente == "minhas";

    let filter = BenchFilter {
        query: query.q.clone(),
        family: query.familia.clone(),
        only_owned,
    };

    let total_catalog = catalog::count_paints(db).await.unwrap_or(0);
    let owned_count = inventory::count_user_paints(db, &user.id).await.unwrap_or(0);
    let families = inventory::list_families(db).await.unwrap_or_default();
    let paints_res = inventory::list_user_bench(db, &user.id, &filter).await;

    let (paints, load_error) = match paints_res {
        Ok(list) => (list, None),
        Err(_) => (
            Vec::new(),
            Some("Não foi possível carregar o catálogo agora. Tente novamente.".to_string()),
        ),
    };

    let banner_error = if !query.erro.trim().is_empty() {
        Some(query.erro.trim().to_string())
    } else {
        load_error
    };

    let active_family = if query.familia.trim().is_empty() {
        "todas".to_string()
    } else {
        query.familia.trim().to_string()
    };
    let has_active_filters = !query.q.trim().is_empty()
        || !active_family.eq_ignore_ascii_case("todas")
        || only_owned;

    let somente_str = if only_owned { "minhas" } else { "" };
    let retry_url = build_bancada_url(&query.q, &active_family, somente_str, None);
    let toggle_owned_url = build_bancada_url(
        &query.q,
        &active_family,
        if only_owned { "" } else { "minhas" },
        None,
    );
    let all_families_url = build_bancada_url(&query.q, "todas", somente_str, None);

    let page = view! {
        shell(title: "Minha Bancada", active: Some("bancada"), user_email: Some(user.email),
            <section class="rounded-xl border border-rule bg-white p-5 sm:p-7">
                <div class="flex flex-col gap-4 lg:flex-row lg:items-center lg:justify-between">
                    <div class="min-w-0">
                        <p class="font-mono text-xs uppercase tracking-[0.16em] text-muted">
                            "Inventário pessoal · Acrilex Acrílica Fosca"
                        </p>
                        <h1 class="mt-1 font-editorial text-3xl text-ink sm:text-4xl">
                            "Minha Bancada"
                        </h1>
                        <p class="mt-1.5 max-w-xl text-sm text-muted">
                            "Marque os potes que você tem disponíveis. Todas as receitas de mistura vão usar apenas estas cores."
                        </p>
                    </div>
                    <div class="flex shrink-0 items-center justify-between gap-4 rounded-xl border border-rule bg-paper px-4 py-3 lg:justify-start">
                        <div>
                            <span class="block font-mono text-2xl font-medium leading-none text-ink">
                                (owned_count)
                            </span>
                            <span class="mt-1 block font-mono text-[11px] uppercase tracking-[0.12em] text-muted">
                                "de " (total_catalog) " cores"
                            </span>
                        </div>
                        if owned_count >= 2 {
                            <a
                                href="/projetos"
                                class="inline-flex min-h-[42px] items-center gap-1.5 rounded-lg bg-accent px-4 py-2 text-xs font-medium text-white transition hover:bg-accent-hover"
                            >
                                icon(data: ICON_PIPETTE)
                                "Ir para Projetos"
                            </a>
                        }
                    </div>
                </div>

                if let Some(err_msg) = banner_error.as_deref() {
                    <div role="alert" class="mt-4 flex flex-wrap items-center justify-between gap-3 rounded-lg border border-danger/30 bg-danger/5 px-4 py-3 text-sm text-danger">
                        <div class="flex items-center gap-2">
                            icon(data: ICON_ALERT)
                            <span>(err_msg)</span>
                        </div>
                        <a href=(retry_url.as_str()) class="font-medium underline">
                            "Tentar novamente"
                        </a>
                    </div>
                }

                if owned_count == 0 {
                    <div class="mt-5 flex flex-wrap items-center justify-between gap-4 rounded-xl border border-accent/25 bg-accent/5 p-4">
                        <div class="max-w-xl">
                            <p class="text-sm font-medium text-ink">
                                "Sua bancada ainda está vazia."
                            </p>
                            <p class="mt-1 text-xs leading-relaxed text-muted">
                                "Para gerar receitas, marque pelo menos 2 tintas — o ideal é começar com Branco (519), Preto (520) e as cores primárias."
                            </p>
                        </div>
                        <form method="post" action="/bancada/kit-basico">
                            <button
                                type="submit"
                                class="inline-flex min-h-[42px] items-center gap-2 rounded-lg bg-accent px-4 py-2 text-xs font-medium text-white transition hover:bg-accent-hover"
                            >
                                icon(data: ICON_SPARKLES)
                                "Marcar kit básico (5 cores)"
                            </button>
                        </form>
                    </div>
                } else if owned_count == 1 {
                    <div class="mt-4 rounded-lg border border-warning/30 bg-warning/5 px-4 py-3 text-xs text-warning">
                        "Você marcou 1 tinta. Marque pelo menos mais 1 cor (ex.: Branco 519 ou Preto 520) para poder gerar receitas de mistura."
                    </div>
                }

                <form method="get" action="/bancada" class="mt-5 flex flex-wrap items-center gap-2.5">
                    <div class="relative min-w-[220px] flex-1">
                        <span class="pointer-events-none absolute left-3 top-1/2 -translate-y-1/2 text-muted">
                            icon(data: ICON_SEARCH)
                        </span>
                        <input
                            type="search"
                            name="q"
                            value=(query.q.as_str())
                            placeholder="Buscar por nome ou código (ex.: 519, Verde, Ocre)..."
                            class="block w-full min-h-[44px] rounded-lg border border-rule bg-paper pl-9 pr-3.5 py-2 text-sm text-ink placeholder:text-muted/70 focus:border-accent focus:outline-none"
                        >
                    </div>
                    if !active_family.eq_ignore_ascii_case("todas") {
                        <input type="hidden" name="familia" value=(active_family.as_str())>
                    }
                    if only_owned {
                        <input type="hidden" name="somente" value="minhas">
                    }
                    <button
                        type="submit"
                        class="min-h-[44px] rounded-lg border border-rule bg-paper-2 px-4 py-2 text-sm font-medium text-ink transition hover:bg-rule/40"
                    >
                        "Buscar"
                    </button>
                    <a
                        href=(toggle_owned_url.as_str())
                        class=(if only_owned {
                            "inline-flex min-h-[44px] items-center gap-1.5 rounded-lg border border-accent bg-accent/10 px-3.5 py-2 text-sm font-medium text-accent"
                        } else {
                            "inline-flex min-h-[44px] items-center gap-1.5 rounded-lg border border-rule bg-white px-3.5 py-2 text-sm font-medium text-muted hover:bg-paper"
                        })
                    >
                        icon(data: ICON_CHECK)
                        "Só minhas (" (owned_count) ")"
                    </a>
                </form>

                <div class="mt-3 flex gap-1.5 overflow-x-auto pb-1 sm:flex-wrap sm:overflow-visible sm:pb-0" role="group" aria-label="Filtrar por família de cor">
                    <a
                        href=(all_families_url.as_str())
                        class=(if active_family.eq_ignore_ascii_case("todas") {
                            "shrink-0 rounded-full border border-ink bg-ink px-3 py-1.5 text-xs font-medium text-white"
                        } else {
                            "shrink-0 rounded-full border border-rule bg-paper px-3 py-1.5 text-xs font-medium text-muted hover:bg-paper-2 hover:text-ink"
                        })
                    >
                        "Todas"
                    </a>
                    for fam in &families {
                        <a
                            href=(build_bancada_url(&query.q, fam, somente_str, None))
                            class=(if active_family == *fam {
                                "shrink-0 rounded-full border border-ink bg-ink px-3 py-1.5 text-xs font-medium text-white"
                            } else {
                                "shrink-0 rounded-full border border-rule bg-paper px-3 py-1.5 text-xs font-medium text-muted hover:bg-paper-2 hover:text-ink"
                            })
                        >
                            (fam.as_str())
                        </a>
                    }
                </div>
            </section>

            if paints.is_empty() {
                <section class="mt-6 rounded-xl border border-rule bg-white p-8 text-center">
                    <p class="font-editorial text-2xl text-ink">"Nenhuma cor encontrada"</p>
                    <p class="mt-1.5 text-sm text-muted">
                        if has_active_filters {
                            "Tente outro nome, código ou limpe os filtros ativos."
                        } else {
                            "Nenhuma tinta disponível no catálogo."
                        }
                    </p>
                    if has_active_filters {
                        <a
                            href="/bancada"
                            class="mt-4 inline-flex min-h-[42px] items-center rounded-lg border border-rule bg-paper px-4 py-2 text-sm font-medium text-ink transition hover:bg-paper-2"
                        >
                            "Limpar filtros"
                        </a>
                    }
                </section>
            } else {
                <section class="mt-6 grid gap-3 sm:grid-cols-2 lg:grid-cols-3 xl:grid-cols-4" aria-label="Catálogo de tintas Acrilex">
                    for paint in &paints {
                        <article
                            class=(if paint.owned {
                                "flex flex-col justify-between rounded-xl border border-accent/50 bg-white p-3.5 shadow-[0_1px_0_rgba(184,74,39,0.12)]"
                            } else {
                                "flex flex-col justify-between rounded-xl border border-rule bg-white p-3.5 transition hover:border-ink/30"
                            })
                        >
                            <div class="flex items-start gap-3">
                                <div
                                    class="h-12 w-12 shrink-0 rounded-lg border border-ink/15 shadow-inner"
                                    style=(format!("background-color: {}", paint.hex))
                                    aria-label=(format!("Amostra da cor {}", paint.name))
                                ></div>
                                <div class="min-w-0 flex-1">
                                    <div class="flex items-center justify-between gap-1.5">
                                        <span class="font-mono text-xs font-medium text-muted">"#" (paint.code.as_str())</span>
                                        <span class="truncate rounded-full bg-paper px-2 py-0.5 font-mono text-[10px] text-muted">
                                            (paint.family.as_str())
                                        </span>
                                    </div>
                                    <h2 class="mt-0.5 truncate font-sans text-sm font-semibold text-ink" title=(paint.name.as_str())>
                                        (paint.name.as_str())
                                    </h2>
                                    <span class="font-mono text-[11px] text-muted">
                                        (paint.hex.as_str())
                                    </span>
                                </div>
                            </div>

                            <div class="mt-3.5 flex flex-col gap-2 border-t border-rule/70 pt-3">
                                <form method="post" action="/bancada/toggle" data-preserve-scroll=(true)>
                                    <input type="hidden" name="paint_id" value=(paint.id.as_str())>
                                    <input type="hidden" name="action" value=(if paint.owned { "remove" } else { "add" })>
                                    <input type="hidden" name="q" value=(query.q.as_str())>
                                    <input type="hidden" name="familia" value=(active_family.as_str())>
                                    <input type="hidden" name="somente" value=(somente_str)>
                                    <button
                                        type="submit"
                                        class=(if paint.owned {
                                            "inline-flex w-full min-h-[42px] items-center justify-center gap-1.5 rounded-lg border border-success/35 bg-success/10 px-3 py-1.5 text-xs font-medium text-success transition hover:border-danger/35 hover:bg-danger/10 hover:text-danger"
                                        } else {
                                            "inline-flex w-full min-h-[42px] items-center justify-center gap-1.5 rounded-lg border border-rule bg-paper px-3 py-1.5 text-xs font-medium text-ink transition hover:border-accent hover:bg-accent/5 hover:text-accent"
                                        })
                                    >
                                        if paint.owned {
                                            icon(data: ICON_CHECK)
                                            "Na bancada"
                                        } else {
                                            icon(data: ICON_PLUS)
                                            "Adicionar"
                                        }
                                    </button>
                                </form>

                                if paint.owned {
                                    <div class="flex items-center justify-between gap-2">
                                        <span class="inline-flex items-center gap-1 text-[11px] text-muted" title="Ajuste opcional caso seu pote esteja mais forte ou mais fraco na prática">
                                            icon(data: ICON_SLIDERS)
                                            "Força"
                                        </span>
                                        <div class="grid grid-cols-3 gap-1">
                                            for (nivel_val, nivel_label, level_enum) in [
                                                ("fraca", "Fraca", StrengthLevel::Fraca),
                                                ("padrao", "Padrão", StrengthLevel::Padrao),
                                                ("forte", "Forte", StrengthLevel::Forte),
                                            ] {
                                                <form method="post" action="/bancada/forca" data-preserve-scroll=(true)>
                                                    <input type="hidden" name="paint_id" value=(paint.id.as_str())>
                                                    <input type="hidden" name="nivel" value=(nivel_val)>
                                                    <input type="hidden" name="q" value=(query.q.as_str())>
                                                    <input type="hidden" name="familia" value=(active_family.as_str())>
                                                    <input type="hidden" name="somente" value=(somente_str)>
                                                    <button
                                                        type="submit"
                                                        class=(if paint.strength_level() == level_enum {
                                                            "w-full rounded-md border border-ink bg-ink px-2 py-1 text-[11px] font-medium text-white"
                                                        } else {
                                                            "w-full rounded-md border border-rule bg-paper px-2 py-1 text-[11px] text-muted hover:bg-paper-2 hover:text-ink"
                                                        })
                                                    >
                                                        (nivel_label)
                                                    </button>
                                                </form>
                                            }
                                        </div>
                                    </div>
                                }
                            </div>
                        </article>
                    }
                </section>
            }
        )
    };
    render_html(cx, StatusCode::OK, page).await
}

#[route(POST "/bancada/toggle")]
pub async fn bancada_toggle_post(cx: &Cx, Form(form): Form<TogglePaintForm>) -> Result<Response> {
    let user = match require_user(cx).await? {
        Ok(u) => u,
        Err(redirect) => return Ok(redirect),
    };
    let db = context::<Database>(cx);
    let owned = match form.action.as_str() {
        "add" => true,
        "remove" => false,
        _ => {
            let url = build_bancada_url(
                &form.q,
                &form.familia,
                &form.somente,
                Some("Ação inválida ao atualizar a bancada."),
            );
            return see_other(url).into_response(cx);
        }
    };

    let err_msg = match inventory::set_paint_owned(db, &user.id, &form.paint_id, owned).await {
        Ok(true) => None,
        Ok(false) => Some("Tinta não encontrada no catálogo."),
        Err(_) => Some("Erro ao salvar alteração na bancada."),
    };
    let url = build_bancada_url(&form.q, &form.familia, &form.somente, err_msg);
    see_other(url).into_response(cx)
}

#[route(POST "/bancada/forca")]
pub async fn bancada_strength_post(
    cx: &Cx,
    Form(form): Form<StrengthPaintForm>,
) -> Result<Response> {
    let user = match require_user(cx).await? {
        Ok(u) => u,
        Err(redirect) => return Ok(redirect),
    };
    let db = context::<Database>(cx);

    let Some(level) = StrengthLevel::from_str_param(&form.nivel) else {
        let url = build_bancada_url(
            &form.q,
            &form.familia,
            &form.somente,
            Some("Nível de força inválido."),
        );
        return see_other(url).into_response(cx);
    };

    let err_msg = match inventory::set_paint_strength(db, &user.id, &form.paint_id, level).await {
        Ok(true) => None,
        Ok(false) => Some("Marque esta tinta na bancada antes de ajustar a força."),
        Err(_) => Some("Erro ao salvar força de tingimento."),
    };
    let url = build_bancada_url(&form.q, &form.familia, &form.somente, err_msg);
    see_other(url).into_response(cx)
}

#[route(POST "/bancada/kit-basico")]
pub async fn bancada_starter_kit_post(cx: &Cx) -> Result<Response> {
    let user = match require_user(cx).await? {
        Ok(u) => u,
        Err(redirect) => return Ok(redirect),
    };
    let db = context::<Database>(cx);
    let err_msg = match inventory::add_starter_kit(db, &user.id).await {
        Ok(_) => None,
        Err(_) => Some("Não foi possível adicionar o kit básico."),
    };
    let url = build_bancada_url("", "", "", err_msg);
    see_other(url).into_response(cx)
}

fn path_param(cx: &Cx, name: &str) -> Option<String> {
    raw_path_params(cx).find_map(|(k, v)| (k == name).then(|| v.as_str().to_string()))
}

fn path_id(cx: &Cx) -> Option<String> {
    path_param(cx, "id")
}

#[derive(Deserialize)]
pub struct AddColorForm {
    #[serde(default)]
    label: String,
    target_hex: String,
    #[serde(default)]
    total_drops: Option<u32>,
}

#[derive(Deserialize)]
pub struct RenameColorForm {
    label: String,
}

#[derive(Deserialize)]
pub struct BatchDropsPayload {
    total_drops: u32,
}

#[derive(Deserialize)]
pub struct CustomRecipeItem {
    paint_id: String,
    drops: u32,
}

#[derive(Deserialize)]
pub struct CustomRecipePayload {
    items: Vec<CustomRecipeItem>,
}

#[derive(Serialize)]
struct BenchPaintClient {
    id: String,
    code: String,
    name: String,
    hex: String,
    strength: f64,
}

#[route(GET "/projetos")]
pub async fn projetos(cx: &Cx) -> Result<Response> {
    let user = match require_user(cx).await? {
        Ok(u) => u,
        Err(redirect) => return Ok(redirect),
    };
    let db = context::<Database>(cx);
    let owned_count = inventory::count_user_paints(db, &user.id).await.unwrap_or(0);
    let list_res = projects::list_user_projects(db, &user.id).await;
    let (items, load_error) = match list_res {
        Ok(list) => (list, None),
        Err(_) => (
            Vec::new(),
            Some("Não foi possível carregar seus projetos agora. Recarregue a página."),
        ),
    };

    let page = view! {
        shell(title: "Projetos", active: Some("projetos"), user_email: Some(user.email),
            <section class="rounded-xl border border-rule bg-white p-5 sm:p-7">
                <div class="flex flex-col gap-4 lg:flex-row lg:items-center lg:justify-between">
                    <div class="min-w-0">
                        <p class="font-mono text-xs uppercase tracking-[0.16em] text-muted">
                            "Caderno de pinturas e miniaturas"
                        </p>
                        <h1 class="mt-1 font-editorial text-3xl text-ink sm:text-4xl">
                            "Meus Projetos"
                        </h1>
                        <p class="mt-1.5 max-w-xl text-sm text-muted">
                            "Envie a foto da sua pintura ou miniatura para extrair as cores essenciais e receber receitas em gotas e porcentagens."
                        </p>
                    </div>
                    <a
                        href="/projetos/novo"
                        class="inline-flex min-h-[44px] shrink-0 items-center justify-center gap-2 rounded-lg bg-accent px-4 py-2.5 text-sm font-medium text-white transition hover:bg-accent-hover"
                    >
                        icon(data: ICON_PLUS)
                        "Novo projeto"
                    </a>
                </div>

                if owned_count < 2 {
                    <div class="mt-4 flex flex-wrap items-center justify-between gap-3 rounded-lg border border-warning/35 bg-warning/5 px-4 py-3 text-sm text-warning">
                        <span>"Marque pelo menos 2 tintas na sua bancada para que os projetos já nasçam com receitas calculadas."</span>
                        <a href="/bancada" class="font-medium underline">"Ir para Minha Bancada"</a>
                    </div>
                }

                if let Some(err) = load_error {
                    <div role="alert" class="mt-4 flex items-center justify-between gap-3 rounded-lg border border-danger/30 bg-danger/5 px-4 py-3 text-sm text-danger">
                        <div class="flex items-center gap-2">
                            icon(data: ICON_ALERT)
                            <span>(err)</span>
                        </div>
                        <a href="/projetos" class="font-medium underline">"Recarregar"</a>
                    </div>
                }
            </section>

            if items.is_empty() {
                <section class="mt-6 rounded-xl border border-dashed border-rule bg-white p-10 text-center">
                    <div class="mx-auto flex h-12 w-12 items-center justify-center rounded-xl border border-rule bg-paper text-accent">
                        icon(data: ICON_IMAGE)
                    </div>
                    <h2 class="mt-4 font-editorial text-2xl text-ink">
                        "Crie seu primeiro projeto enviando uma foto"
                    </h2>
                    <p class="mx-auto mt-1.5 max-w-md text-sm text-muted">
                        "Suba uma imagem de pintura ou miniatura (JPG, PNG ou WebP até 10 MB) e extraímos automaticamente as cores essenciais em CIELAB."
                    </p>
                    <a
                        href="/projetos/novo"
                        class="mt-5 inline-flex min-h-[44px] items-center gap-2 rounded-lg bg-accent px-5 py-2.5 text-sm font-medium text-white transition hover:bg-accent-hover"
                    >
                        icon(data: ICON_UPLOAD)
                        "Novo projeto"
                    </a>
                </section>
            } else {
                <section class="mt-6 grid gap-4 sm:grid-cols-2 lg:grid-cols-3" aria-label="Lista de projetos">
                    for item in &items {
                        <article class="flex flex-col overflow-hidden rounded-xl border border-rule bg-white transition hover:border-ink/35">
                            <a href=(format!("/projetos/{}", item.project.id)) class="block">
                                <div class="aspect-[4/3] w-full overflow-hidden border-b border-rule bg-paper">
                                    <img
                                        src=(format!("/projetos/{}/imagem", item.project.id))
                                        alt=(format!("Referência do projeto {}", item.project.name))
                                        class="h-full w-full object-cover"
                                        loading="lazy"
                                    >
                                </div>
                            </a>
                            <div class="flex flex-1 flex-col justify-between p-4">
                                <div>
                                    <div class="flex items-center justify-between gap-2">
                                        <span class="rounded-full border border-rule bg-paper px-2.5 py-0.5 font-mono text-[10px] uppercase tracking-[0.12em] text-muted">
                                            (if item.project.kind == "miniatura" { "Miniatura" } else { "Pintura" })
                                        </span>
                                        <span class="font-mono text-[11px] text-muted">
                                            (item.color_count) " cores"
                                        </span>
                                    </div>
                                    <h2 class="mt-2 truncate font-editorial text-2xl leading-tight text-ink">
                                        <a href=(format!("/projetos/{}", item.project.id)) class="hover:text-accent">
                                            (item.project.name.as_str())
                                        </a>
                                    </h2>
                                    <div class="mt-3 flex flex-wrap gap-1.5" aria-label="Cores essenciais">
                                        for hex in &item.preview_hexes {
                                            <span
                                                class="h-5 w-5 rounded-md border border-ink/15"
                                                style=(format!("background-color: {hex}"))
                                                title=(hex.as_str())
                                            ></span>
                                        }
                                    </div>
                                </div>
                                <div class="mt-4 flex items-center justify-between border-t border-rule/70 pt-3">
                                    <a
                                        href=(format!("/projetos/{}", item.project.id))
                                        class="text-xs font-medium text-accent hover:underline"
                                    >
                                        "Abrir receitas →"
                                    </a>
                                    <form
                                        method="post"
                                        action=(format!("/projetos/{}/excluir", item.project.id))
                                        data-confirm=(format!("Excluir o projeto \"{}\"? Essa ação não pode ser desfeita.", item.project.name))
                                    >
                                        <button
                                            type="submit"
                                            class="inline-flex min-h-[34px] items-center gap-1 rounded-md px-2.5 py-1 text-xs text-muted transition hover:bg-danger/10 hover:text-danger"
                                            title="Excluir projeto"
                                        >
                                            icon(data: ICON_TRASH)
                                            "Excluir"
                                        </button>
                                    </form>
                                </div>
                            </div>
                        </article>
                    }
                </section>
            }
        )
    };
    render_html(cx, StatusCode::OK, page).await
}

async fn render_new_project_view(
    cx: &Cx,
    user_email: String,
    name_val: &str,
    kind_val: &str,
    error_msg: Option<&str>,
) -> Result<Response> {
    let status = if error_msg.is_some() {
        StatusCode::UNPROCESSABLE_ENTITY
    } else {
        StatusCode::OK
    };
    let is_miniatura = kind_val == "miniatura";

    let page = view! {
        shell(title: "Novo projeto", active: Some("projetos"), user_email: Some(user_email),
            <div class="mx-auto max-w-2xl">
                <a
                    href="/projetos"
                    class="inline-flex items-center gap-1.5 text-sm text-muted hover:text-ink"
                >
                    icon(data: ICON_ARROW_LEFT)
                    "Voltar para Projetos"
                </a>

                <section class="mt-3 rounded-xl border border-rule bg-white p-6 sm:p-8">
                    <p class="font-mono text-xs uppercase tracking-[0.16em] text-muted">
                        "Extração automática em CIELAB"
                    </p>
                    <h1 class="mt-1 font-editorial text-3xl text-ink">
                        "Novo projeto"
                    </h1>
                    <p class="mt-1.5 text-sm text-muted">
                        "Envie a imagem de referência (pintura ou miniatura) para extrair automaticamente de 4 a 8 cores essenciais."
                    </p>

                    if let Some(err) = error_msg {
                        <div role="alert" class="mt-4 flex items-start gap-2 rounded-lg border border-danger/30 bg-danger/5 px-4 py-3 text-sm text-danger">
                            <span class="mt-0.5 shrink-0">icon(data: ICON_ALERT)</span>
                            <span>(err)</span>
                        </div>
                    }

                    <form method="post" action="/projetos/novo" enctype="multipart/form-data" class="mt-5 space-y-5">
                        <div>
                            <label for="name" class="block text-sm font-medium text-ink">
                                "Nome do projeto"
                            </label>
                            <input
                                id="name"
                                name="name"
                                type="text"
                                required=(true)
                                minlength="2"
                                maxlength="100"
                                value=(name_val)
                                placeholder="Ex.: Cavaleiro medieval, Paisagem de outono..."
                                class="mt-1.5 block w-full min-h-[44px] rounded-lg border border-rule bg-paper px-3.5 py-2 text-sm text-ink focus:border-accent focus:outline-none"
                            >
                        </div>

                        <fieldset>
                            <legend class="block text-sm font-medium text-ink">"Categoria"</legend>
                            <div class="mt-2 grid grid-cols-2 gap-3">
                                <label class="flex min-h-[48px] cursor-pointer items-center gap-2.5 rounded-lg border border-rule bg-paper px-3.5 py-2.5 text-sm text-ink has-[:checked]:border-accent has-[:checked]:bg-accent/5">
                                    <input
                                        type="radio"
                                        name="kind"
                                        value="pintura"
                                        checked=(!is_miniatura)
                                        class="accent-accent"
                                    >
                                    <span>"Pintura / Tela"</span>
                                </label>
                                <label class="flex min-h-[48px] cursor-pointer items-center gap-2.5 rounded-lg border border-rule bg-paper px-3.5 py-2.5 text-sm text-ink has-[:checked]:border-accent has-[:checked]:bg-accent/5">
                                    <input
                                        type="radio"
                                        name="kind"
                                        value="miniatura"
                                        checked=(is_miniatura)
                                        class="accent-accent"
                                    >
                                    <span>"Miniatura / Boneco"</span>
                                </label>
                            </div>
                        </fieldset>

                        <div>
                            <label for="image" class="block text-sm font-medium text-ink">
                                "Imagem de referência"
                            </label>
                            <div class="mt-1.5 rounded-xl border border-dashed border-rule bg-paper p-5 text-center">
                                <input
                                    id="image"
                                    name="image"
                                    type="file"
                                    accept="image/jpeg,image/png,image/webp"
                                    required=(true)
                                    class="block w-full text-sm text-muted file:mr-4 file:rounded-lg file:border-0 file:bg-ink file:px-4 file:py-2 file:text-xs file:font-medium file:text-white hover:file:bg-ink/90"
                                >
                                <p class="mt-2 font-mono text-[11px] text-muted">
                                    "Formatos aceitos: JPG, PNG ou WebP · limite de 10 MB (redimensionada automaticamente para até 800px)"
                                </p>
                            </div>
                        </div>

                        <div class="flex flex-wrap items-center justify-end gap-3 pt-2">
                            <a
                                href="/projetos"
                                class="inline-flex min-h-[44px] items-center rounded-lg border border-rule bg-paper px-4 py-2 text-sm font-medium text-ink hover:bg-paper-2"
                            >
                                "Cancelar"
                            </a>
                            <button
                                type="submit"
                                class="inline-flex min-h-[44px] items-center gap-2 rounded-lg bg-accent px-5 py-2.5 text-sm font-medium text-white transition hover:bg-accent-hover"
                            >
                                icon(data: ICON_UPLOAD)
                                "Criar projeto e extrair cores"
                            </button>
                        </div>
                    </form>
                </section>
            </div>
        )
    };
    render_html(cx, status, page).await
}

#[route(GET "/projetos/novo")]
pub async fn projetos_new_get(cx: &Cx) -> Result<Response> {
    let user = match require_user(cx).await? {
        Ok(u) => u,
        Err(redirect) => return Ok(redirect),
    };
    render_new_project_view(cx, user.email, "", "pintura", None).await
}

#[route(POST "/projetos/novo", with(BodyLimit::max(12 * 1024 * 1024)))]
pub async fn projetos_new_post(cx: &Cx, mut multipart: Multipart) -> Result<Response> {
    let user = match require_user(cx).await? {
        Ok(u) => u,
        Err(redirect) => return Ok(redirect),
    };
    let db = context::<Database>(cx);
    let upload_dir = context::<UploadDir>(cx);

    let mut name = String::new();
    let mut kind = "pintura".to_string();
    let mut image_bytes: Vec<u8> = Vec::new();
    let mut too_large = false;

    loop {
        match multipart.next_field().await {
            Ok(Some(field)) => {
                let field_name = field.name().unwrap_or("").to_string();
                match field_name.as_str() {
                    "name" => {
                        if let Ok(val) = field.text().await {
                            name = val;
                        }
                    }
                    "kind" => {
                        if let Ok(val) = field.text().await {
                            kind = val;
                        }
                    }
                    "image" => match field.bytes().await {
                        Ok(bytes) => {
                            if bytes.len() > projects::MAX_IMAGE_BYTES {
                                too_large = true;
                            } else {
                                image_bytes = bytes.to_vec();
                            }
                        }
                        Err(_) => {
                            too_large = true;
                        }
                    },
                    _ => {}
                }
            }
            Ok(None) => break,
            Err(_) => {
                too_large = true;
                break;
            }
        }
    }

    if too_large {
        return render_new_project_view(
            cx,
            user.email,
            &name,
            &kind,
            Some("A imagem ultrapassa o limite de 10 MB."),
        )
        .await;
    }

    match projects::create_project(db, upload_dir, &user.id, &name, &kind, &image_bytes).await {
        Ok(detail) => see_other(format!("/projetos/{}", detail.project.id)).into_response(cx),
        Err(err) => render_new_project_view(cx, user.email, &name, &kind, Some(err.message())).await,
    }
}

#[route(GET "/projetos/{id}")]
pub async fn projeto_detail_get(cx: &Cx) -> Result<Response> {
    let user = match require_user(cx).await? {
        Ok(u) => u,
        Err(redirect) => return Ok(redirect),
    };
    let Some(project_id) = path_id(cx) else {
        return see_other("/projetos").into_response(cx);
    };

    let db = context::<Database>(cx);
    let query: ProjectDetailQuery = parse_query_params(cx).unwrap_or_default();
    let owned_paints = inventory::list_owned_paints(db, &user.id)
        .await
        .unwrap_or_default();
    let owned_count = owned_paints.len();
    let saved_palettes = library::list_saved_palettes(db, &user.id)
        .await
        .unwrap_or_default();
    let saved_mixes = library::list_saved_mixes(db, &user.id)
        .await
        .unwrap_or_default();

    let bench_client: Vec<BenchPaintClient> = owned_paints
        .iter()
        .map(|p| BenchPaintClient {
            id: p.id.clone(),
            code: p.code.clone(),
            name: p.name.clone(),
            hex: p.hex.clone(),
            strength: p.effective_strength(),
        })
        .collect();
    let bench_json = serde_json::to_string(&bench_client).unwrap_or_else(|_| "[]".to_string());

    let Some(detail) = projects::get_user_project(db, &user.id, &project_id).await? else {
        let not_found = view! {
            shell(title: "Projeto não encontrado", active: Some("projetos"), user_email: Some(user.email),
                <section class="rounded-xl border border-rule bg-white p-8 text-center">
                    <h1 class="font-editorial text-3xl text-ink">"Projeto não encontrado"</h1>
                    <p class="mt-2 text-sm text-muted">"Este projeto não existe ou pertence a outra conta."</p>
                    <a href="/projetos" class="mt-4 inline-flex min-h-[42px] items-center rounded-lg bg-accent px-4 py-2 text-sm font-medium text-white">
                        "Voltar para Projetos"
                    </a>
                </section>
            )
        };
        return render_html(cx, StatusCode::NOT_FOUND, not_found).await;
    };

    let notice_msg = match query.aviso.as_str() {
        "paleta_salva" => Some("Paleta salva na sua biblioteca. Você já pode aplicá-la em outros projetos."),
        "mistura_salva" => Some("Mistura salva na sua biblioteca para reutilizar em outros projetos."),
        "paleta_aplicada" => Some("Cores e receitas da paleta aplicadas neste projeto."),
        "mistura_aplicada" => Some("Mistura salva adicionada a este projeto."),
        _ => None,
    };

    let page = view! {
        shell(title: detail.project.name.as_str(), active: Some("projetos"), user_email: Some(user.email),
            <script type="application/json" id="bench-paints-data">(bench_json)</script>

            if let Some(msg) = notice_msg {
                <div class="mb-3 flex flex-wrap items-center justify-between gap-2 rounded-xl border border-success/35 bg-success/10 px-4 py-2.5 text-sm text-success">
                    <span class="inline-flex items-center gap-2 font-medium">
                        icon(data: ICON_CHECK)
                        (msg)
                    </span>
                    <a href="/paletas" class="text-xs font-medium underline">"Abrir biblioteca de Paletas"</a>
                </div>
            }

            <div class="flex flex-wrap items-center justify-between gap-3">
                <a href="/projetos" class="inline-flex items-center gap-1.5 text-sm text-muted hover:text-ink">
                    icon(data: ICON_ARROW_LEFT)
                    "Voltar para Projetos"
                </a>
                <div class="flex flex-wrap items-center gap-2">
                    <span class="rounded-full border border-rule bg-white px-3 py-1 font-mono text-[11px] uppercase tracking-[0.14em] text-muted">
                        (if detail.project.kind == "miniatura" { "Miniatura / Boneco" } else { "Pintura / Tela" })
                    </span>
                    if !detail.colors.is_empty() {
                        <details class="relative">
                            <summary class="inline-flex min-h-[34px] cursor-pointer list-none items-center gap-1.5 rounded-lg border border-accent/35 bg-accent/10 px-3 py-1 text-xs font-medium text-accent transition hover:bg-accent hover:text-white">
                                icon(data: ICON_BOOKMARK_PLUS)
                                "Salvar paleta"
                            </summary>
                            <div class="absolute right-0 z-20 mt-2 w-72 rounded-xl border border-rule bg-white p-3.5 shadow-lg">
                                <p class="text-xs font-medium text-ink">"Salvar todas as " (detail.colors.len()) " cores como paleta"</p>
                                <p class="mt-0.5 text-[11px] text-muted">"Depois você pode aplicar em qualquer outro projeto."</p>
                                <form method="post" action=(format!("/projetos/{}/salvar-paleta", detail.project.id)) class="mt-2.5 space-y-2">
                                    <input
                                        type="text"
                                        name="name"
                                        value=(detail.project.name.as_str())
                                        maxlength="80"
                                        required=(true)
                                        aria-label="Nome da paleta"
                                        placeholder="Ex.: Blood Angels Armadura"
                                        class="w-full min-h-[38px] rounded-lg border border-rule bg-paper px-3 py-1.5 text-xs text-ink focus:border-accent focus:bg-white focus:outline-none"
                                    >
                                    <button
                                        type="submit"
                                        class="inline-flex min-h-[36px] w-full items-center justify-center gap-1.5 rounded-lg bg-accent px-3 py-1.5 text-xs font-medium text-white transition hover:bg-accent-hover"
                                    >
                                        icon(data: ICON_SAVE)
                                        "Confirmar e salvar paleta"
                                    </button>
                                </form>
                            </div>
                        </details>
                    }
                    if owned_count >= 2 {
                        <form method="post" action=(format!("/projetos/{}/recalcular", detail.project.id))>
                            <button
                                type="submit"
                                class="inline-flex min-h-[34px] items-center gap-1.5 rounded-lg border border-rule bg-white px-3 py-1 text-xs font-medium text-ink transition hover:bg-paper-2"
                                title="Recalcular todas as receitas usando os potes atuais da Minha Bancada"
                            >
                                icon(data: ICON_REFRESH)
                                "Recalcular com minha bancada"
                            </button>
                        </form>
                    }
                </div>
            </div>

            <section class="mt-3 grid items-start gap-6 lg:grid-cols-12">
                <div class="lg:col-span-5 lg:sticky lg:top-20">
                    <div class="overflow-hidden rounded-xl border border-rule bg-white p-3.5" data-eyedropper=(true)>
                        <div class="mb-2.5 flex items-baseline justify-between gap-2 px-0.5">
                            <h1 class="truncate font-editorial text-2xl leading-tight text-ink">(detail.project.name.as_str())</h1>
                            <span class="shrink-0 font-mono text-xs text-muted">(detail.colors.len()) " cores"</span>
                        </div>

                        <div class="relative flex items-center justify-center overflow-hidden rounded-lg border border-rule/70 bg-paper">
                            <img
                                src=(format!("/projetos/{}/imagem", detail.project.id))
                                alt=(format!("Foto de referência de {}", detail.project.name))
                                class="block max-h-[44vh] w-auto max-w-full cursor-crosshair select-none object-contain"
                                data-eyedropper-img=(true)
                            >
                            <span
                                class="pointer-events-none hidden absolute h-5 w-5 -translate-x-1/2 -translate-y-1/2 rounded-full border-2 border-white shadow-[0_0_0_2px_rgba(31,36,48,0.85)]"
                                data-eyedropper-pin=(true)
                            ></span>
                        </div>

                        <div class="mt-3 rounded-lg border border-rule bg-paper p-3">
                            <div class="flex items-center justify-between gap-2">
                                <span class="inline-flex items-center gap-1.5 text-xs font-medium text-ink">
                                    icon(data: ICON_PIPETTE)
                                    "Conta-gotas na foto"
                                </span>
                                <span class="font-mono text-[11px] text-muted" data-eyedropper-hex-label=(true)>
                                    "#B84A27"
                                </span>
                            </div>
                            <form method="post" action=(format!("/projetos/{}/cores", detail.project.id)) class="mt-2.5 flex flex-wrap items-center gap-2">
                                <span
                                    class="h-10 w-10 shrink-0 rounded-lg border border-ink/20 bg-white shadow-inner"
                                    style="background-color: #B84A27"
                                    data-eyedropper-swatch=(true)
                                ></span>
                                <input
                                    type="color"
                                    value="#B84A27"
                                    aria-label="Ajustar cor manualmente"
                                    class="h-10 w-10 shrink-0 cursor-pointer rounded-lg border border-rule bg-white p-0.5"
                                    data-eyedropper-picker=(true)
                                >
                                <input type="hidden" name="target_hex" value="#B84A27" data-eyedropper-hex=(true)>
                                <input
                                    type="text"
                                    name="label"
                                    maxlength="60"
                                    placeholder="Nome (ex.: Capa, Pele)..."
                                    class="min-w-[120px] flex-1 min-h-[40px] rounded-lg border border-rule bg-white px-3 py-1.5 text-xs text-ink focus:border-accent focus:outline-none"
                                >
                                <button
                                    type="submit"
                                    class="inline-flex min-h-[40px] shrink-0 items-center gap-1.5 rounded-lg bg-accent px-3.5 py-1.5 text-xs font-medium text-white transition hover:bg-accent-hover"
                                    data-eyedropper-submit=(true)
                                >
                                    icon(data: ICON_PLUS)
                                    "Adicionar"
                                </button>
                            </form>
                        </div>
                    </div>
                </div>

                <div class="space-y-4 lg:col-span-7">
                    if !detail.colors.is_empty() {
                        <nav
                            aria-label="Atalho rápido das cores do projeto"
                            class="rounded-xl border border-rule bg-white p-3.5"
                        >
                            <div class="flex items-center justify-between gap-2">
                                <span class="font-mono text-[11px] uppercase tracking-[0.14em] text-muted">
                                    "Paleta do projeto · clique para ir direto à receita"
                                </span>
                            </div>
                            <div class="mt-2.5 flex flex-wrap gap-1.5">
                                for color in &detail.colors {
                                    <a
                                        href=(format!("#cor-{}", color.id))
                                        class="inline-flex min-h-[36px] items-center gap-2 rounded-lg border border-rule bg-paper px-2.5 py-1.5 text-xs text-ink transition hover:border-accent/60 hover:bg-white"
                                    >
                                        <span
                                            class="h-4 w-4 shrink-0 rounded border border-ink/15"
                                            style=(format!("background-color: {}", color.target_hex))
                                        ></span>
                                        <span class="max-w-[120px] truncate font-medium">(color.label.as_str())</span>
                                        if let Some(ref rec) = color.recipe {
                                            <span class="font-mono text-[11px] text-muted">
                                                (format!("{:.0}%", rec.match_score))
                                            </span>
                                        }
                                    </a>
                                }
                            </div>
                        </nav>
                    }

                    if !saved_palettes.is_empty() || !saved_mixes.is_empty() {
                        <details class="rounded-xl border border-rule bg-white p-3.5">
                            <summary class="flex cursor-pointer list-none items-center justify-between gap-2 text-xs font-medium text-ink">
                                <span class="inline-flex items-center gap-2">
                                    icon(data: ICON_BOOKMARK)
                                    "Aplicar paleta ou mistura salva"
                                </span>
                                <span class="font-mono text-[11px] text-muted">
                                    (saved_palettes.len()) " paletas · " (saved_mixes.len()) " misturas"
                                </span>
                            </summary>
                            <div class="mt-3 grid gap-3 border-t border-rule/70 pt-3 sm:grid-cols-2">
                                if !saved_palettes.is_empty() {
                                    <form method="post" action=(format!("/projetos/{}/aplicar-paleta", detail.project.id)) class="space-y-2">
                                        <label class="block font-mono text-[10px] uppercase tracking-[0.14em] text-muted">
                                            "Aplicar paleta inteira"
                                        </label>
                                        <div class="flex items-center gap-2">
                                            <select
                                                name="palette_id"
                                                class="min-h-[38px] min-w-0 flex-1 rounded-lg border border-rule bg-paper px-2.5 py-1.5 text-xs text-ink focus:border-accent focus:bg-white focus:outline-none"
                                            >
                                                for pal in &saved_palettes {
                                                    <option value=(pal.id.as_str())>
                                                        (pal.name.as_str()) " (" (pal.items.len()) " cores)"
                                                    </option>
                                                }
                                            </select>
                                            <button
                                                type="submit"
                                                class="inline-flex min-h-[38px] shrink-0 items-center gap-1 rounded-lg bg-accent px-3 py-1.5 text-xs font-medium text-white transition hover:bg-accent-hover"
                                            >
                                                icon(data: ICON_PLUS)
                                                "Aplicar"
                                            </button>
                                        </div>
                                    </form>
                                }
                                if !saved_mixes.is_empty() {
                                    <form method="post" action=(format!("/projetos/{}/aplicar-mistura", detail.project.id)) class="space-y-2">
                                        <label class="block font-mono text-[10px] uppercase tracking-[0.14em] text-muted">
                                            "Adicionar mistura individual"
                                        </label>
                                        <div class="flex items-center gap-2">
                                            <select
                                                name="mix_id"
                                                class="min-h-[38px] min-w-0 flex-1 rounded-lg border border-rule bg-paper px-2.5 py-1.5 text-xs text-ink focus:border-accent focus:bg-white focus:outline-none"
                                            >
                                                for mix in &saved_mixes {
                                                    <option value=(mix.id.as_str())>
                                                        (mix.name.as_str()) " (" (mix.target_hex.as_str()) ")"
                                                    </option>
                                                }
                                            </select>
                                            <button
                                                type="submit"
                                                class="inline-flex min-h-[38px] shrink-0 items-center gap-1 rounded-lg border border-rule bg-paper px-3 py-1.5 text-xs font-medium text-ink transition hover:bg-paper-2"
                                            >
                                                icon(data: ICON_PLUS)
                                                "Adicionar"
                                            </button>
                                        </div>
                                    </form>
                                }
                            </div>
                        </details>
                    }

                    if owned_count < 2 {
                        <div class="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-warning/35 bg-warning/5 p-4 text-sm text-warning">
                            <span>"Sua bancada tem menos de 2 tintas. Marque seus potes Acrilex para ver as receitas em gotas e %."</span>
                            <a href="/bancada" class="font-medium underline">"Montar Minha Bancada"</a>
                        </div>
                    }

                    if detail.colors.is_empty() {
                        <section class="rounded-xl border border-dashed border-rule bg-white p-8 text-center">
                            <p class="font-editorial text-2xl text-ink">"Nenhuma cor no caderno"</p>
                            <p class="mt-1.5 text-sm text-muted">
                                "Toque em qualquer ponto da imagem ao lado com o conta-gotas para adicionar cores e gerar receitas."
                            </p>
                        </section>
                    }

                    for color in &detail.colors {
                        <article
                            id=(format!("cor-{}", color.id))
                            class="scroll-mt-24 rounded-xl border border-rule bg-white p-4 sm:p-5"
                            data-plate-card=(true)
                            data-project-id=(detail.project.id.as_str())
                            data-color-id=(color.id.as_str())
                            data-target-hex=(color.target_hex.as_str())
                            data-initial-ingredients=(color.recipe.as_ref().map(|r| serde_json::to_string(&r.ingredients).unwrap_or_else(|_| "[]".to_string())).unwrap_or_else(|| "[]".to_string()))
                        >
                            <div class="flex flex-wrap items-start justify-between gap-3">
                                <div class="flex min-w-0 flex-1 items-center gap-3">
                                    <div class="flex shrink-0 overflow-hidden rounded-lg border border-ink/15">
                                        <span
                                            class="h-12 w-12"
                                            style=(format!("background-color: {}", color.target_hex))
                                            title=(format!("Cor alvo {}", color.target_hex))
                                        ></span>
                                        if let Some(ref rec) = color.recipe {
                                            <span
                                                class="h-12 w-12 border-l border-white/40"
                                                style=(format!("background-color: {}", rec.mixed_hex))
                                                title=(format!("Mistura {}", rec.mixed_hex))
                                                data-mixed-swatch=(true)
                                            ></span>
                                        }
                                    </div>
                                    <div class="min-w-0 flex-1">
                                        <form
                                            method="post"
                                            action=(format!("/projetos/{}/cores/{}/renomear", detail.project.id, color.id))
                                            class="flex items-center gap-1.5"
                                            data-rename-form=(true)
                                        >
                                            <input
                                                type="text"
                                                name="label"
                                                value=(color.label.as_str())
                                                data-initial-label=(color.label.as_str())
                                                maxlength="60"
                                                aria-label="Nome da cor (clique para renomear)"
                                                title="Clique para editar o nome da cor"
                                                class="w-full max-w-[230px] rounded-md border border-transparent bg-transparent px-1.5 py-0.5 font-sans text-base font-semibold text-ink transition hover:border-rule hover:bg-paper/60 focus:border-accent focus:bg-paper focus:outline-none"
                                            >
                                            <button
                                                type="submit"
                                                class="hidden rounded-md border border-accent/40 bg-accent/10 px-2.5 py-1 text-[11px] font-medium text-accent transition hover:bg-accent hover:text-white"
                                                title="Salvar nome da cor"
                                                data-rename-submit=(true)
                                            >
                                                "Salvar"
                                            </button>
                                        </form>
                                        <p class="mt-0.5 px-1.5 font-mono text-xs text-muted">
                                            "Alvo " (color.target_hex.as_str())
                                            if let Some(ref rec) = color.recipe {
                                                " · Mistura " <span data-mixed-hex=(true)>(rec.mixed_hex.as_str())</span>
                                            }
                                        </p>
                                    </div>
                                </div>

                                <div class="flex items-center gap-2">
                                    if let Some(ref rec) = color.recipe {
                                        <div class="text-right">
                                            <span
                                                data-match-badge=(true)
                                                class=(if rec.match_score >= 85.0 {
                                                    "inline-block rounded-full bg-success/10 px-2.5 py-1 font-mono text-xs font-medium text-success"
                                                } else if rec.match_score >= 70.0 {
                                                    "inline-block rounded-full bg-warning/10 px-2.5 py-1 font-mono text-xs font-medium text-warning"
                                                } else {
                                                    "inline-block rounded-full bg-danger/10 px-2.5 py-1 font-mono text-xs font-medium text-danger"
                                                })
                                            >
                                                (format!("{:.0}% fidelidade", rec.match_score))
                                            </span>
                                            <span class="mt-0.5 block font-mono text-[11px] text-muted" data-total-drops=(true)>
                                                "Lote de " (color.total_drops) " gotas"
                                            </span>
                                        </div>
                                    }
                                    <form
                                        method="post"
                                        action=(format!("/projetos/{}/cores/{}/salvar-mistura", detail.project.id, color.id))
                                    >
                                        <button
                                            type="submit"
                                            class="flex h-9 w-9 items-center justify-center rounded-lg border border-rule bg-paper text-muted transition hover:border-accent/40 hover:bg-accent/10 hover:text-accent"
                                            title="Salvar esta mistura na biblioteca para reutilizar em outros projetos"
                                            aria-label=(format!("Salvar mistura {}", color.label))
                                        >
                                            icon(data: ICON_BOOKMARK_PLUS)
                                        </button>
                                    </form>
                                    <form
                                        method="post"
                                        action=(format!("/projetos/{}/cores/{}/excluir", detail.project.id, color.id))
                                        data-confirm=(format!("Remover a cor \"{}\" deste projeto?", color.label))
                                    >
                                        <button
                                            type="submit"
                                            class="flex h-9 w-9 items-center justify-center rounded-lg border border-rule bg-paper text-muted transition hover:border-danger/40 hover:bg-danger/10 hover:text-danger"
                                            title="Remover cor do projeto"
                                            aria-label=(format!("Remover cor {}", color.label))
                                        >
                                            icon(data: ICON_TRASH)
                                        </button>
                                    </form>
                                </div>
                            </div>

                            if let Some(ref rec) = color.recipe {
                                <div class="mt-4 rounded-xl border border-rule bg-paper p-3.5 sm:p-4">
                                    <div class="flex flex-wrap items-center justify-between gap-2">
                                        <span class="font-mono text-[11px] uppercase tracking-[0.14em] text-muted">
                                            "Prato de mistura"
                                        </span>
                                        <div class="flex items-center gap-1" role="group" aria-label="Tamanho do lote em gotas">
                                            for batch in [10_u32, 20, 40] {
                                                <button
                                                    type="button"
                                                    data-batch-drops=(batch.to_string())
                                                    class=(if color.total_drops == batch {
                                                        "min-h-[34px] rounded-md border border-ink bg-ink px-2.5 py-1 font-mono text-[11px] font-medium text-white"
                                                    } else {
                                                        "min-h-[34px] rounded-md border border-rule bg-white px-2.5 py-1 font-mono text-[11px] text-muted transition hover:bg-paper-2 hover:text-ink"
                                                    })
                                                >
                                                    (batch) " gotas"
                                                </button>
                                            }
                                        </div>
                                    </div>

                                    <div class="mt-3.5 flex items-center gap-4">
                                        <div class="flex h-20 w-20 shrink-0 items-center justify-center rounded-full border-2 border-rule bg-white p-2 shadow-inner">
                                            <div
                                                class="h-full w-full rounded-full border border-ink/15 transition-colors duration-150"
                                                style=(format!("background-color: {}", rec.mixed_hex))
                                                data-plate-pool=(true)
                                                title="Prévia da mistura no prato"
                                            ></div>
                                        </div>
                                        <div class="min-w-0 flex-1 space-y-2">
                                            <div
                                                class="flex h-3.5 w-full overflow-hidden rounded-full border border-ink/15 bg-white"
                                                data-plate-bar=(true)
                                                aria-label="Proporção visual das tintas na mistura"
                                            >
                                                for ing in &rec.ingredients {
                                                    <span
                                                        style=(format!("width: {}%; background-color: {}", ing.percentage, ing.hex))
                                                        title=(format!("#{} {} — {}%", ing.code, ing.name, ing.percentage))
                                                    ></span>
                                                }
                                            </div>
                                            <div class="flex flex-wrap gap-x-3 gap-y-1 text-[11px] text-muted" data-plate-legend=(true)>
                                                for ing in &rec.ingredients {
                                                    <span class="inline-flex items-center gap-1.5 font-mono">
                                                        <span class="h-2.5 w-2.5 rounded-full border border-ink/20" style=(format!("background-color: {}", ing.hex))></span>
                                                        "#" (ing.code.as_str()) " · " (ing.percentage) "%"
                                                    </span>
                                                }
                                            </div>
                                        </div>
                                    </div>

                                    <ul class="mt-4 space-y-2 border-t border-rule/70 pt-3" data-plate-ingredients=(true)>
                                        for ing in &rec.ingredients {
                                            <li class="flex items-center justify-between gap-3 text-sm">
                                                <div class="flex min-w-0 items-center gap-2.5">
                                                    <span
                                                        class="h-4 w-4 shrink-0 rounded border border-ink/15"
                                                        style=(format!("background-color: {}", ing.hex))
                                                    ></span>
                                                    <span class="font-mono text-xs text-muted">"#" (ing.code.as_str())</span>
                                                    <span class="truncate font-medium text-ink">(ing.name.as_str())</span>
                                                </div>
                                                <div class="shrink-0 font-mono text-xs text-ink">
                                                    <span class="font-semibold">(ing.drops) (if ing.drops == 1 { " gota" } else { " gotas" })</span>
                                                    <span class="ml-2 text-muted">"(" (ing.percentage) "%)"</span>
                                                </div>
                                            </li>
                                        }
                                    </ul>

                                    <div class="mt-3.5 flex flex-wrap items-center justify-between gap-2.5 border-t border-rule/70 pt-3">
                                        <div class="flex min-w-0 flex-1 items-center gap-1.5">
                                            <select
                                                aria-label="Adicionar tinta da bancada ao prato"
                                                class="min-h-[40px] min-w-0 max-w-[230px] flex-1 rounded-lg border border-rule bg-white px-2.5 py-1.5 text-xs text-ink focus:border-accent focus:outline-none"
                                                data-plate-add-select=(true)
                                            >
                                                <option value="">"+ Testar outra tinta da bancada..."</option>
                                                for bp in &owned_paints {
                                                    <option value=(bp.id.as_str())>
                                                        "#" (bp.code.as_str()) " " (bp.name.as_str())
                                                    </option>
                                                }
                                            </select>
                                            <button
                                                type="button"
                                                class="min-h-[40px] shrink-0 rounded-lg border border-rule bg-white px-3 py-1.5 text-xs font-medium text-ink transition hover:bg-paper-2"
                                                data-plate-add-btn=(true)
                                            >
                                                "+1 gota"
                                            </button>
                                        </div>

                                        <div class="flex items-center gap-2.5">
                                            <span class="text-xs text-muted" data-plate-status=(true)></span>
                                            <button
                                                type="button"
                                                disabled=(true)
                                                class="inline-flex min-h-[40px] items-center gap-1.5 rounded-lg border border-rule bg-white px-3.5 py-1.5 text-xs font-medium text-muted transition disabled:cursor-default disabled:opacity-60"
                                                data-plate-save=(true)
                                            >
                                                icon(data: ICON_SAVE)
                                                "Salvar receita"
                                            </button>
                                        </div>
                                    </div>
                                </div>

                                if let Some(ref hint) = rec.missing_hint {
                                    <p class="mt-3 rounded-lg border border-warning/30 bg-warning/5 px-3 py-2 text-xs text-warning">
                                        (hint.as_str())
                                    </p>
                                }
                            } else {
                                <p class="mt-3 border-t border-rule/70 pt-3 text-xs text-muted">
                                    "Sem receita calculada ainda. Marque pelo menos 2 tintas na sua bancada e clique em Recalcular."
                                </p>
                            }
                        </article>
                    }
                </div>
            </section>
        )
    };
    render_html(cx, StatusCode::OK, page).await
}

#[route(POST "/projetos/{id}/cores")]
pub async fn projeto_add_color_post(
    cx: &Cx,
    Form(form): Form<AddColorForm>,
) -> Result<Response> {
    let user = match require_user(cx).await? {
        Ok(u) => u,
        Err(redirect) => return Ok(redirect),
    };
    let Some(project_id) = path_id(cx) else {
        return see_other("/projetos").into_response(cx);
    };
    let db = context::<Database>(cx);
    let drops = form.total_drops.unwrap_or(projects::DEFAULT_TOTAL_DROPS);
    let _ = projects::add_project_color(
        db,
        &user.id,
        &project_id,
        &form.label,
        &form.target_hex,
        drops,
    )
    .await?;
    see_other(format!("/projetos/{project_id}")).into_response(cx)
}

#[route(POST "/projetos/{id}/cores/{color_id}/renomear")]
pub async fn projeto_rename_color_post(
    cx: &Cx,
    Form(form): Form<RenameColorForm>,
) -> Result<Response> {
    let user = match require_user(cx).await? {
        Ok(u) => u,
        Err(redirect) => return Ok(redirect),
    };
    let (Some(project_id), Some(color_id)) = (path_param(cx, "id"), path_param(cx, "color_id"))
    else {
        return see_other("/projetos").into_response(cx);
    };
    let db = context::<Database>(cx);
    let _ = projects::rename_project_color(db, &user.id, &project_id, &color_id, &form.label).await;
    see_other(format!("/projetos/{project_id}")).into_response(cx)
}

#[route(POST "/projetos/{id}/cores/{color_id}/excluir")]
pub async fn projeto_delete_color_post(cx: &Cx) -> Result<Response> {
    let user = match require_user(cx).await? {
        Ok(u) => u,
        Err(redirect) => return Ok(redirect),
    };
    let (Some(project_id), Some(color_id)) = (path_param(cx, "id"), path_param(cx, "color_id"))
    else {
        return see_other("/projetos").into_response(cx);
    };
    let db = context::<Database>(cx);
    let _ = projects::delete_project_color(db, &user.id, &project_id, &color_id).await;
    see_other(format!("/projetos/{project_id}")).into_response(cx)
}

#[route(POST "/projetos/{id}/recalcular")]
pub async fn projeto_recalculate_post(cx: &Cx) -> Result<Response> {
    let user = match require_user(cx).await? {
        Ok(u) => u,
        Err(redirect) => return Ok(redirect),
    };
    let Some(project_id) = path_id(cx) else {
        return see_other("/projetos").into_response(cx);
    };
    let db = context::<Database>(cx);
    let _ = projects::recalculate_project_recipes(db, &user.id, &project_id).await;
    see_other(format!("/projetos/{project_id}")).into_response(cx)
}

#[route(POST "/projetos/{id}/cores/{color_id}/lote")]
pub async fn projeto_color_batch_post(
    cx: &Cx,
    Json(payload): Json<BatchDropsPayload>,
) -> Result<Response> {
    let user = match require_user(cx).await? {
        Ok(u) => u,
        Err(_) => return (StatusCode::UNAUTHORIZED, r#"{"error":"unauthorized"}"#).into_response(cx),
    };
    let (Some(project_id), Some(color_id)) = (path_param(cx, "id"), path_param(cx, "color_id"))
    else {
        return (StatusCode::BAD_REQUEST, r#"{"error":"invalid_path"}"#).into_response(cx);
    };
    let db = context::<Database>(cx);
    match projects::recalculate_color_batch(
        db,
        &user.id,
        &project_id,
        &color_id,
        payload.total_drops,
    )
    .await?
    {
        Some(recipe) => {
            let body = serde_json::to_string(&recipe).unwrap_or_else(|_| "{}".to_string());
            let mut resp = body.into_response(cx)?;
            resp.headers_mut().insert(
                header::CONTENT_TYPE,
                HeaderValue::from_static("application/json; charset=utf-8"),
            );
            Ok(resp)
        }
        None => (StatusCode::NOT_FOUND, r#"{"error":"not_found"}"#).into_response(cx),
    }
}

#[route(POST "/projetos/{id}/cores/{color_id}/receita")]
pub async fn projeto_color_recipe_post(
    cx: &Cx,
    Json(payload): Json<CustomRecipePayload>,
) -> Result<Response> {
    let user = match require_user(cx).await? {
        Ok(u) => u,
        Err(_) => return (StatusCode::UNAUTHORIZED, r#"{"error":"unauthorized"}"#).into_response(cx),
    };
    let (Some(project_id), Some(color_id)) = (path_param(cx, "id"), path_param(cx, "color_id"))
    else {
        return (StatusCode::BAD_REQUEST, r#"{"error":"invalid_path"}"#).into_response(cx);
    };
    let db = context::<Database>(cx);
    let pairs: Vec<(String, u32)> = payload
        .items
        .into_iter()
        .map(|i| (i.paint_id, i.drops))
        .collect();
    match projects::save_custom_color_recipe(db, &user.id, &project_id, &color_id, &pairs).await? {
        Some(recipe) => {
            let body = serde_json::to_string(&recipe).unwrap_or_else(|_| "{}".to_string());
            let mut resp = body.into_response(cx)?;
            resp.headers_mut().insert(
                header::CONTENT_TYPE,
                HeaderValue::from_static("application/json; charset=utf-8"),
            );
            Ok(resp)
        }
        None => (StatusCode::UNPROCESSABLE_ENTITY, r#"{"error":"invalid_recipe"}"#).into_response(cx),
    }
}

#[route(GET "/projetos/{id}/imagem")]
pub async fn projeto_image_get(cx: &Cx) -> Result<Response> {
    let user = match require_user(cx).await? {
        Ok(u) => u,
        Err(redirect) => return Ok(redirect),
    };
    let Some(project_id) = path_id(cx) else {
        return (StatusCode::NOT_FOUND, "Não encontrada").into_response(cx);
    };
    let db = context::<Database>(cx);
    let upload_dir = context::<UploadDir>(cx);

    let Some(path) =
        projects::get_user_project_image_path(db, upload_dir, &user.id, &project_id).await?
    else {
        return (StatusCode::NOT_FOUND, "Não encontrada").into_response(cx);
    };

    let Ok(bytes) = tokio::fs::read(&path).await else {
        return (StatusCode::NOT_FOUND, "Arquivo ausente").into_response(cx);
    };

    let mut resp = bytes.into_response(cx)?;
    resp.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("image/png"),
    );
    resp.headers_mut().insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("private, max-age=3600"),
    );
    Ok(resp)
}

#[route(POST "/projetos/{id}/excluir")]
pub async fn projeto_delete_post(cx: &Cx) -> Result<Response> {
    let user = match require_user(cx).await? {
        Ok(u) => u,
        Err(redirect) => return Ok(redirect),
    };
    if let Some(project_id) = path_id(cx) {
        let db = context::<Database>(cx);
        let upload_dir = context::<UploadDir>(cx);
        let _ = projects::delete_user_project(db, upload_dir, &user.id, &project_id).await;
    }
    see_other("/projetos").into_response(cx)
}


#[derive(Deserialize, Default)]
pub struct ProjectDetailQuery {
    #[serde(default)]
    aviso: String,
}

#[derive(Deserialize, Default)]
pub struct PaletasQuery {
    #[serde(default)]
    aviso: String,
}

#[derive(Deserialize)]
pub struct SavePaletteForm {
    #[serde(default)]
    name: String,
}

#[derive(Deserialize)]
pub struct ApplyPaletteForm {
    palette_id: String,
}

#[derive(Deserialize)]
pub struct ApplyMixForm {
    mix_id: String,
}

#[derive(Deserialize)]
pub struct ApplyToProjectForm {
    project_id: String,
}

#[route(POST "/projetos/{id}/salvar-paleta")]
pub async fn projeto_save_palette_post(
    cx: &Cx,
    Form(form): Form<SavePaletteForm>,
) -> Result<Response> {
    let user = match require_user(cx).await? {
        Ok(u) => u,
        Err(redirect) => return Ok(redirect),
    };
    let Some(project_id) = path_id(cx) else {
        return see_other("/projetos").into_response(cx);
    };
    let db = context::<Database>(cx);
    let custom = if form.name.trim().is_empty() {
        None
    } else {
        Some(form.name.as_str())
    };
    let saved = library::save_palette_from_project(db, &user.id, &project_id, custom).await?;
    let dest = if saved.is_some() {
        format!("/projetos/{project_id}?aviso=paleta_salva")
    } else {
        format!("/projetos/{project_id}")
    };
    see_other(dest).into_response(cx)
}

#[route(POST "/projetos/{id}/cores/{color_id}/salvar-mistura")]
pub async fn projeto_color_save_mix_post(cx: &Cx) -> Result<Response> {
    let user = match require_user(cx).await? {
        Ok(u) => u,
        Err(redirect) => return Ok(redirect),
    };
    let (Some(project_id), Some(color_id)) = (path_param(cx, "id"), path_param(cx, "color_id"))
    else {
        return see_other("/projetos").into_response(cx);
    };
    let db = context::<Database>(cx);
    let saved = library::save_mix_from_project_color(db, &user.id, &project_id, &color_id, None)
        .await?;
    let dest = if saved.is_some() {
        format!("/projetos/{project_id}?aviso=mistura_salva#cor-{color_id}")
    } else {
        format!("/projetos/{project_id}")
    };
    see_other(dest).into_response(cx)
}

#[route(POST "/projetos/{id}/aplicar-paleta")]
pub async fn projeto_apply_palette_post(
    cx: &Cx,
    Form(form): Form<ApplyPaletteForm>,
) -> Result<Response> {
    let user = match require_user(cx).await? {
        Ok(u) => u,
        Err(redirect) => return Ok(redirect),
    };
    let Some(project_id) = path_id(cx) else {
        return see_other("/projetos").into_response(cx);
    };
    let db = context::<Database>(cx);
    let added =
        library::apply_palette_to_project(db, &user.id, &project_id, &form.palette_id).await?;
    let dest = if added > 0 {
        format!("/projetos/{project_id}?aviso=paleta_aplicada")
    } else {
        format!("/projetos/{project_id}")
    };
    see_other(dest).into_response(cx)
}

#[route(POST "/projetos/{id}/aplicar-mistura")]
pub async fn projeto_apply_mix_post(
    cx: &Cx,
    Form(form): Form<ApplyMixForm>,
) -> Result<Response> {
    let user = match require_user(cx).await? {
        Ok(u) => u,
        Err(redirect) => return Ok(redirect),
    };
    let Some(project_id) = path_id(cx) else {
        return see_other("/projetos").into_response(cx);
    };
    let db = context::<Database>(cx);
    let added = library::apply_mix_to_project(db, &user.id, &project_id, &form.mix_id).await?;
    let dest = if let Some(color) = added {
        format!("/projetos/{project_id}?aviso=mistura_aplicada#cor-{}", color.id)
    } else {
        format!("/projetos/{project_id}")
    };
    see_other(dest).into_response(cx)
}

#[route(GET "/paletas")]
pub async fn paletas_get(cx: &Cx) -> Result<Response> {
    let user = match require_user(cx).await? {
        Ok(u) => u,
        Err(redirect) => return Ok(redirect),
    };
    let db = context::<Database>(cx);
    let query: PaletasQuery = parse_query_params(cx).unwrap_or_default();
    let palettes = library::list_saved_palettes(db, &user.id).await?;
    let mixes = library::list_saved_mixes(db, &user.id).await?;
    let user_projects = projects::list_user_projects(db, &user.id).await?;

    let notice_msg = match query.aviso.as_str() {
        "paleta_removida" => Some("Paleta removida da biblioteca."),
        "mistura_removida" => Some("Mistura removida da biblioteca."),
        _ => None,
    };

    let page = view! {
        shell(title: "Paletas e Misturas Salvas", active: Some("paletas"), user_email: Some(user.email),
            <section class="flex flex-wrap items-end justify-between gap-4">
                <div>
                    <p class="font-mono text-[11px] uppercase tracking-[0.16em] text-muted">"Biblioteca pessoal"</p>
                    <h1 class="mt-1 font-editorial text-4xl leading-none text-ink">"Paletas & Misturas Salvas"</h1>
                    <p class="mt-2 max-w-2xl text-sm text-muted">
                        "Reutilize receitas já testadas na bancada em novos projetos sem recalcular do zero."
                    </p>
                </div>
                <div class="flex items-center gap-2 font-mono text-xs text-muted">
                    <span class="rounded-full border border-rule bg-white px-3 py-1.5">
                        (palettes.len()) " paletas"
                    </span>
                    <span class="rounded-full border border-rule bg-white px-3 py-1.5">
                        (mixes.len()) " misturas"
                    </span>
                </div>
            </section>

            if let Some(msg) = notice_msg {
                <div class="mt-4 flex items-center gap-2 rounded-xl border border-success/35 bg-success/10 px-4 py-2.5 text-sm text-success">
                    icon(data: ICON_CHECK)
                    (msg)
                </div>
            }

            <section class="mt-7">
                <div class="flex items-baseline justify-between gap-2">
                    <h2 class="font-editorial text-2xl text-ink">"Paletas salvas"</h2>
                    <span class="font-mono text-xs text-muted">"Conjuntos completos de cores"</span>
                </div>

                if palettes.is_empty() {
                    <div class="mt-3 rounded-xl border border-dashed border-rule bg-white p-6 text-center">
                        <p class="text-sm font-medium text-ink">"Nenhuma paleta salva ainda"</p>
                        <p class="mt-1 text-xs text-muted">
                            "Abra um projeto e clique em " <strong>"Salvar paleta"</strong> " no topo para guardar todas as cores e receitas juntas."
                        </p>
                        <a href="/projetos" class="mt-3 inline-flex min-h-[38px] items-center rounded-lg border border-rule bg-paper px-3.5 py-1.5 text-xs font-medium text-ink transition hover:bg-paper-2">
                            "Ir para Projetos"
                        </a>
                    </div>
                } else {
                    <div class="mt-3 grid gap-4 md:grid-cols-2">
                        for pal in &palettes {
                            <article class="flex flex-col justify-between rounded-xl border border-rule bg-white p-4">
                                <div>
                                    <div class="flex items-start justify-between gap-3">
                                        <div class="min-w-0">
                                            <h3 class="truncate font-sans text-base font-semibold text-ink">(pal.name.as_str())</h3>
                                            <p class="mt-0.5 font-mono text-xs text-muted">(pal.items.len()) " cores com receita pronta"</p>
                                        </div>
                                        <form
                                            method="post"
                                            action=(format!("/paletas/{}/excluir", pal.id))
                                            data-confirm=(format!("Remover a paleta \"{}\" da sua biblioteca?", pal.name))
                                        >
                                            <button
                                                type="submit"
                                                class="flex h-9 w-9 items-center justify-center rounded-lg border border-rule bg-paper text-muted transition hover:border-danger/40 hover:bg-danger/10 hover:text-danger"
                                                title="Remover paleta salva"
                                                aria-label=(format!("Remover paleta {}", pal.name))
                                            >
                                                icon(data: ICON_TRASH)
                                            </button>
                                        </form>
                                    </div>

                                    <div class="mt-3 flex flex-wrap gap-1.5">
                                        for item in &pal.items {
                                            <span class="inline-flex items-center gap-1.5 rounded-lg border border-rule bg-paper px-2 py-1 text-xs text-ink">
                                                <span
                                                    class="h-3.5 w-3.5 shrink-0 rounded border border-ink/15"
                                                    style=(format!("background-color: {}", item.target_hex))
                                                ></span>
                                                <span class="max-w-[140px] truncate">(item.label.as_str())</span>
                                            </span>
                                        }
                                    </div>
                                </div>

                                if !user_projects.is_empty() {
                                    <form method="post" action=(format!("/paletas/{}/aplicar", pal.id)) class="mt-4 flex flex-wrap items-center gap-2 border-t border-rule/70 pt-3">
                                        <select
                                            name="project_id"
                                            aria-label="Escolher projeto para aplicar paleta"
                                            class="min-h-[38px] min-w-0 flex-1 rounded-lg border border-rule bg-paper px-2.5 py-1.5 text-xs text-ink focus:border-accent focus:bg-white focus:outline-none"
                                        >
                                            for proj in &user_projects {
                                                <option value=(proj.project.id.as_str())>(proj.project.name.as_str())</option>
                                            }
                                        </select>
                                        <button
                                            type="submit"
                                            class="inline-flex min-h-[38px] shrink-0 items-center gap-1.5 rounded-lg bg-accent px-3 py-1.5 text-xs font-medium text-white transition hover:bg-accent-hover"
                                        >
                                            icon(data: ICON_PLUS)
                                            "Aplicar no projeto"
                                        </button>
                                    </form>
                                }
                            </article>
                        }
                    </div>
                }
            </section>

            <section class="mt-8">
                <div class="flex items-baseline justify-between gap-2">
                    <h2 class="font-editorial text-2xl text-ink">"Misturas individuais salvas"</h2>
                    <span class="font-mono text-xs text-muted">"Receitas prontas em gotas"</span>
                </div>

                if mixes.is_empty() {
                    <div class="mt-3 rounded-xl border border-dashed border-rule bg-white p-6 text-center">
                        <p class="text-sm font-medium text-ink">"Nenhuma mistura individual salva ainda"</p>
                        <p class="mt-1 text-xs text-muted">
                            "Em qualquer cartão de cor de um projeto, clique no botão de marcador (salvar mistura) para guardar aquela receita exata."
                        </p>
                    </div>
                } else {
                    <div class="mt-3 grid gap-4 md:grid-cols-2">
                        for mix in &mixes {
                            <article class="flex flex-col justify-between rounded-xl border border-rule bg-white p-4">
                                <div>
                                    <div class="flex items-start justify-between gap-3">
                                        <div class="flex min-w-0 items-center gap-3">
                                            <div class="flex shrink-0 overflow-hidden rounded-lg border border-ink/15">
                                                <span
                                                    class="h-11 w-11"
                                                    style=(format!("background-color: {}", mix.target_hex))
                                                    title=(format!("Alvo {}", mix.target_hex))
                                                ></span>
                                                if let Some(ref rec) = mix.recipe {
                                                    <span
                                                        class="h-11 w-11 border-l border-white/40"
                                                        style=(format!("background-color: {}", rec.mixed_hex))
                                                        title=(format!("Mistura {}", rec.mixed_hex))
                                                    ></span>
                                                }
                                            </div>
                                            <div class="min-w-0">
                                                <h3 class="truncate font-sans text-base font-semibold text-ink">(mix.name.as_str())</h3>
                                                <p class="mt-0.5 font-mono text-xs text-muted">
                                                    (mix.target_hex.as_str())
                                                    " · " (mix.total_drops) " gotas"
                                                    if let Some(ref rec) = mix.recipe {
                                                        " · " (format!("{:.0}%", rec.match_score))
                                                    }
                                                </p>
                                            </div>
                                        </div>

                                        <form
                                            method="post"
                                            action=(format!("/misturas/{}/excluir", mix.id))
                                            data-confirm=(format!("Remover a mistura \"{}\" da sua biblioteca?", mix.name))
                                        >
                                            <button
                                                type="submit"
                                                class="flex h-9 w-9 items-center justify-center rounded-lg border border-rule bg-paper text-muted transition hover:border-danger/40 hover:bg-danger/10 hover:text-danger"
                                                title="Remover mistura salva"
                                                aria-label=(format!("Remover mistura {}", mix.name))
                                            >
                                                icon(data: ICON_TRASH)
                                            </button>
                                        </form>
                                    </div>

                                    if let Some(ref rec) = mix.recipe {
                                        <div class="mt-3 flex flex-wrap gap-1.5">
                                            for ing in &rec.ingredients {
                                                <span class="inline-flex items-center gap-1.5 rounded-md border border-rule bg-paper px-2 py-1 font-mono text-[11px] text-ink">
                                                    <span
                                                        class="h-3 w-3 shrink-0 rounded-full border border-ink/15"
                                                        style=(format!("background-color: {}", ing.hex))
                                                    ></span>
                                                    (ing.drops) "x #" (ing.code.as_str()) " " (ing.name.as_str()) " (" (ing.percentage) "%)"
                                                </span>
                                            }
                                        </div>
                                    }
                                </div>

                                if !user_projects.is_empty() {
                                    <form method="post" action=(format!("/misturas/{}/aplicar", mix.id)) class="mt-4 flex flex-wrap items-center gap-2 border-t border-rule/70 pt-3">
                                        <select
                                            name="project_id"
                                            aria-label="Escolher projeto para adicionar mistura"
                                            class="min-h-[38px] min-w-0 flex-1 rounded-lg border border-rule bg-paper px-2.5 py-1.5 text-xs text-ink focus:border-accent focus:bg-white focus:outline-none"
                                        >
                                            for proj in &user_projects {
                                                <option value=(proj.project.id.as_str())>(proj.project.name.as_str())</option>
                                            }
                                        </select>
                                        <button
                                            type="submit"
                                            class="inline-flex min-h-[38px] shrink-0 items-center gap-1.5 rounded-lg border border-rule bg-paper px-3 py-1.5 text-xs font-medium text-ink transition hover:bg-paper-2"
                                        >
                                            icon(data: ICON_PLUS)
                                            "Adicionar ao projeto"
                                        </button>
                                    </form>
                                }
                            </article>
                        }
                    </div>
                }
            </section>
        )
    };

    render_html(cx, StatusCode::OK, page).await
}

#[route(POST "/paletas/{id}/excluir")]
pub async fn paleta_delete_post(cx: &Cx) -> Result<Response> {
    let user = match require_user(cx).await? {
        Ok(u) => u,
        Err(redirect) => return Ok(redirect),
    };
    if let Some(palette_id) = path_id(cx) {
        let db = context::<Database>(cx);
        let _ = library::delete_saved_palette(db, &user.id, &palette_id).await;
    }
    see_other("/paletas?aviso=paleta_removida").into_response(cx)
}

#[route(POST "/paletas/{id}/aplicar")]
pub async fn paleta_apply_post(
    cx: &Cx,
    Form(form): Form<ApplyToProjectForm>,
) -> Result<Response> {
    let user = match require_user(cx).await? {
        Ok(u) => u,
        Err(redirect) => return Ok(redirect),
    };
    let Some(palette_id) = path_id(cx) else {
        return see_other("/paletas").into_response(cx);
    };
    let db = context::<Database>(cx);
    let added =
        library::apply_palette_to_project(db, &user.id, &form.project_id, &palette_id).await?;
    let dest = if added > 0 {
        format!("/projetos/{}?aviso=paleta_aplicada", form.project_id)
    } else {
        "/paletas".to_string()
    };
    see_other(dest).into_response(cx)
}

#[route(POST "/misturas/{id}/excluir")]
pub async fn mistura_delete_post(cx: &Cx) -> Result<Response> {
    let user = match require_user(cx).await? {
        Ok(u) => u,
        Err(redirect) => return Ok(redirect),
    };
    if let Some(mix_id) = path_id(cx) {
        let db = context::<Database>(cx);
        let _ = library::delete_saved_mix(db, &user.id, &mix_id).await;
    }
    see_other("/paletas?aviso=mistura_removida").into_response(cx)
}

#[route(POST "/misturas/{id}/aplicar")]
pub async fn mistura_apply_post(
    cx: &Cx,
    Form(form): Form<ApplyToProjectForm>,
) -> Result<Response> {
    let user = match require_user(cx).await? {
        Ok(u) => u,
        Err(redirect) => return Ok(redirect),
    };
    let Some(mix_id) = path_id(cx) else {
        return see_other("/paletas").into_response(cx);
    };
    let db = context::<Database>(cx);
    let added = library::apply_mix_to_project(db, &user.id, &form.project_id, &mix_id).await?;
    let dest = if let Some(color) = added {
        format!(
            "/projetos/{}?aviso=mistura_aplicada#cor-{}",
            form.project_id, color.id
        )
    } else {
        "/paletas".to_string()
    };
    see_other(dest).into_response(cx)
}
