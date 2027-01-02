//! Friends and chat, shown in the panel that slides in from the right

use freya::prelude::*;
use serde_json::json;

use super::SolaceLogin;
use super::page::{chip, hint};
use crate::components::{ScrollArea, TextInput};
use crate::hooks::{try_default_account, use_current_account};
use crate::solace_api::{self, Message, Social, explain};
use crate::theme::{colors, rounded, text_size};

#[derive(PartialEq)]
pub struct FriendsPanel;

impl Component for FriendsPanel {
    fn render(&self) -> impl IntoElement {
        let account = try_default_account(&use_current_account());
        rect()
            .expanded()
            .padding(14.)
            .child(match account {
                Some(account) => FriendsOf {
                    key: DiffKey::None,
                    account,
                }
                .key(try_default_account(&use_current_account()).map(|a| a.id))
                .into_element(),
                None => hint("Add an account first to use friends."),
            })
    }
}

struct FriendsOf {
    key: DiffKey,
    account: solace_auth::MinecraftAccount,
}

impl PartialEq for FriendsOf {
    fn eq(&self, other: &Self) -> bool {
        self.account.id == other.account.id && self.account.username == other.account.username
    }
}

impl KeyExt for FriendsOf {
    fn key_mut(&mut self) -> &mut DiffKey {
        &mut self.key
    }
}

impl Component for FriendsOf {
    fn render(&self) -> impl IntoElement {
        let mut token = use_state(|| None::<String>);
        let mut needs_password = use_state(|| false);
        let mut social = use_state(Social::default);
        let mut with = use_state(|| None::<String>);
        let mut chat = use_state(Vec::<Message>::new);
        let mut status = use_state(|| None::<String>);
        let mut adding = use_state(|| false);
        let mut add = use_state(String::new);
        let mut draft = use_state(String::new);
        // Bumped to fetch at once after doing something
        let mut tick = use_state(|| 0u32);

        let account = self.account.clone();
        use_hook(move || {
            spawn(async move {
                match solace_api::sign_in(&account).await {
                    Ok(found) => token.set(Some(found)),
                    Err(err) if err == "not_signed_in" => needs_password.set(true),
                    Err(err) => status.set(Some(explain(&err))),
                }
                loop {
                    let current = token.peek().clone();
                    let seen = *tick.peek();
                    if let Some(current) = current {
                        match solace_api::social(current.clone()).await {
                            Ok(found) => social.set(found),
                            Err(err) => status.set(Some(explain(&err))),
                        }
                        let friend = with.peek().clone();
                        if let Some(friend) = friend
                            && let Ok(found) = solace_api::messages(current, &friend).await
                            && with.peek().as_deref() == Some(&friend)
                        {
                            chat.set(found);
                        }
                    }
                    // Every three seconds, or straight away when asked
                    for _ in 0..30 {
                        if *tick.peek() != seen {
                            break;
                        }
                        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
                    }
                }
            });
        });

        if *needs_password.read() {
            let name = self.account.username.clone();
            let account = self.account.clone();
            return rect()
                .expanded()
                .cross_align(Alignment::Center)
                .child(SolaceLogin {
                    username: name,
                    on_done: EventHandler::new(move |()| {
                        let account = account.clone();
                        spawn(async move {
                            if let Ok(found) = solace_api::sign_in(&account).await {
                                token.set(Some(found));
                                needs_password.set(false);
                                *tick.write() += 1;
                            }
                        });
                    }),
                })
                .into_element();
        }

        let act = move |action: &'static str, body: serde_json::Value| {
            let Some(token) = token.peek().clone() else {
                return;
            };
            spawn(async move {
                match solace_api::act(token, action, body).await {
                    Ok(()) => status.set((action == "request").then(|| "Request sent.".into())),
                    Err(err) => status.set(Some(explain(&err))),
                }
                *tick.write() += 1;
            });
        };

