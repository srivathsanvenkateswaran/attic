//! The Settings detail page: one scrolling column of kit rows, drawn from [`SettingsState`].
//!
//! Every row returns an intent. Menus, scroll position and which folder's context menu is open are
//! visual state; the shell keeps [`SettingsViewState`] and only acts on the intents.

use egui::{Align, Direction, Id, Layout, Pos2, Rect, Sense, Ui, UiBuilder, vec2};

use attic_core::strings;
use attic_kit::{
    ButtonOpts, ButtonVariant, IconButtonOpts, MenuAnchor, MenuItem, ScrollOpts, SegOpts, SetIcon,
    SetIconOpts, SwitchOpts, Symbol, TextStyle,
};
use attic_store::settings::{ThemeMode, TransitionMode};

use crate::model::settings::equaliser::{equaliser_own_summary, equaliser_row_value};
use crate::model::settings::settings::{AnalysisAction, SettingsState};
use crate::screens::Covers;

use super::{content_column, menu_label, record};

fn scroll_id() -> Id {
    Id::NULL.with("attic::screens::settings::scroll")
}

fn transitions_menu_id() -> Id {
    Id::NULL.with("attic::screens::settings::transitions")
}

fn length_menu_id() -> Id {
    Id::NULL.with("attic::screens::settings::length")
}

fn folder_menu_id() -> Id {
    Id::NULL.with("attic::screens::settings::folder")
}

fn transition_label(mode: TransitionMode) -> &'static str {
    match mode {
        TransitionMode::Off => strings::SETTINGS_CROSSFADE_OFF,
        TransitionMode::Crossfade => strings::SETTINGS_CROSSFADE,
        TransitionMode::Smart => strings::SETTINGS_TRANSITIONS_SMART,
    }
}

fn length_label(seconds: i32) -> String {
    attic_core::strings::fmt(
        strings::settings_crossfade_seconds(i64::from(seconds)),
        &[&seconds],
    )
}

/// Where a caller can ask the page to scroll before it draws, for screenshots and page restores.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsAnchor {
    Top,
    Playback,
}

/// Purely visual state the shell owns: scroll position and open menus.
#[derive(Debug, Clone, Copy)]
pub struct SettingsViewState {
    pub scroll_offset: f32,
    pub scroll_to: Option<SettingsAnchor>,
    menu_anchor: Rect,
    folder_menu: Option<(usize, Pos2)>,
}

impl Default for SettingsViewState {
    fn default() -> Self {
        Self {
            scroll_offset: 0.0,
            scroll_to: None,
            menu_anchor: Rect::NOTHING,
            folder_menu: None,
        }
    }
}

/// One control on Settings. The shell decides what each one does.
#[derive(Debug, Clone, PartialEq)]
pub enum SettingsIntent {
    Back,
    SetTheme(ThemeMode),
    AddFolder,
    RemoveFolder(usize),
    ShowFolderInFileManager(usize),
    Rescan,
    SetVolumeLevelling(bool),
    SetTransitions(TransitionMode),
    SetCrossfadeSeconds(i32),
    OpenEqualiser,
    OpenInterests,
    DownloadLyrics,
    CancelLyrics,
    SetAutoplay(bool),
    Analysis(AnalysisAction),
    BackUp,
    Restore,
    OpenAbout,
    OpenLicences,
}

/// Draws the Settings page and returns what the person did.
pub fn show(
    ui: &mut Ui,
    model: &SettingsState,
    _covers: &dyn Covers,
    state: &mut SettingsViewState,
) -> Vec<SettingsIntent> {
    let mut intents = Vec::new();
    let offset = state.scroll_offset;
    let bar = attic_kit::large_title_page(ui, model.title, offset, true, |ui| {
        let mut scroll_to = state.scroll_to.take();
        let scroll = attic_kit::scroll_area(ui, scroll_id(), ScrollOpts::default(), |ui| {
            content_column(ui, |ui| {
                draw_content(ui, model, state, &mut intents, &mut scroll_to);
            });
        });
        state.scroll_offset = scroll.offset;
    });
    if bar.back {
        intents.push(SettingsIntent::Back);
    }
    intents
}

