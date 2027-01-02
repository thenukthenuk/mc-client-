use freya::prelude::*;

use crate::components::{Icon, IconType, window_controls};
use crate::theme::{self, colors};

#[derive(PartialEq)]
pub struct OnboardingNavbar;

impl Component for OnboardingNavbar {
    fn render(&self) -> impl IntoElement {
        rect()
            .width(Size::fill())
            .height(Size::px(theme::NAVBAR_HEIGHT_PX))
            .child(
                rect()
                    .horizontal()
                    .width(Size::fill())
                    .height(Size::fill())
                    .content(Content::Flex)
                    .cross_align(Alignment::Center)
                    .padding(Gaps::new(0., 0., 0., 24.))
                    .child(logo())
                    .child(rect().width(Size::flex(1.0)).height(Size::fill()))
                    .child(window_controls()),
            )
            .child(
                rect()
                    .window_drag()
                    .width(Size::window_percent(100.))
                    .height(Size::px(theme::NAVBAR_HEIGHT_PX))
                    .position(Position::new_absolute().top(0.).left(0.).right(0.)),
            )
    }
}

fn logo() -> impl IntoElement {
    rect()
        .horizontal()
        .cross_align(Alignment::Center)
        .spacing(10.)
        .child(
            Icon::new(IconType::IconLogo)
                .size(22.)
                .color(colors::fg_primary()),
        )
        .child(
            label()
                .text("Solace Client")
                .font_size(theme::text_size(15.))
                .font_weight(FontWeight::BOLD)
                .color(colors::fg_primary()),
        )
        .child(
            label()
                .text(concat!("v", env!("CARGO_PKG_VERSION")))
                .font_size(theme::text_size(12.))
                .color(colors::fg_secondary()),
        )
}
