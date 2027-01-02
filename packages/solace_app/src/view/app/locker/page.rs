use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

use bytes::Bytes;
use freya::animation::*;
use freya::prelude::*;
use solace_auth::MinecraftAccount;
use solace_polyplus::api::BodySlot;

use crate::AppAssets;
use crate::components::{CosmeticBundle, PlayerModel, ScrollArea, TextInput};
use crate::hooks::{try_default_account, use_current_account, use_player_skin};
use crate::solace_api::{self, Catalog, Item, Locker, Profile, explain};
use crate::theme::{colors, rounded, text_size};
use crate::utils::{DEFAULT_SKINS, default_skin};

/// The room picture, and where the top of the stool and the player's height are
/// in it
const ART: (f32, f32) = (1600., 900.);
const STOOL: (f32, f32) = (1130., 656.);
const BODY: f32 = 430.;
/// How much of the model widget's height the standing player fills
const FILL: f32 = 0.74;
/// Pulls the camera back and enlarges the widget by the same amount, leaving
/// room above the head and beside the arms for hats and wings
const ZOOM: f32 = 0.7;

const FRONT: f32 = 0.35;
const BACK: f32 = std::f32::consts::PI + 0.35;

const TABS: [&str; 5] = ["skins", "capes", "hats", "wings", "emotes"];

/// 24x24 outlines, one per tab
fn icon_path(tab: &str) -> &'static str {
    match tab {
        "skins" => "M8 3 3 6l2 5 3-1v11h8V10l3 1 2-5-5-3a4 4 0 0 1-8 0Z",
        "capes" => "M7 3h10l3 18-4-2-4 2-4-2-4 2Z",
        "hats" => "M7 15V6h10v9M3 15h18v3H3Z",
        "wings" => "M12 8C9 3 3 3 2 5c1 7 4 11 10 9 6 2 9-2 10-9-1-2-7-2-10 3ZM12 8v11",
        "boots" => "M7 3h7v10l5 3v5H7Z M7 17h12",
        "glasses" => "M2 11h8v3a4 4 0 0 1-8 0ZM14 11h8v3a4 4 0 0 1-8 0ZM10 12h4M2 11l2-5M22 11l-2-5",
        "emotes" => "M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18ZM8 14c2 3 6 3 8 0M9 9h.01M15 9h.01",
        _ => "M12 3l3 6 6 1-4 4 1 7-6-3-6 3 1-7-4-4 6-1Z",
    }
}

fn icon(tab: &str) -> Element {
    let svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#ffffff" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="{}"/></svg>"##,
        icon_path(tab)
    );
    SvgViewer::new((format!("locker-{tab}"), Bytes::from(svg)))
        .show_loader(false)
        .width(Size::px(24.))
        .height(Size::px(24.))
        .into_element()
}

#[derive(Debug, Clone, PartialEq, Default)]
struct Worn {
    item: Item,
    model: Option<Bytes>,
    texture: Option<Bytes>,
    animation: Option<Bytes>,
    /// An animated cape: every frame stacked, which the model plays itself
    frames: Option<Bytes>,
    /// Built once, a fresh one each redraw would restart the emote
    emote: Option<CosmeticBundle>,
}

async fn fetch(item: Item) -> Worn {
    let get = |path: Option<String>| async move {
        match path {
            Some(path) => solace_api::cached_file(&path).await,
            None => None,
        }
    };
    let mut worn = Worn {
        model: get(item.model.clone()).await,
        texture: get(item.texture.clone()).await,
        animation: get(item.animation.clone()).await,
        frames: get(item.frames.clone()).await,
        emote: None,
        item,
    };
    if worn.item.category == "emotes" {
        worn.emote = emote_bundle(&worn);
    }
    worn
}

/// `name:wide`, `name:slim` or a file in the skins folder
fn skin_bytes(id: &str) -> Option<(Bytes, bool)> {
    if let Some((base, model)) = id.split_once(':') {
        let bytes = AppAssets::get_bytes(&format!("skins/{base}_{model}.png"))?;
        return Some((bytes, model == "slim"));
    }
    let bytes = std::fs::read(solace_api::skins_dir()?.join(id)).ok()?;
    Some((tidy_skin(&bytes)?, id.ends_with(".slim.png")))
}

/// Makes any uploaded skin behave as it does in game: 64x64, old half height
/// ones given their second arm and leg, and no holes in the body itself
fn tidy_skin(bytes: &[u8]) -> Option<Bytes> {
    use image::imageops::{crop_imm, flip_horizontal, overlay};
    let source = image::load_from_memory(bytes).ok()?.to_rgba8();
    if source.width() != 64 || !matches!(source.height(), 64 | 32) {
        return None;
    }
    let mut skin = image::RgbaImage::new(64, 64);
    overlay(&mut skin, &source, 0, 0);
    if source.height() == 32 {
        // A hat layer with no transparency at all would cover the face
        if (32..64).all(|x| (0..16).all(|y| source.get_pixel(x, y)[3] == 255)) {
            for x in 32..64 {
                for y in 0..16 {
                    skin.put_pixel(x, y, image::Rgba([0; 4]));
                }
            }
        }
        // (from x, y) to (x, y): the left limbs mirror the right ones
        for (from_x, to_x, to_y) in [(0, 16, 48), (40, 32, 48)] {
            for (dx, sx, y, w, h) in [
                (4, 4, 0, 4, 4),
                (8, 8, 0, 4, 4),
                (0, 8, 4, 4, 12),
                (4, 4, 4, 4, 12),
                (8, 0, 4, 4, 12),
                (12, 12, 4, 4, 12),
            ] {
                let part = crop_imm(&source, from_x + sx, 16 + y, w, h).to_image();
                image::imageops::replace(
                    &mut skin,
                    &flip_horizontal(&part),
                    i64::from(to_x + dx),
                    i64::from(to_y + y),
                );
            }
        }
    }
    // The base layer is always solid in game
    for (x0, y0, x1, y1) in [(0, 0, 32, 16), (0, 16, 64, 32), (16, 48, 48, 64)] {
        for x in x0..x1 {
            for y in y0..y1 {
                skin.get_pixel_mut(x, y)[3] = 255;
            }
        }
    }
    Some(png(&skin))
}

