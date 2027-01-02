use freya::animation::{AnimNum, Ease, Function, OnCreation, OnFinish, use_animation};
use freya::{prelude::*, router::*};

use crate::AppAssets;
use crate::Route;
use crate::components::{Button, progress_track};
use crate::hooks::use_dispatch;
use crate::hooks::{
    terms_document, terms_is_loading, use_launcher, use_notifications_snapshot,
    use_settings_snapshot, use_splash, use_terms,
};
use crate::i18n::{t, tf};
use crate::theme::{colors, rounded, text_size};

/// Startup is a sequence of boolean gates, not measurable work, so the bar steps
/// once per gate the launcher clears instead of tracking bytes
const STARTUP_STEPS: u8 = 3;
const SPLASH_MS: u64 = 1800;
const GLOW: (u8, u8, u8) = (123, 92, 230);

#[derive(PartialEq)]
struct RecoveryActions {
    snapshots: usize,
}

impl Component for RecoveryActions {
    fn render(&self) -> impl IntoElement {
        let actions = use_dispatch();
        let snapshots = self.snapshots;

        let restore = actions.clone();

        let mut row = rect()
            .horizontal()
            .cross_align(Alignment::Center)
            .spacing(8.)
            .child(
                Button::new()
                    .secondary()
                    .small()
                    .on_press(|_| crate::recovery::open_data_folder())
                    .text(t("solace.startup.recovery.open_data_folder")),
            );

        if snapshots > 0 {
            row = row.child(
                Button::new()
                    .primary()
                    .small()
                    .on_press(move |_| crate::recovery::restore_latest(&restore))
                    .text(t("solace.startup.recovery.restore_backup")),
            );
        }

        row.child(
            Button::new()
                .danger()
                .small()
                .on_press(move |_| crate::recovery::reset(&actions))
                .text(t("solace.startup.recovery.reset_database")),
        )
    }
}

#[derive(PartialEq)]
pub struct Startup;

