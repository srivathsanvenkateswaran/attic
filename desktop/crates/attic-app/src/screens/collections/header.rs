//! The header card and its controls, shared by every collection page.
//!
//! The card is not a kit component: DESIGN.md describes it as a private screen-level surface drawn
//! with kit tokens. Everything inside it — art, text, buttons, tooltips — is a kit component.

use attic_kit::{
    AppBarSurface, BarResponse, ButtonOpts, ButtonSize, ButtonVariant, CoverShape, IconButtonOpts,
    IconButtonVariant, IconButtonWidth, TextStyle, ToggleOpts,
};
use egui::{Pos2, Rect, Response, Sense, Ui, UiBuilder, Vec2};

use crate::{
    model::collections::{CollectionArt, CollectionHeader, PlayControls, RadioInfo},
    screens::Covers,
};

use super::{Control, Frame};

/// The buttons and links a header card drew, so a page can turn them into intents.
pub(crate) struct HeaderResponse {
    pub play: Response,
    pub shuffle: Response,
    pub add: Response,
    pub radio: Option<Response>,
    pub menu: Option<Response>,
    pub byline: Option<Response>,
}

/// Where the card puts each of its parts. Kept as a plain struct so a frame test can click the same
/// rectangle the frame drew.
#[derive(Clone, Debug)]
pub(crate) struct Geometry {
    pub card: Rect,
    pub cover: Rect,
    pub title: Rect,
    pub byline: Option<Rect>,
    pub meta: Vec<Rect>,
    pub play: Rect,
    pub shuffle: Rect,
    pub add: Rect,
    pub radio: Option<Rect>,
    pub menu: Option<Rect>,
    pub buttons_height: f32,
}

fn cover_side(pane_height: f32, inside: f32, rest: f32, two_panes: bool, own_screen: bool) -> f32 {
    if !two_panes {
        return 200.0;
    }
    // The detail bar and the player bar occupy 88 below the title strip on an own screen; beside
    // the Library's list there is neither, so only the card's clearance is reserved.
    let below = if own_screen { 88.0 } else { 8.0 };
    (pane_height - 8.0 - below - 32.0 - rest).clamp(120.0, inside.max(120.0))
}

