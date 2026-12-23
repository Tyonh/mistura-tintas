//! Limite de taxa em memória para login e cadastro.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Máximo de chaves guardadas antes de descartar as expiradas.
const MAX_KEYS: usize = 10_000;

#[derive(Clone, Default)]
pub struct RateLimiter {
    hits: Arc<Mutex<HashMap<String, Vec<Instant>>>>,
}

impl RateLimiter {
    /// Registra a tentativa e devolve `false` se `key` já atingiu `max` dentro da janela.
    /// A tentativa é reservada antes de verificar a senha, então rajadas paralelas
    /// também são contidas.
    pub fn allow(&self, key: &str, max: usize, window: Duration) -> bool {
        let now = Instant::now();
        let mut hits = self.hits.lock().unwrap_or_else(|e| e.into_inner());
        if hits.len() >= MAX_KEYS {
            hits.retain(|_, v| v.iter().any(|t| now.duration_since(*t) < window));
        }
        let entry = hits.entry(key.to_string()).or_default();
        entry.retain(|t| now.duration_since(*t) < window);
        if entry.len() >= max {
            return false;
        }
        entry.push(now);
        true
    }

    /// Zera o contador de `key` (ex.: depois de um login correto).
    pub fn clear(&self, key: &str) {
        self.hits
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(key);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_after_max_and_clears() {
        let limiter = RateLimiter::default();
        let window = Duration::from_secs(60);
        assert!(limiter.allow("a", 2, window));
        assert!(limiter.allow("a", 2, window));
        assert!(!limiter.allow("a", 2, window));
        assert!(limiter.allow("b", 2, window));
        limiter.clear("a");
        assert!(limiter.allow("a", 2, window));
    }
}