fn draw_content(
    ui: &mut Ui,
    model: &SettingsState,
    state: &mut SettingsViewState,
    intents: &mut Vec<SettingsIntent>,
    scroll_to: &mut Option<SettingsAnchor>,
) {
    if *scroll_to == Some(SettingsAnchor::Top) {
        ui.scroll_to_rect(ui.available_rect_before_wrap(), Some(Align::TOP));
        *scroll_to = None;
    }
    attic_kit::large_title(ui, model.title, 8.0);

    attic_kit::settings_section(ui, model.appearance_title);
    draw_theme(ui, model, intents);

    attic_kit::settings_section(ui, model.library_title);
    draw_library(ui, model, state, intents);

    let playback_anchor = ui.available_rect_before_wrap();
    attic_kit::settings_section(ui, model.playback_title);
    if *scroll_to == Some(SettingsAnchor::Playback) {
        ui.scroll_to_rect(playback_anchor, Some(Align::TOP));
        *scroll_to = None;
    }
    draw_playback(ui, model, state, intents);

    attic_kit::settings_section(ui, model.lyrics_title);
    draw_lyrics(ui, model, intents);

    attic_kit::settings_section(ui, model.moods_title);
    draw_interests(ui, model, intents);

    attic_kit::settings_section(ui, model.song_radio_title);
    draw_radio(ui, model, intents);

    attic_kit::settings_section(ui, model.backup_title);
    draw_backup(ui, model, intents);

    attic_kit::settings_section(ui, model.about_title);
    draw_about(ui, model, intents);

    draw_menus(ui, model, state, intents);
}

fn draw_theme(ui: &mut Ui, model: &SettingsState, intents: &mut Vec<SettingsIntent>) {
    let cell = ui.available_rect_before_wrap();
    attic_kit::list_group(ui, 1, |ui, _| {
        ui.add_space(12.0);
        let labels: Vec<&str> = model
            .theme
            .choices
            .iter()
            .map(|pick| pick.label.as_str())
            .collect();
        let selected = model
            .theme
            .choices
            .iter()
            .position(|pick| pick.selected)
            .unwrap_or(0);
        if let Some(index) = attic_kit::connected_button_group(
            ui,
            &labels,
            selected,
            SegOpts {
                unselected: Some(attic_kit::scheme(ui).surface_container_highest),
                ..SegOpts::default()
            },
        ) && let Some(choice) = model.theme.choices.get(index)
        {
            intents.push(SettingsIntent::SetTheme(choice.value));
        }
        ui.add_space(12.0);
    });
    record("theme-cell", cell);
}

fn draw_library(
    ui: &mut Ui,
    model: &SettingsState,
    state: &mut SettingsViewState,
    intents: &mut Vec<SettingsIntent>,
) {
    let folders = model.folders.len().max(1);
    attic_kit::list_group(ui, folders + 2, |ui, index| {
        if index < folders {
            if model.folders.is_empty() {
                attic_kit::set_note(ui, model.folders_empty_note, |_| {});
            } else {
                draw_folder(ui, model, index, state, intents);
            }
        } else if index == folders {
            let add = ui.available_rect_before_wrap();
            let row = attic_kit::set_icon_row(
                ui,
                SetIcon::Symbol(Symbol::Add),
                SetIconOpts::default(),
                None::<fn(&mut Ui)>,
                |ui| {
                    attic_kit::text(ui, TextStyle::SettingTitle, model.add_folder_title);
                    attic_kit::supporting_text(ui, model.add_folder_body);
                },
            );
            record("add-folder", add);
            if row.clicked() || row.activated {
                intents.push(SettingsIntent::AddFolder);
            }
        } else {
            let rescan = ui.available_rect_before_wrap();
            let row = attic_kit::set_icon_row(
                ui,
                SetIcon::Symbol(Symbol::Refresh),
                SetIconOpts {
                    clickable: !model.rescan.scanning,
                    ..SetIconOpts::default()
                },
                Some(|ui: &mut Ui| {
                    if model.rescan.scanning {
                        attic_kit::circular_progress(ui, None, true);
                    }
                }),
                |ui| {
                    attic_kit::text(ui, TextStyle::SettingTitle, model.rescan.title);
                    attic_kit::supporting_text(ui, &model.rescan.summary);
                    if let Some(found) = &model.rescan.found {
                        attic_kit::status(ui, found, false);
                    }
                },
            );
            record("rescan", rescan);
            if (row.clicked() || row.activated) && !model.rescan.scanning {
                intents.push(SettingsIntent::Rescan);
            }
        }
    });
}

