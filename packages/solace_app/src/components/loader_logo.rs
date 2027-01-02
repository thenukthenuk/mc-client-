use freya::prelude::*;
use solace_common::domain::GameLoader;

use super::AssetImage;
use crate::theme::colors;

/// Provider logos are the original files supplied for Solace Client. Return a
/// path only for providers with an explicit logo; unknown legacy loaders use
/// their initials instead of borrowing another provider's mark.
#[must_use]
pub fn loader_logo_path(loader: GameLoader) -> Option<&'static str> {
    match loader {
        GameLoader::Fabric => Some("loaders/fabric.png"),
        GameLoader::Forge => Some("loaders/forge.png"),
        GameLoader::NeoForge => Some("loaders/neoforge.png"),
        GameLoader::Quilt => Some("loaders/quilt.png"),
        GameLoader::Vanilla => Some("loaders/vanilla.png"),
        GameLoader::Ornithe => None,
    }
}

#[derive(Clone, Copy, PartialEq)]
pub struct LoaderLogo {
    pub loader: GameLoader,
    pub size: f32,
}

impl LoaderLogo {
    pub fn new(loader: GameLoader, size: f32) -> Self {
        Self { loader, size }
    }
}

impl Component for LoaderLogo {
    fn render(&self) -> impl IntoElement {
        let fallback: String = self
            .loader
            .to_string()
            .chars()
            .take(2)
            .collect::<String>()
            .to_uppercase();
        rect()
            .width(Size::px(self.size))
            .height(Size::px(self.size))
            .center()
            .maybe_child(loader_logo_path(self.loader).map(|path| {
                AssetImage::new(path, self.size).into_element()
            }))
            .maybe_child(
                (loader_logo_path(self.loader).is_none()).then(|| {
                    label()
                        .text(fallback)
                        .color(colors::fg_secondary())
                        .font_size(self.size * 0.42)
                        .into_element()
                }),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn every_provider_uses_its_own_bundled_logo() {
        let mut paths = HashSet::new();
        for loader in [
            GameLoader::Fabric,
            GameLoader::Quilt,
            GameLoader::Forge,
            GameLoader::NeoForge,
            GameLoader::Vanilla,
        ] {
            let path = loader_logo_path(loader).expect("provider logo path");
            assert!(
                crate::AppAssets::get(path).is_some(),
                "bundled loader logo is missing: {path}"
            );
            assert!(paths.insert(path), "two providers share {path}");
        }
        // Ornithe is a legacy Fabric loader and has no supplied logo of its own.
        assert_eq!(loader_logo_path(GameLoader::Ornithe), None);
    }
}
