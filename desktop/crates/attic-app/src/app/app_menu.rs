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
use attic_kit::space::Os;
use attic_kit::tooltip::shortcut_for;
use attic_platform::menus::{
    AppMenuRow, AppMenuState, MenuAction, Os as MenuOs, RepeatMode as MenuRepeatMode, menu_rows,
};
use egui::{Align, Context, Id, Rect, Ui, Vec2, vec2};

use crate::services::player::RepeatMode;

use super::AtticApp;
use super::actions::AppAction;
use super::platform;

pub(crate) fn id() -> Id {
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

    let os = MenuOs::current();
    let rows = menu_rows(state(app), os);
    let labels: Vec<String> = rows
        .iter()
        .map(|row| {
            row.shortcut
                .map(|raw| shortcut_label(raw, os))
                .unwrap_or_default()
        })
        .collect();
    let viewport = ctx.viewport_rect();
    let page_size = ((viewport.height() - 32.0) / 40.0).floor().max(6.0) as usize;
    let slots = rows.len()
        + rows
            .iter()
            .fold((0, ""), |(count, last), row| {
                if row.section != last {
                    (count + 1, row.section)
                } else {
                    (count, last)
                }
            })
            .0;
    let max_offset = slots.saturating_sub(page_size);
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
        add_rows(menu, &rows, &labels, offset, page_size, &mut picked);
    });
    if response.closed {
        close_scroll(&ctx);
    }
    picked.and_then(|action| platform::menu_action(action, current_key.as_deref()))
}

fn add_rows<'a>(
    menu: &mut Menu<'a>,
    rows: &[AppMenuRow],
    labels: &'a [String],
    offset: usize,
    page_size: usize,
    picked: &mut Option<MenuAction>,
) {
    let mut section = "";
    for (index, row) in rows.iter().enumerate().skip(offset).take(page_size) {
        if row.section != section {
            section = row.section;
            menu.section(section);
            if row.separator {
                continue;
            }
        }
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
        item.shortcut = row.shortcut.map(|_| labels[index].as_str());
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
fn shortcut_label(raw: &'static str, os: MenuOs) -> String {
    let os = match os {
        MenuOs::Macos => Os::Macos,
        MenuOs::Windows => Os::Windows,
        MenuOs::Linux => Os::Linux,
    };
    shortcut_for(raw, os)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_menu_row_label_comes_from_its_accelerator() {
        let state = AppMenuState {
            has_queue: true,
            playing: false,
            shuffle: false,
            repeat: MenuRepeatMode::Off,
            liked: false,
            muted: false,
            recap_available: true,
            full_screen: false,
        };
        let mut labelled = 0;
        for os in MenuOs::ALL {
            for row in menu_rows(state, os) {
                let Some(raw) = row.shortcut else {
                    continue;
                };
                let label = shortcut_label(raw, os);
                assert!(
                    !label.contains("CmdOrCtrl") && !label.contains("Shift+CmdOrCtrl"),
                    "raw accelerator in {os:?} label {label}"
                );
                labelled += 1;
            }
        }
        assert!(labelled > 60);
        assert_eq!(shortcut_label("CmdOrCtrl+R", MenuOs::Macos), "⌘R");
        assert_eq!(shortcut_label("CmdOrCtrl+R", MenuOs::Windows), "Ctrl+R");
        assert_eq!(
            shortcut_label("Shift+CmdOrCtrl+Z", MenuOs::Windows),
            "Ctrl+Shift+Z"
        );
        assert_eq!(
            shortcut_label("Shift+CmdOrCtrl+P", MenuOs::Linux),
            "Ctrl+Shift+P"
        );
        assert_eq!(shortcut_label("CmdOrCtrl+Right", MenuOs::Macos), "⌘→");
        assert_eq!(shortcut_label("F11", MenuOs::Windows), "F11");
        assert_eq!(shortcut_label("Space", MenuOs::Macos), "Space");
    }
}
