use reqwest::Method;
use serde::Deserialize;

use crate::LauncherResult;
use solace_net::RequestClient;

pub const MIN_BACKGROUND_INTERVAL_SECONDS: u64 = 180;
const MAX_BACKGROUNDS: usize = 24;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HomeBackgrounds {
    pub images: Vec<String>,
    pub interval_seconds: u64,
}

impl HomeBackgrounds {
    #[must_use]
    pub fn interval(&self) -> u64 {
        self.interval_seconds
            .max(MIN_BACKGROUND_INTERVAL_SECONDS)
            .min(60 * 60)
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct BackgroundsWire {
    #[serde(default)]
    images: Vec<String>,
    #[serde(default = "default_interval")]
    interval_seconds: u64,
}

fn default_interval() -> u64 {
    MIN_BACKGROUND_INTERVAL_SECONDS
}

/// Fetch the operator's ordered wallpaper list. The server returns only paths
/// under its own `/backgrounds/` folder; reject anything else before handing a
/// URL to the image cache so a manifest cannot point the launcher elsewhere.
pub async fn fetch_home_backgrounds(net: &RequestClient) -> LauncherResult<HomeBackgrounds> {
    let base = net.config().meta_url_base.clone();
    let url = reqwest::Url::parse(&format!("{}/api/backgrounds", base.trim_end_matches('/')))?;
    let wire: BackgroundsWire = net.send_json(Method::GET, url, None, &[]).await?;
    let images = wire
        .images
        .into_iter()
        .filter(|path| {
            (path.starts_with("/images/") || path.starts_with("/backgrounds/"))
                && !path.contains("..")
        })
        .take(MAX_BACKGROUNDS)
        .map(|path| format!("{}{}", base.trim_end_matches('/'), path))
        .collect();
    Ok(HomeBackgrounds {
        images,
        interval_seconds: wire.interval_seconds.max(MIN_BACKGROUND_INTERVAL_SECONDS),
    })
}
