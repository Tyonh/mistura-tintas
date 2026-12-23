mod auth;
mod catalog;
mod db;
mod inventory;
mod library;
mod limits;
mod mixer;
mod projects;
mod routes;
#[cfg(test)]
mod security_tests;
mod ui;

use std::path::PathBuf;

use topcoat::{
    Result,
    context::Cx,
    cookie::CookieLayer,
    font::RouterBuilderFontExt,
    router::{
        Body, HeaderValue, Next, Router, header, layer, response::Response, tower::TowerLayer,
    },
    session::SessionTokenStore,
};
use tower_http::trace::TraceLayer;
use tracing_subscriber::{EnvFilter, fmt};

const CSP: &str = "default-src 'self' data: blob:; \
style-src 'self' 'unsafe-inline' https://cdn.jsdelivr.net; \
font-src 'self' data: https://cdn.jsdelivr.net; \
img-src 'self' data: blob:; \
script-src 'self'; \
object-src 'none'; base-uri 'self'; form-action 'self'; frame-ancestors 'none'";

#[layer("/")]
async fn security_headers(cx: &Cx, body: Body, next: Next<'_>) -> Result<Response> {
    let mut resp = next.run(cx, body).await?;
    let h = resp.headers_mut();
    h.entry(header::CONTENT_SECURITY_POLICY)
        .or_insert(HeaderValue::from_static(CSP));
    h.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    h.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    h.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("same-origin"),
    );
    Ok(resp)
}

pub fn build_router_with_store(
    db: db::Database,
    upload_dir: projects::UploadDir,
    store: auth::AppCookieTokenStore,
) -> Router {
    Router::builder()
        .with(db)
        .with(upload_dir)
        .with(limits::RateLimiter::default())
        .with(SessionTokenStore::new(store))
        .layer(TowerLayer::new(TraceLayer::new_for_http()))
        .layer(CookieLayer::new())
        .layer(security_headers)
        .font(ui::INSTRUMENT_SERIF)
        .font(ui::GEIST)
        .font(ui::GEIST_MONO)
        .page(routes::home)
        .route(routes::app_css)
        .route(routes::app_js)
        .route(routes::hero_miniature_jpg)
        .route(routes::health)
        .route(routes::login_get)
        .route(routes::login_post)
        .route(routes::register_get)
        .route(routes::register_post)
        .route(routes::logout_post)
        .route(routes::bancada)
        .route(routes::bancada_toggle_post)
        .route(routes::bancada_strength_post)
        .route(routes::bancada_starter_kit_post)
        .route(routes::projetos)
        .route(routes::projetos_new_get)
        .route(routes::projetos_new_post)
        .route(routes::projeto_detail_get)
        .route(routes::projeto_image_get)
        .route(routes::projeto_delete_post)
        .route(routes::projeto_add_color_post)
        .route(routes::projeto_rename_color_post)
        .route(routes::projeto_delete_color_post)
        .route(routes::projeto_recalculate_post)
        .route(routes::projeto_color_batch_post)
        .route(routes::projeto_color_recipe_post)
        .route(routes::projeto_save_palette_post)
        .route(routes::projeto_color_save_mix_post)
        .route(routes::projeto_apply_palette_post)
        .route(routes::projeto_apply_mix_post)
        .route(routes::paletas_get)
        .route(routes::paleta_delete_post)
        .route(routes::paleta_apply_post)
        .route(routes::mistura_delete_post)
        .route(routes::mistura_apply_post)
        .build()
}

pub fn build_router(db: db::Database, upload_dir: projects::UploadDir) -> Router {
    build_router_with_store(db, upload_dir, auth::AppCookieTokenStore::from_env())
}

#[tokio::main]
async fn main() {
    fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| EnvFilter::new("mistura_tintas=info,tower_http=info")),
        )
        .init();

    let data_dir = PathBuf::from(std::env::var("MISTURA_DADOS").unwrap_or_else(|_| "dados".into()));
    let uploads_path = data_dir.join("uploads");
    std::fs::create_dir_all(&uploads_path).expect("criar pasta de uploads");

    let db = db::Database::connect(&data_dir.join("mistura_tintas.db"))
        .await
        .expect("conectar ao banco SQLite e aplicar migrations");

    let router = build_router(db, projects::UploadDir(uploads_path));

    let host = std::env::var("HOST").unwrap_or_else(|_| "127.0.0.1".into());
    let port = std::env::var("PORT").unwrap_or_else(|_| "3000".into());
    tracing::info!("Mistura Tintas ouvindo em http://{host}:{port}");

    topcoat::start(router)
        .await
        .expect("iniciar servidor Topcoat");
}