/// Measure the card for a pane. `radio` replaces Add on a genre; `menu` adds a kebab at the row's
/// end beside the Library's list.
pub(crate) fn geometry(
    ui: &Ui,
    frame: &Frame,
    header: &CollectionHeader,
    controls: &PlayControls,
    radio: bool,
    menu: bool,
) -> Geometry {
    let inside = (frame.card_width - 32.0).max(0.0);
    let title_style = if matches!(header.art, CollectionArt::Artist(_)) {
        TextStyle::ArtistTitle
    } else {
        TextStyle::CollectionTitle
    };
    let title_h = attic_kit::measure_text(ui, title_style, &header.title, inside, 3).y;
    let byline_h = header.byline.as_ref().map_or(0.0, |_| 28.0 + 10.0);
    let meta: Vec<f32> = header
        .meta
        .iter()
        .map(|line| attic_kit::measure_text(ui, TextStyle::BodyMedium, line, inside, 2).y + 6.0)
        .collect();
    let texts = title_h + byline_h + meta.iter().sum::<f32>();

    let label = if controls.is_playing {
        controls.pause_label
    } else {
        controls.play_label
    };
    let play_min = attic_kit::text_width(ui, TextStyle::PlayLabel, label).max(
        attic_kit::text_width(ui, TextStyle::PlayLabel, controls.pause_label),
    ) + 24.0
        + 8.0
        + ACTION_BOX;
    let gap = attic_kit::space::CHIP_GAP;
    let round = 56.0;
    // Play, the gap after it, both round buttons and their gaps, and the menu with its own gap.
    let extra = round + gap + round + gap + if menu { gap + ACTION_BOX } else { 0.0 };
    let one_row = inside - extra >= play_min;
    let buttons_height = if one_row { 56.0 } else { 56.0 * 2.0 + 8.0 };
    let rest = 16.0 + texts + 16.0 + buttons_height;
    let side = cover_side(
        ui.available_height(),
        inside,
        rest,
        frame.two_panes,
        frame.back,
    );
    let card_x = ui.min_rect().left() + if frame.two_panes { frame.lead } else { 24.0 };
    let card_y = ui.min_rect().top() + 8.0;
    let card = Rect::from_min_size(
        Pos2::new(card_x, card_y),
        Vec2::new(
            frame.card_width,
            16.0 + side + 16.0 + texts + 16.0 + buttons_height + 16.0,
        ),
    );
    let mut y = card.top() + 16.0 + side + 16.0;
    let title = Rect::from_min_size(Pos2::new(card.left() + 16.0, y), Vec2::new(inside, title_h));
    y += title_h;
    let byline = header.byline.as_ref().map(|_| {
        let rect = Rect::from_min_size(
            Pos2::new(card.left() + 16.0, y + 10.0),
            Vec2::new(inside, 28.0),
        );
        y += byline_h;
        rect
    });
    let mut meta_rects = Vec::new();
    for height in meta {
        y += 6.0;
        meta_rects.push(Rect::from_min_size(
            Pos2::new(card.left() + 16.0, y),
            Vec2::new(inside, height - 6.0),
        ));
        y += height;
    }
    let buttons_y = card.top() + 16.0 + side + 16.0 + texts + 16.0;
    let play_width = if one_row { inside - extra } else { inside };
    let play = Rect::from_min_size(
        Pos2::new(card.left() + 16.0, buttons_y),
        Vec2::new(play_width.max(0.0), 56.0),
    );
    let small_y = if one_row {
        buttons_y
    } else {
        buttons_y + 56.0 + 8.0
    };
    let small_x = if one_row {
        play.right() + gap
    } else {
        card.left() + 16.0
    };
    let shuffle = Rect::from_min_size(Pos2::new(small_x, small_y), Vec2::splat(round));
    let add = Rect::from_min_size(
        Pos2::new(shuffle.right() + gap, small_y),
        Vec2::splat(round),
    );
    let radio =
        radio.then(|| Rect::from_min_size(Pos2::new(add.left(), add.top()), Vec2::splat(round)));
    let menu = menu.then(|| {
        Rect::from_min_size(
            Pos2::new(add.right() + gap, small_y),
            Vec2::new(ACTION_BOX, round),
        )
    });
    Geometry {
        card,
        cover: Rect::from_min_size(
            Pos2::new(card.left() + 16.0, card.top() + 16.0),
            Vec2::splat(side),
        ),
        title,
        byline,
        meta: meta_rects,
        play,
        shuffle,
        add,
        radio,
        menu,
        buttons_height,
    }
}

