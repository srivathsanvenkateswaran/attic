//! Add to playlist, Playlist name, Delete playlist, Add songs, Song language, Share, Sleep timer
//! and Backup and restore dialogs (desktop/DESIGN.md, Screens).

use attic_core::backup::RestoreReport;
use attic_core::sleep_timer::SleepChoice;
use attic_core::strings;
use attic_kit::{
    CellOpts, CoverShape, DialogHead, DialogOpts, FieldOpts, RowLead, SearchLead, SheetRowOpts,
    SongRowOpts, Symbol, TextStyle,
};
use attic_kit::{
    circular_progress, dialog, dialog_body as kit_dialog_body, dialog_text_field, group_cell,
    list_group, mosaic, paint_text, row_add_toggle, search_field, set_radio_row, sheet_row,
    song_row, text_aligned, text_job,
};
use egui::{Align, Align2, Color32, Key, Pos2, Rect, Response, Sense, Ui, UiBuilder, Vec2};

use crate::model::settings::backup::{
    BackupDialog, BackupSummary, BackupUiState, RestoreProblem, restore_confirm_body,
    restore_problem_body, restore_result_body,
};
use crate::model::settings::sleep_timer::SleepTimerState;
use crate::model::sheets::{
    AddSongsModel, DeletePlaylistModel, LanguagePickerModel, PlaylistNameModel,
    PlaylistPickerModel, ShareAction, ShareModel, ShareSubject, SleepTimerDialogModel,
};
use crate::screens::Covers;
use crate::services::library::CoverKey;

/// Text fields the shell keeps while a form dialog is open. The models describe the choices; this
/// holds what a person is typing.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct DialogViewState {
    /// The playlist name field.
    pub name: String,
    /// The Add songs search field.
    pub query: String,
}

/// What the Add to playlist dialog did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AddToPlaylistIntent {
    /// Add the songs to this playlist.
    AddTo(i64),
    /// Replace this dialog with the playlist name dialog.
    NewPlaylist,
    /// Close without adding.
    Cancel,
}

/// What the Playlist name dialog did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlaylistNameIntent {
    /// Create or rename with this trimmed name.
    Confirm(String),
    /// Close without saving.
    Cancel,
}

/// What the Delete playlist dialog did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeletePlaylistIntent {
    /// Delete the playlist.
    Confirm,
    /// Keep it.
    Cancel,
}

/// What the Add songs dialog did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AddSongsIntent {
    /// The search field changed; the shell filters the model.
    Query(String),
    /// Add or remove this song.
    Toggle(String),
    /// Close the dialog.
    Close,
}

/// What the Song language dialog did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LanguageIntent {
    /// Save this language code.
    Choose(String),
    /// Leave the language as it was.
    Cancel,
}

/// What the Share dialog did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShareIntent {
    /// Run one of the file or picture actions.
    Action(ShareAction),
    /// Close without acting.
    Cancel,
}

/// What a Sleep timer dialog did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SleepTimerIntent {
    /// Set this choice.
    Choose(SleepChoice),
    /// Leave the timer as it was.
    Cancel,
}

/// What a Backup and restore dialog did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackupIntent {
    /// Go ahead with the restore.
    Restore,
    /// Close the question, result or problem.
    Dismiss,
}

fn dialog_id(name: &'static str) -> egui::Id {
    egui::Id::NULL.with("attic::dialog").with(name)
}

/// The dialog's content column. The kit's `dialog_body` lays out horizontally, so rows and lists
/// are put in a vertical child to stack below the head.
fn dialog_column(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    kit_dialog_body(ui, |ui| {
        ui.vertical(add);
    });
}

/// The height of `rows` cells at `height` points, with the kit's two point gap between them.
fn group_height(rows: usize, height: f32) -> f32 {
    if rows == 0 {
        0.0
    } else {
        rows as f32 * height + (rows - 1) as f32 * 2.0
    }
}

/// A row's pointer click or a keyboard activation while it has focus.
fn activated(ui: &Ui, response: &Response) -> bool {
    response.clicked()
        || (response.has_focus()
            && ui.input(|input| input.key_pressed(Key::Enter) || input.key_pressed(Key::Space)))
}

/// Keep the first row focused in a dialog that has no built-in confirm button. The kit's dialog
/// asks for its confirm button every frame, so this runs after it and takes focus back only while
/// nothing else has claimed the keyboard.
fn focus_first(ctx: &egui::Context, dialog: egui::Id, target: egui::Id) {
    let focused = ctx.memory(|memory| memory.focused());
    if focused.is_none() || focused == Some(dialog.with("attic_kit::confirm")) {
        ctx.memory_mut(|memory| memory.request_focus(target));
    }
}

/// A coloured square with one glyph, for the "New playlist" action.
fn tile(ui: &mut Ui, rect: Rect, symbol: Symbol, container: Color32, content: Color32) {
    let radius = attic_kit::CornerRadii::same(attic_kit::shapes::MEDIUM).to_egui();
    ui.painter().rect_filled(rect, radius, container);
    paint_text(
        ui,
        Rect::from_center_size(rect.center(), Vec2::splat(24.0)),
        attic_kit::symbol_job(symbol, 24.0, false, content),
        Align2::CENTER_CENTER,
        None,
    );
}

/// One line of text at an explicit position, in a kit style.
fn line(ui: &mut Ui, rect: Rect, style: TextStyle, text: &str, color: Color32) {
    paint_text(
        ui,
        rect,
        text_job(style, text, color, rect.width(), 1, Align::LEFT),
        Align2::LEFT_CENTER,
        None,
    );
}

