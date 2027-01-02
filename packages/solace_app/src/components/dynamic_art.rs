use std::path::PathBuf;
use std::collections::HashMap;
use std::sync::LazyLock;

use bytes::Bytes;
use freya::animation::{
    AnimNum, Ease, Function, OnChange, OnCreation, OnFinish, use_animation_with_dependencies,
};
use freya::prelude::*;
use solace_common::domain::GameLoader;
use solace_common::version::format_mc_version;
use solace_common::{VersionKey, parse_mc_version};
use solace_core::clusters::Cluster;
use solace_core::images::{DEFAULT_IMAGE_EDGE, PREVIEW_IMAGE_EDGE};

use crate::AppAssets;
use crate::hooks::{
    loaded_image, resolve_art_url, settled_or_loading, use_cached_image, use_local_image,
    use_version_art, use_version_metadata,
};
use crate::layout::DEFAULT_COVER_ASSET;
use crate::theme::colors;
use crate::ui::ImageFallbackExt;

pub const ART_PREVIEW_EDGE: u32 = PREVIEW_IMAGE_EDGE;

#[derive(PartialEq, Clone)]
pub struct DynamicArt {
    major: Option<u32>,
    key: Option<VersionKey>,
    loader: Option<GameLoader>,
    cover: Option<PathBuf>,
    cover_picked: bool,
    max_edge: u32,
    preview_edge: Option<u32>,
    url: Option<String>,
    skeleton: bool,
    /// Bundled picture used instead of the gray cover
    fallback_asset: Option<&'static str>,
}

impl DynamicArt {
    pub fn for_version(major: u32, key: Option<VersionKey>, loader: Option<GameLoader>) -> Self {
        Self {
            major: Some(major),
            key,
            loader,
            ..Self::fallback()
        }
    }

    pub fn for_cluster(cluster: &Cluster) -> Self {
        let parsed = parse_mc_version(&cluster.mc_version);
        Self {
            major: parsed.as_ref().map(|p| p.major),
            key: parsed.and_then(|p| p.key()),
            loader: Some(cluster.mc_loader),
            cover: cluster.cover_file(),
            ..Self::fallback()
        }
    }

    pub fn for_url(url: String) -> Self {
        Self {
            url: Some(url),
            ..Self::fallback()
        }
    }

    /// Art bundled with the launcher instead of an image fetched from a URL.
    pub fn bundled(path: &'static str) -> Self {
        Self {
            url: Some(format!("bundled:{path}")),
            ..Self::fallback()
        }
    }

    pub fn fallback() -> Self {
        Self {
            major: None,
            key: None,
            loader: None,
            cover: None,
            cover_picked: false,
            max_edge: DEFAULT_IMAGE_EDGE,
            preview_edge: None,
            url: None,
            skeleton: false,
            fallback_asset: None,
        }
    }

    #[must_use]
    pub fn cover(mut self, cover: Option<PathBuf>) -> Self {
        self.cover = cover;
        self
    }

    #[must_use]
    pub fn picked_cover(mut self, cover: Option<PathBuf>) -> Self {
        self.cover = cover;
        self.cover_picked = true;
        self
    }

    #[must_use]
    pub fn skeleton(mut self, skeleton: bool) -> Self {
        self.skeleton = skeleton;
        self
    }

    #[must_use]
    pub fn max_edge(mut self, max_edge: u32) -> Self {
        self.max_edge = max_edge;
        self
    }

}

impl DynamicArt {
    /// Shows `asset` instead of the gray cover when there is no official art
    pub fn or_bundled(mut self, asset: &'static str) -> Self {
        self.fallback_asset = Some(asset);
        if self.url.as_deref() == Some(&format!("bundled:{DEFAULT_COVER_ASSET}")) {
            self.url = Some(format!("bundled:{asset}"));
        }
        self
    }
}

pub fn use_art_bytes(art: &DynamicArt) -> (String, Bytes) {
    let max_edge = art.max_edge;
    use_resolved_art(art)
        .unwrap_or_else(|| (format!("{max_edge}|{DEFAULT_COVER_ASSET}"), bundled_art()))
}

fn bundled_art() -> Bytes {
    static ART: LazyLock<Bytes> =
        LazyLock::new(|| AppAssets::get_bytes(DEFAULT_COVER_ASSET).unwrap_or_default());
    ART.clone()
}

/// Mojang's launcher publishes one header image for each version in its patch
/// notes feed. Keep the URL lookup in the binary so a fresh install can show
/// version art before the Solace metadata server is reachable.
fn mojang_version_covers() -> &'static HashMap<String, String> {
    static COVERS: LazyLock<HashMap<String, String>> = LazyLock::new(|| {
        let value: serde_json::Value = serde_json::from_str(include_str!(
            "../../assets/data/mojang_version_covers.json"
        ))
        .unwrap_or(serde_json::Value::Null);
        value
            .get("covers")
            .and_then(serde_json::Value::as_object)
            .map(|covers| {
                covers
                    .iter()
                    .filter_map(|(version, url)| {
                        Some((version.clone(), url.as_str()?.to_string()))
                    })
                    .collect()
            })
            .unwrap_or_default()
    });
    &COVERS
}