fn draw_folder(
    ui: &mut Ui,
    model: &SettingsState,
    index: usize,
    state: &mut SettingsViewState,
    intents: &mut Vec<SettingsIntent>,
) {
    let folder = &model.folders[index];
    let rect = ui.available_rect_before_wrap();
    let mut missing_icon = |ui: &mut Ui| {
        let colors = attic_kit::scheme(ui);
        ui.painter().rect_filled(
            ui.max_rect(),
            attic_kit::CornerRadii::same(20.0).to_egui(),
            colors.error_container,
        );
        attic_kit::symbol(ui, Symbol::Error, 20.0, false, colors.on_error_container);
    };
    let leading = if folder.missing {
        SetIcon::Custom(&mut missing_icon)
    } else {
        SetIcon::Symbol(Symbol::Folder)
    };
    let mut remove = false;
    let row = attic_kit::set_icon_row(
        ui,
        leading,
        SetIconOpts {
            clickable: false,
            ..SetIconOpts::default()
        },
        Some(|ui: &mut Ui| {
            remove = attic_kit::icon_button(
                ui,
                Symbol::Close,
                &folder.remove_cd,
                IconButtonOpts {
                    dense: true,
                    icon_size: 20.0,
                    ..IconButtonOpts::default()
                },
            )
            .clicked();
        }),
        |ui| {
            ui.set_width((ui.available_width() - 56.0).max(1.0));
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                attic_kit::text(ui, TextStyle::SettingTitle, &folder.name);
                if folder.missing {
                    missing_badge(ui);
                }
            });
            attic_kit::secondary_text(ui, TextStyle::BodyMedium, &folder.display_path);
            if folder.missing {
                let color = attic_kit::scheme(ui).error;
                attic_kit::text_colored(ui, TextStyle::BodySmall, &folder.status, color);
            } else {
                attic_kit::secondary_text(ui, TextStyle::BodySmall, &folder.status);
            }
        },
    );
    attic_kit::tooltip(&row.response, &folder.path.to_string_lossy(), None);
    record(if index == 0 { "folder-0" } else { "folder" }, rect);
    if remove {
        intents.push(SettingsIntent::RemoveFolder(index));
    }

    let hit = ui.interact(
        rect,
        Id::NULL
            .with("attic::screens::settings::folder-hit")
            .with(index),
        Sense::click(),
    );
    if hit.secondary_clicked() {
        let at = ui.input(|input| {
            input
                .pointer
                .interact_pos()
                .unwrap_or_else(|| rect.center())
        });
        state.folder_menu = Some((index, at));
        attic_kit::open_context_menu(ui.ctx(), folder_menu_id(), at);
    }
}

fn missing_badge(ui: &mut Ui) {
    let colors = attic_kit::scheme(ui);
    let label = strings::DESKTOP_FOLDER_MISSING;
    let style = TextStyle::LabelMediumEmphasized;
    let width = attic_kit::measure_text(ui, style, label, f32::INFINITY, 1).x + 16.0;
    let (rect, _) = ui.allocate_exact_size(vec2(width, 20.0), Sense::hover());
    ui.painter().rect_filled(
        rect,
        attic_kit::CornerRadii::same(10.0).to_egui(),
        colors.error_container,
    );
    let mut child = ui.new_child(
        UiBuilder::new()
            .max_rect(rect)
            .layout(Layout::centered_and_justified(Direction::TopDown)),
    );
    attic_kit::text_colored(&mut child, style, label, colors.on_error_container);
}