/// The header as a row above a single scrolling column, for the Library's narrow detail pane.
pub(crate) fn row_card(
    ui: &mut Ui,
    frame: &Frame,
    header: &CollectionHeader,
    controls: &PlayControls,
    covers: &dyn Covers,
    radio: Option<&RadioInfo>,
    menu_label: Option<&str>,
) -> HeaderResponse {
    let colors = attic_kit::scheme(ui);
    let card = Rect::from_min_size(
        Pos2::new(ui.min_rect().left() + 24.0, ui.min_rect().top() + 8.0),
        Vec2::new(frame.card_width.max(0.0), 232.0),
    );
    let draw = |ui: &mut Ui| {
        ui.painter().rect_filled(
            card,
            attic_kit::CornerRadii::same(attic_kit::shapes::EXTRA_LARGE_INCREASED).to_egui(),
            colors.surface_container,
        );
        let mut child = ui.new_child(UiBuilder::new().max_rect(card));
        child.spacing_mut().item_spacing = Vec2::ZERO;
        let cover = Rect::from_min_size(
            Pos2::new(card.left() + 16.0, card.top() + 16.0),
            Vec2::splat(200.0),
        );
        place(&mut child, cover, |ui| {
            let texture = |key: &crate::services::library::CoverKey| covers.texture(key, 200.0);
            match &header.art {
                CollectionArt::Cover(key) => attic_kit::cover(
                    ui,
                    key.as_ref().and_then(texture),
                    Some(200.0),
                    CoverShape::BySize,
                ),
                CollectionArt::Artist(key) => {
                    attic_kit::artist_cover(ui, key.as_ref().and_then(texture), Some(200.0))
                }
                CollectionArt::Mosaic(keys) => {
                    let arts: Vec<_> = keys.iter().filter_map(texture).collect();
                    attic_kit::mosaic(ui, &arts, Some(200.0), CoverShape::BySize)
                }
                CollectionArt::Favourites => {
                    attic_kit::favourites_art(ui, Some(200.0), CoverShape::BySize)
                }
            };
        });
        let text_x = cover.right() + 20.0;
        let text_w = (card.right() - 16.0 - text_x).max(0.0);
        let mut y = card.top() + 16.0;
        let title_style = if matches!(header.art, CollectionArt::Artist(_)) {
            TextStyle::ArtistTitle
        } else {
            TextStyle::CollectionTitle
        };
        let title_h = attic_kit::measure_text(ui, title_style, &header.title, text_w, 2).y;
        place(
            &mut child,
            Rect::from_min_size(Pos2::new(text_x, y), Vec2::new(text_w, title_h)),
            |ui| {
                attic_kit::narrowing_text(
                    ui,
                    &header.title,
                    title_style,
                    colors.on_surface,
                    text_w,
                    2,
                    &[],
                )
            },
        );
        y += title_h;
        if let Some(byline) = &header.byline {
            y += 10.0;
            let rect = Rect::from_min_size(Pos2::new(text_x, y), Vec2::new(text_w, 28.0));
            let link = byline.open_artist_key.is_some();
            let response =
                child.allocate_rect(rect, if link { Sense::click() } else { Sense::hover() });
            place(&mut child, rect, |ui| {
                let art = byline
                    .cover
                    .as_ref()
                    .and_then(|key| covers.texture(key, 28.0));
                ui.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::ZERO;
                    attic_kit::artist_cover(ui, art, Some(28.0));
                    ui.add_space(8.0);
                    attic_kit::text_colored(
                        ui,
                        TextStyle::SheetHeaderTitle,
                        &byline.name,
                        if link {
                            colors.primary
                        } else {
                            colors.on_surface
                        },
                    );
                });
            });
            y += 38.0;
            return (response, y);
        }
        (child.allocate_response(Vec2::ZERO, Sense::hover()), y)
    };
    let (byline, mut y) = match header.cover_seed.as_ref().and_then(|key| covers.seed(key)) {
        Some(seed) => attic_kit::from_art(ui, seed, draw),
        None => draw(ui),
    };
    // Meta lines and buttons are drawn after the closure so the row's column can be laid out from
    // the same tokens a card uses. The return value carries the byline response.
    let mut child = ui.new_child(UiBuilder::new().max_rect(card));
    child.spacing_mut().item_spacing = Vec2::ZERO;
    let text_x = card.left() + 16.0 + 200.0 + 20.0;
    let text_w = (card.right() - 16.0 - text_x).max(0.0);
    for line in &header.meta {
        y += 6.0;
        let height = attic_kit::measure_text(&child, TextStyle::BodyMedium, line, text_w, 2).y;
        place(
            &mut child,
            Rect::from_min_size(Pos2::new(text_x, y), Vec2::new(text_w, height)),
            |ui| attic_kit::secondary_text(ui, TextStyle::BodyMedium, line),
        );
        y += height;
    }
    let buttons_y = card.bottom() - 16.0 - 56.0;
    let label = if controls.is_playing {
        controls.pause_label
    } else {
        controls.play_label
    };
    let gap = attic_kit::space::CHIP_GAP;
    let round = 56.0;
    let extra = round
        + gap
        + round
        + gap
        + if menu_label.is_some() {
            gap + ACTION_BOX
        } else {
            0.0
        };
    let play_w = (text_w - extra).max(0.0);
    let play = place(
        &mut child,
        Rect::from_min_size(Pos2::new(text_x, buttons_y), Vec2::new(play_w, 56.0)),
        |ui| {
            attic_kit::button(
                ui,
                label,
                ButtonOpts {
                    variant: ButtonVariant::Filled,
                    size: ButtonSize::Medium,
                    leading: Some(if controls.is_playing {
                        attic_kit::Symbol::Pause
                    } else {
                        attic_kit::Symbol::PlayArrow
                    }),
                    leading_filled: true,
                    squared: controls.is_playing,
                    enabled: controls.enabled,
                    fill_width: true,
                    ..ButtonOpts::default()
                },
            )
        },
    );
    let small_x = text_x + play_w + gap;
    let shuffle = place(
        &mut child,
        Rect::from_min_size(Pos2::new(small_x, buttons_y), Vec2::splat(round)),
        |ui| {
            attic_kit::toggle_button(
                ui,
                attic_kit::Symbol::Shuffle,
                controls.shuffle_on,
                &controls.shuffle_cd,
                ToggleOpts {
                    medium: true,
                    tonal_when_off: true,
                    enabled: controls.enabled,
                    ..ToggleOpts::default()
                },
            )
        },
    );
    let add_x = small_x + round + gap;
    let add = if radio.is_none() {
        place(
            &mut child,
            Rect::from_min_size(Pos2::new(add_x, buttons_y), Vec2::splat(56.0)),
            |ui| {
                attic_kit::icon_button(
                    ui,
                    attic_kit::Symbol::PlaylistAdd,
                    &controls.add_to_playlist_cd,
                    IconButtonOpts {
                        variant: IconButtonVariant::Tonal,
                        medium: true,
                        enabled: controls.enabled,
                        ..IconButtonOpts::default()
                    },
                )
            },
        )
    } else {
        child.allocate_response(Vec2::ZERO, Sense::hover())
    };
    let radio = radio.map(|info| {
        place(
            &mut child,
            Rect::from_min_size(Pos2::new(add_x, buttons_y), Vec2::splat(56.0)),
            |ui| {
                attic_kit::icon_button(
                    ui,
                    attic_kit::Symbol::Sensors,
                    &info.cd,
                    IconButtonOpts {
                        variant: IconButtonVariant::Tonal,
                        medium: true,
                        enabled: controls.enabled,
                        ..IconButtonOpts::default()
                    },
                )
            },
        )
    });
    let menu = menu_label.map(|label| {
        place(
            &mut child,
            Rect::from_min_size(
                Pos2::new(add_x + round + gap, buttons_y),
                Vec2::new(ACTION_BOX, round),
            ),
            |ui| {
                attic_kit::icon_button(
                    ui,
                    attic_kit::Symbol::MoreVert,
                    label,
                    IconButtonOpts {
                        variant: IconButtonVariant::Standard,
                        width: IconButtonWidth::Narrow,
                        medium: true,
                        ..IconButtonOpts::default()
                    },
                )
            },
        )
    });
    ui.advance_cursor_after_rect(card);
    HeaderResponse {
        play,
        shuffle,
        add,
        radio,
        menu,
        byline: header.byline.as_ref().map(|_| byline),
    }
}

