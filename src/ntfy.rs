//! Einziger Weg zu ntfy. Der Server steht in der .env, das Thema wählt jeder Nutzer selbst.

use std::time::Duration;

use bauhaus_kit::{config::var, AppError, AppResult};
use reqwest::{redirect::Policy, Client, StatusCode};
use serde_json::json;

pub struct Ntfy {
    http: Client,
    base: String,
    token: Option<String>,
    /// Öffentliche Adresse der App. Ein Tipp auf die Nachricht führt dorthin.
    public: Option<String>,
}

impl Ntfy {
    /// Ohne `NTFY_URL` gibt es keine Nachrichten.
    pub fn from_env() -> anyhow::Result<Option<Self>> {
        var("NTFY_URL").map(|base| Self::new(base, var("NTFY_TOKEN"), var("PUBLIC_URL"))).transpose()
    }

    pub fn new(base: String, token: Option<String>, public: Option<String>) -> anyhow::Result<Self> {
        let http = Client::builder().timeout(Duration::from_secs(10)).redirect(Policy::none()).build()?;
        Ok(Self { http, base, token, public: public.map(|p| p.trim_end_matches('/').to_string()) })
    }

    pub async fn send(&self, topic: &str, title: &str, message: &str) -> AppResult<()> {
        let mut body = json!({ "topic": topic, "title": title, "message": message, "tags": ["clapper"] });
        if let Some(public) = &self.public {
            body["click"] = json!(format!("{public}/#/starts"));
        }
        let mut request = self.http.post(&self.base).json(&body);
        if let Some(token) = &self.token {
            request = request.bearer_auth(token);
        }
        let resp = request.send().await.map_err(|err| {
            tracing::warn!(error = ?err.without_url(), "ntfy request failed");
            AppError::Upstream("ntfy ist gerade nicht erreichbar. Bitte NTFY_URL in der .env prüfen.".into())
        })?;
        match resp.status() {
            status if status.is_success() => Ok(()),
            StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => {
                Err(AppError::Upstream("ntfy erlaubt das Senden an dieses Thema nicht. Bitte NTFY_TOKEN in der .env und die Rechte in ntfy prüfen.".into()))
            }
            status => {
                tracing::warn!(%status, "ntfy answered with an error");
                Err(AppError::Upstream("ntfy hat die Nachricht nicht angenommen.".into()))
            }
        }
    }
}

/// So viel erlaubt ntfy selbst.
pub fn is_topic(topic: &str) -> bool {
    (1..=64).contains(&topic.len()) && topic.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}