impl Component for Startup {
    fn render(&self) -> impl IntoElement {
        let launcher = use_launcher();
        let settings = use_settings_snapshot();
        let notifications = use_notifications_snapshot();
        let terms = use_terms();
        let splash = use_splash();

        // The logo stays up long enough to be seen, even on a fast PC
        let mut flashed = use_state(|| false);
        use_hook(move || {
            spawn(async move {
                tokio::time::sleep(std::time::Duration::from_millis(SPLASH_MS)).await;
                flashed.set(true);
            });
        });
        let flash_done = *flashed.read();

        let intro = use_animation(|conf| {
            conf.on_creation(OnCreation::Run);
            AnimNum::new(0., 1.)
                .time(620)
                .ease(Ease::Out)
                .function(Function::Cubic)
        });

        let pulse = use_animation(|conf| {
            conf.on_creation(OnCreation::Run);
            conf.on_finish(OnFinish::reverse());
            AnimNum::new(0.82, 1.0)
                .time(1600)
                .ease(Ease::InOut)
                .function(Function::Sine)
        });

        let logo = use_memo(|| AppAssets::get_bytes("logo.svg").unwrap_or_default());

        if launcher.needs_location && flash_done {
            let _ = RouterContext::get().replace(Route::OnboardingLanguage {});
            return rect().into_element();
        }

        if flash_done && launcher.ready && !terms_is_loading(&terms) {
            let document = terms_document(&terms);
            let required_terms = document.as_ref().map(|doc| doc.version).unwrap_or(1);
            let required_privacy = document
                .as_ref()
                .map(|doc| doc.privacy_version())
                .unwrap_or(1);

            let stale = settings.settings.accepted_tos_version < required_terms
                || settings.settings.accepted_privacy_version < required_privacy;

            let destination = if !settings.settings.seen_onboarding {
                Route::OnboardingLanguage {}
            } else if settings.settings.declined_tos {
                Route::Home {}
            } else if stale {
                Route::OnboardingTerms {}
            } else {
                Route::Home {}
            };

            let heading_to_onboarding = matches!(destination, Route::OnboardingLanguage { .. });
            let heading_to_terms = matches!(destination, Route::OnboardingTerms { .. });
            if !heading_to_onboarding || !launcher.fetching {
                // Raise the splash curtain so the hard route swap is hidden until Home settles onboarding animates itself
                if !heading_to_onboarding && !heading_to_terms {
                    let mut active = splash.active;
                    let mut home_ready = splash.home_ready;
                    home_ready.set(false);
                    active.set(true);
                }
                let _ = RouterContext::get().replace(destination);
                return rect().into_element();
            }
        }

        let active = notifications.inbox.iter().find(|entry| entry.is_loading);

        let (message, detail, step): (String, Option<String>, u8) =
            if let Some(err) = launcher.error.as_deref() {
                let step = if launcher.ready { 2 } else { 1 };
                (
                    t("solace.startup.error").to_string(),
                    Some(err.to_string()),
                    step,
                )
            } else if let Some(entry) = active {
                let detail = entry
                    .tasks
                    .iter()
                    .find(|t| t.total == 0 || t.current < t.total)
                    .map(|t| t.label.clone())
                    .or_else(|| entry.progress.map(|(c, t)| format!("{c} / {t}")));
                (entry.title.clone(), detail, 3)
            } else if launcher.ready {
                (t("solace.startup.fetching").to_string(), None, 2)
            } else {
                (t("solace.startup.starting").to_string(), None, 1)
            };

        let is_error = launcher.error.is_some();

        let appear = intro.get().value();
        let breath = pulse.read().value();

        let dot_color = if is_error {
            colors::danger()
        } else {
            colors::brand()
        };

        let filled = f32::from(step) / f32::from(STARTUP_STEPS + 1) * 100.;

        let progress = rect().width(Size::px(288.)).child(progress_track(
            filled,
            4.,
            dot_color,
            colors::fg_primary().with_a(30),
        ));

        let loading_row = rect()
            .horizontal()
            .cross_align(Alignment::Center)
            .spacing(9.)
            .child(
                rect()
                    .width(Size::px(8.))
                    .height(Size::px(8.))
                    .corner_radius(rounded(4.))
                    .background(dot_color),
            )
            .child(
                label()
                    .text(message)
                    .font_size(text_size(14.))
                    .color(colors::fg_primary().with_a(180)),
            );

        // A violet halo behind the mark, which pops in from slightly small
        let mark = 112. * (0.86 + 0.14 * appear);
        let halo = rect()
            .position(Position::new_absolute().top(75.).left(75.))
            .width(Size::px(70.))
            .height(Size::px(70.))
            .corner_radius(rounded(35.))
            .shadow(Shadow::from((
                0.,
                0.,
                90.,
                34.,
                Color::from_argb((95. * breath) as u8, GLOW.0, GLOW.1, GLOW.2),
            )));
        let emblem = rect()
            .width(Size::px(220.))
            .height(Size::px(220.))
            .center()
            .child(halo)
            .child(
                SvgViewer::new(("logo.svg", logo.read().cloned()))
                    .show_loader(false)
                    .width(Size::px(mark))
                    .height(Size::px(mark))
                    .color(Color::WHITE),
            );

        let mut content = rect()
            .center()
            .vertical()
            .spacing(14.)
            .child(emblem)
            .child(
                label()
                    .text("Solace Client")
                    .font_size(text_size(34.))
                    .font_weight(FontWeight::BOLD)
                    .color(Color::WHITE),
            );

        // Only a slow or failed start needs the progress details
        if flash_done || is_error {
            content = content.child(loading_row).child(progress);
        }

        if let Some(detail) = detail {
            content = content.child(
                label()
                    .text(detail)
                    .font_size(text_size(12.))
                    .max_lines(if is_error { 4 } else { 1 })
                    .color(colors::fg_secondary().with_a(180)),
            );
        }

        if is_error {
            content = content
                .child(rect().height(Size::px(6.)))
                .child(RecoveryActions {
                    snapshots: launcher.snapshots,
                })
                .child(
                    label()
                        .text(tf("solace.startup.data_safe", &[&launcher.data_dir]))
                        .font_size(text_size(11.))
                        .max_lines(2)
                        .color(colors::fg_secondary().with_a(130)),
                );
        }

        let content = content
            .position(Position::new_absolute())
            .width(Size::fill())
            .height(Size::fill())
            .center()
            .opacity(appear);

        rect()
            .width(Size::fill())
            .height(Size::fill())
            .background(Color::BLACK)
            .window_drag()
            .child(content)
            .into_element()
    }
}