/// A 56 square of mosaic art at a row's start.
fn row_art(ui: &mut Ui, x: f32, center_y: f32, covers: &dyn Covers, keys: &[CoverKey]) {
    let rect = Rect::from_center_size(Pos2::new(x + 28.0, center_y), Vec2::splat(56.0));
    let arts: Vec<_> = keys
        .iter()
        .filter_map(|key| covers.texture(key, 56.0))
        .collect();
    let mut art_ui = ui.new_child(UiBuilder::new().max_rect(rect));
    mosaic(&mut art_ui, &arts, Some(56.0), CoverShape::BySize);
}

/// The Add to playlist dialog.
pub fn add_to_playlist(
    ui: &mut Ui,
    model: &PlaylistPickerModel,
    covers: &dyn Covers,
) -> Vec<AddToPlaylistIntent> {
    let id = dialog_id("add_to_playlist");
    let mut intents = Vec::new();
    let mut first_row = None;
    let response = dialog(
        ui,
        id,
        DialogOpts {
            width: 400.0,
            body: Some(&model.subtitle),
            confirm: "",
            dismiss: Some(&model.cancel),
            destructive: false,
            content_height: Some(
                (72.0
                    + if model.playlists.is_empty() {
                        0.0
                    } else {
                        12.0 + group_height(model.playlists.len(), 72.0)
                    })
                .min(400.0),
            ),
        },
        DialogHead::Title(&model.title),
        |ui| {
            dialog_column(ui, |ui| {
                let count = model.playlists.len() + 1;
                let colors = attic_kit::scheme(ui);
                group_cell(ui, 0, count, CellOpts::default(), |ui| {
                    let (rect, row) = ui
                        .allocate_exact_size(Vec2::new(ui.available_width(), 72.0), Sense::click());
                    if activated(ui, &row) {
                        intents.push(AddToPlaylistIntent::NewPlaylist);
                    }
                    first_row = Some(row.id);
                    tile(
                        ui,
                        Rect::from_center_size(
                            Pos2::new(rect.min.x + 36.0, rect.center().y),
                            Vec2::splat(56.0),
                        ),
                        Symbol::Add,
                        colors.primary_container,
                        colors.on_primary_container,
                    );
                    let text_x = rect.min.x + 8.0 + 56.0 + 12.0;
                    line(
                        ui,
                        Rect::from_min_size(
                            Pos2::new(text_x, rect.center().y - 11.0),
                            Vec2::new((rect.max.x - 20.0 - text_x).max(0.0), 22.0),
                        ),
                        TextStyle::RowTitle,
                        &model.new_playlist_label,
                        colors.on_surface,
                    );
                });
                if !model.playlists.is_empty() {
                    ui.add_space(12.0);
                }
                for (index, playlist) in model.playlists.iter().enumerate() {
                    let selected = playlist.already_in;
                    let colors = attic_kit::scheme(ui);
                    group_cell(
                        ui,
                        index + 1,
                        count,
                        CellOpts {
                            color: selected.then_some(colors.secondary_container),
                            ..CellOpts::default()
                        },
                        |ui| {
                            let (rect, row) = ui.allocate_exact_size(
                                Vec2::new(ui.available_width(), 72.0),
                                Sense::click(),
                            );
                            if activated(ui, &row) {
                                intents.push(AddToPlaylistIntent::AddTo(playlist.id));
                            }
                            row_art(
                                ui,
                                rect.min.x + 8.0,
                                rect.center().y,
                                covers,
                                &playlist.covers,
                            );
                            let text_x = rect.min.x + 8.0 + 56.0 + 12.0;
                            let check = if selected { 36.0 } else { 0.0 };
                            let text_width = (rect.max.x - 12.0 - check - text_x).max(0.0);
                            line(
                                ui,
                                Rect::from_min_size(
                                    Pos2::new(text_x, rect.min.y + 13.0),
                                    Vec2::new(text_width, 22.0),
                                ),
                                TextStyle::RowTitle,
                                &playlist.name,
                                colors.on_surface,
                            );
                            line(
                                ui,
                                Rect::from_min_size(
                                    Pos2::new(text_x, rect.min.y + 37.0),
                                    Vec2::new(text_width, 20.0),
                                ),
                                TextStyle::BodyMedium,
                                &playlist.count_label,
                                colors.on_surface_variant,
                            );
                            if selected {
                                tile(
                                    ui,
                                    Rect::from_center_size(
                                        Pos2::new(rect.max.x - 24.0, rect.center().y),
                                        Vec2::splat(24.0),
                                    ),
                                    Symbol::Check,
                                    Color32::TRANSPARENT,
                                    colors.primary,
                                );
                            }
                        },
                    );
                }
            });
        },
        |_| {},
    );
    if let Some(row) = first_row {
        focus_first(ui.ctx(), id, row);
    }
    if response.dismissed {
        intents.push(AddToPlaylistIntent::Cancel);
    }
    intents
}