/// Draw the card in `geo`, tinted from the collection's cover seed when one has loaded.
pub(crate) fn card(
    ui: &mut Ui,
    geo: &Geometry,
    header: &CollectionHeader,
    controls: &PlayControls,
    covers: &dyn Covers,
    radio: Option<&RadioInfo>,
    menu_label: Option<&str>,
) -> HeaderResponse {
    let seed = header.cover_seed.as_ref().and_then(|key| covers.seed(key));
    let draw = |ui: &mut Ui| draw_card(ui, geo, header, controls, covers, radio, menu_label);
    match seed {
        Some(seed) => attic_kit::from_art(ui, seed, draw),
        None => draw(ui),
    }
}

fn draw_card(
    ui: &mut Ui,
    geo: &Geometry,
    header: &CollectionHeader,
    controls: &PlayControls,
    covers: &dyn Covers,
    radio: Option<&RadioInfo>,
    menu_label: Option<&str>,
) -> HeaderResponse {
    let colors = attic_kit::scheme(ui);
    ui.painter().rect_filled(
        geo.card,
        attic_kit::CornerRadii::same(attic_kit::shapes::EXTRA_LARGE_INCREASED).to_egui(),
        colors.surface_container,
    );
    let mut card_ui = ui.new_child(UiBuilder::new().max_rect(geo.card));
    card_ui.spacing_mut().item_spacing = Vec2::ZERO;

    place(&mut card_ui, geo.cover, |ui| {
        let side = geo.cover.width();
        let texture = |key: &crate::services::library::CoverKey| covers.texture(key, side);
        match &header.art {
            CollectionArt::Cover(key) => attic_kit::cover(
                ui,
                key.as_ref().and_then(texture),
                Some(side),
                CoverShape::BySize,
            ),
            CollectionArt::Artist(key) => {
                attic_kit::artist_cover(ui, key.as_ref().and_then(texture), Some(side))
            }
            CollectionArt::Mosaic(keys) => {
                let arts: Vec<_> = keys.iter().filter_map(texture).collect();
                attic_kit::mosaic(ui, &arts, Some(side), CoverShape::BySize)
            }
            CollectionArt::Favourites => {
                attic_kit::favourites_art(ui, Some(side), CoverShape::BySize)
            }
        };
    });

    let title_style = if matches!(header.art, CollectionArt::Artist(_)) {
        TextStyle::ArtistTitle
    } else {
        TextStyle::CollectionTitle
    };
    place(&mut card_ui, geo.title, |ui| {
        attic_kit::narrowing_text(
            ui,
            &header.title,
            title_style,
            colors.on_surface,
            geo.title.width(),
            3,
            &[],
        );
    });

    let byline = geo.byline.as_ref().map(|rect| {
        let byline = header.byline.as_ref().expect("byline rect has a byline");
        let link = byline.open_artist_key.is_some();
        let response =
            card_ui.allocate_rect(*rect, if link { Sense::click() } else { Sense::hover() });
        if link && response.hovered() {
            card_ui
                .ctx()
                .set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        place(&mut card_ui, *rect, |ui| {
            let art = byline
                .cover
                .as_ref()
                .and_then(|key| covers.texture(key, 28.0));
            ui.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                attic_kit::artist_cover(ui, art, Some(28.0));
                ui.add_space(8.0);
                attic_kit::text_colored(
                    ui,
                    TextStyle::SheetHeaderTitle,
                    &byline.name,
                    if link {
                        colors.primary
                    } else {
                        colors.on_surface
                    },
                );
            });
        });
        response
    });

    for (line, rect) in header.meta.iter().zip(geo.meta.iter()) {
        place(&mut card_ui, *rect, |ui| {
            attic_kit::secondary_text(ui, TextStyle::BodyMedium, line);
        });
    }

    let label = if controls.is_playing {
        controls.pause_label
    } else {
        controls.play_label
    };
    let play = place(&mut card_ui, geo.play, |ui| {
        attic_kit::button(
            ui,
            label,
            ButtonOpts {
                variant: ButtonVariant::Filled,
                size: ButtonSize::Medium,
                leading: Some(if controls.is_playing {
                    attic_kit::Symbol::Pause
                } else {
                    attic_kit::Symbol::PlayArrow
                }),
                leading_filled: true,
                squared: controls.is_playing,
                enabled: controls.enabled,
                fill_width: true,
                ..ButtonOpts::default()
            },
        )
    });
    let shuffle = place(&mut card_ui, geo.shuffle, |ui| {
        attic_kit::toggle_button(
            ui,
            attic_kit::Symbol::Shuffle,
            controls.shuffle_on,
            &controls.shuffle_cd,
            ToggleOpts {
                medium: true,
                tonal_when_off: true,
                enabled: controls.enabled,
                ..ToggleOpts::default()
            },
        )
    });
    let add = if radio.is_none() {
        place(&mut card_ui, geo.add, |ui| {
            attic_kit::icon_button(
                ui,
                attic_kit::Symbol::PlaylistAdd,
                &controls.add_to_playlist_cd,
                IconButtonOpts {
                    variant: IconButtonVariant::Tonal,
                    medium: true,
                    enabled: controls.enabled,
                    ..IconButtonOpts::default()
                },
            )
        })
    } else {
        card_ui.allocate_response(Vec2::ZERO, Sense::hover())
    };
    let radio = radio.as_ref().map(|info| {
        let rect = geo.radio.unwrap_or(geo.add);
        place(&mut card_ui, rect, |ui| {
            attic_kit::icon_button(
                ui,
                attic_kit::Symbol::Sensors,
                &info.cd,
                IconButtonOpts {
                    variant: IconButtonVariant::Tonal,
                    medium: true,
                    enabled: controls.enabled,
                    ..IconButtonOpts::default()
                },
            )
        })
    });
    let menu = menu_label.map(|label| {
        let rect = geo.menu.expect("menu rect has a label");
        place(&mut card_ui, rect, |ui| {
            attic_kit::icon_button(
                ui,
                attic_kit::Symbol::MoreVert,
                label,
                IconButtonOpts {
                    variant: IconButtonVariant::Standard,
                    width: IconButtonWidth::Narrow,
                    medium: true,
                    ..IconButtonOpts::default()
                },
            )
        })
    });
    HeaderResponse {
        play,
        shuffle,
        add,
        radio,
        menu,
        byline,
    }
}

