use freya::animation::*;
use bytes::Bytes;
use freya::engine::prelude::{Paint, SamplingOptions, SkData, SkImage, SkRect};
use freya::prelude::*;
use freya::query::QueryStateData;
use freya::router::*;
use skia_safe::canvas::SrcRectConstraint;
use skia_safe::sampling_options::CubicResampler;

use crate::Route;
use crate::components::Button;
use crate::components::{
    AppNavbar, CodeBlock, CrashDialog, FileDropOverlay, Icon,
    IconType, OverlayPopup, accept_drop, copy_button, use_provide_home_stack, use_provide_lobby,
};
use crate::i18n::{t, tf};
use crate::layout::AnimatedAppOutlet;
use solace_db::models::ClusterId;

use crate::components::upload_mclogs::use_mclogs_feedback;
use crate::hooks::{
    ActiveClusterState, BROWSER_COMPAT_DEFAULT, BrowserCompatState, BrowserStateStore,
    BrowserTypeState, DataPackWorldState, loaded_image, settled_or_loading, use_backgrounds, use_cached_image, use_clusters, use_current_account,
    use_dispatch, use_game_snapshot, use_launcher, use_provide_active_cluster,
    use_provide_browser_compat, use_provide_browser_state, use_provide_browser_type,
    use_provide_datapack_world, use_splash, use_upload_log,
};
use crate::theme::{colors, rounded, text_size};
use solace_events::LaunchStage;
use std::collections::HashMap;
use std::path::PathBuf;

#[derive(PartialEq)]
pub struct AppShell;

impl Component for AppShell {
    fn render(&self) -> impl IntoElement {
        let active_cluster = use_state(|| None::<ClusterId>);
        use_provide_active_cluster(ActiveClusterState(active_cluster));
        use_provide_lobby();
        use_provide_home_stack();

        let browser_compat = use_state(|| BROWSER_COMPAT_DEFAULT);
        use_provide_browser_compat(BrowserCompatState(browser_compat));

        let browser_state = use_state(HashMap::new);
        use_provide_browser_state(BrowserStateStore(browser_state));

        let browser_type = use_state(|| "mod".to_string());
        use_provide_browser_type(BrowserTypeState(browser_type));

        let datapack_world = use_state(HashMap::new);
        use_provide_datapack_world(DataPackWorldState(datapack_world));

        use_mclogs_feedback(use_upload_log());

        let dispatch = use_dispatch();
        if let Some(account) = settled_or_loading(&use_current_account()) {
            dispatch.sync_chat_owner(account.as_ref());
        }

        // `FileDrop` bubbles so anything a drop zone doesn't `stop_propagation()` lands here
        let mut drop_hovering = use_state(|| false);
        let drop_pending = use_state(Vec::<PathBuf>::new);
        let dropped_modpacks = use_state(Vec::<PathBuf>::new);

        let game = use_game_snapshot();

        let running_cluster = game
            .stages
            .iter()
            .find(|(_, s)| **s == LaunchStage::Running)
            .map(|(id, _)| *id);

        // Peeked so turning the setting back on mid-game doesn't yank the view
        let station = use_dispatch().station();
        use_side_effect_with_deps(&running_cluster, move |running| {
            let open_log = station.peek().settings.settings.open_game_log_on_launch;
            if let Some(cluster_id) = *running
                && open_log
            {
                spawn(async move {
                    let _ = RouterContext::get().push(Route::ProcessLogs { cluster_id });
                });
            }
        });

        rect()
            .vertical()
            .width(Size::fill())
            .height(Size::fill())
            .color(colors::fg_primary())
            .overflow(Overflow::Clip)
            .on_global_file_hover(move |_| drop_hovering.set(true))
            .on_global_file_hover_cancelled(move |_| drop_hovering.set(false))
            .on_file_drop(move |e: Event<FileEventData>| {
                drop_hovering.set(false);
                accept_drop(&e.file_paths, drop_pending, dropped_modpacks);
            })
            .child(AppNavbar)
            .child(AppHomeBackground)
            .child(
                rect()
                    .width(Size::fill())
                    .height(Size::fill())
                    .child(AnimatedRouter::<Route>::new(AnimatedAppOutlet)),
            )
            .child(FileDropOverlay {
                hovering: drop_hovering,
                pending: drop_pending,
                modpacks: dropped_modpacks,
            })
            .maybe_child(
                game.error
                    .clone()
                    .map(|message| LaunchErrorDialog { message }.into_element()),
            )
            .maybe_child(
                game.current_crash()
                    .filter(|_| game.error.is_none())
                    .map(|crash| CrashDialog { crash }.into_element()),
            )
    }
}

