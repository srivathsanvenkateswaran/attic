//! Visual state the shell owns between frames. Screens draw from this and their models; the app
//! changes it when it maps an intent. Nothing here is service data.

use std::collections::HashMap;

use attic_core::backup::Interests;
use attic_radio::recap::RecapPeriod;

use super::debug_launch::WindowDebug;

use crate::model::home::HomeFilter;
use crate::model::library::LibraryView;
use crate::model::settings::onboarding::OnboardingStep;
use crate::screens::collections::PlaylistViewState;
use crate::screens::dialogs::DialogViewState;
use crate::screens::equaliser::EqualiserViewState;
use crate::screens::first_run::DropOverlay;
use crate::screens::library::LibraryViewState;
use crate::screens::lyrics::LyricsViewState;
use crate::screens::moods::InterestsViewState;
use crate::screens::now_playing::NowPlayingViewState;
use crate::screens::queue::QueueViewState;
use crate::screens::recap::StoryViewState;
use crate::screens::search::SearchViewState;
use crate::screens::settings::licences::LicencesViewState;
use crate::screens::settings::page::SettingsViewState;
use crate::screens::song_menu::SongMenuViewState;

/// Where a song menu was opened, so its rows know what applies to the song.
#[derive(Clone, Debug, Default)]
pub struct SongMenuContext {
    pub key: String,
    pub playlist_id: Option<i64>,
    pub from_queue: bool,
    pub from_now_playing: bool,
}

/// All per-screen state the app keeps. Detail screens that can appear more than once in a stack
/// keep their state in a map keyed by route id.
pub struct UiState {
    pub home_filter: HomeFilter,
    pub search: SearchViewState,
    pub library_view: LibraryView,
    pub library: LibraryViewState,
    /// The item open in Library's detail pane, or as its own screen.
    pub library_selection: Option<String>,
    pub now_playing: NowPlayingViewState,
    pub queue_overlay: QueueViewState,
    pub queue_side: QueueViewState,
    pub lyrics_overlay: LyricsViewState,
    pub lyrics_side: LyricsViewState,
    /// The end half of Now Playing while its overlay is open.
    pub now_playing_panel: crate::model::now_playing::NowPlayingPanel,
    pub song_menu: SongMenuViewState,
    pub song_menu_context: SongMenuContext,
    pub dialog: DialogViewState,
    /// Keys waiting for a new playlist to be named in the picker.
    pub pending_playlist_keys: Vec<String>,
    pub equaliser_dialog: EqualiserViewState,
    pub equaliser_page: EqualiserViewState,
    /// The preset dialog open inside the equaliser dialog.
    pub eq_dialog: Option<crate::model::settings::equaliser::EqPresetDialog>,
    /// The preset dialog open inside Settings › Equaliser.
    pub eq_page_dialog: Option<crate::model::settings::equaliser::EqPresetDialog>,
    pub settings: SettingsViewState,
    pub licences: LicencesViewState,
    pub interests: InterestsViewState,
    pub interests_draft: Interests,
    pub onboarding_step: OnboardingStep,
    pub onboarding_download_lyrics: bool,
    pub playlist_views: HashMap<i64, crate::model::collections::PlaylistView>,
    pub playlist_states: HashMap<i64, PlaylistViewState>,
    pub liked_overflow: bool,
    pub recap_period: RecapPeriod,
    pub story_index: usize,
    pub story: StoryViewState,
    pub drop: Option<DropOverlay>,
    /// A window state forced by `--attic-screen` for screenshots.
    pub debug_window: Option<WindowDebug>,
    /// Open the launch flag's menu on the first frame, when the live egui context is known.
    pub pending_debug_menu: bool,
}

impl Default for UiState {
    fn default() -> Self {
        let mut queue_side = QueueViewState::default();
        queue_side.layout = crate::screens::queue::QueueLayout::SidePane;
        let mut lyrics_side = LyricsViewState::default();
        lyrics_side.layout = crate::screens::lyrics::LyricsLayout::SidePane;
        Self {
            home_filter: HomeFilter::All,
            search: SearchViewState::default(),
            library_view: LibraryView::default(),
            library: LibraryViewState::default(),
            library_selection: None,
            now_playing: NowPlayingViewState::default(),
            queue_overlay: QueueViewState::default(),
            queue_side,
            lyrics_overlay: LyricsViewState::default(),
            lyrics_side,
            now_playing_panel: crate::model::now_playing::NowPlayingPanel::default(),
            song_menu: SongMenuViewState::default(),
            song_menu_context: SongMenuContext::default(),
            dialog: DialogViewState::default(),
            pending_playlist_keys: Vec::new(),
            equaliser_dialog: EqualiserViewState::default(),
            equaliser_page: EqualiserViewState::default(),
            eq_dialog: None,
            eq_page_dialog: None,
            settings: SettingsViewState::default(),
            licences: LicencesViewState::default(),
            interests: InterestsViewState::default(),
            interests_draft: Interests::default(),
            onboarding_step: OnboardingStep::Welcome,
            onboarding_download_lyrics: false,
            playlist_views: HashMap::new(),
            playlist_states: HashMap::new(),
            liked_overflow: false,
            recap_period: RecapPeriod::Year,
            story_index: 0,
            story: StoryViewState::default(),
            drop: None,
            debug_window: None,
            pending_debug_menu: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_recap_opens_on_this_year() {
        assert_eq!(RecapPeriod::Year, UiState::default().recap_period);
    }
}