/// The Playlist name dialog, used to create and to rename. `view.name` is the field's text.
pub fn playlist_name(
    ui: &mut Ui,
    model: &PlaylistNameModel,
    _covers: &dyn Covers,
    view: &mut DialogViewState,
) -> Vec<PlaylistNameIntent> {
    let can_confirm = model.can_confirm;
    let response = dialog(
        ui,
        dialog_id("playlist_name"),
        DialogOpts {
            width: 400.0,
            body: None,
            confirm: if can_confirm { &model.confirm } else { "" },
            dismiss: Some(&model.cancel),
            destructive: false,
            content_height: Some(72.0),
        },
        DialogHead::Title(&model.title),
        |ui| {
            dialog_column(ui, |ui| {
                let field = dialog_text_field(
                    ui,
                    &mut view.name,
                    &model.label,
                    FieldOpts {
                        select_all_on_open: true,
                        ..FieldOpts::default()
                    },
                );
                field.response.on_hover_text(&model.label);
            });
        },
        |ui| {
            if !can_confirm {
                let colors = attic_kit::scheme(ui);
                text_aligned(
                    ui,
                    TextStyle::Button,
                    &model.confirm,
                    colors.on_surface.gamma_multiply(0.38),
                    Align::Max,
                    1,
                );
            }
        },
    );
    if response.confirmed && can_confirm {
        vec![PlaylistNameIntent::Confirm(model.trimmed_name())]
    } else if response.dismissed {
        vec![PlaylistNameIntent::Cancel]
    } else {
        Vec::new()
    }
}

/// The Delete playlist confirmation.
pub fn delete_playlist(
    ui: &mut Ui,
    model: &DeletePlaylistModel,
    _covers: &dyn Covers,
) -> Vec<DeletePlaylistIntent> {
    let response = dialog(
        ui,
        dialog_id("delete_playlist"),
        DialogOpts {
            width: 400.0,
            body: Some(&model.body),
            confirm: &model.confirm,
            dismiss: Some(&model.cancel),
            destructive: true,
            content_height: None,
        },
        DialogHead::Title(&model.title),
        |_| {},
        |_| {},
    );
    if response.confirmed {
        vec![DeletePlaylistIntent::Confirm]
    } else if response.dismissed {
        vec![DeletePlaylistIntent::Cancel]
    } else {
        Vec::new()
    }
}

fn share_glyph(action: ShareAction) -> Symbol {
    match action {
        ShareAction::Reveal => Symbol::FolderOpen,
        ShareAction::CopyFile | ShareAction::CopyImage => Symbol::IosShare,
        ShareAction::SaveCopy | ShareAction::SaveImage => Symbol::FileSave,
    }
}

/// The Share dialog, for a song's file or a Recap picture.
pub fn share(ui: &mut Ui, model: &ShareModel, covers: &dyn Covers) -> Vec<ShareIntent> {
    let id = dialog_id("share");
    let mut intents = Vec::new();
    let mut first_row = None;
    let head = match &model.subject {
        ShareSubject::Song {
            title,
            artist,
            cover,
            ..
        } => DialogHead::Song {
            title,
            subtitle: artist,
            art: covers.texture(cover, 56.0),
        },
        ShareSubject::Image { .. } => DialogHead::Title(&model.title),
    };
    let response = dialog(
        ui,
        id,
        DialogOpts {
            width: 400.0,
            body: None,
            confirm: "",
            dismiss: Some(&model.cancel),
            destructive: false,
            content_height: Some(
                group_height(model.rows.len(), 56.0)
                    + if matches!(&model.subject, ShareSubject::Image { .. }) {
                        16.0 + 160.0 + 8.0 + 20.0
                    } else {
                        16.0
                    },
            ),
        },
        head,
        |ui| {
            dialog_column(ui, |ui| {
                if let ShareSubject::Image { name } = &model.subject {
                    let colors = attic_kit::scheme(ui);
                    let rect = Rect::from_center_size(
                        Pos2::new(ui.max_rect().center().x, ui.cursor().min.y + 80.0),
                        Vec2::new(90.0, 160.0),
                    );
                    ui.painter().rect_filled(
                        rect,
                        attic_kit::CornerRadii::same(attic_kit::shapes::MEDIUM).to_egui(),
                        colors.surface_container_high,
                    );
                    paint_text(
                        ui,
                        Rect::from_center_size(rect.center(), Vec2::splat(24.0)),
                        attic_kit::symbol_job(
                            Symbol::Image,
                            24.0,
                            false,
                            colors.on_surface_variant,
                        ),
                        Align2::CENTER_CENTER,
                        None,
                    );
                    ui.allocate_space(Vec2::new(ui.available_width(), 160.0));
                    line(
                        ui,
                        Rect::from_min_size(
                            Pos2::new(rect.min.x, rect.max.y + 8.0),
                            Vec2::new(rect.width(), 20.0),
                        ),
                        TextStyle::BodySmall,
                        name,
                        colors.on_surface_variant,
                    );
                }
                for (index, row) in model.rows.iter().enumerate() {
                    group_cell(ui, index, model.rows.len(), CellOpts::default(), |ui| {
                        let response = sheet_row(
                            ui,
                            share_glyph(row.action),
                            &row.label,
                            SheetRowOpts::default(),
                        );
                        if index == 0 {
                            first_row = Some(response.id);
                        }
                        if activated(ui, &response) {
                            intents.push(ShareIntent::Action(row.action));
                        }
                    });
                }
            });
        },
        |_| {},
    );
    if let Some(id) = first_row {
        focus_first(ui.ctx(), id, id);
    }
    if response.dismissed {
        intents.push(ShareIntent::Cancel);
    }
    intents
}