fn png(image: &image::RgbaImage) -> Bytes {
    let mut out = std::io::Cursor::new(Vec::new());
    if image.write_to(&mut out, image::ImageFormat::Png).is_err() {
        return Bytes::new();
    }
    out.into_inner().into()
}

/// The player seen from the front, drawn flat from the skin
fn front_view(skin: &[u8], slim: bool) -> Bytes {
    use image::imageops::{crop_imm, overlay, resize};
    let Ok(skin) = image::load_from_memory(skin).map(|i| i.to_rgba8()) else {
        return Bytes::new();
    };
    let arm = if slim { 3 } else { 4 };
    let mut out = image::RgbaImage::new(16, 32);
    let tall = skin.height() == 64;
    // (from x, y, width, height, to x, y): base layer, then the outer layer
    let mut parts = vec![
        (8, 8, 8, 8, 4, 0),
        (20, 20, 8, 12, 4, 8),
        (44, 20, arm, 12, 4 - arm, 8),
        (4, 20, 4, 12, 4, 20),
        (40, 8, 8, 8, 4, 0),
    ];
    if tall {
        parts.extend([
            (36, 52, arm, 12, 12, 8),
            (20, 52, 4, 12, 8, 20),
            (20, 36, 8, 12, 4, 8),
            (44, 36, arm, 12, 4 - arm, 8),
            (4, 36, 4, 12, 4, 20),
            (52, 52, arm, 12, 12, 8),
            (4, 52, 4, 12, 8, 20),
        ]);
    } else {
        parts.extend([(44, 20, arm, 12, 12, 8), (4, 20, 4, 12, 8, 20)]);
    }
    for (x, y, w, h, to_x, to_y) in parts {
        let piece = crop_imm(&skin, x, y, w, h).to_image();
        overlay(&mut out, &piece, i64::from(to_x), i64::from(to_y));
    }
    png(&resize(&out, 128, 256, image::imageops::FilterType::Nearest))
}

/// Card pictures, made once
fn skin_thumb(id: &str) -> Bytes {
    static MADE: LazyLock<Mutex<HashMap<String, Bytes>>> = LazyLock::new(Default::default);
    let mut made = MADE.lock().unwrap_or_else(|e| e.into_inner());
    made.entry(id.to_string())
        .or_insert_with(|| {
            skin_bytes(id).map_or_else(Bytes::new, |(skin, slim)| front_view(&skin, slim))
        })
        .clone()
}

fn cape_thumb(texture: &[u8]) -> Bytes {
    let Ok(image) = image::load_from_memory(texture).map(|i| i.to_rgba8()) else {
        return Bytes::new();
    };
    let scale = (image.width() / 64).max(1);
    let face = image::imageops::crop_imm(&image, scale, scale, 10 * scale, 16 * scale).to_image();
    png(&image::imageops::resize(
        &face,
        100,
        160,
        image::imageops::FilterType::Nearest,
    ))
}

fn picture(key: &str, bytes: Bytes) -> Element {
    ImageViewer::new((format!("thumb-{key}"), bytes))
        // Exactly half as wide as tall, like the drawing, so it sits centred
        .width(Size::px(46.))
        .height(Size::px(92.))
        .into_element()
}

fn slot(category: &str) -> Option<BodySlot> {
    match category {
        "wings" => Some(BodySlot::Wings),
        "hats" => Some(BodySlot::Hat),
        "glasses" => Some(BodySlot::Glasses),
        "backpacks" => Some(BodySlot::Backpack),
        "boots" => Some(BodySlot::Boots),
        "tails" => Some(BodySlot::Tail),
        "shoulders" => Some(BodySlot::Shoulder),
        "lefthand" => Some(BodySlot::LeftHand),
        "righthand" => Some(BodySlot::RightHand),
        _ => None,
    }
}

fn bundle(worn: &Worn) -> CosmeticBundle {
    CosmeticBundle {
        geometry: worn.model.clone(),
        texture: worn.texture.clone(),
        animation: worn.animation.clone(),
        ..Default::default()
    }
}

/// Items worn on the back are shown from behind
fn facing(category: &str) -> f32 {
    match category {
        "capes" | "wings" | "backpacks" | "tails" => BACK,
        _ => FRONT,
    }
}

fn emote_bundle(worn: &Worn) -> Option<CosmeticBundle> {
    let clip = worn.animation.clone()?;
    let name = worn.item.id.rsplit('/').next()?.to_string();
    let manifest = serde_json::json!({
        "format": 1, "kind": "emote", "id": name, "animations": [name]
    });
    CosmeticBundle::read(
        vec![
            ("manifest.json".into(), manifest.to_string().into()),
            (format!("animations/{name}.animation.json"), clip),
        ],
        None,
        false,
    )
    .ok()
}

/// A question shown over the room
#[derive(Debug, Clone, PartialEq)]
enum Ask {
    /// Normal or slim arms for a default skin
    Arms(String),
    /// Name and arms for an uploaded one
    Upload(Bytes),
}

