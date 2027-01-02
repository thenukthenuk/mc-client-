mod account;
mod language;
mod location;
mod migration;
mod selection;
mod terms;
#[cfg(test)]
pub(crate) mod test_support;
mod welcome;

pub(crate) use selection::{
    UNCREATED_CLUSTER, bundle_taken, default_selection,
    is_default_bundle, is_default_file, pkg_key, set_archive_selected,
};

pub use account::OnboardingAccount;
pub use language::OnboardingLanguage;
pub use location::OnboardingLocation;
pub use migration::OnboardingMigration;
pub use terms::OnboardingTerms;
pub use welcome::OnboardingWelcome;

use std::sync::atomic::{AtomicUsize, Ordering};

use freya::animation::*;
use freya::prelude::*;
use freya::router::{RouterContext, use_route};

use crate::Route;
use crate::components::{Button, Icon, IconType};
use crate::hooks::{has_migration_data, use_migration, use_onboarding_selection};
use crate::i18n::t;
use crate::theme::{colors, rounded, text_size};
use crate::ui::{border_all_color, entrance_motion_layer};

pub fn onboarding_step_index(route: &Route, has_migration: bool, picks_location: bool) -> usize {
    let location = usize::from(picks_location);
    match route {
        Route::OnboardingWelcome {} => 1,
        Route::OnboardingLocation {} => 2,
        Route::OnboardingTerms {} => 2 + location,
        Route::OnboardingMigration {} => 3 + location,
        Route::OnboardingAccount {} => 3 + location + usize::from(has_migration),
        _ => 0,
    }
}

static LAST_STEP: AtomicUsize = AtomicUsize::new(0);

const SLIDE_DISTANCE: f32 = 44.;

pub(crate) fn onboarding_slide(content: impl IntoElement) -> impl IntoElement {
    let route = use_route::<Route>();
    let migration_query = use_migration();
    let selection = use_onboarding_selection();
    let step = onboarding_step_index(
        &route,
        has_migration_data(&migration_query),
        *selection.picks_location.read(),
    );
    let reduce_motion = selection.reduce_motion;

    let direction = use_hook(|| {
        let prev = LAST_STEP.swap(step, Ordering::Relaxed);
        if step >= prev { 1.0_f32 } else { -1.0 }
    });

    let anim = use_animation(|conf| {
        conf.on_creation(OnCreation::Run);
        AnimNum::new(0., 1.)
            .time(320)
            .ease(Ease::Out)
            .function(Function::Cubic)
    });

    let anim_finished = *anim.has_run_yet().read() && !*anim.is_running().read();
    let motion = !*reduce_motion.read();

    use_side_effect_with_deps(&anim_finished, move |&finished| {
        if finished {
            Platform::get().current_window().request_redraw();
        }
    });

    let p = if anim_finished {
        1.0
    } else {
        anim.get().value()
    };
    let slide_x = if motion {
        direction * (1. - p) * SLIDE_DISTANCE
    } else {
        0.
    };
    let opacity = if motion && !anim_finished { p } else { 1. };

    rect()
        .width(Size::fill())
        .height(Size::flex(1.0))
        .child(entrance_motion_layer(slide_x, 0., opacity, content))
        .into_element()
}

const COMPACT_PAGE_WIDTH: f32 = 1100.;
const SHORT_PAGE_HEIGHT: f32 = 720.;

fn onboarding_needs_scroll(width: f32, height: f32) -> bool {
    width < COMPACT_PAGE_WIDTH || height < SHORT_PAGE_HEIGHT
}

pub(crate) fn onboarding_page(
    illustration: impl IntoElement,
    content: impl IntoElement,
    nav: impl IntoElement,
) -> impl IntoElement {
    // Below this width the illustration would squeeze the step into a sliver, so it drops out
    // and the step takes the whole width, scrolling if it is still too tall
    let size = *Platform::get().current_window().root_size.read();
    let compact = size.width < COMPACT_PAGE_WIDTH;
    let scrollable = onboarding_needs_scroll(size.width, size.height);

    let body = if compact {
        ScrollView::new()
            .width(Size::fill())
            .height(Size::fill())
            .child(
                rect()
                    .vertical()
                    .width(Size::fill())
                    .padding(Gaps::new(16., 40., 20., 40.))
                    .child(content),
            )
            .into_element()
    } else {
        let content = rect()
            .vertical()
            .width(Size::fill())
            .padding(Gaps::new(48., 80., 40., 24.))
            .child(content);
        let details = if scrollable {
            ScrollView::new()
                .width(Size::flex(1.0))
                .height(Size::fill())
                .child(content)
                .into_element()
        } else {
            rect()
                .width(Size::flex(1.0))
                .height(Size::fill())
                .vertical()
                .main_align(Alignment::Center)
                .child(content)
                .into_element()
        };
        rect()
            .horizontal()
            .width(Size::fill())
            .height(Size::fill())
            .content(Content::Flex)
            .child(
                rect()
                    .width(Size::flex(1.0))
                    .height(Size::fill())
                    .center()
                    .padding(Gaps::new_all(48.))
                    .child(illustration),
            )
            .child(details)
            .into_element()
    };

    rect()
        .vertical()
        .width(Size::fill())
        .height(Size::fill())
        .content(Content::Flex)
        .child(onboarding_slide(body))
        // Marks where scrolled content ends so it doesn't look cut off under the buttons
        .maybe_child(scrollable.then(|| {
            rect()
                .width(Size::fill())
                .height(Size::px(1.))
                .background(colors::component_border())
                .into_element()
        }))
        .child(nav)
        .into_element()
}