fn mojang_cover(major: Option<u32>, key: Option<VersionKey>) -> Option<String> {
    let (major, (minor, patch)) = major.zip(key)?;
    let version = format_mc_version(major, minor, patch);
    if let Some(name) = update_cover(&version) {
        return Some(format!("bundled:covers/{name}.jpg"));
    }
    crate::mojang_art::live_cover(&version)
        .or_else(|| mojang_version_covers().get(&version).cloned())
}

/// The key art of the update a version belongs to
fn update_cover(version: &str) -> Option<&'static str> {
    let mut parts = version.split('.').map(|p| p.parse::<u32>().unwrap_or(0));
    let (major, minor, patch) = (
        parts.next()?,
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
    );
    Some(match (major, minor, patch) {
        (1, 12, _) => "world_color",
        (1, 13, _) => "aquatic",
        (1, 14, _) => "village",
        (1, 15, _) => "bees",
        (1, 16, _) => "nether",
        (1, 17 | 18, _) => "caves",
        (1, 19, _) => "wild",
        (1, 20, _) => "trails",
        (1, 21, 0 | 1) => "tricky",
        (1, 21, 2 | 3) => "bravery",
        (1, 21, 4) => "garden",
        (1, 21, 5) => "spring",
        (1, 21, 6..=8) => "skies",
        (1, 21, 9 | 10) => "copper",
        (1, 21, _) => "mayhem",
        (26, 1, _) => "tiny",
        (26, 2, _) => "chaos",
        (26, 3, _) => "wilderness",
        (26, 4, _) => "freeze",
        _ => return None,
    })
}

fn use_resolved_art(art: &DynamicArt) -> Option<(String, Bytes)> {
    let DynamicArt {
        major,
        key,
        loader,
        cover,
        cover_picked,
        max_edge,
        preview_edge,
        url,
        skeleton: _,
        fallback_asset,
    } = art.clone();

    let cover_query = use_local_image(
        cover.clone().unwrap_or_default(),
        max_edge,
        cover_picked,
        false,
    );

    let cover_bytes = cover.as_ref().and_then(|path| {
        settled_or_loading(&cover_query)
            .filter(|bytes: &Bytes| !bytes.is_empty())
            .map(|bytes| (format!("{max_edge}|{}", path.display()), bytes))
    });

    let curated = use_version_metadata(major, key, loader);
    let candidates = use_version_art(major, key);
    // A chosen address wins, then the version's own artwork
    let named = url.clone().or_else(|| mojang_cover(major, key));
    // The narrow new-instance panel takes the tall crop of the same artwork
    let named = match named {
        Some(path) if fallback_asset.is_some() && path.starts_with("bundled:covers/") => {
            Some(path.replace(".jpg", "-tall.jpg"))
        }
        other => other,
    };
    let bundled_path = named.as_deref().and_then(|url| url.strip_prefix("bundled:"));
    let bundled_bytes = bundled_path.and_then(|path| {
        let bytes = AppAssets::get_bytes(path)?;
        (!bytes.is_empty()).then(|| (format!("{max_edge}|bundled:{path}"), bytes))
    });
    let art_url = match bundled_path {
        Some(_) => None,
        None => named
            .clone()
            .or_else(|| resolve_art_url(curated.as_ref(), &candidates)),
    };

    let image_query = use_cached_image(art_url.clone(), max_edge);

    let preview_edge = preview_edge.filter(|edge| *edge != max_edge);
    let preview_query = match preview_edge {
        Some(edge) => use_cached_image(art_url.clone(), edge),
        None => use_cached_image(None, 0),
    };

    let full = loaded_image(art_url.as_deref(), &image_query)
        .map(|(url, bytes)| (format!("{max_edge}|{url}"), bytes));
    let preview = || {
        let edge = preview_edge?;
        loaded_image(art_url.as_deref(), &preview_query)
            .map(|(url, bytes)| (format!("{edge}|{url}"), bytes))
    };

    cover_bytes.or(full).or_else(preview).or(bundled_bytes)
}

impl Component for DynamicArt {
    fn render(&self) -> impl IntoElement {
        let resolved = use_resolved_art(self);
        let show_skeleton = self.skeleton && resolved.is_none();

        let pulse = use_animation_with_dependencies(&show_skeleton, |conf, show| {
            conf.on_change(OnChange::Rerun);

            if *show {
                conf.on_creation(OnCreation::Run);
                conf.on_finish(OnFinish::reverse());
            }

            AnimNum::new(0.4, 0.9)
                .time(800)
                .ease(Ease::InOut)
                .function(Function::Sine)
        });
        let pulse_v = pulse.read().value();

        if show_skeleton {
            return rect()
                .width(Size::fill())
                .height(Size::fill())
                .background(colors::component_bg())
                .opacity(pulse_v)
                .into_element();
        }

        let max_edge = self.max_edge;
        let asset = self.fallback_asset;
        let (key, bytes) = resolved.unwrap_or_else(|| {
            if let Some(asset) = asset
                && let Some(bytes) = AppAssets::get_bytes(asset)
            {
                return (format!("{max_edge}|{asset}"), bytes);
            }
            (
                format!("{max_edge}|{DEFAULT_COVER_ASSET}"),
                bundled_art(),
            )
        });

        ImageViewer::new((key, bytes))
            .width(Size::fill())
            .height(Size::fill())
            .aspect_ratio(AspectRatio::Max)
            .image_cover(ImageCover::Center)
            .fallback(rect().width(Size::fill()).height(Size::fill()))
            .into_element()
    }
}