/// Picked in the list and shown on the player, not yet equipped
#[derive(Debug, Clone, PartialEq)]
enum Pick {
    Skin(String),
    Item(Worn),
}

fn uploaded_skins() -> Vec<String> {
    let Some(entries) = solace_api::skins_dir().and_then(|dir| std::fs::read_dir(dir).ok()) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .flatten()
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|name| name.ends_with(".png"))
        .collect();
    names.sort();
    names
}

async fn choose_file() -> Result<Option<Bytes>, String> {
    let Some(picked) = rfd::AsyncFileDialog::new()
        .add_filter("Minecraft skin (PNG)", &["png"])
        .pick_file()
        .await
    else {
        return Ok(None);
    };
    let bytes = picked.read().await;
    let image = image::load_from_memory_with_format(&bytes, image::ImageFormat::Png)
        .map_err(|_| "That file is not a PNG picture")?;
    if image.width() != 64 || !matches!(image.height(), 64 | 32) || bytes.len() > 40_000 {
        return Err("A skin must be 64x64 or 64x32 pixels".into());
    }
    Ok(Some(bytes.into()))
}

fn keep_upload(name: &str, slim: bool, bytes: &[u8]) -> Result<String, String> {
    let stem: String = name
        .trim()
        .chars()
        .filter(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | ' '))
        .take(24)
        .collect();
    if stem.is_empty() {
        return Err("Give the skin a name".into());
    }
    let dir = solace_api::skins_dir().ok_or("No data folder")?;
    let suffix = if slim { ".slim" } else { "" };
    // Never reuse a file name, pictures already on screen are cached by it
    let file = (1..)
        .map(|n| match n {
            1 => format!("{stem}{suffix}.png"),
            n => format!("{stem} {n}{suffix}.png"),
        })
        .find(|file| !dir.join(file).exists())
        .ok_or("Could not name the skin")?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    std::fs::write(dir.join(&file), bytes).map_err(|e| e.to_string())?;
    Ok(file)
}

#[derive(PartialEq)]
pub struct Wardrobe;

impl Component for Wardrobe {
    fn render(&self) -> impl IntoElement {
        room(false)
    }
}

#[derive(PartialEq)]
pub struct Store;

impl Component for Store {
    fn render(&self) -> impl IntoElement {
        let account = try_default_account(&use_current_account());
        let mojang = use_player_skin(
            account
                .as_ref()
                .map(|a| a.id.to_string())
                .unwrap_or_default(),
        );
        let mut catalog = use_state(Catalog::default);
        let mut art = use_state(HashMap::<String, Worn>::new);
        let mut owned = use_state(Vec::<String>::new);
        let mut kind = use_state(|| "all".to_string());
        let mut chosen = use_state(|| None::<String>);
        let mut note = use_state(|| Some("Loading...".to_string()));
        let mut online = use_state(|| None::<bool>);
        let search = use_state(String::new);

        let name = account.as_ref().map(|a| a.username.clone());
        use_hook(move || {
            spawn(async move {
                // The store needs the server; pictures already saved are reused
                match solace_api::catalog().await {
                    Ok(found) => {
                        online.set(Some(true));
                        note.set(None);
                        catalog.set(found);
                    }
                    Err(_) => {
                        online.set(Some(false));
                        return;
                    }
                }
                if let Some(name) = name
                    && let Ok(profile) = solace_api::profile(&name).await
                {
                    owned.set(profile.owned);
                }
                let items = catalog.peek().items.clone();
                for item in items.into_iter().filter(|i| i.price.is_some() && !i.free) {
                    let id = item.id.clone();
                    let worn = fetch(item).await;
                    art.write().insert(id, worn);
                }
            });
        });

        if *online.read() == Some(false) {
            return rect()
                .expanded()
                .center()
                .child(hint("Connect to the internet to open the store."))
                .into_element();
        }

        // The mannequin wears what the player wears
        let skin = account.as_ref().map(|account| {
            Locker::load(&account.id.simple().to_string())
                .skin
                .as_deref()
                .and_then(skin_bytes)
                .unwrap_or_else(|| {
                    if account.is_offline() {
                        default_skin(&account.username)
                    } else {
                        mojang.clone()
                    }
                })
        });

        let found = catalog.read().clone();
        let current = kind.read().clone();
        let wanted = search.read().to_lowercase();
        let mut kinds = vec!["all".to_string()];
        for item in found.items.iter().filter(|i| i.price.is_some() && !i.free) {
            if !kinds.contains(&item.category) {
                kinds.push(item.category.clone());
            }
        }
        let tabs: Vec<Element> = kinds
            .into_iter()
            .map(|id| {
                let mut title = id.clone();
                title[..1].make_ascii_uppercase();
                let selected = current == id;
                rect()
                    .key(id.clone())
                    .width(Size::px(104.))
                    .child(chip(&title, selected, move || kind.set(id.clone())))
                    .into_element()
            })
            .collect();

        let picked = chosen.read().clone();
        let cards: Vec<Element> = found
            .items
            .iter()
            .filter(|i| i.price.is_some() && !i.free)
            .filter(|i| current == "all" || i.category == current)
            .filter(|i| i.name.to_lowercase().contains(wanted.trim()))
            .map(|item| {
                let picture = art
                    .read()
                    .get(&item.id)
                    .and_then(|worn| item_picture(worn, 1.5))
                    .unwrap_or_else(|| icon(&item.category));
                let price = if owned.read().contains(&item.id) {
                    "Owned".to_string()
                } else {
                    item.price.clone().unwrap_or_default()
                };
                let id = item.id.clone();
                store_card(
                    &item.name,
                    &price,
                    picked.as_deref() == Some(&item.id),
                    picture,
                    move || chosen.set(Some(id.clone())),
                )
            })
            .collect();

        let panel = picked.as_ref().and_then(|id| {
            let worn = art.read().get(id).cloned()?;
            let has = owned.read().contains(id);
            let url = found.store_url.clone();
            let price = worn.item.price.clone().unwrap_or_default();
            let mut model = PlayerModel::new("mannequin")
                .skin(skin.clone())
                .yaw(facing(&worn.item.category))
                .draggable(true)
                .turntable(true)
                .zoom(ZOOM);
            match worn.item.category.as_str() {
                "capes" => model = model.cape(worn.frames.clone().or_else(|| worn.texture.clone())),
                "emotes" => model = model.emote(worn.emote.clone()),
                category => {
                    if let Some(slot) = slot(category) {
                        model = model.cosmetics(vec![(slot, bundle(&worn))]);
                    }
                }
            }
            Some(
                rect()
                    .width(Size::px(320.))
                    .height(Size::fill())
                    .padding(14.)
                    .spacing(10.)
                    .cross_align(Alignment::Center)
                    .corner_radius(rounded(16.))
                    .background(Color::from_argb(220, 20, 20, 32))
                    .child(heading(&worn.item.name))
                    .child(
                        rect()
                            .key(id.clone())
                            .width(Size::fill())
                            .height(Size::window_percent(52.))
                            .child(model),
                    )
                    .child(chip(
                        &if has {
                            "Owned - equip it in the wardrobe".to_string()
                        } else {
                            format!("Buy  {price}")
                        },
                        true,
                        move || match (&url, has) {
                            (_, true) => {}
                            (Some(url), false) => crate::platform::open_path(url),
                            (None, false) => {
                                note.set(Some("The store website is not set up yet.".into()));
                            }
                        },
                    ))
                    .maybe_child(note.read().clone().map(|s| hint(&s)))
                    .into_element(),
            )
        });

        let side = if panel.is_some() { 336. } else { 0. };
        let columns = ((Platform::get().current_window().root_size.read().width - 64. - side) / 160.)
            .max(1.) as usize;
        let mut rows: Vec<Element> = Vec::new();
        let mut cards = cards.into_iter().peekable();
        while cards.peek().is_some() {
            rows.push(
                rect()
                    .horizontal()
                    .spacing(10.)
                    .children(cards.by_ref().take(columns).collect::<Vec<_>>())
                    .into_element(),
            );
        }

        rect()
            .expanded()
            .horizontal()
            .content(Content::Flex)
            .padding(Gaps::new(8., 32., 24., 32.))
            .spacing(16.)
            .child(
                rect()
                    .width(Size::flex(1.))
                    .height(Size::fill())
                    .spacing(10.)
                    .child(
                        TextInput::new(search)
                            .placeholder("Search the store")
                            .width(Size::px(320.)),
                    )
                    .child(rect().horizontal().spacing(8.).children(tabs))
                    .maybe_child(
                        note.read()
                            .clone()
                            .filter(|_| picked.is_none())
                            .map(|s| hint(&s)),
                    )
                    .child(
                        ScrollArea::new()
                            .width(Size::fill())
                            .height(Size::fill())
                            .spacing(10.)
                            .children(rows),
                    ),
            )
            .maybe_child(panel)
            .into_element()
    }
}