/// Draw a widget at an exact rect without disturbing the parent's cursor.
fn place<R>(ui: &mut Ui, rect: Rect, add: impl FnOnce(&mut Ui) -> R) -> R {
    let mut child = ui.new_child(UiBuilder::new().max_rect(rect));
    child.set_width(rect.width());
    let result = add(&mut child);
    ui.advance_cursor_after_rect(rect);
    result
}

/// Draw the top of a two-pane collection: the detail bar over the song pane and the card on the
/// cover's scheme. Returns the card's responses, the bar's actions and whether Back was pressed.
#[allow(clippy::too_many_arguments)]
pub(crate) fn start<T>(
    ui: &mut Ui,
    frame: &Frame,
    geo: &Geometry,
    header: &CollectionHeader,
    controls: &PlayControls,
    covers: &dyn Covers,
    radio: Option<&RadioInfo>,
    menu_label: Option<&str>,
    back: bool,
    mut actions: impl FnMut(&mut Ui) -> Vec<T>,
) -> (HeaderResponse, Vec<T>, bool) {
    let top = ui.min_rect().top();
    let left = ui.min_rect().left();
    let mut extra = Vec::new();
    let mut pressed_back = false;
    if frame.two_panes && back {
        let bar_rect = Rect::from_min_max(
            Pos2::new(left + frame.start - 16.0, top),
            Pos2::new(left + frame.pane, top + attic_kit::space::DETAIL_BAR),
        );
        let mut bar_ui = ui.new_child(UiBuilder::new().max_rect(bar_rect));
        let bar = attic_kit::detail_app_bar(&mut bar_ui, "", AppBarSurface::Plain, true, |ui| {
            extra.extend(actions(ui));
        });
        pressed_back = bar.back;
    } else if frame.two_panes {
        let bar_rect = Rect::from_min_max(
            Pos2::new(left + frame.start - 16.0, top),
            Pos2::new(left + frame.pane, top + attic_kit::space::DETAIL_BAR),
        );
        let mut bar_ui = ui.new_child(UiBuilder::new().max_rect(bar_rect));
        attic_kit::detail_app_bar(&mut bar_ui, "", AppBarSurface::Plain, false, |ui| {
            extra.extend(actions(ui));
        });
    }
    let card_rect = Rect::from_min_max(
        Pos2::new(left, top),
        Pos2::new(left + frame.start, top + geo.card.height()),
    );
    let mut card_ui = ui.new_child(UiBuilder::new().max_rect(card_rect));
    let response = card(
        &mut card_ui,
        geo,
        header,
        controls,
        covers,
        radio,
        menu_label,
    );
    ui.advance_cursor_after_rect(card_rect);
    let list_top = top
        + if back && frame.two_panes {
            attic_kit::space::DETAIL_BAR + frame.gap()
        } else {
            frame.gap()
        };
    if list_top > ui.cursor().top() {
        ui.allocate_space(Vec2::new(0.0, list_top - ui.cursor().top()));
    }
    (response, extra, pressed_back)
}

/// The detail bar with back and the page's own trailing actions.
pub(crate) fn bar(ui: &mut Ui, back: bool, actions: impl FnMut(&mut Ui)) -> BarResponse {
    attic_kit::detail_app_bar(ui, "", AppBarSurface::Plain, back, actions)
}

/// The empty state under an empty playlist or Favourites.
pub(crate) fn empty(ui: &mut Ui, title: &str, body: &str) {
    attic_kit::empty_state(
        ui,
        title,
        Some(body),
        attic_kit::EmptyPicture::None,
        None::<fn(&mut Ui)>,
    );
}

/// The size of a standard action box in the detail bar.
pub(crate) const ACTION_BOX: f32 = 48.0;

/// Collect the clicks shared by all six pages in the same order.
pub(crate) fn controls_intents<T>(
    out: &mut Vec<T>,
    responses: &HeaderResponse,
    make: impl Fn(Control) -> Option<T>,
) {
    super::push_controls(out, responses, make);
}