fn sleep_timer_dialog(
    ui: &mut Ui,
    id: egui::Id,
    title: &str,
    summary: &str,
    cancel: &str,
    choices: &[(SleepChoice, &str, bool)],
) -> Vec<SleepTimerIntent> {
    let mut intents = Vec::new();
    let response = dialog(
        ui,
        id,
        DialogOpts {
            width: 400.0,
            body: Some(summary),
            confirm: "",
            dismiss: Some(cancel),
            destructive: false,
            content_height: Some(group_height(choices.len(), 64.0)),
        },
        DialogHead::Title(title),
        |ui| {
            dialog_column(ui, |ui| {
                for (index, (choice, label, selected)) in choices.iter().enumerate() {
                    let colors = attic_kit::scheme(ui);
                    group_cell(
                        ui,
                        index,
                        choices.len(),
                        CellOpts {
                            color: selected.then_some(colors.secondary_container),
                            ..CellOpts::default()
                        },
                        |ui| {
                            let row = set_radio_row(ui, label, *selected, None);
                            if activated(ui, &row.response) {
                                intents.push(SleepTimerIntent::Choose(*choice));
                            }
                        },
                    );
                }
            });
        },
        |_| {},
    );
    if response.dismissed {
        intents.push(SleepTimerIntent::Cancel);
    }
    intents
}

/// The Sleep timer dialog from the settings model.
pub fn sleep_timer(
    ui: &mut Ui,
    model: &SleepTimerState,
    _covers: &dyn Covers,
) -> Vec<SleepTimerIntent> {
    let choices: Vec<_> = model
        .rows
        .iter()
        .map(|row| (row.choice, row.label, row.selected))
        .collect();
    sleep_timer_dialog(
        ui,
        dialog_id("sleep_timer"),
        model.title,
        &model.summary,
        model.cancel,
        &choices,
    )
}

/// The Sleep timer dialog from the sheets model, which carries owned labels.
pub fn sleep_timer_sheet(
    ui: &mut Ui,
    model: &SleepTimerDialogModel,
    _covers: &dyn Covers,
) -> Vec<SleepTimerIntent> {
    let choices: Vec<_> = model
        .choices
        .iter()
        .map(|row| (row.choice, row.label.as_str(), row.selected))
        .collect();
    sleep_timer_dialog(
        ui,
        dialog_id("sleep_timer_sheet"),
        &model.title,
        model.summary.as_deref().unwrap_or(""),
        &model.cancel,
        &choices,
    )
}

/// The Song language dialog. Picking a row saves at once; there is no confirm button.
pub fn song_language(
    ui: &mut Ui,
    model: &LanguagePickerModel,
    _covers: &dyn Covers,
) -> Vec<LanguageIntent> {
    let mut intents = Vec::new();
    let response = dialog(
        ui,
        dialog_id("song_language"),
        DialogOpts {
            width: 400.0,
            body: model.song_title.as_deref(),
            confirm: "",
            dismiss: Some(&model.cancel),
            destructive: false,
            content_height: Some(group_height(model.choices.len(), 64.0)),
        },
        DialogHead::Title(&model.title),
        |ui| {
            dialog_column(ui, |ui| {
                for (index, choice) in model.choices.iter().enumerate() {
                    let colors = attic_kit::scheme(ui);
                    group_cell(
                        ui,
                        index,
                        model.choices.len(),
                        CellOpts {
                            color: choice.selected.then_some(colors.secondary_container),
                            ..CellOpts::default()
                        },
                        |ui| {
                            let row = set_radio_row(ui, &choice.name, choice.selected, None);
                            if activated(ui, &row.response) {
                                intents.push(LanguageIntent::Choose(choice.code.clone()));
                            }
                        },
                    );
                }
            });
        },
        |_| {},
    );
    if response.dismissed {
        intents.push(LanguageIntent::Cancel);
    }
    intents
}

/// The Add songs dialog. `view.query` is the search field's text.
pub fn add_songs(
    ui: &mut Ui,
    model: &AddSongsModel,
    covers: &dyn Covers,
    view: &mut DialogViewState,
) -> Vec<AddSongsIntent> {
    let mut intents = Vec::new();
    let response = dialog(
        ui,
        dialog_id("add_songs"),
        DialogOpts {
            width: 560.0,
            body: Some(&model.subtitle),
            confirm: "",
            dismiss: Some(&model.close),
            destructive: false,
            content_height: Some(504.0),
        },
        DialogHead::Title(&model.title),
        |ui| {
            dialog_column(ui, |ui| {
                let scope = ui.scope_id();
                let lead = SearchLead::Glyph;
                let search = search_field(ui, &mut view.query, &model.placeholder, lead);
                let edit_id = scope.with("search_field").with(lead as u8).with("edit");
                ui.ctx().accesskit_node_builder(edit_id, |node| {
                    node.set_label(model.placeholder.clone())
                });
                if search.changed {
                    intents.push(AddSongsIntent::Query(view.query.clone()));
                }
                ui.add_space(12.0);
                list_group(ui, model.matches.len(), |ui, index| {
                    let row_model = &model.matches[index];
                    let mut toggled = false;
                    let row = song_row(
                        ui,
                        &row_model.title,
                        &row_model.artist,
                        RowLead::Cover(covers.texture(&row_model.cover, 48.0)),
                        SongRowOpts::default(),
                        |ui| {
                            if row_add_toggle(ui, &row_model.title, row_model.selected).clicked() {
                                toggled = true;
                            }
                        },
                    );
                    if toggled || row.clicked() {
                        intents.push(AddSongsIntent::Toggle(row_model.key.clone()));
                    }
                });
            });
        },
        |_| {},
    );
    if response.dismissed {
        intents.push(AddSongsIntent::Close);
    }
    intents
}