fn store_card(
    title: &str,
    price: &str,
    selected: bool,
    art: Element,
    mut on_press: impl FnMut() + 'static,
) -> Element {
    let line = |text: &str, size: f32, color: Color| {
        label()
            .text(text.to_string())
            .width(Size::fill())
            .text_align(TextAlign::Center)
            .max_lines(1)
            .text_overflow(TextOverflow::Ellipsis)
            .font_size(text_size(size))
            .color(color)
    };
    rect()
        .width(Size::px(150.))
        .height(Size::px(206.))
        .padding(8.)
        .spacing(4.)
        .center()
        .cross_align(Alignment::Center)
        .corner_radius(rounded(14.))
        .background(Color::from_argb(220, 30, 30, 46))
        .border(crate::ui::border_all_color(
            2.,
            if selected {
                colors::brand()
            } else {
                Color::TRANSPARENT
            },
        ))
        .a11y_role(AccessibilityRole::Button)
        .cursor(CursorIcon::Pointer)
        .on_press(move |_| on_press())
        .child(
            rect()
                .height(Size::px(140.))
                .center()
                .cross_align(Alignment::Center)
                .child(art),
        )
        .child(line(title, 13., Color::WHITE))
        .child(line(price, 12., colors::fg_secondary()))
        .into_element()
}

/// A cape's front, the cosmetic on its own, or a player posed in the emote
fn item_picture(worn: &Worn, grow: f32) -> Option<Element> {
    let frame = |child: Element| {
        rect()
            .width(Size::px(80. * grow))
            .height(Size::px(92. * grow))
            .interactive(false)
            .child(child)
            .into_element()
    };
    if worn.item.category == "capes" {
        return worn.texture.as_ref().map(|t| {
            ImageViewer::new((format!("thumb-{grow}-{}", worn.item.id), cape_thumb(t)))
                .width(Size::px(46. * grow))
                .height(Size::px(92. * grow))
                .into_element()
        });
    }
    if worn.item.category == "emotes" {
        // A still of the player doing it
        let emote = worn.emote.clone()?;
        return Some(frame(
            PlayerModel::new("thumb")
                .skin(AppAssets::get_bytes("skins/steve_wide.png").map(|s| (s, false)))
                .emote(Some(emote))
                .yaw(0.45)
                .draggable(false)
                .into_element(),
        ));
    }
    slot(&worn.item.category).map(|slot| {
        frame(
            PlayerModel::new("thumb")
                .cosmetics(vec![(slot, bundle(worn))])
                .solo(true)
                .yaw(facing(&worn.item.category))
                .draggable(false)
                .into_element(),
        )
    })
}

