//! The application menu on Windows and Linux.
//!
//! macOS puts these commands in the native menu bar. Here the rail's mark opens the same rows,
//! drawn with the kit's menu rather than muda's popup (which needs a GTK window on Linux). The rows
//! come from `attic_platform::menus::menu_rows`, the table the native menu also reads. The kit menu
//! has no submenus or scroll pane, so Repeat's children are flattened and long menus are paged by
//! the wheel.

use attic_kit::foundation::menu::{
    Menu, MenuAnchor, MenuItem, is_menu_open, menu, menu_position, open_menu,
};
use attic_platform::menus::{
    AppMenuRow, AppMenuState, MenuAction, RepeatMode as MenuRepeatMode, menu_rows,
};
use egui::{Align, Context, Id, Rect, Ui, Vec2, vec2};

use crate::services::player::RepeatMode;

use super::AtticApp;
use super::actions::AppAction;
use super::platform;

fn id() -> Id {
    Id::unique("attic.app_menu")
}

/// Opens the menu under the rail's mark. Callers that receive the mark's click can use this
/// directly; [`show_app_menu`] also opens on a click over `rect` when it is called each frame.
pub fn open(ctx: &Context, rect: Rect) {
    close_scroll(ctx);
    open_menu(ctx, id(), MenuAnchor::Under(rect, Align::Min));
}

/// Draws the menu and returns the action the user picked. `rect` is the rail mark's rect in window
/// coordinates.
pub fn show_app_menu(ui: &mut Ui, rect: Rect, app: &AtticApp) -> Option<AppAction> {
    let ctx = ui.ctx().clone();
    if !is_menu_open(&ctx, id())
        && ui.input(|input| {
            input.pointer.primary_clicked()
                && input
                    .pointer
                    .interact_pos()
                    .is_some_and(|at| rect.contains(at))
        })
    {
        open(&ctx, rect);
    }

    let rows = menu_rows(state(app));
    let viewport = ctx.viewport_rect();
    let page_size = ((viewport.height() - 32.0) / 40.0).floor().max(6.0) as usize;
    let max_offset = rows.len().saturating_sub(page_size);
    let menu_size = vec2(280.0, (page_size * 40 + 16) as f32);
    let menu_origin = menu_position(MenuAnchor::Under(rect, Align::Min), menu_size, viewport);
    let menu_rect = Rect::from_min_size(menu_origin, menu_size);
    let mut offset = scroll_offset(&ctx);
    let wheel = ui.input(|input| {
        let mut delta = 0.0;
        for event in &input.events {
            if let egui::Event::MouseWheel {
                delta: Vec2 { y, .. },
                ..
            } = event
            {
                delta += *y;
            }
        }
        delta
    });
    if wheel != 0.0
        && ui
            .input(|input| input.pointer.interact_pos())
            .is_some_and(|at| menu_rect.contains(at))
    {
        offset = (offset as isize + wheel.signum() as isize).clamp(0, max_offset as isize) as usize;
        set_scroll_offset(&ctx, offset);
    }
    offset = offset.min(max_offset);

    let current_key = app.services.player.state().current_key;
    let mut picked = None;
    let response = menu(ui, id(), MenuAnchor::Under(rect, Align::Min), |menu| {
        add_rows(menu, &rows, offset, page_size, &mut picked);
    });
    if response.closed {
        close_scroll(&ctx);
    }
    picked.and_then(|action| platform::menu_action(action, current_key.as_deref()))
}

fn add_rows(
    menu: &mut Menu<'_>,
    rows: &[AppMenuRow],
    offset: usize,
    page_size: usize,
    picked: &mut Option<MenuAction>,
) {
    for row in rows.iter().skip(offset).take(page_size) {
        if row.separator {
            menu.divider();
            continue;
        }
        let checkable = matches!(
            row.action,
            Some(MenuAction::ToggleShuffle | MenuAction::Repeat(_) | MenuAction::ToggleLike)
        );
        let mut item = MenuItem::new(if row.repeat_parent {
            "Repeat ▸"
        } else {
            row.label
        });
        item.enabled = row.enabled;
        item.shortcut = row.shortcut.map(shortcut_label);
        if checkable {
            item.checked = Some(row.checked);
        }
        if menu.item(item) && row.enabled {
            *picked = row.action;
        }
    }
}

fn state(app: &AtticApp) -> AppMenuState {
    let player = app.services.player.state();
    let liked = player
        .current_key
        .as_deref()
        .is_some_and(|key| app.services.user_data.snapshot().is_liked(key));
    AppMenuState {
        has_queue: !player.keys.is_empty(),
        playing: player.playing,
        shuffle: player.shuffle,
        repeat: match player.repeat {
            RepeatMode::Off => MenuRepeatMode::Off,
            RepeatMode::All => MenuRepeatMode::All,
            RepeatMode::One => MenuRepeatMode::One,
        },
        liked,
        muted: player.volume <= 0.0,
        recap_available: app.recap_available,
        full_screen: app.window.fullscreen,
    }
}

