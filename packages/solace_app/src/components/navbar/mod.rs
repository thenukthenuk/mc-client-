mod app_navbar;
mod onboarding_navbar;

pub use app_navbar::Navbar as AppNavbar;
pub use onboarding_navbar::OnboardingNavbar;

use freya::prelude::*;

use crate::components::{Button, Icon, IconType};
use crate::i18n::t;
use crate::theme::colors;

pub(crate) fn navbar_button(foreground: Option<Color>) -> Button {
    Button::new()
        .ghost()
        .foreground(foreground)
        .icon()
        .width(Size::px(36.))
        .height(Size::px(36.))
}

pub fn window_controls() -> impl IntoElement {
    window_controls_with(None, close_launcher)
}

pub(crate) fn close_launcher() {
    crate::view::chat::close_chat_window();
    crate::platform::close();
}

/// Windows caption buttons: flat, 46px wide, red when hovering close
pub fn window_controls_with(foreground: Option<Color>, on_close: fn()) -> impl IntoElement {
    rect()
        .horizontal()
        .main_align(Alignment::End)
        .cross_align(Alignment::Center)
        .layer(Layer::OverlayLevel(15))
        .child(CaptionButton {
            kind: Caption::Minimize,
            foreground,
            on_close,
        })
        .child(CaptionButton {
            kind: Caption::Maximize,
            foreground,
            on_close,
        })
        .child(CaptionButton {
            kind: Caption::Close,
            foreground,
            on_close,
        })
}

#[derive(Clone, Copy, PartialEq)]
enum Caption {
    Minimize,
    Maximize,
    Close,
}

struct CaptionButton {
    kind: Caption,
    foreground: Option<Color>,
    on_close: fn(),
}

impl PartialEq for CaptionButton {
    fn eq(&self, other: &Self) -> bool {
        self.kind == other.kind && self.foreground == other.foreground
    }
}

impl Component for CaptionButton {
    fn render(&self) -> impl IntoElement {
        let mut hovered = use_state(|| false);
        let kind = self.kind;
        let on_close = self.on_close;
        let hot = *hovered.read();

        let (fill, ink) = match (hot, kind) {
            (true, Caption::Close) => (Color::from_rgb(196, 43, 28), Color::WHITE),
            (true, _) => (
                colors::ghost_overlay_hover(),
                self.foreground.unwrap_or_else(colors::fg_primary),
            ),
            (false, _) => (
                Color::TRANSPARENT,
                self.foreground.unwrap_or_else(colors::fg_primary),
            ),
        };

        let glyph = match kind {
            Caption::Minimize => rect()
                .width(Size::px(10.))
                .height(Size::px(1.))
                .background(ink)
                .into_element(),
            Caption::Maximize => rect()
                .width(Size::px(10.))
                .height(Size::px(10.))
                .border(crate::ui::border_all_color(1., ink))
                .into_element(),
            Caption::Close => Icon::new(IconType::X).size(16.).color(ink).into_element(),
        };

        let name = match kind {
            Caption::Minimize => t("solace.components.navbar.minimize"),
            Caption::Maximize => t("solace.components.navbar.maximize"),
            Caption::Close => t("solace.common.close"),
        };

        rect()
            .width(Size::px(46.))
            .height(Size::px(32.))
            .center()
            .background(fill)
            .a11y_role(AccessibilityRole::Button)
            .a11y_alt(name)
            .cursor(CursorIcon::Pointer)
            .on_pointer_enter(move |_| hovered.set(true))
            .on_pointer_leave(move |_| hovered.set(false))
            .on_press(move |_| match kind {
                Caption::Minimize => {
                    Platform::get().with_window(Platform::window_id(), |win| {
                        win.set_minimized(true);
                    });
                }
                Caption::Maximize => {
                    Platform::get().with_window(Platform::window_id(), |win| {
                        win.set_maximized(!win.is_maximized());
                    });
                }
                Caption::Close => on_close(),
            })
            .child(glyph)
    }
}