/// Keyed by account so a switch starts from that account's own outfit
fn room(store: bool) -> Element {
    RoomFor {
        key: DiffKey::None,
        store,
    }
    .key(store)
    .into_element()
}

#[derive(PartialEq)]
struct RoomFor {
    key: DiffKey,
    store: bool,
}

impl KeyExt for RoomFor {
    fn key_mut(&mut self) -> &mut DiffKey {
        &mut self.key
    }
}

impl Component for RoomFor {
    fn render(&self) -> impl IntoElement {
        match try_default_account(&use_current_account()) {
            Some(account) => {
                let id = account.id;
                rect()
                    .expanded()
                    .child(
                        Dressing {
                            key: DiffKey::None,
                            account,
                            store: self.store,
                        }
                        .key(id),
                    )
                    .into_element()
            }
            None => rect()
                .expanded()
                .center()
                .child(hint("Add an account first."))
                .into_element(),
        }
    }
}

struct Dressing {
    key: DiffKey,
    account: MinecraftAccount,
    store: bool,
}

impl PartialEq for Dressing {
    fn eq(&self, other: &Self) -> bool {
        self.account.id == other.account.id
            && self.account.username == other.account.username
            && self.store == other.store
    }
}

impl KeyExt for Dressing {
    fn key_mut(&mut self) -> &mut DiffKey {
        &mut self.key
    }
}