#[cfg(test)]
mod tests {
    use super::*;
    use topcoat::router::{StatusCode, request::Request};

    fn test_router(db: db::Database) -> Router {
        let dir = std::env::temp_dir().join(format!("mistura-test-{}", uuid::Uuid::new_v4()));
        build_router_with_store(
            db,
            projects::UploadDir(dir),
            auth::AppCookieTokenStore::for_testing(),
        )
    }

    fn test_router_with_dir(db: db::Database, dir: PathBuf) -> Router {
        build_router_with_store(
            db,
            projects::UploadDir(dir),
            auth::AppCookieTokenStore::for_testing(),
        )
    }

    fn build_multipart_project_body(
        boundary: &str,
        name: &str,
        kind: &str,
        filename: &str,
        content_type: &str,
        bytes: &[u8],
    ) -> Vec<u8> {
        let mut body = Vec::new();
        body.extend_from_slice(
            format!(
                "--{boundary}\r\nContent-Disposition: form-data; name=\"name\"\r\n\r\n{name}\r\n"
            )
            .as_bytes(),
        );
        body.extend_from_slice(
            format!(
                "--{boundary}\r\nContent-Disposition: form-data; name=\"kind\"\r\n\r\n{kind}\r\n"
            )
            .as_bytes(),
        );
        body.extend_from_slice(
            format!(
                "--{boundary}\r\nContent-Disposition: form-data; name=\"image\"; filename=\"{filename}\"\r\nContent-Type: {content_type}\r\n\r\n"
            )
            .as_bytes(),
        );
        body.extend_from_slice(bytes);
        body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
        body
    }

    fn make_sample_png() -> Vec<u8> {
        use image::{DynamicImage, ImageBuffer, ImageFormat, Rgba};
        let mut img: ImageBuffer<Rgba<u8>, Vec<u8>> = ImageBuffer::new(100, 100);
        for (x, y, px) in img.enumerate_pixels_mut() {
            *px = match (x < 50, y < 50) {
                (true, true) => Rgba([220, 40, 40, 255]),
                (false, true) => Rgba([40, 145, 60, 255]),
                (true, false) => Rgba([35, 85, 195, 255]),
                (false, false) => Rgba([245, 210, 45, 255]),
            };
        }
        let mut cursor = std::io::Cursor::new(Vec::new());
        DynamicImage::ImageRgba8(img)
            .write_to(&mut cursor, ImageFormat::Png)
            .unwrap();
        cursor.into_inner()
    }

    fn extract_session_cookie(resp: &Response) -> Option<String> {
        resp.headers()
            .get_all(header::SET_COOKIE)
            .iter()
            .filter_map(|v| v.to_str().ok())
            .find_map(|raw| {
                let pair = raw.split(';').next()?.trim();
                if pair.starts_with("mistura_session=") {
                    Some(pair.to_string())
                } else {
                    None
                }
            })
    }