        let mut request = move || {
            let to = add.peek().trim().to_string();
            if !to.is_empty() {
                act("request", json!({ "to": to }));
                add.set(String::new());
            }
        };
        let mut send = move || {
            let text = draft.peek().trim().to_string();
            if let Some(to) = with.peek().clone()
                && !text.is_empty()
            {
                act("messages", json!({ "to": to, "text": text }));
                draft.set(String::new());
            }
        };

        if let Some(friend) = with.read().clone() {
            let gone = friend.clone();
            let mut act = act;
            let lines: Vec<Element> = chat
                .read()
                .iter()
                .map(|message| {
                    let mine = message.from.eq_ignore_ascii_case(&self.account.username);
                    rect()
                        .width(Size::fill())
                        .cross_align(if mine {
                            Alignment::End
                        } else {
                            Alignment::Start
                        })
                        .child(
                            rect()
                                .padding(Gaps::new_symmetric(8., 12.))
                                .corner_radius(rounded(12.))
                                .background(if mine {
                                    colors::brand()
                                } else {
                                    colors::component_bg()
                                })
                                .child(
                                    label()
                                        .text(message.text.clone())
                                        .font_size(text_size(13.))
                                        .color(Color::WHITE),
                                ),
                        )
                        .into_element()
                })
                .collect();
            let skip = lines.len().saturating_sub(10);
            return rect()
                .expanded()
                .content(Content::Flex)
                .spacing(10.)
                .child(chip(&format!("<  {friend}"), false, move || with.set(None)))
                .child(
                    rect()
                        .width(Size::fill())
                        .height(Size::flex(1.))
                        .main_align(Alignment::End)
                        .overflow(Overflow::Clip)
                        .spacing(6.)
                        .children(lines.into_iter().skip(skip).collect::<Vec<_>>()),
                )
                .child(
                    TextInput::new(draft)
                        .placeholder("Message, then press Enter")
                        .on_submit(move |_| send())
                        .width(Size::fill()),
                )
                .child(chip("Remove friend", false, move || {
                    act("remove", json!({ "to": gone }));
                    with.set(None);
                }))
                .into_element();
        }

        let found = social.read().clone();
        let mut list: Vec<Element> = Vec::new();
        for from in found.incoming {
            let accept = from.clone();
            let mut act = act;
            list.push(chip(&format!("Accept {from}"), true, move || {
                act("accept", json!({ "to": accept }));
            }));
        }
        for friend in found.friends {
            let dot = if friend.online { "● " } else { "○ " };
            let name = friend.username.clone();
            list.push(chip(&format!("{dot}{}", friend.username), false, move || {
                chat.set(Vec::new());
                with.set(Some(name.clone()));
                *tick.write() += 1;
            }));
        }
        for to in found.outgoing {
            list.push(hint(&format!("Waiting for {to}")));
        }
        if list.is_empty() {
            list.push(hint("No friends yet."));
        }

        rect()
            .expanded()
            .spacing(10.)
            .child(
                label()
                    .text("Friends")
                    .font_size(text_size(18.))
                    .font_weight(FontWeight::BOLD)
                    .color(colors::fg_primary()),
            )
            .child(chip("+ Add friends", true, move || {
                let open = !*adding.peek();
                adding.set(open);
            }))
            .maybe_child(adding.read().then(|| {
                rect()
                    .spacing(8.)
                    .child(
                        TextInput::new(add)
                            .placeholder("Type a username")
                            .auto_focus(true)
                            .on_submit(move |_| request())
                            .width(Size::fill()),
                    )
                    .child(chip("Send request", false, move || request()))
                    .into_element()
            }))
            .maybe_child(status.read().clone().map(|s| hint(&s)))
            .child(
                ScrollArea::new()
                    .width(Size::fill())
                    .height(Size::fill())
                    .spacing(6.)
                    .children(list),
            )
            .into_element()
    }
}