impl Component for Dressing {
    fn render(&self) -> impl IntoElement {
        let username = self.account.username.clone();
        let file = self.account.id.simple().to_string();
        let store = self.store;

        let mut tab = use_state(|| "skins".to_string());
        let mut locker = use_state({
            let file = file.clone();
            move || Locker::load(&file)
        });
        let mut catalog = use_state(Catalog::default);
        let mut profile = use_state(Profile::default);
        let mut equipped = use_state(Vec::<Worn>::new);
        let mut loaded = use_state(HashMap::<String, Worn>::new);
        let mut pick = use_state(|| None::<Pick>);
        let mut ask = use_state(|| None::<Ask>);
        let mut note = use_state(|| None::<String>);
        let mut uploads = use_state(uploaded_skins);
        let skin_name = use_state(String::new);
        let search = use_state(String::new);
        let mut yaw = use_state(|| (FRONT, FRONT));

        let name = username.clone();
        use_hook(move || {
            spawn(async move {
                if let Some(saved) = solace_api::saved_catalog() {
                    let mine: Vec<Item> = saved
                        .items
                        .iter()
                        .filter(|i| locker.peek().equipped.get(&i.category) == Some(&i.id))
                        .cloned()
                        .collect();
                    catalog.set(saved);
                    for item in mine {
                        let id = item.id.clone();
                        let worn = fetch(item).await;
                        equipped.write().push(worn.clone());
                        loaded.write().insert(id, worn);
                    }
                }
                match solace_api::catalog().await {
                    Ok(found) => catalog.set(found),
                    Err(err) => {
                        if catalog.peek().items.is_empty() {
                            note.set(Some(explain(&err)));
                            return;
                        }
                    }
                }
                if let Ok(found) = solace_api::profile(&name).await {
                    profile.set(found);
                }
                // Everything is fetched once for the card pictures, and what is
                // still owned goes back on
                let mut items = catalog.peek().items.clone();
                items.sort_by_key(|i| locker.peek().equipped.get(&i.category) != Some(&i.id));
                for item in items {
                    let id = item.id.clone();
                    let worn = fetch(item).await;
                    let mine = locker.peek().equipped.get(&worn.item.category) == Some(&id)
                        && (worn.item.free || profile.peek().owned.contains(&id));
                    if mine {
                        equipped.write().retain(|w| w.item.category != worn.item.category);
                        equipped.write().push(worn.clone());
                    }
                    loaded.write().insert(id, worn);
                }
            });
        });

        // Turns the player round smoothly rather than jumping
        let (from, to) = *yaw.read();
        let turn = use_animation_with_dependencies(&(from, to), |conf, (from, to)| {
            conf.on_change(OnChange::Rerun);
            conf.on_creation(OnCreation::Run);
            AnimNum::new(*from, *to)
                .time(600)
                .ease(Ease::InOut)
                .function(Function::Cubic)
        });
        let angle = turn.read().value();
        let mut face = move |target: f32| {
            let current = yaw.peek().1;
            if current != target {
                yaw.set((current, target));
            }
        };

        // A Microsoft account that has not picked here shows its Mojang skin
        let mojang = use_player_skin(self.account.id.to_string());
        let saved_skin = locker.read().skin.clone();
        let base_skin = saved_skin
            .as_deref()
            .and_then(skin_bytes)
            .unwrap_or_else(|| {
                if self.account.is_offline() {
                    default_skin(&username)
                } else {
                    mojang.clone()
                }
            });

        let picked = pick.read().clone();
        let found = catalog.read().clone();
        let mut owned = profile.read().owned.clone();
        owned.extend(found.items.iter().filter(|i| i.free).map(|i| i.id.clone()));

        let shown_skin = match &picked {
            Some(Pick::Skin(id)) => skin_bytes(id).unwrap_or_else(|| base_skin.clone()),
            _ => base_skin,
        };
        let mut shown: Vec<Worn> = equipped.read().clone();
        if let Some(Pick::Item(worn)) = &picked {
            shown.retain(|w| w.item.category != worn.item.category);
            shown.push(worn.clone());
        }
        let mut cape = None;
        let mut cosmetics = Vec::new();
        let mut emote = None;
        for worn in &shown {
            match worn.item.category.as_str() {
                "capes" => cape = worn.frames.clone().or_else(|| worn.texture.clone()),
                "emotes" => emote = worn.emote.clone(),
                category => {
                    if let Some(slot) = slot(category) {
                        cosmetics.push((slot, bundle(worn)));
                    }
                }
            }
        }

        // What the button under the player does with the pick
        let action = picked.as_ref().map(|pick| match pick {
            Pick::Skin(id) if saved_skin.as_deref() == Some(id) => "Equipped".to_string(),
            Pick::Skin(_) => "Equip".to_string(),
            Pick::Item(worn) if !owned.contains(&worn.item.id) => match &worn.item.price {
                Some(price) => format!("Buy  {price}"),
                None => "Locked".to_string(),
            },
            Pick::Item(worn) if equipped.read().iter().any(|w| w.item.id == worn.item.id) => {
                "Unequip".to_string()
            }
            Pick::Item(_) => "Equip".to_string(),
        });

        let account = self.account.clone();
        let equip_file = file.clone();
        let store_url = found.store_url.clone();
        let equip = move || {
            let Some(current) = pick.peek().clone() else {
                return;
            };
            let account = account.clone();
            match current {
                Pick::Skin(id) => {
                    let Some((bytes, slim)) = skin_bytes(&id) else {
                        return;
                    };
                    locker.write().skin = Some(id.clone());
                    locker.peek().save(&equip_file);
                    note.set(Some("Applying skin...".into()));
                    spawn(async move {
                        note.set(Some(
                            match solace_api::apply_skin(account, bytes, slim).await {
                                Ok(done) => done.to_string(),
                                Err(err) => format!("Skin not applied. {}", explain(&err)),
                            },
                        ));
                    });
                }
                Pick::Item(worn) => {
                    if !worn.item.free && !profile.peek().owned.contains(&worn.item.id) {
                        match &store_url {
                            Some(url) if worn.item.price.is_some() => {
                                crate::platform::open_path(url);
                            }
                            _ => note.set(Some("The store website is not set up yet.".into())),
                        }
                        return;
                    }
                    let category = worn.item.category.clone();
                    let off = equipped.peek().iter().any(|w| w.item.id == worn.item.id);
                    equipped.write().retain(|w| w.item.category != category);
                    if off {
                        locker.write().equipped.remove(&category);
                        pick.set(None);
                    } else {
                        locker
                            .write()
                            .equipped
                            .insert(category, worn.item.id.clone());
                        equipped.write().push(worn);
                    }
                    locker.peek().save(&equip_file);
                    let ids: Vec<String> = locker.peek().equipped.values().cloned().collect();
                    spawn(async move {
                        // Lets other players see the choice
                        let result = match solace_api::sign_in(&account).await {
                            Ok(token) => {
                                let body = serde_json::json!({ "cosmetics": ids });
                                solace_api::act(token, "equip", body).await
                            }
                            Err(err) => Err(err),
                        };
                        // The outfit is saved on this PC whatever the server says
                        note.set(result.err().map(|err| format!("Saved here. {}", explain(&err))));
                    });
                }
            }
        };
        let mut on_equip = equip;

        // Window-sized layout: where the stool lands once the picture covers it
        let window = *Platform::get().current_window().root_size.read();
        let (w, h) = (window.width, window.height);
        let scale = (w / ART.0).max(h / ART.1);
        let stool = (
            (w - ART.0 * scale) / 2. + STOOL.0 * scale,
            (h - ART.1 * scale) / 2. + STOOL.1 * scale,
        );
        // The room's contents rise into view
        let rise = use_animation(|conf| {
            conf.on_creation(OnCreation::Run);
            AnimNum::new(1., 0.)
                .time(550)
                .ease(Ease::Out)
                .function(Function::Cubic)
        });
        let drop = rise.read().value() * h;
        let stool = (stool.0, stool.1 + drop);
        let filled = FILL * ZOOM;
        let height = BODY * scale / filled;
        let width = height * 0.7;

        let model = PlayerModel::new("locker")
            .skin(Some(shown_skin))
            .cape(cape)
            .cosmetics(cosmetics)
            .emote(emote)
            .yaw(angle)
            .pitch(0.06)
            .draggable(true)
            .turntable(true)
            .zoom(ZOOM);

        let current_tab = tab.read().clone();
        let mut names: Vec<String> = TABS.iter().map(ToString::to_string).collect();
        for item in &found.items {
            if !names.contains(&item.category) {
                names.push(item.category.clone());
            }
        }
        let menu = names.into_iter().fold(rect().spacing(8.), |menu, id| {
            let selected = current_tab == id;
            menu.child(
                rect()
                    .key(id.clone())
                    .width(Size::px(52.))
                    .height(Size::px(52.))
                    .center()
                    .corner_radius(rounded(14.))
                    .background(if selected {
                        colors::brand()
                    } else {
                        Color::from_argb(200, 18, 18, 30)
                    })
                    .a11y_role(AccessibilityRole::Button)
                    .a11y_alt(id.clone())
                    .cursor(CursorIcon::Pointer)
                    .child(icon(&id))
                    .on_press(move |_| {
                        face(facing(&id));
                        pick.set(None);
                        note.set(None);
                        tab.set(id.clone());
                    }),
            )
        });

        let mut cards: Vec<Element> = Vec::new();
        if !store && current_tab == "skins" {
            cards.push(card(
                "+ Upload",
                false,
                label()
                    .text("+")
                    .font_size(text_size(40.))
                    .color(Color::WHITE)
                    .into_element(),
                move || {
                    spawn(async move {
                        match choose_file().await {
                            Ok(Some(bytes)) => ask.set(Some(Ask::Upload(bytes))),
                            Ok(None) => {}
                            Err(err) => note.set(Some(err)),
                        }
                    });
                },
            ));
            for file in uploads.read().clone() {
                let title = file.trim_end_matches(".png").trim_end_matches(".slim");
                let selected = picked == Some(Pick::Skin(file.clone()));
                let id = file.clone();
                cards.push(card(
                    title,
                    selected,
                    picture(&file, skin_thumb(&file)),
                    move || {
                        face(FRONT);
                        pick.set(Some(Pick::Skin(id.clone())));
                    },
                ));
            }
            let wanted = search.read().to_lowercase();
            for name in DEFAULT_SKINS.into_iter().filter(|n| n.contains(wanted.trim())) {
                let mut title = name.to_string();
                title[..1].make_ascii_uppercase();
                let selected = matches!(&picked, Some(Pick::Skin(id)) if id.split(':').next() == Some(name));
                let wide = format!("{name}:wide");
                cards.push(card(
                    &title,
                    selected,
                    picture(&wide, skin_thumb(&wide)),
                    move || ask.set(Some(Ask::Arms(name.to_string()))),
                ));
            }
        } else {
            let wanted = search.read().to_lowercase();
            let listed = found.items.iter().filter(|item| {
                if !item.name.to_lowercase().contains(wanted.trim()) {
                    return false;
                }
                item.category == current_tab && owned.contains(&item.id)
            });
            for item in listed {
                let worn = loaded.read().get(&item.id).cloned();
                let art = worn
                    .as_ref()
                    .and_then(|worn| item_picture(worn, 1.))
                    .unwrap_or_else(|| icon(&item.category));
                let title = match (&item.price, owned.contains(&item.id)) {
                    (Some(price), false) if store => format!("{} {price}", item.name),
                    _ => item.name.clone(),
                };
                let selected =
                    matches!(&picked, Some(Pick::Item(w)) if w.item.id == item.id);
                let chosen = item.id.clone();
                cards.push(card(&title, selected, art, move || {
                    let worn = loaded.peek().get(&chosen).cloned();
                    if let Some(worn) = worn {
                        face(facing(&worn.item.category));
                        note.set(None);
                        pick.set(Some(Pick::Item(worn)));
                    }
                }));
            }
        }
        let empty = cards.is_empty();

        // Three cards a row
        let mut rows: Vec<Element> = Vec::new();
        let mut cards = cards.into_iter().peekable();
        while cards.peek().is_some() {
            rows.push(
                rect()
                    .horizontal()
                    .spacing(8.)
                    .children(cards.by_ref().take(3).collect::<Vec<_>>())
                    .into_element(),
            );
        }
        if empty {
            rows.push(hint("Nothing here yet. Get more in the Store."));
        }

        let tier = match profile.read().tier.as_deref() {
            Some("plus") => "  +",
            Some("plusplus") => "  ++",
            _ => "",
        };

        let dialog = ask.read().clone().map(|question| {
            let option = |title: &'static str,
                          art: Bytes,
                          key: String,
                          mut run: Box<dyn FnMut()>| {
                arm_card(title, key, art, move || run())
            };
            let body = match question {
                Ask::Arms(name) => {
                    let pick_arm = |model: &'static str, title: &'static str| {
                        let id = format!("{name}:{model}");
                        let art = skin_thumb(&id);
                        let key = id.clone();
                        option(
                            title,
                            art,
                            key,
                            Box::new(move || {
                                face(FRONT);
                                pick.set(Some(Pick::Skin(id.clone())));
                                ask.set(None);
                            }),
                        )
                    };
                    rect()
                        .spacing(12.)
                        .child(heading("Normal or slim arms?"))
                        .child(
                            rect()
                                .horizontal()
                                .spacing(10.)
                                .child(pick_arm("wide", "Normal"))
                                .child(pick_arm("slim", "Slim")),
                        )
                }
                Ask::Upload(bytes) => {
                    let save = |slim: bool, title: &'static str| {
                        let bytes = bytes.clone();
                        let art = front_view(&bytes, slim);
                        let key = format!("upload-{slim}-{}", bytes.len());
                        option(
                            title,
                            art,
                            key,
                            Box::new(move || match keep_upload(&skin_name.peek(), slim, &bytes) {
                                Ok(file) => {
                                    uploads.set(uploaded_skins());
                                    face(FRONT);
                                    pick.set(Some(Pick::Skin(file)));
                                    note.set(None);
                                    ask.set(None);
                                }
                                Err(err) => note.set(Some(err)),
                            }),
                        )
                    };
                    rect()
                        .spacing(12.)
                        .child(heading("Name your skin, then choose its arms"))
                        .child(
                            TextInput::new(skin_name)
                                .placeholder("Skin name")
                                .auto_focus(true)
                                .width(Size::px(220.)),
                        )
                        .child(
                            rect()
                                .horizontal()
                                .spacing(10.)
                                .child(save(false, "Normal"))
                                .child(save(true, "Slim")),
                        )
                }
            };
            rect()
                .position(Position::new_global().top(0.).left(0.))
                .width(Size::px(w))
                .height(Size::px(h))
                .layer(Layer::Overlay)
                .center()
                .background(Color::from_argb(150, 0, 0, 0))
                .on_press(move |_| ask.set(None))
                .child(
                    rect()
                        .padding(22.)
                        .spacing(12.)
                        .cross_align(Alignment::Center)
                        .corner_radius(rounded(18.))
                        .background(Color::from_rgb(20, 20, 32))
                        .on_press(|e: Event<PressEventData>| e.stop_propagation())
                        .child(body)
                        .maybe_child(note.read().clone().map(|s| hint(&s))),
                )
                .into_element()
        });