/// Turns muda's accelerator spelling into the shortcut the kit draws beside a row.
fn shortcut_label(raw: &'static str) -> &'static str {
    let mac = cfg!(target_os = "macos");
    match raw {
        "Ctrl+CmdOrCtrl+F" if mac => "⌃⌘F",
        "CmdOrCtrl+F" if mac => "⌘F",
        "CmdOrCtrl+R" if mac => "⌘R",
        "CmdOrCtrl+," if mac => "⌘,",
        "CmdOrCtrl+O" if mac => "⌘O",
        "CmdOrCtrl+N" if mac => "⌘N",
        "CmdOrCtrl+W" if mac => "⌘W",
        "CmdOrCtrl+Q" if mac => "⌘Q",
        "CmdOrCtrl+Z" if mac => "⌘Z",
        "Shift+CmdOrCtrl+Z" if mac => "⇧⌘Z",
        "CmdOrCtrl+X" if mac => "⌘X",
        "CmdOrCtrl+C" if mac => "⌘C",
        "CmdOrCtrl+V" if mac => "⌘V",
        "CmdOrCtrl+A" if mac => "⌘A",
        "CmdOrCtrl+Right" if mac => "⌘→",
        "CmdOrCtrl+Left" if mac => "⌘←",
        "CmdOrCtrl+Up" if mac => "⌘↑",
        "CmdOrCtrl+Down" if mac => "⌘↓",
        "CmdOrCtrl+S" if mac => "⌘S",
        "CmdOrCtrl+L" if mac => "⌘L",
        "CmdOrCtrl+1" if mac => "⌘1",
        "CmdOrCtrl+2" if mac => "⌘2",
        "CmdOrCtrl+3" if mac => "⌘3",
        "CmdOrCtrl+0" if mac => "⌘0",
        "CmdOrCtrl++" if mac => "⌘+",
        "CmdOrCtrl+-" if mac => "⌘−",
        "Alt+CmdOrCtrl+R" if mac => "⌥⌘R",
        "Alt+CmdOrCtrl+H" if mac => "⌥⌘H",
        "Alt+CmdOrCtrl+Down" if mac => "⌥⌘↓",
        "Shift+CmdOrCtrl+Right" if mac => "⇧⌘→",
        "Shift+CmdOrCtrl+Left" if mac => "⇧⌘←",
        "Shift+CmdOrCtrl+P" if mac => "⇧⌘P",
        "Shift+CmdOrCtrl+U" if mac => "⇧⌘U",
        "Shift+CmdOrCtrl+L" if mac => "⇧⌘L",
        "Shift+CmdOrCtrl+E" if mac => "⇧⌘E",
        "Shift+CmdOrCtrl+T" if mac => "⇧⌘T",
        "Ctrl+CmdOrCtrl+F" => "Ctrl+F",
        "CmdOrCtrl+F" => "Ctrl+F",
        "CmdOrCtrl+," => "Ctrl+,",
        "CmdOrCtrl+O" => "Ctrl+O",
        "CmdOrCtrl+N" => "Ctrl+N",
        "CmdOrCtrl+W" => "Ctrl+W",
        "CmdOrCtrl+Q" => "Ctrl+Q",
        "CmdOrCtrl+Z" => "Ctrl+Z",
        "Shift+CmdOrCtrl+Z" => "Shift+Z",
        "CmdOrCtrl+X" => "Ctrl+X",
        "CmdOrCtrl+C" => "Ctrl+C",
        "CmdOrCtrl+V" => "Ctrl+V",
        "CmdOrCtrl+A" => "Ctrl+A",
        "CmdOrCtrl+S" => "Ctrl+S",
        "CmdOrCtrl+L" => "Ctrl+L",
        "CmdOrCtrl+1" => "Ctrl+1",
        "CmdOrCtrl+2" => "Ctrl+2",
        "CmdOrCtrl+3" => "Ctrl+3",
        "CmdOrCtrl+0" => "Ctrl+0",
        "CmdOrCtrl++" => "Ctrl++",
        "CmdOrCtrl+-" => "Ctrl+-",
        "CmdOrCtrl+Right" => "Ctrl+→",
        "CmdOrCtrl+Left" => "Ctrl+←",
        "CmdOrCtrl+Up" => "Ctrl+↑",
        "CmdOrCtrl+Down" => "Ctrl+↓",
        "Alt+CmdOrCtrl+R" => "Alt+R",
        "Shift+CmdOrCtrl+Right" => "Shift+→",
        "Shift+CmdOrCtrl+Left" => "Shift+←",
        "Alt+CmdOrCtrl+H" => "Alt+H",
        "Alt+CmdOrCtrl+Down" => "Alt+↓",
        "CmdOrCtrl+R" => "Alt+R",
        other => other,
    }
}

fn scroll_offset(ctx: &Context) -> usize {
    ctx.data(|data| data.get_temp::<usize>(id().with("scroll")))
        .unwrap_or(0)
}

fn set_scroll_offset(ctx: &Context, offset: usize) {
    ctx.data_mut(|data| data.insert_temp(id().with("scroll"), offset));
    ctx.request_repaint();
}

fn close_scroll(ctx: &Context) {
    ctx.data_mut(|data| data.remove_temp::<usize>(id().with("scroll")));
}
