//! The 3D wardrobe room, rendered from the model into one picture that the live
//! player model stands in

use freya::prelude::*;

use crate::AppAssets;
use crate::components::PlayerModel;
use crate::theme::{colors, rounded, text_size};
use crate::utils::default_skin;

/// Covers its parent, behind whatever is laid on top
pub(super) fn room_backdrop() -> Element {
    static ROOM: std::sync::LazyLock<bytes::Bytes> = std::sync::LazyLock::new(|| {
        AppAssets::get_bytes("backgrounds/wardrobe.jpg").unwrap_or_default()
    });
    rect()
        .position(Position::new_absolute())
        .width(Size::fill())
        .height(Size::fill())
        .overflow(Overflow::Clip)
        .interactive(false)
        .child(
            ImageViewer::new(("wardrobe-room", ROOM.clone()))
                .width(Size::fill())
                .height(Size::fill())
                .aspect_ratio(AspectRatio::Max)
                .image_cover(ImageCover::Center),
        )
        .into_element()
}

/// An offline player in the room, wearing the skin the game will give them
pub(super) fn offline_room(name: &str, note: &str) -> Element {
    rect()
        .width(Size::fill())
        .height(Size::fill())
        .child(room_backdrop())
        .child(
            rect()
                .width(Size::fill())
                .height(Size::fill())
                .layer(Layer::Relative(4))
                .center()
                .spacing(10.)
                .child(
                    rect().width(Size::px(280.)).height(Size::percent(62.)).child(
                        PlayerModel::new("wardrobe-offline")
                            .skin(Some(default_skin(name)))
                            .yaw(0.4)
                            .draggable(true),
                    ),
                )
                .child(
                    rect()
                        .cross_align(Alignment::Center)
                        .padding(Gaps::new_symmetric(10., 18.))
                        .corner_radius(rounded(12.))
                        .background(colors::with_alpha(colors::page(), 225))
                        .child(
                            label()
                                .text(name.to_string())
                                .font_size(text_size(18.))
                                .font_weight(FontWeight::BOLD)
                                .color(colors::fg_primary()),
                        )
                        .child(
                            label()
                                .text(note.to_string())
                                .font_size(text_size(12.))
                                .color(colors::fg_secondary()),
                        ),
                ),
        )
        .into_element()
}