fn draw_playback(
    ui: &mut Ui,
    model: &SettingsState,
    state: &mut SettingsViewState,
    intents: &mut Vec<SettingsIntent>,
) {
    attic_kit::list_group(
        ui,
        if model.crossfade_length.is_some() {
            4
        } else {
            3
        },
        |ui, index| match index {
            0 => {
                let rect = ui.available_rect_before_wrap();
                let on = model.volume_levelling.on;
                let row = attic_kit::set_icon_row(
                    ui,
                    SetIcon::Symbol(Symbol::VolumeUp),
                    SetIconOpts::default(),
                    Some(|ui: &mut Ui| {
                        attic_kit::switch(
                            ui,
                            on,
                            SwitchOpts {
                                dense: true,
                                interactive: false,
                                ..SwitchOpts::default()
                            },
                        );
                    }),
                    |ui| {
                        attic_kit::text(ui, TextStyle::SettingTitle, model.volume_levelling.title);
                        attic_kit::supporting_text(ui, model.volume_levelling.body);
                    },
                );
                record("volume-levelling", rect);
                if row.clicked() || row.activated {
                    intents.push(SettingsIntent::SetVolumeLevelling(!on));
                }
            }
            1 => {
                let rect = ui.available_rect_before_wrap();
                let row = attic_kit::set_icon_row(
                    ui,
                    SetIcon::Symbol(Symbol::TransitionFade),
                    SetIconOpts::default(),
                    None::<fn(&mut Ui)>,
                    |ui| {
                        attic_kit::text(ui, TextStyle::SettingTitle, model.transitions.title);
                        attic_kit::supporting_text(ui, &model.transitions.summary);
                        attic_kit::secondary_text(
                            ui,
                            TextStyle::BodySmall,
                            &model.transitions.status,
                        );
                    },
                );
                record("transitions", rect);
                if row.clicked() || row.activated {
                    state.menu_anchor = rect;
                    attic_kit::open_menu(
                        ui.ctx(),
                        transitions_menu_id(),
                        MenuAnchor::Under(rect, Align::LEFT),
                    );
                }
            }
            2 => {
                if let Some(length) = &model.crossfade_length {
                    let rect = ui.available_rect_before_wrap();
                    let row = attic_kit::set_icon_row(
                        ui,
                        SetIcon::Symbol(Symbol::Schedule),
                        SetIconOpts::default(),
                        None::<fn(&mut Ui)>,
                        |ui| {
                            attic_kit::text(ui, TextStyle::SettingTitle, length.title);
                            attic_kit::supporting_text(ui, &length.summary);
                            attic_kit::text_max_lines(
                                    ui,
                                    TextStyle::BodySmall,
                                    &length.status,
                                    attic_kit::scheme(ui).on_surface_variant,
                                    usize::MAX,
                                );
                        },
                    );
                    record("crossfade-length", rect);
                    if row.clicked() || row.activated {
                        state.menu_anchor = rect;
                        attic_kit::open_menu(
                            ui.ctx(),
                            length_menu_id(),
                            MenuAnchor::Under(rect, Align::LEFT),
                        );
                    }
                } else {
                    draw_equaliser(ui, model, intents);
                }
            }
            _ => draw_equaliser(ui, model, intents),
        },
    );
}

fn draw_equaliser(ui: &mut Ui, model: &SettingsState, intents: &mut Vec<SettingsIntent>) {
    let rect = ui.available_rect_before_wrap();
    let row = attic_kit::set_icon_row(
        ui,
        SetIcon::Symbol(Symbol::Equalizer),
        SetIconOpts::default(),
        None::<fn(&mut Ui)>,
        |ui| {
            attic_kit::text(ui, TextStyle::SettingTitle, strings::EQUALISER);
            attic_kit::supporting_text(ui, &equaliser_row_value(&model.equaliser));
            if let Some(summary) = equaliser_own_summary(&model.equaliser) {
                attic_kit::text_max_lines(
                    ui,
                    TextStyle::BodySmall,
                    &summary,
                    attic_kit::scheme(ui).on_surface_variant,
                    usize::MAX,
                );
            }
        },
    );
    record("equaliser", rect);
    if row.clicked() || row.activated {
        intents.push(SettingsIntent::OpenEqualiser);
    }
}

fn draw_lyrics(ui: &mut Ui, model: &SettingsState, intents: &mut Vec<SettingsIntent>) {
    attic_kit::list_group(ui, 2, |ui, index| {
        if index == 0 {
            attic_kit::set_icon_row(
                ui,
                SetIcon::Symbol(Symbol::Lyrics),
                SetIconOpts {
                    clickable: false,
                    ..SetIconOpts::default()
                },
                None::<fn(&mut Ui)>,
                |ui| {
                    attic_kit::secondary_text(ui, TextStyle::BodyMedium, &model.saved_lyrics);
                },
            );
        } else {
            let rect = ui.available_rect_before_wrap();
            let download = &model.download_lyrics;
            let row = attic_kit::set_icon_row(
                ui,
                SetIcon::Symbol(Symbol::Download),
                SetIconOpts {
                    clickable: download.enabled,
                    ..SetIconOpts::default()
                },
                None::<fn(&mut Ui)>,
                |ui| {
                    attic_kit::text(ui, TextStyle::SettingTitle, download.title);
                    attic_kit::supporting_text(ui, download.body);
                    if let Some(progress) = &download.progress {
                        attic_kit::linear_progress(ui, progress.fraction);
                        attic_kit::status(ui, &progress.status, false);
                        if attic_kit::button(
                            ui,
                            strings::CANCEL,
                            ButtonOpts {
                                variant: ButtonVariant::Text,
                                ..ButtonOpts::default()
                            },
                        )
                        .clicked()
                        {
                            intents.push(SettingsIntent::CancelLyrics);
                        }
                    } else if let Some(failure) = &download.failure {
                        let color = attic_kit::scheme(ui).error;
                        ui.add_space(8.0);
                        attic_kit::text_colored(ui, TextStyle::BodySmall, failure, color);
                    }
                },
            );
            record("lyrics-download", rect);
            if download.enabled && (row.clicked() || row.activated) {
                intents.push(SettingsIntent::DownloadLyrics);
            }
        }
    });
}

