//! Radio Browser API client (https://api.radio-browser.info/).
//!
//! Follows the API's usage rules:
//! - a descriptive user agent (`AirglowFM/<version>`),
//! - servers picked at random from the mirror list at `all.api.radio-browser.info`, with
//!   failover to the next mirror when one fails,
//! - a click reported via `/json/url/{uuid}` every time the user starts a station.

pub mod models;
mod servers;

use std::time::Duration;

use reqwest::Client;
use serde::de::DeserializeOwned;

use crate::audio::USER_AGENT;
use models::{Category, ClickResult, SearchQuery, Station, VoteResult};
use servers::ServerPool;

const DEFAULT_LIMIT: u32 = 50;
const MAX_LIMIT: u32 = 200;

pub struct RadioBrowser {
    http: Client,
    servers: ServerPool,
}

#[derive(Clone, Copy, Debug)]
pub enum CategoryKind {
    Tags,
    Countries,
    Languages,
}

impl RadioBrowser {
    pub fn new() -> Result<Self, String> {
        let http = Client::builder()
            .user_agent(USER_AGENT)
            .connect_timeout(Duration::from_secs(5))
            .timeout(Duration::from_secs(15))
            .build()
            .map_err(|e| e.to_string())?;
        Ok(Self { servers: ServerPool::new(), http })
    }

    pub async fn search(&self, q: &SearchQuery) -> Result<Vec<Station>, String> {
        let (order, reverse) = q.order.api_params();
        let mut params: Vec<(&str, String)> = vec![
            ("order", order.into()),
            ("reverse", reverse.to_string()),
            ("hidebroken", q.hide_broken.to_string()),
            ("limit", q.limit.unwrap_or(DEFAULT_LIMIT).min(MAX_LIMIT).to_string()),
            ("offset", q.offset.unwrap_or(0).to_string()),
        ];
        let mut push = |key: &'static str, value: &Option<String>| {
            if let Some(v) = value.as_deref().map(str::trim).filter(|v| !v.is_empty()) {
                params.push((key, v.to_string()));
            }
        };
        push("name", &q.name);
        push("tag", &q.tag);
        push("countrycode", &q.countrycode);
        push("language", &q.language);
        push("codec", &q.codec);
        if let Some(b) = q.bitrate_min.filter(|b| *b > 0) {
            params.push(("bitrateMin", b.to_string()));
        }
        if q.tag.is_some() {
            params.push(("tagExact", "true".into()));
        }
        if q.language.is_some() {
            params.push(("languageExact", "true".into()));
        }
        let stations: Vec<Station> = self.get_json("/json/stations/search", &params).await?;
        // HLS streams aren't supported by the player yet.
        Ok(stations.into_iter().filter(|s| s.hls == 0).collect())
    }

    pub async fn categories(&self, kind: CategoryKind, limit: u32) -> Result<Vec<Category>, String> {
        let path = match kind {
            CategoryKind::Tags => "/json/tags",
            CategoryKind::Countries => "/json/countries",
            CategoryKind::Languages => "/json/languages",
        };
        let params = [
            ("order", "stationcount".to_string()),
            ("reverse", "true".to_string()),
            ("hidebroken", "true".to_string()),
            ("limit", limit.min(500).to_string()),
        ];
        let list: Vec<Category> = self.get_json(path, &params).await?;
        Ok(list.into_iter().filter(|c| !c.name.trim().is_empty() && c.stationcount > 0).collect())
    }

    pub async fn stations_by_uuid(&self, uuids: &[String]) -> Result<Vec<Station>, String> {
        if uuids.is_empty() {
            return Ok(Vec::new());
        }
        self.get_json("/json/stations/byuuid", &[("uuids", uuids.join(","))]).await
    }

    /// Counts a click for the station and returns its resolved stream URL, if the API gave one.
    pub async fn click(&self, uuid: &str) -> Result<Option<String>, String> {
        let r: ClickResult = self.get_json(&format!("/json/url/{}", encode_path(uuid)), &[]).await?;
        Ok((r.ok && !r.url.is_empty()).then_some(r.url))
    }

    pub async fn vote(&self, uuid: &str) -> Result<VoteResult, String> {
        self.get_json(&format!("/json/vote/{}", encode_path(uuid)), &[]).await
    }

    /// GET on the current mirror, falling back to the others in turn.
    async fn get_json<T: DeserializeOwned>(&self, path: &str, params: &[(&str, String)]) -> Result<T, String> {
        let candidates = self.servers.candidates(&self.http).await;
        let mut last_error = String::from("no Radio Browser servers available");
        for server in candidates {
            let url = format!("https://{server}{path}");
            let result =
                async { self.http.get(&url).query(params).send().await?.error_for_status()?.json::<T>().await }.await;
            match result {
                Ok(value) => {
                    self.servers.mark_good(&server);
                    return Ok(value);
                }
                Err(e) => {
                    log::warn!("Radio Browser mirror {server} failed: {e}");
                    // A 4xx means the request itself is wrong; another mirror won't help.
                    if e.status().is_some_and(|s| s.is_client_error()) {
                        return Err(e.without_url().to_string());
                    }
                    self.servers.mark_bad(&server);
                    last_error = e.without_url().to_string();
                }
            }
        }
        Err(last_error)
    }
}

/// Station UUIDs are hex and dashes; reject anything else rather than building odd paths.
fn encode_path(uuid: &str) -> String {
    uuid.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').collect()
}
