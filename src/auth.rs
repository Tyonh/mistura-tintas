use std::time::{Duration, SystemTime, UNIX_EPOCH};

use argon2::password_hash::rand_core::OsRng;
use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use argon2::Argon2;
use topcoat::{
    Result,
    context::Cx,
    cookie::{Cookie, Cookies, SameSite, cookies},
    session::{self, Token, TokenStore, TokenStoreFuture},
};
use uuid::Uuid;

use crate::db::Database;

#[derive(Debug, Clone)]
pub struct User {
    pub id: String,
    pub email: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AuthError {
    InvalidEmail,
    WeakPassword,
    PasswordMismatch,
    EmailAlreadyExists,
    InvalidCredentials,
    Internal(String),
}

impl AuthError {
    pub fn message(&self) -> &'static str {
        match self {
            Self::InvalidEmail => "Informe um endereço de e-mail válido.",
            Self::WeakPassword => "A senha precisa ter pelo menos 6 caracteres.",
            Self::PasswordMismatch => "As senhas digitadas não conferem.",
            Self::EmailAlreadyExists => "Já existe uma conta cadastrada com este e-mail.",
            Self::InvalidCredentials => "E-mail ou senha incorretos.",
            Self::Internal(_) => "Não foi possível processar sua solicitação. Tente novamente.",
        }
    }
}

/// TokenStore baseado em cookie HttpOnly + SameSite=Lax.
/// Em produção (COOKIE_SECURE=1), ativa o prefixo `__Host-` e `Secure`.
pub struct AppCookieTokenStore {
    name: &'static str,
    secure: bool,
}

impl AppCookieTokenStore {
    pub fn from_env() -> Self {
        let secure = matches!(
            std::env::var("COOKIE_SECURE").as_deref(),
            Ok("1") | Ok("true") | Ok("TRUE")
        );
        Self {
            name: "mistura_session",
            secure,
        }
    }

    pub fn for_testing() -> Self {
        Self {
            name: "mistura_session",
            secure: false,
        }
    }

    fn jar(&self, cx: &Cx) -> impl Cookies {
        cookies(cx)
            .override_same_site(SameSite::Lax)
            .override_http_only(true)
            .override_secure(self.secure)
            .override_path("/")
    }
}

impl TokenStore for AppCookieTokenStore {
    fn read<'a>(&'a self, cx: &'a Cx) -> TokenStoreFuture<'a, Option<Token>> {
        Box::pin(async move {
            let Some(cookie) = self.jar(cx).get(self.name) else {
                return Ok(None);
            };
            Ok(Token::decode(cookie.value_trimmed()).ok())
        })
    }

    fn write<'a>(
        &'a self,
        cx: &'a Cx,
        token: Token,
        max_age: Duration,
    ) -> TokenStoreFuture<'a, ()> {
        Box::pin(async move {
            let max_age = topcoat::cookie::time::Duration::try_from(max_age)?;
            self.jar(cx)
                .override_max_age(max_age)
                .add(Cookie::new(self.name, token.encode()));
            Ok(())
        })
    }

    fn delete<'a>(&'a self, cx: &'a Cx) -> TokenStoreFuture<'a, ()> {
        Box::pin(async move {
            self.jar(cx).remove(Cookie::new(self.name, ""));
            Ok(())
        })
    }
}

fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

pub fn normalize_email(raw: &str) -> Option<String> {
    let trimmed = raw.trim().to_lowercase();
    let (local, domain) = trimmed.split_once('@')?;
    if local.is_empty() || domain.len() < 3 || !domain.contains('.') || trimmed.contains(' ') {
        return None;
    }
    Some(trimmed)
}

pub fn hash_password(password: &str) -> std::result::Result<String, AuthError> {
    let salt = SaltString::generate(&mut OsRng);
    Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .map(|h| h.to_string())
        .map_err(|e| AuthError::Internal(e.to_string()))
}

