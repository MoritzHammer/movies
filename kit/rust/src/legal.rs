//! Impressum und Datenschutz ohne Anmeldung unter `/ext`, und für den Admin, was dort noch fehlt.
//!
//! `Legal::new(&kit, include_str!("legal.json"))`, dazu `.merge(legal.routes())` unter `/api` und `Ext::open(legal.links())`.

use std::sync::Arc;

use axum::{extract::State, response::Html, routing::get, Json, Router};
use serde_json::{json, Value};

use crate::{
    legal_page::{Facts, Operator},
    AppResult, CurrentUser, Kit,
};

/// Unter dieser Adresse liegen die Seiten, am Proxy gilt dafür schon die Ausnahme für `/ext`.
pub const BASE: &str = "/ext";

#[derive(Clone)]
pub struct Legal {
    kit: Kit,
    facts: Arc<Facts>,
    operator: Arc<Operator>,
}

impl Legal {
    pub fn new(kit: &Kit, facts: &str) -> anyhow::Result<Self> {
        Self::with(kit, facts, Operator::from_env().map_err(anyhow::Error::msg)?)
    }

    pub fn with(kit: &Kit, facts: &str, operator: Operator) -> anyhow::Result<Self> {
        let legal = Self { kit: kit.clone(), facts: Arc::new(Facts::parse(facts).map_err(anyhow::Error::msg)?), operator: Arc::new(operator) };
        let missing = legal.missing();
        if !missing.is_empty() {
            tracing::warn!("Impressum und Datenschutz sind unvollständig, es fehlt: {}", missing.join(", "));
        }
        Ok(legal)
    }

    /// Ohne öffentliche Seiten braucht ein privater Kreis kein Impressum, dann fehlt auch nichts.
    fn missing(&self) -> Vec<&'static str> {
        if self.facts.public { self.operator.missing() } else { Vec::new() }
    }

    /// Ohne Anmeldung: `/ext/impressum` und `/ext/datenschutz`.
    pub fn links(&self) -> Router {
        Router::new()
            .route("/impressum", get(|State(l): State<Self>| async move { Html(l.facts.imprint(&l.operator, BASE)) }))
            .route("/datenschutz", get(|State(l): State<Self>| async move { Html(l.facts.privacy(&l.operator, BASE)) }))
            .with_state(self.clone())
    }

    /// Hinter der Anmeldung: `GET /legal` für den Admin.
    pub fn routes(&self) -> Router {
        Router::new().route("/legal", get(status)).with_state(self.clone())
    }
}

async fn status(State(legal): State<Legal>, user: CurrentUser) -> AppResult<Json<Value>> {
    legal.kit.require_admin(&user)?;
    Ok(Json(json!({ "missing": legal.missing() })))
}
