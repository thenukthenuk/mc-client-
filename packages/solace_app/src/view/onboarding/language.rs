use freya::animation::*;
use freya::prelude::*;
use freya::router::RouterContext;

use crate::components::{Icon, IconType, ScrollArea};
use crate::hooks::{use_dispatch, use_onboarding_selection, use_settings_snapshot};
use crate::routes::Route;
use crate::theme::{colors, rounded, text_size};
use crate::translations;

const DIM: (u8, u8, u8) = (112, 112, 112);

/// First-run language picker: the names on the left, a greeting on the right
/// that speaks whichever language the pointer is on
#[derive(PartialEq)]
pub struct OnboardingLanguage;

impl Component for OnboardingLanguage {
    fn render(&self) -> impl IntoElement {
        let current = use_settings_snapshot().settings.language;
        let hovered = use_state(|| None::<Option<String>>);
        let shown = hovered.read().clone().unwrap_or_else(|| current.clone());

        let rows: Vec<Element> = translations::setup_choices()
            .into_iter()
            .enumerate()
            .map(|(position, code)| {
                LanguageName {
                    position,
                    selected: code == current,
                    code,
                    hovered,
                }
                .into_element()
            })
            .collect();

        // The mark breathes gently
        let float = use_animation(|conf| {
            conf.on_creation(OnCreation::Run);
            conf.on_finish(OnFinish::reverse());
            AnimNum::new(0., 1.)
                .time(2200)
                .ease(Ease::InOut)
                .function(Function::Sine)
        });
        let lift = float.read().value();

        rect()
            .horizontal()
            .width(Size::fill())
            .height(Size::fill())
            .content(Content::Flex)
            .child(
                rect()
                    .width(Size::px(420.))
                    .height(Size::fill())
                    .padding(Gaps::new(16., 0., 24., 104.))
                    .child(
                        ScrollArea::new()
                            .width(Size::fill())
                            .height(Size::fill())
                            .children(rows),
                    ),
            )
            .child(
                rect()
                    .vertical()
                    .width(Size::flex(1.0))
                    .height(Size::fill())
                    .content(Content::Flex)
                    .cross_align(Alignment::End)
                    .padding(Gaps::new(0., 96., 72., 0.))
                    .child(
                        rect()
                            .width(Size::fill())
                            .height(Size::flex(1.0))
                            .center()
                            .child(
                                rect()
                                    .margin(Gaps::new(0., 0., lift * 18., 0.))
                                    .corner_radius(rounded(70.))
                                    .shadow(Shadow::from((
                                        0.,
                                        0.,
                                        90. + lift * 40.,
                                        20.,
                                        Color::from_argb((55. + lift * 45.) as u8, 123, 92, 230),
                                    )))
                                    .child(
                                        Icon::new(IconType::IconLogo)
                                            .size(130.)
                                            .color(Color::WHITE),
                                    ),
                            ),
                    )
                    .child(
                        label()
                            .text(translations::setup_text(
                                shown.as_deref(),
                                "solace.onboarding.language.hello",
                            ))
                            .font_size(text_size(44.))
                            .font_weight(FontWeight::BOLD)
                            .color(Color::WHITE),
                    )
                    .child(
                        label()
                            .text(translations::setup_text(
                                shown.as_deref(),
                                "solace.onboarding.language.choose",
                            ))
                            .font_size(text_size(16.))
                            .color(colors::fg_secondary()),
                    ),
            )
    }
}

#[derive(PartialEq)]
struct LanguageName {
    position: usize,
    code: Option<String>,
    selected: bool,
    hovered: State<Option<Option<String>>>,
}

impl Component for LanguageName {
    fn render(&self) -> impl IntoElement {
        let dispatch = use_dispatch();
        let mut chosen = use_onboarding_selection().language;
        let mut hovered = self.hovered;
        let code = self.code.clone();
        let hover_code = self.code.clone();
        let hot = hovered.read().as_ref() == Some(&self.code);
        let (name, _) = translations::names(self.code.as_deref());
        // One line each, as in "Português", not "Português (Portugal)"
        let name = name.split(" (").next().unwrap_or_default().to_string();

        // Names slide in one after another
        let delay = self.position as u64 * 35;
        let enter = use_animation(move |conf| {
            conf.on_creation(OnCreation::Run);
            let total = delay + 320;
            AnimNum::new(-(delay as f32) / 320., 1.)
                .time(total)
                .ease(Ease::Out)
                .function(Function::Cubic)
        });
        let shown = enter.read().value().clamp(0., 1.);

        rect()
            .horizontal()
            .opacity(shown)
            .margin(Gaps::new(0., 0., 0., (1. - shown) * -40.))
            .height(Size::px(40.))
            .cross_align(Alignment::Center)
            .spacing(24.)
            .padding(Gaps::new(0., 0., 0., if hot { 20. } else { 0. }))
            .a11y_role(AccessibilityRole::Button)
            .cursor(CursorIcon::Pointer)
            .on_pointer_enter(move |_| hovered.set(Some(hover_code.clone())))
            .on_press(move |_| {
                let code = code.clone();
                chosen.set(code.clone());
                translations::select(code.clone());
                dispatch.edit_settings(|settings| settings.language = code);
                let _ = RouterContext::get().replace(Route::OnboardingWelcome {});
            })
            .child(
                label()
                    .text(name)
                    .font_size(text_size(28.))
                    .font_weight(FontWeight::BOLD)
                    .color(if hot {
                        Color::WHITE
                    } else {
                        Color::from_rgb(DIM.0, DIM.1, DIM.2)
                    }),
            )
            .maybe_child(hot.then(|| {
                Icon::new(IconType::ChevronRight)
                    .size(22.)
                    .color(Color::WHITE)
                    .into_element()
            }))
            .maybe_child((self.selected && !hot).then(|| {
                rect()
                    .width(Size::px(8.))
                    .height(Size::px(8.))
                    .corner_radius(4.)
                    .background(Color::from_rgb(DIM.0, DIM.1, DIM.2))
                    .into_element()
            }))
    }
}