pub fn hides_overlay(route: &Route) -> bool {
    matches!(route, Route::Home {})
}

#[derive(PartialEq)]
struct LaunchErrorDialog {
    message: String,
}

impl Component for LaunchErrorDialog {
    fn render(&self) -> impl IntoElement {
        let dispatch = crate::hooks::use_dispatch();
        let close = dispatch.clone();
        let outside_close = dispatch.clone();
        let copy_dispatch = dispatch.clone();
        OverlayPopup::new()
            .on_close(move |_| close.dismiss_game_error())
            .child(
                rect()
                    .width(Size::window_percent(100.))
                    .height(Size::window_percent(100.))
                    .center()
                    .on_press(move |_| outside_close.dismiss_game_error())
                    .child(
                        rect()
                            .vertical()
                            .width(Size::px(560.))
                            .background(colors::page_elevated())
                            .corner_radius(rounded(16.))
                            .padding(Gaps::new_all(24.))
                            .spacing(16.)
                            .border(crate::ui::border_all_color(1., colors::component_border()))
                            .on_press(|e: Event<PressEventData>| e.stop_propagation())
                            .child(
                                rect()
                                    .horizontal()
                                    .cross_align(Alignment::Center)
                                    .spacing(10.)
                                    .child(
                                        Icon::new(IconType::AlertTriangle)
                                            .size(20.)
                                            .color(colors::danger()),
                                    )
                                    .child(
                                        label()
                                            .text(t("solace.layout.game_error.title"))
                                            .font_size(text_size(18.))
                                            .font_weight(FontWeight::SEMI_BOLD)
                                            .color(colors::fg_primary()),
                                    ),
                            )
                            .child(
                                label()
                                    .text(t("solace.layout.game_error.description"))
                                    .font_size(text_size(13.))
                                    .color(colors::fg_secondary()),
                            )
                            .child(
                                CodeBlock::new(self.message.clone())
                                    .background(colors::page())
                                    .height(260.),
                            )
                            .child(
                                rect()
                                    .horizontal()
                                    .width(Size::fill())
                                    .main_align(Alignment::End)
                                    .spacing(10.)
                                    .child(copy_button(
                                        self.message.clone(),
                                        t("solace.layout.game_error.copied"),
                                        copy_dispatch,
                                    ))
                                    .child(
                                        Button::new()
                                            .primary()
                                            .on_press(move |_| dispatch.dismiss_game_error())
                                            .text(t("solace.common.close")),
                                    ),
                            ),
                    ),
            )
    }
}

pub(crate) fn appshell_overlay(alpha: f32) -> Rect {
    let alpha = alpha.clamp(0., 1.);
    let scale = |a: u8| (f32::from(a) * alpha).round() as u8;
    let top = if colors::is_light() { 215 } else { 100 };

    rect()
        .width(Size::fill())
        .height(Size::fill())
        .position(Position::new_absolute())
        .interactive(false)
        .layer(Layer::Relative(2))
        .child(
            rect()
                .height(Size::px(200.))
                .width(Size::fill())
                .background(
                    LinearGradient::new()
                        .stop((colors::shade().with_a(scale(top)), 0.))
                        .stop((colors::page().with_a(scale(255)), 95.0)),
                ),
        )
        .child(
            rect()
                .height(Size::fill())
                .width(Size::fill())
                .background(colors::page().with_a(scale(255))),
        )
}

pub const HOME_BACKGROUND_ASSET: &str = "backgrounds/bg.jpg";

