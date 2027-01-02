//! Official version covers from Mojang's patch notes feed. The list bundled
//! with the build covers older versions; this picks up releases made since.

use std::collections::HashMap;
use std::sync::{Once, RwLock};

const BASE: &str = "https://launchercontent.mojang.com";

static LIVE: RwLock<Option<HashMap<String, String>>> = RwLock::new(None);

pub fn live_cover(version: &str) -> Option<String> {
    LIVE.read()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()?
        .get(version)
        .cloned()
}

fn parse(feed: &serde_json::Value) -> HashMap<String, String> {
    let entries = feed.get("entries").and_then(|v| v.as_array());
    entries
        .into_iter()
        .flatten()
        .filter_map(|entry| {
            let version = entry.get("version")?.as_str()?;
            let path = entry.get("image")?.get("url")?.as_str()?;
            path.starts_with('/')
                .then(|| (version.to_string(), format!("{BASE}{path}")))
        })
        .collect()
}

/// Fetches the feed once per run. Offline, the bundled list is used.
pub fn refresh(client: solace_net::RequestClient) {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        tokio::spawn(async move {
            let url = format!("{BASE}/javaPatchNotes.json");
            let response = client
                .http()
                .get(&url)
                .timeout(std::time::Duration::from_secs(20))
                .send()
                .await
                .and_then(|r| r.error_for_status());
            let Ok(response) = response else { return };
            let Ok(bytes) = response.bytes().await else {
                return;
            };
            if let Ok(feed) = serde_json::from_slice(&bytes) {
                *LIVE.write().unwrap_or_else(|e| e.into_inner()) = Some(parse(&feed));
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_full_urls_from_the_feed() {
        let feed = serde_json::json!({ "entries": [
            { "version": "1.21.4", "image": { "url": "/images/a.jpeg" } },
            { "version": "bad" },
        ]});
        let covers = parse(&feed);
        assert_eq!(covers.len(), 1);
        assert_eq!(covers["1.21.4"], format!("{BASE}/images/a.jpeg"));
    }
}
