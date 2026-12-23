//! Testes de segurança pela interface HTTP: IDOR, CSRF, limite de taxa, injeção e upload.

use std::path::PathBuf;

use topcoat::router::{Body, Router, StatusCode, header, request::Request, response::Response};

use crate::{auth, build_router_with_store, db, projects};

struct App {
    router: Router,
    db: db::Database,
    dir: PathBuf,
}

async fn app() -> App {
    let db = db::Database::connect_in_memory().await.expect("db");
    let dir = std::env::temp_dir().join(format!("mistura-sec-{}", uuid::Uuid::new_v4()));
    let router = build_router_with_store(
        db.clone(),
        projects::UploadDir(dir.clone()),
        auth::AppCookieTokenStore::for_testing(),
    );
    App { router, db, dir }
}

impl Drop for App {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

async fn send(
    app: &App,
    method: &str,
    uri: &str,
    cookie: &str,
    kind: &str,
    body: Vec<u8>,
) -> Response {
    let mut req = Request::builder().method(method).uri(uri);
    if !cookie.is_empty() {
        req = req.header(header::COOKIE, cookie);
    }
    if !kind.is_empty() {
        req = req.header(header::CONTENT_TYPE, kind);
    }
    app.router.handle(req.body(Body::from(body)).unwrap()).await
}

async fn form(app: &App, uri: &str, cookie: &str, body: &str) -> Response {
    send(
        app,
        "POST",
        uri,
        cookie,
        "application/x-www-form-urlencoded",
        body.into(),
    )
    .await
}

fn session_cookie(resp: &Response) -> String {
    let raw = resp.headers()[header::SET_COOKIE].to_str().unwrap();
    raw.split(';').next().unwrap().to_string()
}

async fn register(app: &App, name: &str) -> String {
    let body =
        format!("email={name}%40exemplo.com&password=segredo123&confirm_password=segredo123");
    let resp = form(app, "/cadastro", "", &body).await;
    assert_eq!(resp.status(), StatusCode::SEE_OTHER);
    session_cookie(&resp)
}

fn png(width: u32, height: u32) -> Vec<u8> {
    use image::{DynamicImage, ImageFormat, RgbImage};
    let img = RgbImage::from_fn(width, height, |x, _| {
        if x < width / 2 {
            image::Rgb([200, 30, 30])
        } else {
            image::Rgb([30, 60, 200])
        }
    });
    let mut out = std::io::Cursor::new(Vec::new());
    DynamicImage::ImageRgb8(img)
        .write_to(&mut out, ImageFormat::Png)
        .unwrap();
    out.into_inner()
}

async fn upload(app: &App, cookie: &str, filename: &str, bytes: &[u8]) -> Response {
    let mut body = Vec::new();
    for (name, value) in [("name", "Projeto da Ana"), ("kind", "miniatura")] {
        body.extend_from_slice(
            format!("--B\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n")
                .as_bytes(),
        );
    }
    body.extend_from_slice(
        format!("--B\r\nContent-Disposition: form-data; name=\"image\"; filename=\"{filename}\"\r\nContent-Type: image/png\r\n\r\n").as_bytes(),
    );
    body.extend_from_slice(bytes);
    body.extend_from_slice(b"\r\n--B--\r\n");
    send(
        app,
        "POST",
        "/projetos/novo",
        cookie,
        "multipart/form-data; boundary=B",
        body,
    )
    .await
}

async fn scalar(app: &App, sql: &'static str) -> String {
    sqlx::query_scalar(sql)
        .fetch_one(app.db.pool())
        .await
        .unwrap()
}

/// Retrato de tudo o que pertence à conta `ana`.
async fn snapshot(app: &App) -> String {
    scalar(
        app,
        "SELECT json_array(
            (SELECT group_concat(p.id || p.name) FROM projects p JOIN users u ON u.id = p.user_id WHERE u.email = 'ana@exemplo.com'),
            (SELECT group_concat(c.id || c.label || c.recipe_json) FROM project_colors c JOIN projects p ON p.id = c.project_id JOIN users u ON u.id = p.user_id WHERE u.email = 'ana@exemplo.com'),
            (SELECT group_concat(m.id) FROM saved_mixes m JOIN users u ON u.id = m.user_id WHERE u.email = 'ana@exemplo.com'),
            (SELECT group_concat(s.id) FROM saved_palettes s JOIN users u ON u.id = s.user_id WHERE u.email = 'ana@exemplo.com'))",
    )
    .await
}