pub fn verify_password(password: &str, hash: &str) -> bool {
    let Ok(parsed) = PasswordHash::new(hash) else {
        return false;
    };
    Argon2::default()
        .verify_password(password.as_bytes(), &parsed)
        .is_ok()
}

pub async fn register_user(
    db: &Database,
    raw_email: &str,
    password: &str,
    confirm_password: &str,
) -> std::result::Result<User, AuthError> {
    let email = normalize_email(raw_email).ok_or(AuthError::InvalidEmail)?;
    if password.chars().count() < 6 {
        return Err(AuthError::WeakPassword);
    }
    if password != confirm_password {
        return Err(AuthError::PasswordMismatch);
    }

    let password_hash = hash_password(password)?;
    let id = Uuid::new_v4().to_string();
    let created_at = now_unix().to_string();

    let res = sqlx::query(
        "INSERT INTO users (id, email, password_hash, created_at) VALUES (?, ?, ?, ?)",
    )
    .bind(&id)
    .bind(&email)
    .bind(&password_hash)
    .bind(&created_at)
    .execute(db.pool())
    .await;

    match res {
        Ok(_) => Ok(User { id, email }),
        Err(sqlx::Error::Database(db_err)) if db_err.is_unique_violation() => {
            Err(AuthError::EmailAlreadyExists)
        }
        Err(e) => Err(AuthError::Internal(e.to_string())),
    }
}

pub async fn authenticate_user(
    db: &Database,
    raw_email: &str,
    password: &str,
) -> std::result::Result<User, AuthError> {
    let email = normalize_email(raw_email).ok_or(AuthError::InvalidCredentials)?;
    let row: Option<(String, String, String)> = sqlx::query_as(
        "SELECT id, email, password_hash FROM users WHERE email = ?",
    )
    .bind(&email)
    .fetch_optional(db.pool())
    .await
    .map_err(|e| AuthError::Internal(e.to_string()))?;

    let Some((id, stored_email, stored_hash)) = row else {
        return Err(AuthError::InvalidCredentials);
    };

    if !verify_password(password, &stored_hash) {
        return Err(AuthError::InvalidCredentials);
    }

    Ok(User {
        id,
        email: stored_email,
    })
}

pub async fn create_session(cx: &Cx, db: &Database, user_id: &str) -> Result<()> {
    let sess = session::start(cx).await?;
    let now = now_unix();
    let expires_at = now + 30 * 24 * 3600;
    let created_at = now.to_string();

    sqlx::query(
        "INSERT INTO sessions (token_hash, user_id, expires_at, created_at) VALUES (?, ?, ?, ?)",
    )
    .bind(sess.token_hash.as_slice())
    .bind(user_id)
    .bind(expires_at)
    .bind(created_at)
    .execute(db.pool())
    .await
    .map_err(|e| topcoat::Error::msg(e.to_string()))?;

    Ok(())
}

pub async fn current_user(cx: &Cx, db: &Database) -> Result<Option<User>> {
    let Some(token_hash) = session::token_hash(cx).await? else {
        return Ok(None);
    };

    let now = now_unix();
    let row: Option<(String, String)> = sqlx::query_as(
        "SELECT u.id, u.email
         FROM sessions s
         INNER JOIN users u ON u.id = s.user_id
         WHERE s.token_hash = ? AND s.expires_at > ?",
    )
    .bind(token_hash.as_slice())
    .bind(now)
    .fetch_optional(db.pool())
    .await
    .map_err(|e| topcoat::Error::msg(e.to_string()))?;

    Ok(row.map(|(id, email)| User { id, email }))
}

pub async fn destroy_session(cx: &Cx, db: &Database) -> Result<()> {
    if let Some(hash) = session::stop(cx).await? {
        sqlx::query("DELETE FROM sessions WHERE token_hash = ?")
            .bind(hash.as_slice())
            .execute(db.pool())
            .await
            .map_err(|e| topcoat::Error::msg(e.to_string()))?;
    }
    Ok(())
}
