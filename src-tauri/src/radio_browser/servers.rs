//! Mirror selection for the Radio Browser API.

use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use reqwest::Client;

use super::models::ServerEntry;

/// The round-robin DNS name that lists every mirror; also our last-resort fallback.
const DISCOVERY_HOST: &str = "all.api.radio-browser.info";
/// Re-fetch the mirror list after this long.
const LIST_TTL: Duration = Duration::from_secs(6 * 60 * 60);
/// A failed mirror is tried last for this long.
const BAD_FOR: Duration = Duration::from_secs(10 * 60);

#[derive(Default)]
struct State {
    /// Shuffled mirror host names.
    servers: Vec<String>,
    fetched_at: Option<Instant>,
    /// Mirror that answered last; tried first.
    current: Option<String>,
    bad: Vec<(String, Instant)>,
}

pub struct ServerPool {
    state: Mutex<State>,
}

impl ServerPool {
    pub fn new() -> Self {
        Self { state: Mutex::new(State::default()) }
    }

    /// Mirrors in the order to try them: the last good one, then the rest (failed ones last),
    /// and finally the discovery host itself.
    pub async fn candidates(&self, http: &Client) -> Vec<String> {
        let stale = {
            let s = self.lock();
            s.servers.is_empty() || s.fetched_at.is_none_or(|t| t.elapsed() > LIST_TTL)
        };
        if stale {
            match fetch_server_list(http).await {
                Ok(mut list) if !list.is_empty() => {
                    shuffle(&mut list);
                    let mut s = self.lock();
                    s.servers = list;
                    s.fetched_at = Some(Instant::now());
                }
                Ok(_) => log::warn!("Radio Browser mirror list was empty"),
                Err(e) => log::warn!("can't fetch Radio Browser mirror list: {e}"),
            }
        }

        let s = self.lock();
        let now = Instant::now();
        let is_bad = |name: &str| s.bad.iter().any(|(b, at)| b == name && now.duration_since(*at) < BAD_FOR);
        let mut order: Vec<String> = Vec::with_capacity(s.servers.len() + 2);
        if let Some(cur) = s.current.as_ref().filter(|c| !is_bad(c)) {
            order.push(cur.clone());
        }
        let (bad, good): (Vec<&String>, Vec<&String>) = s.servers.iter().partition(|n| is_bad(n));
        for name in good.into_iter().chain(bad) {
            if !order.contains(name) {
                order.push(name.clone());
            }
        }
        if !order.iter().any(|n| n == DISCOVERY_HOST) {
            order.push(DISCOVERY_HOST.to_string());
        }
        order
    }

    pub fn mark_good(&self, name: &str) {
        let mut s = self.lock();
        s.current = Some(name.to_string());
        s.bad.retain(|(b, _)| b != name);
    }

    pub fn mark_bad(&self, name: &str) {
        let mut s = self.lock();
        if s.current.as_deref() == Some(name) {
            s.current = None;
        }
        s.bad.retain(|(b, _)| b != name);
        s.bad.push((name.to_string(), Instant::now()));
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
}

async fn fetch_server_list(http: &Client) -> Result<Vec<String>, reqwest::Error> {
    let entries: Vec<ServerEntry> =
        http.get(format!("https://{DISCOVERY_HOST}/json/servers")).send().await?.error_for_status()?.json().await?;
    let mut names: Vec<String> = entries
        .into_iter()
        .map(|e| e.name.trim().to_ascii_lowercase())
        .filter(|n| n.ends_with(".radio-browser.info"))
        .collect();
    names.sort();
    names.dedup();
    Ok(names)
}

/// Fisher–Yates with a small xorshift seeded from the clock; good enough to spread load.
fn shuffle<T>(items: &mut [T]) {
    let mut seed = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(1) | 1;
    for i in (1..items.len()).rev() {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        items.swap(i, (seed % (i as u64 + 1)) as usize);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shuffle_keeps_items() {
        let mut v: Vec<u32> = (0..20).collect();
        shuffle(&mut v);
        let mut sorted = v.clone();
        sorted.sort();
        assert_eq!(sorted, (0..20).collect::<Vec<_>>());
    }

    #[test]
    fn bad_mirrors_go_last_and_good_one_first() {
        let pool = ServerPool::new();
        {
            let mut s = pool.lock();
            s.servers = vec![
                "a.api.radio-browser.info".into(),
                "b.api.radio-browser.info".into(),
                "c.api.radio-browser.info".into(),
            ];
            s.fetched_at = Some(Instant::now());
        }
        pool.mark_bad("a.api.radio-browser.info");
        pool.mark_good("c.api.radio-browser.info");
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let order = rt.block_on(pool.candidates(&Client::new()));
        assert_eq!(
            order,
            vec!["c.api.radio-browser.info", "b.api.radio-browser.info", "a.api.radio-browser.info", DISCOVERY_HOST]
        );
    }
}