fn draw_interests(ui: &mut Ui, model: &SettingsState, intents: &mut Vec<SettingsIntent>) {
    let rect = ui.available_rect_before_wrap();
    let row = attic_kit::set_icon_row(
        ui,
        SetIcon::Symbol(Symbol::PartlyCloudyDay),
        SetIconOpts::default(),
        Some(|ui: &mut Ui| {
            ui.add_space(10.0);
            attic_kit::symbol(
                ui,
                Symbol::ChevronRight,
                20.0,
                false,
                attic_kit::scheme(ui).on_surface_variant,
            );
        }),
        |ui| {
            attic_kit::text(ui, TextStyle::SettingTitle, model.interests.title);
            attic_kit::supporting_text(ui, &model.interests.summary);
        },
    );
    record("interests", rect);
    if row.clicked() || row.activated {
        intents.push(SettingsIntent::OpenInterests);
    }
}

fn draw_radio(ui: &mut Ui, model: &SettingsState, intents: &mut Vec<SettingsIntent>) {
    attic_kit::list_group(ui, 2, |ui, index| {
        if index == 0 {
            let rect = ui.available_rect_before_wrap();
            let on = model.autoplay.on;
            let row = attic_kit::set_icon_row(
                ui,
                SetIcon::Symbol(Symbol::Autoplay),
                SetIconOpts::default(),
                Some(|ui: &mut Ui| {
                    attic_kit::switch(
                        ui,
                        on,
                        SwitchOpts {
                            dense: true,
                            interactive: false,
                            ..SwitchOpts::default()
                        },
                    );
                }),
                |ui| {
                    attic_kit::text(ui, TextStyle::SettingTitle, model.autoplay.title);
                    attic_kit::supporting_text(ui, model.autoplay.body);
                },
            );
            record("autoplay", rect);
            if row.clicked() || row.activated {
                intents.push(SettingsIntent::SetAutoplay(!on));
            }
        } else {
            draw_analysis(ui, &model.analysis, intents);
        }
    });
}

fn draw_analysis(
    ui: &mut Ui,
    analysis: &crate::model::settings::settings::AnalysisRow,
    intents: &mut Vec<SettingsIntent>,
) {
    let running = matches!(analysis.button, Some((AnalysisAction::Pause, _)));
    attic_kit::set_icon_row(
        ui,
        SetIcon::Symbol(Symbol::GraphicEq),
        SetIconOpts {
            clickable: false,
            ..SetIconOpts::default()
        },
        None::<fn(&mut Ui)>,
        |ui| {
            attic_kit::supporting_text(ui, analysis.privacy);
            if running {
                attic_kit::wavy_linear_progress(ui, analysis.fraction, true, None);
            } else {
                attic_kit::linear_progress(ui, analysis.fraction);
            }
            attic_kit::status(ui, &analysis.status, false);
            if let Some((action, label)) = analysis.button
                && attic_kit::button(
                    ui,
                    label,
                    ButtonOpts {
                        variant: ButtonVariant::Tonal,
                        ..ButtonOpts::default()
                    },
                )
                .clicked()
            {
                intents.push(SettingsIntent::Analysis(action));
            }
        },
    );
}

fn draw_backup(ui: &mut Ui, model: &SettingsState, intents: &mut Vec<SettingsIntent>) {
    let backup = &model.backup;
    attic_kit::list_group(ui, 3, |ui, index| match index {
        0 | 1 => {
            let (glyph, title, body, status) = if index == 0 {
                (
                    Symbol::FileSave,
                    backup.save_title,
                    backup.save_body,
                    backup.save_status,
                )
            } else {
                (
                    Symbol::FileOpen,
                    backup.restore_title,
                    backup.restore_body,
                    backup.restore_status,
                )
            };
            let rect = ui.available_rect_before_wrap();
            let row = attic_kit::set_icon_row(
                ui,
                SetIcon::Symbol(glyph),
                SetIconOpts {
                    clickable: backup.enabled,
                    ..SetIconOpts::default()
                },
                None::<fn(&mut Ui)>,
                |ui| {
                    attic_kit::text(ui, TextStyle::SettingTitle, title);
                    attic_kit::supporting_text(ui, body);
                    if let Some(status) = status {
                        attic_kit::status(ui, status, false);
                    }
                },
            );
            let name = if index == 0 {
                "backup-save"
            } else {
                "backup-restore"
            };
            record(name, rect);
            if backup.enabled && (row.clicked() || row.activated) {
                intents.push(if index == 0 {
                    SettingsIntent::BackUp
                } else {
                    SettingsIntent::Restore
                });
            }
        }
        _ => {
            attic_kit::set_note(ui, backup.note, |_| {});
        }
    });
}