/// The confirmation for removing a music folder from the library.
pub fn remove_folder(ui: &mut Ui, name: &str) -> Vec<DeletePlaylistIntent> {
    let body = strings::fmt(strings::DESKTOP_FOLDER_REMOVE_BODY, &[&name]);
    let title = strings::fmt(strings::DESKTOP_FOLDER_REMOVE_TITLE, &[&name]);
    let response = dialog(
        ui,
        dialog_id("remove_folder"),
        DialogOpts {
            width: 400.0,
            body: Some(&body),
            confirm: strings::DESKTOP_FOLDER_REMOVE_CONFIRM,
            dismiss: Some(strings::CANCEL),
            destructive: true,
            content_height: None,
        },
        DialogHead::Title(&title),
        |_| {},
        |_| {},
    );
    if response.confirmed {
        vec![DeletePlaylistIntent::Confirm]
    } else if response.dismissed {
        vec![DeletePlaylistIntent::Cancel]
    } else {
        Vec::new()
    }
}

/// The restore question. Its body is the summary's date and counts.
pub fn backup_confirm(
    ui: &mut Ui,
    summary: &BackupSummary,
    _covers: &dyn Covers,
) -> Vec<BackupIntent> {
    let body = restore_confirm_body(summary);
    let response = dialog(
        ui,
        dialog_id("backup_confirm"),
        DialogOpts {
            width: 560.0,
            body: Some(&body),
            confirm: strings::RESTORE_CONFIRM,
            dismiss: Some(strings::CANCEL),
            destructive: false,
            content_height: None,
        },
        DialogHead::Title(strings::RESTORE_CONFIRM_TITLE),
        |_| {},
        |_| {},
    );
    if response.confirmed {
        vec![BackupIntent::Restore]
    } else if response.dismissed {
        vec![BackupIntent::Dismiss]
    } else {
        Vec::new()
    }
}

/// The result of a finished restore.
pub fn backup_result(
    ui: &mut Ui,
    report: &RestoreReport,
    _covers: &dyn Covers,
) -> Vec<BackupIntent> {
    let body = restore_result_body(report);
    let response = dialog(
        ui,
        dialog_id("backup_result"),
        DialogOpts {
            width: 560.0,
            body: Some(&body),
            confirm: "",
            dismiss: Some(strings::CLOSE),
            destructive: false,
            content_height: None,
        },
        DialogHead::Title(strings::RESTORE_DONE_TITLE),
        |_| {},
        |_| {},
    );
    if response.dismissed {
        vec![BackupIntent::Dismiss]
    } else {
        Vec::new()
    }
}

/// Why a restore could not be used.
pub fn backup_problem(
    ui: &mut Ui,
    problem: RestoreProblem,
    _covers: &dyn Covers,
) -> Vec<BackupIntent> {
    let response = dialog(
        ui,
        dialog_id("backup_problem"),
        DialogOpts {
            width: 400.0,
            body: Some(restore_problem_body(problem)),
            confirm: "",
            dismiss: Some(strings::CLOSE),
            destructive: false,
            content_height: None,
        },
        DialogHead::Title(strings::RESTORE_FAILED_TITLE),
        |_| {},
        |_| {},
    );
    if response.dismissed {
        vec![BackupIntent::Dismiss]
    } else {
        Vec::new()
    }
}

/// A spinner while a backup is being written or read. No button can dismiss running work.
pub fn backup_progress(ui: &mut Ui, restoring: bool, _covers: &dyn Covers) -> Vec<BackupIntent> {
    let title = if restoring {
        strings::SETTINGS_BACKUP_RESTORING
    } else {
        strings::SETTINGS_BACKUP_SAVING
    };
    let _ = dialog(
        ui,
        dialog_id("backup_progress"),
        DialogOpts {
            width: 400.0,
            body: None,
            confirm: "",
            dismiss: None,
            destructive: false,
            content_height: Some(48.0),
        },
        DialogHead::Title(title),
        |ui| {
            dialog_column(ui, |ui| {
                ui.horizontal(|ui| {
                    circular_progress(ui, None, false);
                });
            });
        },
        |_| {},
    );
    Vec::new()
}