    #[tokio::test]
    async fn health_endpoint_returns_ok() {
        let db = db::Database::connect_in_memory().await.expect("db");
        let router = test_router(db);
        let req = Request::builder()
            .method("GET")
            .uri("/health")
            .body(Body::empty())
            .unwrap();
        let resp = router.handle(req).await;
        assert_eq!(resp.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn home_page_returns_ok() {
        let db = db::Database::connect_in_memory().await.expect("db");
        let router = test_router(db);
        let req = Request::builder()
            .method("GET")
            .uri("/")
            .body(Body::empty())
            .unwrap();
        let resp = router.handle(req).await;
        assert_eq!(resp.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn acrilex_catalog_seed_is_idempotent_with_official_colors() {
        let db = db::Database::connect_in_memory().await.expect("db");
        let first_count = catalog::count_paints(&db).await.expect("count 1");
        assert_eq!(first_count, 95);

        // Rodar novamente não pode duplicar registros
        catalog::seed_acrilex_catalog(&db).await.expect("re-seed");
        let second_count = catalog::count_paints(&db).await.expect("count 2");
        assert_eq!(second_count, 95);

        let paints = catalog::list_paints(&db).await.expect("list paints");
        assert!(paints.iter().any(|p| p.code == "519" && p.name == "Branco"));
        assert!(paints.iter().any(|p| p.code == "520" && p.name == "Preto"));
    }

    #[tokio::test]
    async fn protected_routes_redirect_when_unauthenticated() {
        let db = db::Database::connect_in_memory().await.expect("db");
        let router = test_router(db);

        for uri in ["/bancada", "/projetos", "/paletas"] {
            let req = Request::builder()
                .method("GET")
                .uri(uri)
                .body(Body::empty())
                .unwrap();
            let resp = router.handle(req).await;
            assert_eq!(resp.status(), StatusCode::SEE_OTHER);
            assert_eq!(
                resp.headers()
                    .get(header::LOCATION)
                    .and_then(|v| v.to_str().ok()),
                Some("/entrar")
            );
        }
    }

    #[tokio::test]
    async fn full_auth_flow_register_reject_bad_password_login_and_logout() {
        let db = db::Database::connect_in_memory().await.expect("db");
        let router = test_router(db);

        // 1. Cadastro válido cria sessão e redireciona para /bancada
        let req = Request::builder()
            .method("POST")
            .uri("/cadastro")
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
            .body(Body::from(
                "email=pintor%40exemplo.com&password=segredo123&confirm_password=segredo123",
            ))
            .unwrap();
        let resp = router.handle(req).await;
        assert_eq!(resp.status(), StatusCode::SEE_OTHER);
        let cookie = extract_session_cookie(&resp).expect("cookie de sessão após cadastro");

        // 2. Acesso à rota protegida com cookie funciona
        let req = Request::builder()
            .method("GET")
            .uri("/bancada")
            .header(header::COOKIE, &cookie)
            .body(Body::empty())
            .unwrap();
        let resp = router.handle(req).await;
        assert_eq!(resp.status(), StatusCode::OK);

        // 3. Logout invalida sessão
        let req = Request::builder()
            .method("POST")
            .uri("/sair")
            .header(header::COOKIE, &cookie)
            .body(Body::empty())
            .unwrap();
        let resp = router.handle(req).await;
        assert_eq!(resp.status(), StatusCode::SEE_OTHER);

        // 4. Mesmo cookie não acessa mais /bancada
        let req = Request::builder()
            .method("GET")
            .uri("/bancada")
            .header(header::COOKIE, &cookie)
            .body(Body::empty())
            .unwrap();
        let resp = router.handle(req).await;
        assert_eq!(resp.status(), StatusCode::SEE_OTHER);

        // 5. Login com senha errada retorna 422
        let req = Request::builder()
            .method("POST")
            .uri("/entrar")
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
            .body(Body::from("email=pintor%40exemplo.com&password=errada"))
            .unwrap();
        let resp = router.handle(req).await;
        assert_eq!(resp.status(), StatusCode::UNPROCESSABLE_ENTITY);

        // 6. Login com senha certa cria nova sessão e acessa /projetos
        let req = Request::builder()
            .method("POST")
            .uri("/entrar")
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
            .body(Body::from("email=pintor%40exemplo.com&password=segredo123"))
            .unwrap();
        let resp = router.handle(req).await;
        assert_eq!(resp.status(), StatusCode::SEE_OTHER);
        let new_cookie = extract_session_cookie(&resp).expect("cookie de sessão após login");

        let req = Request::builder()
            .method("GET")
            .uri("/projetos")
            .header(header::COOKIE, &new_cookie)
            .body(Body::empty())
            .unwrap();
        let resp = router.handle(req).await;
        assert_eq!(resp.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn bancada_persists_paints_strength_and_isolates_users() {
        let db = db::Database::connect_in_memory().await.expect("db");
        let router = test_router(db.clone());

        // Cria Usuário A e Usuário B
        let register = |email: &str| {
            Request::builder()
                .method("POST")
                .uri("/cadastro")
                .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
                .body(Body::from(format!(
                    "email={email}&password=segredo123&confirm_password=segredo123"
                )))
                .unwrap()
        };

        let resp_a = router.handle(register("ana%40exemplo.com")).await;
        assert_eq!(resp_a.status(), StatusCode::SEE_OTHER);
        let cookie_a = extract_session_cookie(&resp_a).expect("cookie A");

        let resp_b = router.handle(register("bruno%40exemplo.com")).await;
        assert_eq!(resp_b.status(), StatusCode::SEE_OTHER);
        let cookie_b = extract_session_cookie(&resp_b).expect("cookie B");

        // Usuário A adiciona Branco (519) e ajusta força para forte
        let req = Request::builder()
            .method("POST")
            .uri("/bancada/toggle")
            .header(header::COOKIE, &cookie_a)
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
            .body(Body::from("paint_id=acrilex-fosca-519&action=add"))
            .unwrap();
        let resp = router.handle(req).await;
        assert_eq!(resp.status(), StatusCode::SEE_OTHER);

        let req = Request::builder()
            .method("POST")
            .uri("/bancada/forca")
            .header(header::COOKIE, &cookie_a)
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
            .body(Body::from("paint_id=acrilex-fosca-519&nivel=forte"))
            .unwrap();
        let resp = router.handle(req).await;
        assert_eq!(resp.status(), StatusCode::SEE_OTHER);

        // Usuário B adiciona kit básico (5 cores) e tenta alterar força de uma tinta que ele não possui (501)
        let req = Request::builder()
            .method("POST")
            .uri("/bancada/kit-basico")
            .header(header::COOKIE, &cookie_b)
            .body(Body::empty())
            .unwrap();
        let resp = router.handle(req).await;
        assert_eq!(resp.status(), StatusCode::SEE_OTHER);

        // Usuário B tenta mudar a força da 519 para fraca (altera só a dele, não a de A)
        let req = Request::builder()
            .method("POST")
            .uri("/bancada/forca")
            .header(header::COOKIE, &cookie_b)
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
            .body(Body::from("paint_id=acrilex-fosca-519&nivel=fraca"))
            .unwrap();
        let resp = router.handle(req).await;
        assert_eq!(resp.status(), StatusCode::SEE_OTHER);

        // Confirma isolamento no banco
        let user_a = auth::authenticate_user(&db, "ana@exemplo.com", "segredo123")
            .await
            .expect("user A");
        let user_b = auth::authenticate_user(&db, "bruno@exemplo.com", "segredo123")
            .await
            .expect("user B");

        let owned_a = inventory::list_owned_paints(&db, &user_a.id)
            .await
            .expect("owned A");
        let owned_b = inventory::list_owned_paints(&db, &user_b.id)
            .await
            .expect("owned B");

        assert_eq!(owned_a.len(), 1);
        assert_eq!(owned_a[0].code, "519");
        assert_eq!(owned_a[0].strength_level(), inventory::StrengthLevel::Forte);

        assert_eq!(owned_b.len(), 5);
        let b_white = owned_b.iter().find(|p| p.code == "519").expect("519 em B");
        assert_eq!(b_white.strength_level(), inventory::StrengthLevel::Fraca);

        // Usuário A remove a tinta 519 e B continua intacto
        let req = Request::builder()
            .method("POST")
            .uri("/bancada/toggle")
            .header(header::COOKIE, &cookie_a)
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
            .body(Body::from("paint_id=acrilex-fosca-519&action=remove"))
            .unwrap();
        let resp = router.handle(req).await;
        assert_eq!(resp.status(), StatusCode::SEE_OTHER);

        assert_eq!(
            inventory::count_user_paints(&db, &user_a.id).await.unwrap(),
            0
        );
        assert_eq!(
            inventory::count_user_paints(&db, &user_b.id).await.unwrap(),
            5
        );

        // Filtros na rota /bancada respondem 200 OK
        for uri in [
            "/bancada?q=branco",
            "/bancada?familia=Azuis",
            "/bancada?somente=minhas",
            "/bancada?q=nao-existe-999",
        ] {
            let req = Request::builder()
                .method("GET")
                .uri(uri)
                .header(header::COOKIE, &cookie_b)
                .body(Body::empty())
                .unwrap();
            let resp = router.handle(req).await;
            assert_eq!(resp.status(), StatusCode::OK, "falha em {uri}");
        }
    }

    #[tokio::test]
    async fn project_upload_validates_extracts_colors_isolates_and_cleans_up() {
        let db = db::Database::connect_in_memory().await.expect("db");
        let upload_dir =
            std::env::temp_dir().join(format!("mistura-upload-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&upload_dir).expect("temp upload dir");
        let router = test_router_with_dir(db.clone(), upload_dir.clone());

        let register = |email: &str| {
            Request::builder()
                .method("POST")
                .uri("/cadastro")
                .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
                .body(Body::from(format!(
                    "email={email}&password=segredo123&confirm_password=segredo123"
                )))
                .unwrap()
        };

        let resp_a = router.handle(register("clara%40exemplo.com")).await;
        let cookie_a = extract_session_cookie(&resp_a).expect("cookie A");
        let resp_b = router.handle(register("diego%40exemplo.com")).await;
        let cookie_b = extract_session_cookie(&resp_b).expect("cookie B");

        // Clara adiciona kit básico para gerar receitas automaticamente
        let req = Request::builder()
            .method("POST")
            .uri("/bancada/kit-basico")
            .header(header::COOKIE, &cookie_a)
            .body(Body::empty())
            .unwrap();
        assert_eq!(router.handle(req).await.status(), StatusCode::SEE_OTHER);

        // 1. Arquivo inválido retorna 422 e não grava lixo em disco
        let boundary = "----MisturaBoundary123";
        let bad_body = build_multipart_project_body(
            boundary,
            "Miniatura Teste",
            "miniatura",
            "falso.png",
            "image/png",
            b"isso nao e um png valido",
        );
        let req = Request::builder()
            .method("POST")
            .uri("/projetos/novo")
            .header(header::COOKIE, &cookie_a)
            .header(
                header::CONTENT_TYPE,
                format!("multipart/form-data; boundary={boundary}"),
            )
            .body(Body::from(bad_body))
            .unwrap();
        let resp = router.handle(req).await;
        assert_eq!(resp.status(), StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(std::fs::read_dir(&upload_dir).unwrap().count(), 0);

        // 2. Arquivo acima de 10 MB retorna 422 e não grava lixo em disco
        let big_bytes = vec![0_u8; projects::MAX_IMAGE_BYTES + 1024];
        let big_body = build_multipart_project_body(
            boundary,
            "Gigante",
            "pintura",
            "grande.png",
            "image/png",
            &big_bytes,
        );
        let req = Request::builder()
            .method("POST")
            .uri("/projetos/novo")
            .header(header::COOKIE, &cookie_a)
            .header(
                header::CONTENT_TYPE,
                format!("multipart/form-data; boundary={boundary}"),
            )
            .body(Body::from(big_body))
            .unwrap();
        let resp = router.handle(req).await;
        assert_eq!(resp.status(), StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(std::fs::read_dir(&upload_dir).unwrap().count(), 0);

        // 3. Upload válido cria projeto, salva 1 imagem, extrai 4-8 cores e gera receitas
        let png = make_sample_png();
        let good_body = build_multipart_project_body(
            boundary,
            "Cavaleiro Medieval",
            "miniatura",
            "cavaleiro.png",
            "image/png",
            &png,
        );
        let req = Request::builder()
            .method("POST")
            .uri("/projetos/novo")
            .header(header::COOKIE, &cookie_a)
            .header(
                header::CONTENT_TYPE,
                format!("multipart/form-data; boundary={boundary}"),
            )
            .body(Body::from(good_body))
            .unwrap();
        let resp = router.handle(req).await;
        assert_eq!(resp.status(), StatusCode::SEE_OTHER);
        let location = resp
            .headers()
            .get(header::LOCATION)
            .and_then(|v| v.to_str().ok())
            .expect("redirect para /projetos/{id}")
            .to_string();
        assert!(location.starts_with("/projetos/"));
        assert_eq!(std::fs::read_dir(&upload_dir).unwrap().count(), 1);

        // Clara acessa detalhe e imagem (200 OK)
        let req = Request::builder()
            .method("GET")
            .uri(&location)
            .header(header::COOKIE, &cookie_a)
            .body(Body::empty())
            .unwrap();
        assert_eq!(router.handle(req).await.status(), StatusCode::OK);

        let img_uri = format!("{location}/imagem");
        let req = Request::builder()
            .method("GET")
            .uri(&img_uri)
            .header(header::COOKIE, &cookie_a)
            .body(Body::empty())
            .unwrap();
        let img_resp = router.handle(req).await;
        assert_eq!(img_resp.status(), StatusCode::OK);

        // Diego (outra conta) recebe 404 no projeto e na imagem de Clara
        let req = Request::builder()
            .method("GET")
            .uri(&location)
            .header(header::COOKIE, &cookie_b)
            .body(Body::empty())
            .unwrap();
        assert_eq!(router.handle(req).await.status(), StatusCode::NOT_FOUND);

        let req = Request::builder()
            .method("GET")
            .uri(&img_uri)
            .header(header::COOKIE, &cookie_b)
            .body(Body::empty())
            .unwrap();
        assert_eq!(router.handle(req).await.status(), StatusCode::NOT_FOUND);

        // Excluir projeto limpa banco e disco
        let del_uri = format!("{location}/excluir");
        let req = Request::builder()
            .method("POST")
            .uri(&del_uri)
            .header(header::COOKIE, &cookie_a)
            .body(Body::empty())
            .unwrap();
        assert_eq!(router.handle(req).await.status(), StatusCode::SEE_OTHER);
        assert_eq!(std::fs::read_dir(&upload_dir).unwrap().count(), 0);

        let _ = std::fs::remove_dir_all(&upload_dir);
    }

    #[tokio::test]
    async fn eyedropper_and_interactive_plate_end_to_end_flow() {
        let db = db::Database::connect_in_memory().await.expect("db");
        let upload_dir =
            std::env::temp_dir().join(format!("mistura-e2e-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&upload_dir).expect("temp upload dir");
        let router = test_router_with_dir(db.clone(), upload_dir.clone());

        // 0. Script /assets/app.js responde 200 OK
        let req = Request::builder()
            .method("GET")
            .uri("/assets/app.js")
            .body(Body::empty())
            .unwrap();
        assert_eq!(router.handle(req).await.status(), StatusCode::OK);

        // 1. Cadastra usuária e adiciona kit básico (5 cores Acrilex)
        let req = Request::builder()
            .method("POST")
            .uri("/cadastro")
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
            .body(Body::from(
                "email=elena%40exemplo.com&password=segredo123&confirm_password=segredo123",
            ))
            .unwrap();
        let resp = router.handle(req).await;
        let cookie = extract_session_cookie(&resp).expect("cookie");

        let req = Request::builder()
            .method("POST")
            .uri("/bancada/kit-basico")
            .header(header::COOKIE, &cookie)
            .body(Body::empty())
            .unwrap();
        assert_eq!(router.handle(req).await.status(), StatusCode::SEE_OTHER);

        // 2. Cria projeto com foto válida
        let boundary = "----E2EBoundary";
        let png = make_sample_png();
        let body = build_multipart_project_body(
            boundary,
            "Orc Miniatura",
            "miniatura",
            "orc.png",
            "image/png",
            &png,
        );
        let req = Request::builder()
            .method("POST")
            .uri("/projetos/novo")
            .header(header::COOKIE, &cookie)
            .header(
                header::CONTENT_TYPE,
                format!("multipart/form-data; boundary={boundary}"),
            )
            .body(Body::from(body))
            .unwrap();
        let resp = router.handle(req).await;
        assert_eq!(resp.status(), StatusCode::SEE_OTHER);
        let project_url = resp
            .headers()
            .get(header::LOCATION)
            .unwrap()
            .to_str()
            .unwrap()
            .to_string();
        let project_id = project_url.strip_prefix("/projetos/").unwrap().to_string();

        let user = auth::authenticate_user(&db, "elena@exemplo.com", "segredo123")
            .await
            .unwrap();
        let before = projects::get_user_project(&db, &user.id, &project_id)
            .await
            .unwrap()
            .unwrap();
        let initial_count = before.colors.len();

        // 3. Adiciona nova cor via conta-gotas (T-07)
        let req = Request::builder()
            .method("POST")
            .uri(format!("/projetos/{project_id}/cores"))
            .header(header::COOKIE, &cookie)
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
            .body(Body::from("label=Pele+verde&target_hex=%232E7D32"))
            .unwrap();
        assert_eq!(router.handle(req).await.status(), StatusCode::SEE_OTHER);

        let after_add = projects::get_user_project(&db, &user.id, &project_id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(after_add.colors.len(), initial_count + 1);
        let added = after_add
            .colors
            .iter()
            .find(|c| c.label == "Pele verde")
            .expect("cor pescada salva");
        assert!(added.recipe.is_some());
        let color_id = added.id.clone();

        // 4. Renomeia a cor (T-07)
        let req = Request::builder()
            .method("POST")
            .uri(format!("/projetos/{project_id}/cores/{color_id}/renomear"))
            .header(header::COOKIE, &cookie)
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
            .body(Body::from("label=Capa+floresta"))
            .unwrap();
        assert_eq!(router.handle(req).await.status(), StatusCode::SEE_OTHER);

        // 5. Troca lote para 40 gotas via API JSON do prato (T-08)
        let req = Request::builder()
            .method("POST")
            .uri(format!("/projetos/{project_id}/cores/{color_id}/lote"))
            .header(header::COOKIE, &cookie)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(r#"{"total_drops":40}"#))
            .unwrap();
        assert_eq!(router.handle(req).await.status(), StatusCode::OK);

        let after_batch = projects::get_user_project(&db, &user.id, &project_id)
            .await
            .unwrap()
            .unwrap();
        let renamed = after_batch
            .colors
            .iter()
            .find(|c| c.id == color_id)
            .unwrap();
        assert_eq!(renamed.label, "Capa floresta");
        assert_eq!(renamed.total_drops, 40);

        // 6. Salva receita customizada no prato interativo (+1/-1 gotas) (T-08)
        let req = Request::builder()
            .method("POST")
            .uri(format!("/projetos/{project_id}/cores/{color_id}/receita"))
            .header(header::COOKIE, &cookie)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                r#"{"items":[{"paint_id":"acrilex-fosca-504","drops":7},{"paint_id":"acrilex-fosca-503","drops":3}]}"#,
            ))
            .unwrap();
        assert_eq!(router.handle(req).await.status(), StatusCode::OK);

        let after_save = projects::get_user_project(&db, &user.id, &project_id)
            .await
            .unwrap()
            .unwrap();
        let saved_color = after_save.colors.iter().find(|c| c.id == color_id).unwrap();
        assert_eq!(saved_color.total_drops, 10);
        let saved_rec = saved_color.recipe.as_ref().expect("receita custom salva");
        assert_eq!(saved_rec.ingredients.len(), 2);
        assert_eq!(
            saved_rec
                .ingredients
                .iter()
                .map(|i| i.percentage)
                .sum::<u32>(),
            100
        );

        // 7. Remove a cor e confirma persistência (T-07)
        let req = Request::builder()
            .method("POST")
            .uri(format!("/projetos/{project_id}/cores/{color_id}/excluir"))
            .header(header::COOKIE, &cookie)
            .body(Body::empty())
            .unwrap();
        assert_eq!(router.handle(req).await.status(), StatusCode::SEE_OTHER);

        let after_del = projects::get_user_project(&db, &user.id, &project_id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(after_del.colors.len(), initial_count);

        let _ = std::fs::remove_dir_all(&upload_dir);
    }

    #[tokio::test]
    async fn saved_palettes_and_mixes_flow_works_across_projects() {
        let db = db::Database::connect_in_memory().await.unwrap();
        let upload_dir = std::env::temp_dir().join(format!(
            "mistura-tintas-test-paletas-{}",
            uuid::Uuid::new_v4()
        ));
        let store = auth::AppCookieTokenStore::for_testing();
        let router =
            build_router_with_store(db.clone(), projects::UploadDir(upload_dir.clone()), store);

        let user = auth::register_user(&db, "paletas@teste.local", "senha12345", "senha12345")
            .await
            .unwrap();
        let other_user = auth::register_user(&db, "outro@teste.local", "senha12345", "senha12345")
            .await
            .unwrap();
        let req = Request::builder()
            .method("POST")
            .uri("/entrar")
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
            .body(Body::from(
                "email=paletas%40teste.local&password=senha12345",
            ))
            .unwrap();
        let resp = router.handle(req).await;
        let cookie = extract_session_cookie(&resp).expect("cookie");
        inventory::add_starter_kit(&db, &user.id).await.unwrap();

        let img_bytes = make_sample_png();
        let p1 = projects::create_project(
            &db,
            &projects::UploadDir(upload_dir.clone()),
            &user.id,
            "Blood Angels",
            "miniatura",
            &img_bytes,
        )
        .await
        .unwrap();
        let p2 = projects::create_project(
            &db,
            &projects::UploadDir(upload_dir.clone()),
            &user.id,
            "Space Marines 2",
            "miniatura",
            &img_bytes,
        )
        .await
        .unwrap();

        let added = projects::add_project_color(
            &db,
            &user.id,
            &p1.project.id,
            "Armadura Red",
            "#9B130B",
            20,
        )
        .await
        .unwrap()
        .unwrap();
        let p1_color_count = projects::get_user_project(&db, &user.id, &p1.project.id)
            .await
            .unwrap()
            .unwrap()
            .colors
            .len();
        let p2_initial_count = p2.colors.len();

        // 1. Salvar mistura individual via rota HTTP
        let req = Request::builder()
            .method("POST")
            .uri(format!(
                "/projetos/{}/cores/{}/salvar-mistura",
                p1.project.id, added.id
            ))
            .header(header::COOKIE, &cookie)
            .body(Body::empty())
            .unwrap();
        assert_eq!(router.handle(req).await.status(), StatusCode::SEE_OTHER);

        // 2. Salvar paleta completa do projeto 1
        let req = Request::builder()
            .method("POST")
            .uri(format!("/projetos/{}/salvar-paleta", p1.project.id))
            .header(header::COOKIE, &cookie)
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
            .body(Body::from("name=Paleta+Blood+Angels"))
            .unwrap();
        assert_eq!(router.handle(req).await.status(), StatusCode::SEE_OTHER);

        // 3. Conferir página /paletas
        let req = Request::builder()
            .method("GET")
            .uri("/paletas")
            .header(header::COOKIE, &cookie)
            .body(Body::empty())
            .unwrap();
        let resp = router.handle(req).await;
        assert_eq!(resp.status(), StatusCode::OK);

        // 4. Isolamento: outro usuário não enxerga paletas nem misturas
        assert!(
            library::list_saved_palettes(&db, &other_user.id)
                .await
                .unwrap()
                .is_empty()
        );
        assert!(
            library::list_saved_mixes(&db, &other_user.id)
                .await
                .unwrap()
                .is_empty()
        );

        let mixes = library::list_saved_mixes(&db, &user.id).await.unwrap();
        let palettes = library::list_saved_palettes(&db, &user.id).await.unwrap();
        assert_eq!(mixes.len(), 1);
        assert_eq!(palettes.len(), 1);

        // 5. Aplicar mistura e paleta no projeto 2
        let req = Request::builder()
            .method("POST")
            .uri(format!("/projetos/{}/aplicar-mistura", p2.project.id))
            .header(header::COOKIE, &cookie)
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
            .body(Body::from(format!("mix_id={}", mixes[0].id)))
            .unwrap();
        assert_eq!(router.handle(req).await.status(), StatusCode::SEE_OTHER);

        let req = Request::builder()
            .method("POST")
            .uri(format!("/projetos/{}/aplicar-paleta", p2.project.id))
            .header(header::COOKIE, &cookie)
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
            .body(Body::from(format!("palette_id={}", palettes[0].id)))
            .unwrap();
        assert_eq!(router.handle(req).await.status(), StatusCode::SEE_OTHER);

        let p2_after = projects::get_user_project(&db, &user.id, &p2.project.id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(p2_after.colors.len(), p2_initial_count + 1 + p1_color_count);

        let _ = std::fs::remove_dir_all(&upload_dir);
    }
}