/// Card art for a version with no official Mojang cover
pub const DEFAULT_COVER_ASSET: &str = "versions/version.jpg";

/// Subtle enough to keep the picture recognisable
const BACKGROUND_BLUR: f32 = 1.;
const BACKGROUND_DIM: u8 = 90;

/// The server's `images` folder when it can be reached, otherwise the bundled
/// background picture
#[derive(PartialEq, Clone, Copy)]
pub struct AppHomeBackground;

impl Component for AppHomeBackground {
    fn render(&self) -> impl IntoElement {
        let clusters_query = use_clusters();
        let launcher = use_launcher();
        let splash = use_splash();

        // The home view is populated once these settle which releases the splash curtain
        let clusters_settled = matches!(
            &*clusters_query.read().state(),
            QueryStateData::Settled { .. }
        );
        let home_ready = clusters_settled && !launcher.fetching;
        use_side_effect_with_deps(&home_ready, move |&ready| {
            if ready {
                let mut flag = splash.home_ready;
                if !*flag.peek() {
                    flag.set(true);
                }
            }
        });

        let background_list = settled_or_loading(&use_backgrounds()).unwrap_or_default();
        let count = background_list.images.len();
        let interval = background_list.interval();
        let mut wallpaper = use_state(|| 0usize);
        let mut wallpaper_task = use_state(|| None::<OwnedTaskHandle>);
        use_side_effect_with_deps(&(count, interval), move |&(count, interval)| {
            if count <= 1 {
                wallpaper_task.set(None);
                return;
            }
            let first = *wallpaper.peek() % count;
            wallpaper.set(first);
            let handle = spawn(async move {
                loop {
                    tokio::time::sleep(std::time::Duration::from_secs(interval)).await;
                    let next = (*wallpaper.peek() + 1) % count;
                    wallpaper.set(next);
                }
            });
            wallpaper_task.set(Some(handle.owned()));
        });
        let wallpaper_url = (count > 0)
            .then(|| background_list.images.get(*wallpaper.read() % count).cloned())
            .flatten();
        let wallpaper_query = use_cached_image(
            wallpaper_url.clone(),
            solace_core::images::BACKGROUND_IMAGE_EDGE,
        );
        let art_bytes = loaded_image(wallpaper_url.as_deref(), &wallpaper_query)
            .map(|(_, bytes)| bytes)
            .unwrap_or_else(bundled_background);

        if matches!(
            use_route::<crate::routes::Route>(),
            crate::routes::Route::Wardrobe {}
        ) {
            static ROOM: std::sync::LazyLock<Bytes> = std::sync::LazyLock::new(|| {
                crate::AppAssets::get_bytes("backgrounds/wardrobe.jpg").unwrap_or_default()
            });
            return BackgroundArt {
                art_bytes: ROOM.clone(),
                blur: 0.,
                dim: 0,
                rise: true,
            }
            .into_element();
        }
        BackgroundArt {
            art_bytes,
            blur: BACKGROUND_BLUR,
            dim: BACKGROUND_DIM,
            rise: false,
        }
        .into_element()
    }
}

fn bundled_background() -> Bytes {
    static ART: std::sync::LazyLock<Bytes> = std::sync::LazyLock::new(|| {
        crate::AppAssets::get_bytes(HOME_BACKGROUND_ASSET).unwrap_or_default()
    });
    ART.clone()
}

#[derive(PartialEq, Clone)]
struct BackgroundArt {
    art_bytes: Bytes,
    blur: f32,
    dim: u8,
    /// Slides up from the bottom when it first appears
    rise: bool,
}