/// Draw the dialog the backup status asks for, if any.
pub fn backup(ui: &mut Ui, state: &BackupUiState, covers: &dyn Covers) -> Vec<BackupIntent> {
    if state.busy() {
        return backup_progress(ui, state.restoring, covers);
    }
    match &state.dialog {
        Some(BackupDialog::Confirm(summary)) => backup_confirm(ui, summary, covers),
        Some(BackupDialog::Restored(report)) => backup_result(ui, report, covers),
        Some(BackupDialog::Failed(problem)) => backup_problem(ui, *problem, covers),
        None => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use attic_core::sleep_timer::SleepChoice;
    use attic_kit::{Scheme, set_app_scheme};
    use egui::{Event, Key, Modifiers, RawInput};

    use crate::model::settings::sleep_timer::SleepTimerState;
    use crate::model::sheets::{
        AddSongsRow, LanguageChoice, LanguageSource, PickerPlaylist, ShareRow,
    };
    use crate::screens::NoCovers;
    use crate::services::backup::BackupSummary;
    use crate::services::library::CoverKey;

    use super::*;

    fn ctx() -> egui::Context {
        let context = egui::Context::default();
        attic_kit::install(&context);
        set_app_scheme(&context, &Scheme::app(false));
        context
    }

    fn keys(codes: &[Key]) -> RawInput {
        RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 800.0))),
            events: codes
                .iter()
                .map(|&key| Event::Key {
                    key,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: Modifiers::NONE,
                })
                .collect(),
            ..RawInput::default()
        }
    }

    fn draw<R>(context: &egui::Context, raw: RawInput, draw: impl FnOnce(&mut Ui) -> R) -> R {
        let got = std::cell::RefCell::new(None);
        let mut draw = Some(draw);
        let mut output = context.run_ui(raw, |ui| {
            if let Some(draw) = draw.take() {
                *got.borrow_mut() = Some(draw(ui));
            }
        });
        output.textures_delta.clear();
        drop(output);
        got.into_inner().expect("the dialog was drawn")
    }

    fn picker() -> PlaylistPickerModel {
        PlaylistPickerModel {
            title: strings::PLAYLIST_PICKER_TITLE.to_owned(),
            subtitle: "Iravu Rail".to_owned(),
            playlists: vec![
                PickerPlaylist {
                    id: 7,
                    name: "Long drive".to_owned(),
                    song_count: 12,
                    count_label: "12 songs".to_owned(),
                    already_in: true,
                    covers: vec![CoverKey::Track("one".to_owned())],
                },
                PickerPlaylist {
                    id: 8,
                    name: "Rainy evening".to_owned(),
                    song_count: 4,
                    count_label: "4 songs".to_owned(),
                    already_in: false,
                    covers: Vec::new(),
                },
            ],
            creating: false,
            song_title: Some("Iravu Rail".to_owned()),
            song_count: 1,
            new_playlist_label: strings::PLAYLIST_PICKER_NEW.to_owned(),
            cancel: strings::CANCEL.to_owned(),
        }
    }

    fn name_model() -> PlaylistNameModel {
        crate::model::sheets::build_playlist_name(
            crate::model::sheets::PlaylistNameKind::New,
            "",
            "Sunday Drive",
        )
    }

    fn delete_model() -> DeletePlaylistModel {
        crate::model::sheets::build_delete_playlist("Long drive")
    }

    fn songs_model() -> AddSongsModel {
        AddSongsModel {
            matches: vec![
                AddSongsRow {
                    key: "one".to_owned(),
                    title: "Iravu Rail".to_owned(),
                    artist: "Anbulla".to_owned(),
                    cover: CoverKey::Track("one".to_owned()),
                    selected: true,
                    add_cd: "Add Iravu Rail".to_owned(),
                    remove_cd: "Remove Iravu Rail".to_owned(),
                },
                AddSongsRow {
                    key: "two".to_owned(),
                    title: "Neelam".to_owned(),
                    artist: "Kadal".to_owned(),
                    cover: CoverKey::Track("two".to_owned()),
                    selected: false,
                    add_cd: "Add Neelam".to_owned(),
                    remove_cd: "Remove Neelam".to_owned(),
                },
            ],
            query: String::new(),
            playlist_name: Some("Long drive".to_owned()),
            subtitle: "Long drive, 12 songs".to_owned(),
            title: strings::ADD_SONGS_TITLE.to_owned(),
            placeholder: strings::ADD_SONGS_PLACEHOLDER.to_owned(),
            close: strings::CLOSE.to_owned(),
        }
    }

    fn language_model() -> LanguagePickerModel {
        LanguagePickerModel {
            current: Some("ta".to_owned()),
            choices: vec![
                LanguageChoice {
                    code: "ta".to_owned(),
                    name: "Tamil".to_owned(),
                    selected: true,
                },
                LanguageChoice {
                    code: "hi".to_owned(),
                    name: "Hindi".to_owned(),
                    selected: false,
                },
            ],
            song_title: Some("Iravu Rail".to_owned()),
            source: LanguageSource::Manual,
            title: strings::LANGUAGE_PICKER_TITLE.to_owned(),
            cancel: strings::CANCEL.to_owned(),
        }
    }

    fn share_model() -> ShareModel {
        ShareModel {
            title: strings::MENU_SHARE.to_owned(),
            subject: ShareSubject::Song {
                key: "one".to_owned(),
                title: "Iravu Rail".to_owned(),
                artist: "Anbulla".to_owned(),
                cover: CoverKey::Track("one".to_owned()),
                path: std::path::PathBuf::from("/Music/Iravu Rail.mp3"),
            },
            rows: vec![
                ShareRow {
                    action: ShareAction::Reveal,
                    label: strings::DESKTOP_SHARE_REVEAL.to_owned(),
                },
                ShareRow {
                    action: ShareAction::CopyFile,
                    label: strings::DESKTOP_SHARE_COPY_FILE.to_owned(),
                },
                ShareRow {
                    action: ShareAction::SaveCopy,
                    label: strings::DESKTOP_SHARE_SAVE_COPY.to_owned(),
                },
            ],
            cancel: strings::CANCEL.to_owned(),
        }
    }

    fn timer_model() -> SleepTimerState {
        crate::model::settings::sleep_timer::build(
            &attic_core::sleep_timer::SleepTimerStatus {
                choice: SleepChoice::Minutes30,
                ends_at_elapsed_ms: Some(30 * 60_000),
            },
            0,
        )
    }

    fn sheet_timer_model() -> SleepTimerDialogModel {
        crate::model::sheets::build_sleep_timer_dialog(
            &attic_core::sleep_timer::SleepTimerStatus {
                choice: SleepChoice::Off,
                ends_at_elapsed_ms: None,
            },
            0,
        )
    }

    fn summary() -> BackupSummary {
        BackupSummary {
            created_at: 0,
            likes: 3,
            playlists: 2,
            plays: 12,
            lyrics: 4,
        }
    }

    #[test]
    fn every_dialog_draws_without_panicking() {
        let context = ctx();
        let mut view = DialogViewState::default();
        let model = picker();
        draw(&context, RawInput::default(), |ui| {
            add_to_playlist(ui, &model, &NoCovers)
        });
        let model = name_model();
        draw(&context, RawInput::default(), |ui| {
            playlist_name(ui, &model, &NoCovers, &mut view)
        });
        let model = delete_model();
        draw(&context, RawInput::default(), |ui| {
            delete_playlist(ui, &model, &NoCovers)
        });
        let model = songs_model();
        draw(&context, RawInput::default(), |ui| {
            add_songs(ui, &model, &NoCovers, &mut view)
        });
        let model = language_model();
        draw(&context, RawInput::default(), |ui| {
            song_language(ui, &model, &NoCovers)
        });
        let model = share_model();
        draw(&context, RawInput::default(), |ui| {
            share(ui, &model, &NoCovers)
        });
        let model = timer_model();
        draw(&context, RawInput::default(), |ui| {
            sleep_timer(ui, &model, &NoCovers)
        });
        let model = sheet_timer_model();
        draw(&context, RawInput::default(), |ui| {
            sleep_timer_sheet(ui, &model, &NoCovers)
        });
        let s = summary();
        draw(&context, RawInput::default(), |ui| {
            backup_confirm(ui, &s, &NoCovers)
        });
        draw(&context, RawInput::default(), |ui| {
            backup_result(ui, &RestoreReport::default(), &NoCovers)
        });
        draw(&context, RawInput::default(), |ui| {
            backup_problem(ui, RestoreProblem::Damaged, &NoCovers)
        });
        draw(&context, RawInput::default(), |ui| {
            backup_progress(ui, true, &NoCovers)
        });
        let state = BackupUiState {
            saving: false,
            restoring: false,
            confirm: Some(summary()),
            restored: None,
            problem: None,
            dialog: Some(BackupDialog::Confirm(summary())),
        };
        draw(&context, RawInput::default(), |ui| {
            backup(ui, &state, &NoCovers)
        });
    }

    #[test]
    fn a_running_job_keeps_its_progress_dialog_instead_of_the_question() {
        let context = ctx();
        let state = BackupUiState {
            saving: false,
            restoring: true,
            confirm: Some(summary()),
            restored: None,
            problem: None,
            dialog: Some(BackupDialog::Confirm(summary())),
        };
        assert!(
            draw(&context, keys(&[Key::Escape]), |ui| backup(
                ui, &state, &NoCovers
            ))
            .is_empty()
        );
    }

    #[test]
    fn escape_cancels_every_dialog() {
        let context = ctx();
        let mut view = DialogViewState::default();
        let model = picker();
        assert_eq!(
            vec![AddToPlaylistIntent::Cancel],
            draw(&context, keys(&[Key::Escape]), |ui| add_to_playlist(
                ui, &model, &NoCovers
            ))
        );
        let model = name_model();
        assert_eq!(
            vec![PlaylistNameIntent::Cancel],
            draw(&context, keys(&[Key::Escape]), |ui| {
                playlist_name(ui, &model, &NoCovers, &mut view)
            })
        );
        let model = delete_model();
        assert_eq!(
            vec![DeletePlaylistIntent::Cancel],
            draw(&context, keys(&[Key::Escape]), |ui| delete_playlist(
                ui, &model, &NoCovers
            ))
        );
        let model = songs_model();
        assert_eq!(
            vec![AddSongsIntent::Close],
            draw(&context, keys(&[Key::Escape]), |ui| add_songs(
                ui, &model, &NoCovers, &mut view
            ))
        );
        let model = language_model();
        assert_eq!(
            vec![LanguageIntent::Cancel],
            draw(&context, keys(&[Key::Escape]), |ui| song_language(
                ui, &model, &NoCovers
            ))
        );
        let model = share_model();
        assert_eq!(
            vec![ShareIntent::Cancel],
            draw(&context, keys(&[Key::Escape]), |ui| share(
                ui, &model, &NoCovers
            ))
        );
        let model = timer_model();
        assert_eq!(
            vec![SleepTimerIntent::Cancel],
            draw(&context, keys(&[Key::Escape]), |ui| sleep_timer(
                ui, &model, &NoCovers
            ))
        );
        let model = sheet_timer_model();
        assert_eq!(
            vec![SleepTimerIntent::Cancel],
            draw(&context, keys(&[Key::Escape]), |ui| sleep_timer_sheet(
                ui, &model, &NoCovers
            ))
        );
        let s = summary();
        assert_eq!(
            vec![BackupIntent::Dismiss],
            draw(&context, keys(&[Key::Escape]), |ui| backup_confirm(
                ui, &s, &NoCovers
            ))
        );
        assert_eq!(
            vec![BackupIntent::Dismiss],
            draw(&context, keys(&[Key::Escape]), |ui| {
                backup_result(ui, &RestoreReport::default(), &NoCovers)
            })
        );
        assert_eq!(
            vec![BackupIntent::Dismiss],
            draw(&context, keys(&[Key::Escape]), |ui| {
                backup_problem(ui, RestoreProblem::TooNew, &NoCovers)
            })
        );
    }

    #[test]
    fn confirm_buttons_report_their_intents() {
        let context = ctx();
        let model = delete_model();
        assert_eq!(
            vec![DeletePlaylistIntent::Confirm],
            draw(&context, keys(&[Key::Enter]), |ui| delete_playlist(
                ui, &model, &NoCovers
            ))
        );
        let s = summary();
        assert_eq!(
            vec![BackupIntent::Restore],
            draw(&context, keys(&[Key::Enter]), |ui| backup_confirm(
                ui, &s, &NoCovers
            ))
        );
        let mut view = DialogViewState {
            name: "  Sunday Drive  ".to_owned(),
            ..DialogViewState::default()
        };
        let model = crate::model::sheets::build_playlist_name(
            crate::model::sheets::PlaylistNameKind::New,
            "",
            &view.name,
        );
        assert_eq!(
            vec![PlaylistNameIntent::Confirm("Sunday Drive".to_owned())],
            draw(&context, keys(&[Key::Enter]), |ui| {
                playlist_name(ui, &model, &NoCovers, &mut view)
            })
        );
        let blank = crate::model::sheets::build_playlist_name(
            crate::model::sheets::PlaylistNameKind::New,
            "",
            "   ",
        );
        let mut view = DialogViewState::default();
        assert!(
            draw(&context, keys(&[Key::Enter]), |ui| {
                playlist_name(ui, &blank, &NoCovers, &mut view)
            })
            .is_empty()
        );
    }

    #[test]
    fn typing_a_name_reaches_the_view_state() {
        let context = ctx();
        let mut view = DialogViewState::default();
        let model = name_model();
        draw(&context, RawInput::default(), |ui| {
            playlist_name(ui, &model, &NoCovers, &mut view)
        });
        let field = context
            .data(|d| {
                d.get_temp::<Option<egui::Id>>(egui::Id::NULL.with("attic_kit::dialog_first_field"))
            })
            .flatten()
            .expect("the field claimed first focus");
        context.memory_mut(|memory| memory.request_focus(field));
        let typed = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 800.0))),
            events: "Long drive"
                .chars()
                .map(|ch| Event::Text(ch.to_string()))
                .collect(),
            ..RawInput::default()
        };
        draw(&context, typed, |ui| {
            playlist_name(ui, &model, &NoCovers, &mut view)
        });
        assert_eq!("Long drive", view.name);
    }

    #[test]
    fn shots_of_every_dialog() {
        let picker = picker();
        let model = name_model();
        let mut view = DialogViewState::default();
        let mut dark_view = DialogViewState::default();
        let result =
            crate::screens::shots::shoot("dialog-add-to-playlist", 1280.0, 800.0, false, |ui| {
                let _ = add_to_playlist(ui, &picker, &NoCovers);
            });
        report(result);
        let result =
            crate::screens::shots::shoot("dialog-add-to-playlist", 1280.0, 800.0, true, |ui| {
                let _ = add_to_playlist(ui, &picker, &NoCovers);
            });
        report(result);
        let result =
            crate::screens::shots::shoot("dialog-playlist-name", 1280.0, 800.0, false, |ui| {
                let _ = playlist_name(ui, &model, &NoCovers, &mut view);
            });
        report(result);
        let result =
            crate::screens::shots::shoot("dialog-playlist-name", 1280.0, 800.0, true, |ui| {
                let _ = playlist_name(ui, &model, &NoCovers, &mut dark_view);
            });
        report(result);
        let model = delete_model();
        let result =
            crate::screens::shots::shoot("dialog-delete-playlist", 1280.0, 800.0, false, |ui| {
                let _ = delete_playlist(ui, &model, &NoCovers);
            });
        report(result);
        let model = songs_model();
        let result = crate::screens::shots::shoot("dialog-add-songs", 1280.0, 800.0, false, |ui| {
            let _ = add_songs(ui, &model, &NoCovers, &mut view);
        });
        report(result);
        let model = language_model();
        let result =
            crate::screens::shots::shoot("dialog-song-language", 1280.0, 800.0, false, |ui| {
                let _ = song_language(ui, &model, &NoCovers);
            });
        report(result);
        let model = share_model();
        let result = crate::screens::shots::shoot("dialog-share", 1280.0, 800.0, false, |ui| {
            let _ = share(ui, &model, &NoCovers);
        });
        report(result);
        let model = timer_model();
        let result =
            crate::screens::shots::shoot("dialog-sleep-timer", 1280.0, 800.0, false, |ui| {
                let _ = sleep_timer(ui, &model, &NoCovers);
            });
        report(result);
        let s = summary();
        let result =
            crate::screens::shots::shoot("dialog-backup-confirm", 1280.0, 800.0, false, |ui| {
                let _ = backup_confirm(ui, &s, &NoCovers);
            });
        report(result);
        let report_model = RestoreReport::default();
        let result =
            crate::screens::shots::shoot("dialog-backup-result", 1280.0, 800.0, false, |ui| {
                let _ = backup_result(ui, &report_model, &NoCovers);
            });
        report(result);
        let result =
            crate::screens::shots::shoot("dialog-backup-problem", 1280.0, 800.0, false, |ui| {
                let _ = backup_problem(ui, RestoreProblem::Damaged, &NoCovers);
            });
        report(result);
    }

    fn report(result: Result<std::path::PathBuf, String>) {
        match result {
            Ok(path) => assert!(path.exists()),
            Err(message) => eprintln!("no GPU for screenshots here: {message}"),
        }
    }
}