fn draw_about(ui: &mut Ui, model: &SettingsState, intents: &mut Vec<SettingsIntent>) {
    attic_kit::list_group(ui, 2, |ui, index| {
        if index == 0 {
            let rect = ui.available_rect_before_wrap();
            let mut mark = |ui: &mut Ui| {
                attic_kit::mark(ui, 22.0, attic_kit::scheme(ui).on_secondary_container);
            };
            let row = attic_kit::set_icon_row(
                ui,
                SetIcon::Custom(&mut mark),
                SetIconOpts::default(),
                None::<fn(&mut Ui)>,
                |ui| {
                    attic_kit::secondary_text(ui, TextStyle::BodyMedium, &model.about.body);
                },
            );
            record("about", rect);
            if row.clicked() || row.activated {
                intents.push(SettingsIntent::OpenAbout);
            }
        } else {
            let rect = ui.available_rect_before_wrap();
            let row = attic_kit::set_icon_row(
                ui,
                SetIcon::Symbol(Symbol::Info),
                SetIconOpts {
                    center: true,
                    ..SetIconOpts::default()
                },
                None::<fn(&mut Ui)>,
                |ui| {
                    attic_kit::text(ui, TextStyle::SettingTitle, model.licences.title);
                },
            );
            record("licences", rect);
            if row.clicked() || row.activated {
                intents.push(SettingsIntent::OpenLicences);
            }
        }
    });
}

fn draw_menus(
    ui: &mut Ui,
    model: &SettingsState,
    state: &mut SettingsViewState,
    intents: &mut Vec<SettingsIntent>,
) {
    let anchor = MenuAnchor::Under(state.menu_anchor, Align::LEFT);
    let transitions: Vec<(TransitionMode, bool)> = model
        .transitions
        .choices
        .iter()
        .map(|choice| (choice.value, choice.selected))
        .collect();
    attic_kit::menu(ui, transitions_menu_id(), anchor, |menu| {
        for (value, selected) in &transitions {
            let label = menu_label(transition_label(*value));
            let mut item = MenuItem::new(label);
            if *selected {
                item.symbol = Some(Symbol::Check);
            }
            if menu.item(item) {
                intents.push(SettingsIntent::SetTransitions(*value));
            }
        }
    });
    let lengths: Vec<(i32, bool)> = model
        .crossfade_length
        .as_ref()
        .map(|length| {
            length
                .choices
                .iter()
                .map(|choice| (choice.value, choice.selected))
                .collect()
        })
        .unwrap_or_default();
    attic_kit::menu(ui, length_menu_id(), anchor, |menu| {
        for (seconds, selected) in &lengths {
            let label = menu_label(&length_label(*seconds));
            let mut item = MenuItem::new(label);
            if *selected {
                item.symbol = Some(Symbol::Check);
            }
            if menu.item(item) {
                intents.push(SettingsIntent::SetCrossfadeSeconds(*seconds));
            }
        }
    });
    if let Some((index, at)) = state.folder_menu {
        let missing = model
            .folders
            .get(index)
            .is_some_and(|folder| folder.missing);
        attic_kit::context_menu(ui, folder_menu_id(), at, |menu| {
            let mut show = MenuItem::new(menu_label(strings::DESKTOP_SHOW_IN_FILE_MANAGER));
            show.symbol = Some(Symbol::OpenInNew);
            show.enabled = !missing;
            if menu.item(show) {
                intents.push(SettingsIntent::ShowFolderInFileManager(index));
            }
            let mut remove = MenuItem::new(menu_label(strings::DESKTOP_FOLDER_REMOVE_CONFIRM));
            remove.symbol = Some(Symbol::Delete);
            remove.danger = true;
            if menu.item(remove) {
                intents.push(SettingsIntent::RemoveFolder(index));
            }
        });
    }
}
