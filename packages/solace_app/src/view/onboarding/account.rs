use freya::prelude::*;
use freya::query::MutationStateData;
use freya::router::RouterContext;

use crate::utils::default_skin;
use crate::components::{
    Avatar, Button, Icon, IconType, PlayerModel, TextInput, use_microsoft_login,
};
use crate::hooks::{
    Actions, AddOfflineAccountKeys, try_default_account, use_add_offline_account,
    use_current_account, use_dispatch, use_migration, use_onboarding_selection,
    has_migration_data, migration_detection,
};
use crate::i18n::{t, tf};
use crate::routes::Route;
use crate::theme::{colors, rounded, text_size};
use crate::ui::border_all_color;

const BLURPLE: (u8, u8, u8) = (88, 101, 242);
const BUTTON_W: f32 = 300.;
const BUTTON_H: f32 = 60.;

/// Ends setup: brings over the chosen files, remembers the language, goes Home
fn use_finish() -> impl FnMut() + Clone + 'static {
    let dispatch: Actions = use_dispatch();
    let selection = use_onboarding_selection();
    let detection = migration_detection(&use_migration());
    let mut done = use_state(|| false);

    move || {
        if *done.peek() {
            return;
        }
        done.set(true);
        if let (Some(detection), Some(folder)) =
            (detection.as_ref(), selection.import_folder.peek().clone())
        {
            dispatch.import_launcher(
                detection.source,
                folder,
                solace_core::ImportTarget::Shared,
            );
        }
        let language = selection.language.peek().clone();
        dispatch.edit_settings(|settings| settings.language = language);
        dispatch.mark_onboarding_seen();
        let _ = RouterContext::get().replace(Route::Home {});
    }
}

#[derive(PartialEq)]
pub struct OnboardingAccount;

impl Component for OnboardingAccount {
    fn render(&self) -> impl IntoElement {
        let account_query = use_current_account();
        let msa = use_microsoft_login();
        let mut offline = use_state(|| false);
        let finish = use_finish();
        let back = if has_migration_data(&use_migration()) {
            Route::OnboardingMigration {}
        } else {
            Route::OnboardingTerms {}
        };

        if *offline.read() {
            return OfflinePlayer { offline }.into_element();
        }

        let account = try_default_account(&account_query);
        let start = msa.clone();
        let mut finish_now = finish.clone();

        let actions = match &account {
            Some(account) => rect()
                .vertical()
                .cross_align(Alignment::Center)
                .spacing(20.)
                .child(
                    rect()
                        .horizontal()
                        .spacing(12.)
                        .cross_align(Alignment::Center)
                        .child(
                            Avatar::new(account.id.to_string())
                                .width(Size::px(44.))
                                .height(Size::px(44.)),
                        )
                        .child(
                            label()
                                .text(account.username.clone())
                                .font_size(text_size(18.))
                                .font_weight(FontWeight::SEMI_BOLD)
                                .color(Color::WHITE),
                        ),
                )
                .child(
                    Button::new()
                        .primary()
                        .large()
                        .width(Size::px(BUTTON_W))
                        .on_press(move |_| finish_now())
                        .text(t("solace.onboarding.account.continue")),
                )
                .into_element(),
            None => rect()
                .horizontal()
                .spacing(14.)
                .child(provider_button(
                    microsoft_mark(),
                    if msa.pending {
                        t("solace.onboarding.account.signing_in")
                    } else {
                        t("solace.onboarding.account.microsoft")
                    },
                    Color::BLACK,
                    Color::from_rgb(52, 52, 52),
                    move || {
                        if !start.pending {
                            start.start()
                        }
                    },
                ))
                .child(DiscordLink)
                .into_element(),
        };

        let page = rect()
            .width(Size::fill())
            .height(Size::fill())
            .center()
            .spacing(36.)
            .child(
                label()
                    .text(t("solace.onboarding.language.hello"))
                    .font_size(text_size(48.))
                    .font_weight(FontWeight::BOLD)
                    .color(Color::WHITE),
            )
            .child(actions)
            .maybe_child(msa.error.clone().map(|message| {
                label()
                    .text(message)
                    .font_size(text_size(13.))
                    .color(colors::danger())
                    .into_element()
            }))
            .child(
                rect()
                    .horizontal()
                    .spacing(28.)
                    .child(text_link(t("solace.common.back"), move || {
                        let _ = RouterContext::get().replace(back.clone());
                    }))
                    .maybe_child(account.is_none().then(|| {
                        text_link(t("solace.onboarding.account.offline_open"), move || {
                            offline.set(true)
                        })
                        .into_element()
                    })),
            );

        rect()
            .width(Size::fill())
            .height(Size::fill())
            .child(page)
            .maybe_child(msa.popup())
            .into_element()
    }
}