impl Component for BackgroundArt {
    fn render(&self) -> impl IntoElement {
        let mut img_cache = use_state(|| None::<(usize, SkImage)>);
        let src_ptr = self.art_bytes.as_ptr() as usize;
        let cached = img_cache.peek().clone();
        let image = match cached {
            Some((ptr, img)) if ptr == src_ptr => Some(img),
            _ => {
                let decoded = decode_background_image(&self.art_bytes);
                if let Some(img) = &decoded {
                    img_cache.set(Some((src_ptr, img.clone())));
                }
                decoded
            }
        };

        let sigma = self.blur;
        let rising = self.rise;
        let slide = use_animation_with_dependencies(&rising, |conf, &rising| {
            conf.on_creation(OnCreation::Run);
            conf.on_change(OnChange::Rerun);
            AnimNum::new(if rising { 1. } else { 0. }, 0.)
                .time(550)
                .ease(Ease::Out)
                .function(Function::Cubic)
        });
        let offset = slide.read().value();
        let render_cb = RenderCallback::new(move |ctx: &mut FillRenderContext| {
            let RenderTarget::Background { canvas, .. } = &ctx.target else {
                return;
            };
            let Some(image) = &image else {
                return;
            };
            let (w, h) = (ctx.size.width, ctx.size.height);
            let (iw, ih) = (image.width() as f32, image.height() as f32);
            if w <= 0.0 || h <= 0.0 || iw <= 0.0 || ih <= 0.0 {
                return;
            }

            // Cover the window: crop the long side, never stretch
            let (crop_w, crop_h) = if iw / ih > w / h {
                (ih * w / h, ih)
            } else {
                (iw, iw * h / w)
            };
            let src = SkRect::new(
                (iw - crop_w) * 0.5,
                (ih - crop_h) * 0.5,
                (iw + crop_w) * 0.5,
                (ih + crop_h) * 0.5,
            );
            // Drawn past the edges so the blur has no pale fringe
            let bleed = sigma * 3.;
            let drop = offset * h;
            let dst = SkRect::new(-bleed, drop - bleed, w + bleed, drop + h + bleed);

            let mut paint = Paint::default();
            paint.set_anti_alias(true);
            if sigma > 0. {
                paint.set_image_filter(freya::engine::prelude::blur(
                    (sigma, sigma),
                    None,
                    None,
                    None,
                ));
            }
            let sampling = SamplingOptions::from(CubicResampler::mitchell());
            canvas.draw_image_rect_with_sampling_options(
                image,
                Some((&src, SrcRectConstraint::Strict)),
                dst,
                sampling,
                &paint,
            );
        });

        rect()
            .width(Size::fill())
            .height(Size::fill())
            .overflow(Overflow::Clip)
            .position(Position::new_absolute())
            .background(colors::art_backdrop())
            .interactive(false)
            .child(
                rect()
                    .expanded()
                    .position(Position::new_absolute())
                    .layer(Layer::Relative(1))
                    .background(Color::BLACK.with_a(self.dim)),
            )
            .child(
                rect()
                    .key(src_ptr as u64)
                    .width(Size::fill())
                    .height(Size::fill())
                    .position(Position::new_absolute())
                    .layer(Layer::Relative(0))
                    .background(render_cb),
            )
    }
}

fn decode_background_image(bytes: &Bytes) -> Option<SkImage> {
    let data = unsafe { SkData::new_bytes(bytes) };
    let img = SkImage::from_encoded(data)?;
    Some(img.make_raster_image(None, None).unwrap_or(img))
}


pub(crate) fn navigate_back(at_home: bool) {
    let router = RouterContext::get();
    if router.can_go_back() {
        router.go_back();
    } else if !at_home {
        let _ = router.push(Route::Home {});
    }
}

pub(crate) fn back_button(destination: &str) -> impl IntoElement {
    Button::new()
        .ghost()
        .small()
        .on_press(|_| {
            // Only rendered off home so the history-empty fallback is reachable
            navigate_back(false);
        })
        .margin(Gaps::new(0., 0., 0., 32.))
        .child(Icon::new(IconType::ArrowLeft).size(12.))
        .text(tf("solace.layout.back_to", &[&destination]))
}

pub(crate) fn home_button() -> impl IntoElement {
    Button::new()
        .ghost()
        .small()
        .on_press(|_| {
            let _ = freya::router::RouterContext::get().replace(crate::routes::Route::Home {});
        })
        .margin(Gaps::new(0., 0., 0., 32.))
        .child(Icon::new(IconType::ArrowLeft).size(12.))
        .text(tf("solace.layout.back_to", &[&crate::routes::Route::Home {}.title()]))
}