#[tokio::test]
async fn another_account_cannot_read_or_change_anything() {
    let app = app().await;
    let ana = register(&app, "ana").await;
    assert_eq!(
        form(&app, "/bancada/kit-basico", &ana, "").await.status(),
        StatusCode::SEE_OTHER
    );
    assert_eq!(
        upload(&app, &ana, "a.png", &png(64, 64)).await.status(),
        StatusCode::SEE_OTHER
    );
    let p = scalar(&app, "SELECT id FROM projects").await;
    let c = scalar(&app, "SELECT id FROM project_colors LIMIT 1").await;
    let paint = scalar(&app, "SELECT paint_id FROM user_paints LIMIT 1").await;
    form(
        &app,
        &format!("/projetos/{p}/salvar-paleta"),
        &ana,
        "name=x",
    )
    .await;
    form(
        &app,
        &format!("/projetos/{p}/cores/{c}/salvar-mistura"),
        &ana,
        "",
    )
    .await;
    let palette = scalar(&app, "SELECT id FROM saved_palettes").await;
    let mix = scalar(&app, "SELECT id FROM saved_mixes").await;

    let bruno = register(&app, "bruno").await;
    form(&app, "/bancada/kit-basico", &bruno, "").await;
    let before = snapshot(&app).await;

    for uri in [format!("/projetos/{p}"), format!("/projetos/{p}/imagem")] {
        let resp = send(&app, "GET", &uri, &bruno, "", Vec::new()).await;
        assert_eq!(resp.status(), StatusCode::NOT_FOUND, "{uri}");
    }

    let attacks = [
        (
            format!("/projetos/{p}/cores"),
            "target_hex=%23ff0000".to_string(),
        ),
        (
            format!("/projetos/{p}/cores/{c}/renomear"),
            "label=invadido".to_string(),
        ),
        (format!("/projetos/{p}/cores/{c}/excluir"), String::new()),
        (format!("/projetos/{p}/recalcular"), String::new()),
        (
            format!("/projetos/{p}/salvar-paleta"),
            "name=roubo".to_string(),
        ),
        (
            format!("/projetos/{p}/cores/{c}/salvar-mistura"),
            String::new(),
        ),
        (
            format!("/projetos/{p}/aplicar-paleta"),
            format!("palette_id={palette}"),
        ),
        (
            format!("/projetos/{p}/aplicar-mistura"),
            format!("mix_id={mix}"),
        ),
        (
            format!("/paletas/{palette}/aplicar"),
            format!("project_id={p}"),
        ),
        (
            format!("/misturas/{mix}/aplicar"),
            format!("project_id={p}"),
        ),
        (format!("/paletas/{palette}/excluir"), String::new()),
        (format!("/misturas/{mix}/excluir"), String::new()),
        (format!("/projetos/{p}/excluir"), String::new()),
    ];
    for (uri, body) in attacks {
        form(&app, &uri, &bruno, &body).await;
        assert_eq!(snapshot(&app).await, before, "IDOR em {uri}");
    }
    for (uri, body) in [
        (
            format!("/projetos/{p}/cores/{c}/lote"),
            r#"{"total_drops":40}"#.to_string(),
        ),
        (
            format!("/projetos/{p}/cores/{c}/receita"),
            format!(r#"{{"items":[{{"paint_id":"{paint}","drops":3}}]}}"#),
        ),
    ] {
        let resp = send(
            &app,
            "POST",
            &uri,
            &bruno,
            "application/json",
            body.into_bytes(),
        )
        .await;
        assert!(resp.status().is_client_error(), "{uri}: {}", resp.status());
        assert_eq!(snapshot(&app).await, before, "IDOR em {uri}");
    }
}

#[tokio::test]
async fn cross_site_posts_are_rejected() {
    let app = app().await;
    let ana = register(&app, "ana").await;
    for (name, value) in [
        ("sec-fetch-site", "cross-site"),
        ("origin", "http://atacante.example"),
    ] {
        let req = Request::builder()
            .method("POST")
            .uri("/sair")
            .header(header::HOST, "127.0.0.1:3000")
            .header(header::COOKIE, &ana)
            .header(name, value)
            .body(Body::empty())
            .unwrap();
        assert_eq!(
            app.router.handle(req).await.status(),
            StatusCode::FORBIDDEN,
            "{name}"
        );
    }
}

#[tokio::test]
async fn login_is_rate_limited_even_with_the_right_password() {
    let app = app().await;
    register(&app, "ana").await;
    for _ in 0..5 {
        let resp = form(
            &app,
            "/entrar",
            "",
            "email=ana%40exemplo.com&password=errada00",
        )
        .await;
        assert_eq!(resp.status(), StatusCode::UNPROCESSABLE_ENTITY);
    }
    let resp = form(
        &app,
        "/entrar",
        "",
        "email=ANA%40exemplo.com&password=segredo123",
    )
    .await;
    assert_eq!(resp.status(), StatusCode::TOO_MANY_REQUESTS);
}

#[tokio::test]
async fn sql_and_html_payloads_stay_as_plain_text() {
    let app = app().await;
    let resp = form(
        &app,
        "/entrar",
        "",
        "email=a%40b.com%27+OR+1%3D1--&password=x",
    )
    .await;
    assert!(resp.headers().get(header::SET_COOKIE).is_none());

    let ana = register(&app, "ana").await;
    upload(&app, &ana, "a.png", &png(64, 64)).await;
    let p = scalar(&app, "SELECT id FROM projects").await;
    let c = scalar(&app, "SELECT id FROM project_colors LIMIT 1").await;
    form(
        &app,
        &format!("/projetos/{p}/cores/{c}/renomear"),
        &ana,
        "label=%22%3E%3Cscript%3Ex%3C%2Fscript%3E",
    )
    .await;
    let resp = send(&app, "GET", &format!("/projetos/{p}"), &ana, "", Vec::new()).await;
    assert_eq!(resp.status(), StatusCode::OK);
    assert_eq!(resp.headers()["x-frame-options"], "DENY");
    let html = String::from_utf8(
        topcoat::router::to_bytes(resp.into_body(), usize::MAX)
            .await
            .unwrap()
            .to_vec(),
    )
    .unwrap();
    assert!(
        !html.contains("\"><script>x</script>"),
        "HTML do usuário saiu sem escape"
    );
}

#[tokio::test]
async fn upload_ignores_client_filename_and_refuses_bad_files() {
    let app = app().await;
    let ana = register(&app, "ana").await;

    // PDF disfarçado de PNG e imagem de dimensões absurdas não viram projeto.
    upload(&app, &ana, "a.png", b"%PDF-1.7 falso").await;
    upload(&app, &ana, "bomba.png", &png(13_000, 2)).await;
    assert_eq!(
        scalar(&app, "SELECT CAST(COUNT(*) AS TEXT) FROM projects").await,
        "0"
    );

    upload(&app, &ana, "../../fora.png", &png(64, 64)).await;
    let stored = scalar(&app, "SELECT image_path FROM projects").await;
    assert!(!stored.contains("fora") && !stored.contains('/'));
    assert!(app.dir.join(stored).is_file());
}

#[tokio::test]
async fn huge_drop_counts_are_refused() {
    let app = app().await;
    let ana = register(&app, "ana").await;
    form(&app, "/bancada/kit-basico", &ana, "").await;
    upload(&app, &ana, "a.png", &png(64, 64)).await;
    let p = scalar(&app, "SELECT id FROM projects").await;
    let c = scalar(&app, "SELECT id FROM project_colors LIMIT 1").await;
    let ids: Vec<String> = sqlx::query_scalar("SELECT paint_id FROM user_paints LIMIT 2")
        .fetch_all(app.db.pool())
        .await
        .unwrap();
    let body = format!(
        r#"{{"items":[{{"paint_id":"{}","drops":4294967295}},{{"paint_id":"{}","drops":4294967295}}]}}"#,
        ids[0], ids[1]
    );
    let resp = send(
        &app,
        "POST",
        &format!("/projetos/{p}/cores/{c}/receita"),
        &ana,
        "application/json",
        body.into_bytes(),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::UNPROCESSABLE_ENTITY);
}