fn microsoft_mark() -> Element {
    let square = |r, g, b| {
        rect()
            .width(Size::px(10.))
            .height(Size::px(10.))
            .background(Color::from_rgb(r, g, b))
    };
    let row = |a: Rect, b: Rect| rect().horizontal().spacing(2.).child(a).child(b);
    rect()
        .spacing(2.)
        .child(row(square(242, 80, 34), square(127, 186, 0)))
        .child(row(square(0, 164, 239), square(255, 185, 0)))
        .into_element()
}

fn provider_button(
    mark: Element,
    text: &'static str,
    fill: Color,
    edge: Color,
    on_press: impl FnMut() + 'static,
) -> Element {
    ProviderButton {
        mark,
        text,
        fill,
        edge,
        on_press: EventHandler::new({
            let mut on_press = on_press;
            move |()| on_press()
        }),
    }
    .into_element()
}

#[derive(PartialEq)]
struct ProviderButton {
    mark: Element,
    text: &'static str,
    fill: Color,
    edge: Color,
    on_press: EventHandler<()>,
}

impl Component for ProviderButton {
    fn render(&self) -> impl IntoElement {
        let mut hovered = use_state(|| false);
        let hot = *hovered.read();
        let on_press = self.on_press.clone();
        let edge = if hot { Color::WHITE } else { self.edge };
        rect()
        .horizontal()
        .width(Size::px(BUTTON_W))
        .height(Size::px(BUTTON_H))
        .center()
        .spacing(14.)
        .corner_radius(rounded(14.))
        .background(self.fill)
        .border(border_all_color(1., edge))
        .shadow(Shadow::from((
            0.,
            0.,
            if hot { 40. } else { 0. },
            2.,
            Color::from_argb(110, 123, 92, 230),
        )))
        .margin(Gaps::new(if hot { 0. } else { 4. }, 0., if hot { 4. } else { 0. }, 0.))
        .on_pointer_enter(move |_| hovered.set(true))
        .on_pointer_leave(move |_| hovered.set(false))
        .a11y_role(AccessibilityRole::Button)
        .cursor(CursorIcon::Pointer)
        .on_press(move |_| on_press.call(()))
        .child(self.mark.clone())
        .child(
            label()
                .text(self.text)
                .font_size(text_size(16.))
                .color(Color::WHITE),
        )
    }
}

fn text_link(text: &'static str, mut on_press: impl FnMut() + 'static) -> Element {
    rect()
        .padding(Gaps::new_symmetric(6., 10.))
        .a11y_role(AccessibilityRole::Button)
        .cursor(CursorIcon::Pointer)
        .on_press(move |_| on_press())
        .child(
            label()
                .text(text)
                .font_size(text_size(16.))
                .color(colors::fg_secondary()),
        )
        .into_element()
}

/// Reads who is signed in to the Discord app and turns Rich Presence on. It
/// does not sign the player in to anything.
#[derive(PartialEq)]
struct DiscordLink;

