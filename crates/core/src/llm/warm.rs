//! A 1-token request as a recording starts that a model's answer follows:
//! a server that freed its weights while idle (Splash after 10 min, LM
//! Studio's auto-unload, Ollama's keep_alive) loads them while the user
//! still speaks. Splash, measured: cold 5.3–6.2 s, 3.4–3.8 s with a 2 s
//! head start; the gain is the head start.

use super::Client;
use crate::{config::Endpoint, lock};
use serde_json::json;
use std::time::{Duration, Instant};

/// A request this recent: the model is warm, no warm-up.
pub const IDLE: Duration = Duration::from_secs(60);

impl Client {
    /// The warm-up, unless a request went out within [`IDLE`] or the
    /// server is not on this machine (a cloud one stays warm, and bills
    /// it). Whether it was sent; its answer and errors are of no use.
    pub async fn prewarm(&self, ep: &Endpoint, model: &str) -> bool {
        if !super::is_local(&ep.url) || !self.due() {
            return false;
        }
        let body = json!({
            "model": model,
            "messages": [{"role": "user", "content": "hi"}],
            "max_tokens": 1,
            "stream": false,
        });
        let sent = (self.request(reqwest::Method::POST, ep, "chat/completions"))
            .json(&body)
            .send()
            .await;
        if let Err(e) = sent {
            log::debug!("prewarm: {e}");
        }
        true
    }

    /// No request within [`IDLE`]: true, and now counts as one.
    fn due(&self) -> bool {
        let mut last = lock(&self.used);
        if last.is_some_and(|t| t.elapsed() < IDLE) {
            return false;
        }
        *last = Some(Instant::now());
        true
    }

    /// A chat request goes out: the model is warm for [`IDLE`].
    pub(super) fn used_now(&self) {
        *lock(&self.used) = Some(Instant::now());
    }
}