pub(crate) fn onboarding_illustration(icon: IconType) -> impl IntoElement {
    Icon::new(icon).size(240.).color(colors::fg_strong())
}

pub(crate) fn onboarding_nav(
    back: Option<Route>,
    next: Route,
    next_enabled: bool,
) -> impl IntoElement {
    onboarding_nav_action(back, t("solace.common.next"), next_enabled, move |()| {
        let _ = RouterContext::get().replace(next.clone());
    })
}

pub(crate) fn onboarding_nav_action(
    back: Option<Route>,
    next_label: &str,
    next_enabled: bool,
    on_next: impl FnMut(()) + 'static,
) -> impl IntoElement {
    let mut on_next = on_next;

    rect()
        .horizontal()
        .width(Size::fill())
        .main_align(Alignment::End)
        .cross_align(Alignment::Center)
        .spacing(12.)
        .padding(Gaps::new(0., 40., 32., 40.))
        .maybe_child(back.map(|route| {
            Button::new()
                .secondary()
                .width(Size::px(128.))
                .on_press(move |_| {
                    let _ = RouterContext::get().replace(route.clone());
                })
                .text(t("solace.common.back"))
                .into_element()
        }))
        .child(
            Button::new()
                .primary()
                .width(Size::px(140.))
                .enabled(next_enabled)
                .on_press(move |_| on_next(()))
                .text(next_label.to_string())
                .child(Icon::new(IconType::ArrowRight).size(16.)),
        )
        .into_element()
}

pub(crate) fn choice_row(
    title: &str,
    subtitle: &str,
    active: bool,
    on_press: impl FnMut(()) + 'static,
) -> Element {
    choice_row_sized(
        title,
        subtitle,
        active,
        Size::auto(),
        colors::fg_primary(),
        on_press,
    )
}

pub(crate) fn choice_row_sized(
    title: &str,
    subtitle: &str,
    active: bool,
    height: Size,
    fg: Color,
    on_press: impl FnMut(()) + 'static,
) -> Element {
    let mut on_press = on_press;
    let border_color = if active {
        fg
    } else {
        colors::component_border()
    };

    rect()
        .horizontal()
        .width(Size::fill())
        .height(height)
        .content(Content::Flex)
        .cross_align(Alignment::Center)
        .spacing(10.)
        .padding(Gaps::new_symmetric(8., 12.))
        .corner_radius(rounded(8.))
        .border(border_all_color(1., border_color))
        .a11y_role(AccessibilityRole::Button)
        .cursor(CursorIcon::Pointer)
        .on_press(move |_| on_press(()))
        .child(
            rect()
                .vertical()
                .width(Size::flex(1.0))
                .spacing(2.)
                .child(
                    label()
                        .text(title.to_string())
                        .font_size(text_size(13.))
                        .font_weight(FontWeight::MEDIUM)
                        .color(fg),
                )
                .maybe_child((!subtitle.is_empty()).then(|| {
                    label()
                        .text(subtitle.to_string())
                        .font_size(text_size(11.))
                        .color(fg)
                        .into_element()
                })),
        )
        .maybe_child(active.then(|| Icon::new(IconType::Check).size(15.).color(fg)))
        .into_element()
}

pub(crate) fn step_heading(title: &str, subtitle: &str) -> impl IntoElement {
    rect()
        .vertical()
        .width(Size::fill())
        .spacing(8.)
        .child(
            label()
                .text(title.to_string())
                .font_size(text_size(36.))
                .font_weight(FontWeight::BOLD)
                .color(colors::fg_primary()),
        )
        .child(
            label()
                .text(subtitle.to_string())
                .font_size(text_size(16.))
                .color(colors::fg_secondary()),
        )
        .into_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn onboarding_keeps_content_scrollable_in_wide_short_windows() {
        assert!(onboarding_needs_scroll(1240., 600.));
        assert!(onboarding_needs_scroll(820., 900.));
        assert!(!onboarding_needs_scroll(1240., 900.));
    }

    #[test]
    fn setup_runs_language_first_and_account_last() {
        let steps = [
            Route::OnboardingLanguage {},
            Route::OnboardingWelcome {},
            Route::OnboardingLocation {},
            Route::OnboardingTerms {},
            Route::OnboardingMigration {},
            Route::OnboardingAccount {},
        ];
        for (position, route) in steps.iter().enumerate() {
            assert_eq!(onboarding_step_index(route, true, true), position, "{route:?}");
        }
    }
}