impl Component for DiscordLink {
    fn render(&self) -> impl IntoElement {
        let dispatch = use_dispatch();
        // None: not asked yet, Some(None): Discord did not answer
        let mut linked = use_state(|| None::<Option<String>>);
        let status = linked.read().clone();
        let fill = Color::from_rgb(BLURPLE.0, BLURPLE.1, BLURPLE.2);

        rect()
            .cross_align(Alignment::Center)
            .spacing(8.)
            .child(provider_button(
                Icon::new(IconType::Discord)
                    .size(22.)
                    .color(Color::WHITE)
                    .into_element(),
                t("solace.onboarding.account.discord"),
                fill,
                fill,
                move || {
                    let dispatch = dispatch.clone();
                    spawn(async move {
                        let name = crate::launcher::off_ui(async {
                            tokio::task::spawn_blocking(solace_core::discord_linked_user)
                                .await
                                .ok()
                                .flatten()
                        })
                        .await;
                        if name.is_some() {
                            dispatch.edit_settings(|settings| settings.discord_enabled = true);
                        }
                        linked.set(Some(name));
                    });
                },
            ))
            .maybe_child(status.map(|name| {
                label()
                    .text(match name {
                        Some(name) => tf("solace.onboarding.account.discord_linked", &[&name]),
                        None => t("solace.onboarding.account.discord_missing").to_string(),
                    })
                    .font_size(text_size(12.))
                    .color(colors::fg_secondary())
                    .into_element()
            }))
    }
}

#[derive(PartialEq)]
struct OfflinePlayer {
    offline: State<bool>,
}

impl Component for OfflinePlayer {
    fn render(&self) -> impl IntoElement {
        let mut offline = self.offline;
        let username = use_state(String::new);
        let add = use_add_offline_account();
        let mut finish = use_finish();
        // The name waiting for its sign-in before the account is added
        let mut securing = use_state(|| None::<String>);

        let (error, added) = match &*add.read().state() {
            MutationStateData::Settled { res: Ok(_), .. } => (None, true),
            MutationStateData::Settled { res: Err(err), .. } => (Some(err.to_string()), false),
            _ => (None, false),
        };
        use_side_effect_with_deps(&added, move |&added| {
            if added {
                finish();
            }
        });

        let name = username.read().trim().to_string();
        let valid = solace_auth::validate_offline_username(&name).is_ok();
        let submit = move || {
            let name = username.peek().trim().to_string();
            if solace_auth::validate_offline_username(&name).is_ok() {
                securing.set(Some(name));
            }
        };
        let mut on_enter = submit.clone();
        let mut on_click = submit;

        if let Some(name) = securing.read().clone()
            && !added
            && error.is_none()
        {
            let username = name.clone();
            return rect()
                .expanded()
                .center()
                .spacing(16.)
                .child(crate::view::app::locker::SolaceLogin {
                    username: name,
                    on_done: EventHandler::new(move |()| {
                        add.mutate(AddOfflineAccountKeys {
                            username: username.clone(),
                        });
                    }),
                })
                .child(text_link(t("solace.common.back"), move || securing.set(None)))
                .into_element();
        }

        rect()
            .width(Size::fill())
            .height(Size::fill())
            .cross_align(Alignment::Center)
            .spacing(14.)
            .padding(Gaps::new(8., 24., 24., 24.))
            .child(
                label()
                    .text(t("solace.onboarding.account.offline_title"))
                    .font_size(text_size(44.))
                    .font_weight(FontWeight::BOLD)
                    .color(Color::WHITE),
            )
            .child(
                TextInput::new(username)
                    .placeholder("Steve")
                    .auto_focus(true)
                    .on_submit(move |_| on_enter())
                    .width(Size::px(220.)),
            )
            .child(
                rect().width(Size::px(260.)).height(Size::px(320.)).child(
                    PlayerModel::new("offline-preview")
                        .skin(Some(default_skin(&name)))
                        .yaw(0.)
                        .pitch(0.),
                ),
            )
            .child(
                label()
                    .text(match &error {
                        Some(message) => message.clone(),
                        None => t("solace.onboarding.account.offline_hint").to_string(),
                    })
                    .font_size(text_size(13.))
                    .color(if error.is_some() {
                        colors::danger()
                    } else {
                        colors::fg_secondary()
                    }),
            )
            .child(
                rect()
                    .horizontal()
                    .cross_align(Alignment::Center)
                    .spacing(20.)
                    .child(text_link(t("solace.common.back"), move || offline.set(false)))
                    .child(
                        Button::new()
                            .primary()
                            .large()
                            .width(Size::px(260.))
                            .enabled(valid)
                            .on_press(move |_| on_click())
                            .text(t("solace.onboarding.account.offline_submit")),
                    ),
            )
            .into_element()
    }
}
