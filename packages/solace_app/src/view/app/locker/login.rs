//! Sign-in for offline names. Accounts are made on the sign-up page; a name
//! that has none cannot be added.

use freya::prelude::*;
use serde_json::json;

use super::page::{chip, hint};
use crate::components::TextInput;
use crate::solace_api::{self, explain};
use crate::theme::{colors, text_size};

#[derive(Clone, PartialEq)]
enum Known {
    Checking,
    Registered,
    Unregistered,
    Unreachable(String),
}

#[derive(PartialEq)]
pub struct SolaceLogin {
    pub username: String,
    pub on_done: EventHandler<()>,
}

impl Component for SolaceLogin {
    fn render(&self) -> impl IntoElement {
        let mut known = use_state(|| Known::Checking);
        let password = use_state(String::new);
        let mut status = use_state(|| None::<String>);
        let mut busy = use_state(|| false);
        let mut attempt = use_state(|| 0u32);

        let name = self.username.clone();
        use_side_effect_with_deps(&*attempt.read(), move |_| {
            let name = name.clone();
            known.set(Known::Checking);
            spawn(async move {
                known.set(match solace_api::is_registered(&name).await {
                    Ok(true) => Known::Registered,
                    Ok(false) => Known::Unregistered,
                    Err(err) => Known::Unreachable(explain(&err)),
                });
            });
        });

        let username = self.username.clone();
        let done = self.on_done.clone();
        let submit = move || {
            if *busy.peek() {
                return;
            }
            busy.set(true);
            status.set(None);
            let name = username.clone();
            let done = done.clone();
            let body = json!({ "username": name, "password": *password.peek() });
            spawn(async move {
                match solace_api::enter("login", body, &name).await {
                    Ok(_) => done.call(()),
                    Err(err) => status.set(Some(explain(&err))),
                }
                busy.set(false);
            });
        };
        let mut on_enter = submit.clone();
        let mut on_click = submit;

        let state = known.read().clone();
        let title = match &state {
            Known::Checking => "Checking this username...".to_string(),
            Known::Registered => format!("Sign in as {}", self.username),
            Known::Unregistered => format!("{} has not signed up yet", self.username),
            Known::Unreachable(_) => "Cannot check this username".to_string(),
        };
        let mut form = rect()
            .width(Size::px(300.))
            .spacing(10.)
            .child(
                label()
                    .text(title)
                    .font_size(text_size(16.))
                    .font_weight(FontWeight::BOLD)
                    .color(colors::fg_primary()),
            );
        match state {
            Known::Checking => {}
            Known::Registered => {
                form = form
                    .child(
                        TextInput::new(password)
                            .placeholder("Password")
                            .mode(InputMode::Hidden('*'))
                            .auto_focus(true)
                            .on_submit(move |_| on_enter())
                            .width(Size::fill()),
                    )
                    .child(chip("Sign in", true, move || on_click()));
            }
            Known::Unregistered => {
                let url = format!("{}/signup", solace_api::base());
                let open = url.clone();
                form = form
                    .child(hint("Create your account on the website first:"))
                    .child(
                        label()
                            .text(url)
                            .font_size(text_size(13.))
                            .color(colors::brand()),
                    )
                    .child(chip("Open sign-up page", true, move || {
                        crate::platform::open_path(&open);
                    }))
                    .child(chip("I have signed up", false, move || *attempt.write() += 1));
            }
            Known::Unreachable(why) => {
                form = form
                    .child(hint(&why))
                    .child(chip("Try again", true, move || *attempt.write() += 1));
            }
        }
        form.maybe_child(status.read().clone().map(|s| hint(&s)))
    }
}