        rect()
            .width(Size::fill())
            .height(Size::fill())
            .child(
                rect()
                    .position(
                        Position::new_global()
                            .left(stool.0 - width / 2.)
                            .top(stool.1 - height * (1. + filled) / 2.),
                    )
                    .width(Size::px(width))
                    .height(Size::px(height))
                    .layer(Layer::Relative(2))
                    .child(model),
            )
            .child(
                rect()
                    .position(Position::new_global().left(stool.0 - 130.).top(h - 156. + drop))
                    .width(Size::px(260.))
                    .cross_align(Alignment::Center)
                    .spacing(8.)
                    .layer(Layer::Relative(4))
                    .child(
                        rect()
                            .padding(Gaps::new_symmetric(8., 20.))
                            .corner_radius(rounded(19.))
                            .background(Color::from_argb(210, 12, 12, 22))
                            .child(
                                label()
                                    .text(format!("{username}{tier}"))
                                    .font_size(text_size(15.))
                                    .font_weight(FontWeight::BOLD)
                                    .color(Color::WHITE),
                            ),
                    )
                    .maybe_child(action.map(|title| {
                        rect()
                            .width(Size::px(180.))
                            .child(chip(&title, true, move || on_equip()))
                            .into_element()
                    }))
                    .maybe_child(note.read().clone().map(|s| hint(&s))),
            )
            .child(
                rect()
                    .horizontal()
                    .height(Size::fill())
                    .padding(Gaps::new(12., 0., 24., 24.))
                    .margin(Gaps::new(drop, 0., 0., 0.))
                    .spacing(12.)
                    .layer(Layer::Relative(6))
                    .maybe_child((!store).then(|| menu.into_element()))
                    .child(
                        rect()
                            .width(Size::px(340.))
                            .height(Size::fill())
                            .padding(10.)
                            .corner_radius(rounded(16.))
                            .background(Color::from_argb(190, 12, 12, 22))
                            .spacing(8.)
                            .child(
                                TextInput::new(search)
                                    .placeholder("Search")
                                    .width(Size::fill()),
                            )
                            .child(
                                ScrollArea::new()
                                    .width(Size::fill())
                                    .height(Size::fill())
                                    .spacing(8.)
                                    .children(rows),
                            ),
                    ),
            )
            .maybe_child(dialog)
    }
}

fn heading(text: &str) -> Element {
    label()
        .text(text.to_string())
        .font_size(text_size(16.))
        .font_weight(FontWeight::BOLD)
        .color(Color::WHITE)
        .into_element()
}

/// A larger card, so the one pixel difference between arm styles shows
fn arm_card(
    title: &'static str,
    key: String,
    art: Bytes,
    mut on_press: impl FnMut() + 'static,
) -> Element {
    rect()
        .width(Size::px(130.))
        .padding(10.)
        .spacing(8.)
        .cross_align(Alignment::Center)
        .corner_radius(rounded(12.))
        .background(Color::from_rgb(30, 30, 46))
        .a11y_role(AccessibilityRole::Button)
        .cursor(CursorIcon::Pointer)
        .on_press(move |_| on_press())
        .child(
            ImageViewer::new((format!("arms-{key}"), art))
                .width(Size::px(88.))
                .height(Size::px(176.)),
        )
        .child(
            label()
                .text(title)
                .font_size(text_size(13.))
                .font_weight(FontWeight::SEMI_BOLD)
                .color(Color::WHITE),
        )
        .into_element()
}

fn card(title: &str, selected: bool, art: Element, mut on_press: impl FnMut() + 'static) -> Element {
    rect()
        .width(Size::px(100.))
        .height(Size::px(144.))
        .center()
        .cross_align(Alignment::Center)
        .spacing(6.)
        .padding(6.)
        .corner_radius(rounded(12.))
        .background(Color::from_argb(220, 30, 30, 46))
        .border(crate::ui::border_all_color(
            2.,
            if selected {
                colors::brand()
            } else {
                Color::TRANSPARENT
            },
        ))
        .a11y_role(AccessibilityRole::Button)
        .cursor(CursorIcon::Pointer)
        .on_press(move |_| on_press())
        .child(art)
        .child(
            label()
                .text(title.to_string())
                .width(Size::fill())
                .max_lines(2)
                .text_align(TextAlign::Center)
                .text_overflow(TextOverflow::Ellipsis)
                .font_size(text_size(11.))
                .color(Color::WHITE),
        )
        .into_element()
}

pub(super) fn hint(text: &str) -> Element {
    label()
        .text(text.to_string())
        .font_size(text_size(12.))
        .color(colors::fg_secondary())
        .into_element()
}

pub(super) fn chip(title: &str, selected: bool, mut on_press: impl FnMut() + 'static) -> Element {
    rect()
        .width(Size::fill())
        .padding(Gaps::new_symmetric(10., 12.))
        .corner_radius(rounded(10.))
        .background(if selected {
            colors::brand()
        } else {
            Color::from_argb(200, 30, 30, 46)
        })
        .a11y_role(AccessibilityRole::Button)
        .cursor(CursorIcon::Pointer)
        .on_press(move |_| on_press())
        .child(
            label()
                .text(title.to_string())
                .max_lines(1)
                .text_overflow(TextOverflow::Ellipsis)
                .font_size(text_size(13.))
                .font_weight(FontWeight::SEMI_BOLD)
                .color(Color::WHITE),
        )
        .into_element()
}
