//! Port of data/Onboarding.kt: first-run steps and the rule that decides whether to show them.
//! The desktop gate is synchronous; the caller invokes it once when the window opens.

/// The first-run steps, in order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OnboardingStep {
    Welcome,
    Look,
    Access,
    Library,
}

impl OnboardingStep {
    /// The step Continue leads to, or `None` after the last one, where the first run ends.
    pub fn next(self) -> Option<Self> {
        match self {
            Self::Welcome => Some(Self::Look),
            Self::Look => Some(Self::Access),
            Self::Access => Some(Self::Library),
            Self::Library => None,
        }
    }

    /// The step back leads to, or `None` on Welcome, where back leaves the app.
    pub fn previous(self) -> Option<Self> {
        match self {
            Self::Welcome => None,
            Self::Look => Some(Self::Welcome),
            Self::Access => Some(Self::Look),
            Self::Library => Some(Self::Access),
        }
    }

    /// Continue from Access needs audio access; every other step can always go on.
    pub fn can_continue(self, audio_granted: bool) -> bool {
        self != Self::Access || audio_granted
    }

    /// How many steps there are.
    pub fn count() -> usize {
        4
    }
}

/// Rules for deciding whether the first run is over.
pub struct OnboardingRules;

impl OnboardingRules {
    /// Whether the first run is over. A saved decision always wins, so a first run interrupted after
    /// the look was picked (which writes settings) still resumes. Without one, any sign of an
    /// earlier install counts as onboarded: a value in settings, or anything saved in the database.
    /// An install from before onboarding existed may have data and no settings at all.
    pub fn already_onboarded(
        saved: Option<bool>,
        settings_had_values: bool,
        has_user_data: bool,
    ) -> bool {
        saved.unwrap_or(settings_had_values || has_user_data)
    }
}

/// Decides once per install whether to show the first run, and remembers the answer in settings.
/// `done` is `None` until the decision is made. Desktop has no coroutine scope, so [`Self::start`]
/// resolves at once; the I/O is supplied as closures by the caller.
pub struct OnboardingGate<Sa, Se, Us, Sv>
where
    Sa: Fn() -> Option<bool>,
    Se: Fn() -> bool,
    Us: Fn() -> bool,
    Sv: FnMut(bool),
{
    saved: Sa,
    settings_had_values: Se,
    has_user_data: Us,
    save: Sv,
    done: Option<bool>,
}

impl<Sa, Se, Us, Sv> OnboardingGate<Sa, Se, Us, Sv>
where
    Sa: Fn() -> Option<bool>,
    Se: Fn() -> bool,
    Us: Fn() -> bool,
    Sv: FnMut(bool),
{
    pub fn new(saved: Sa, settings_had_values: Se, has_user_data: Us, save: Sv) -> Self {
        Self {
            saved,
            settings_had_values,
            has_user_data,
            save,
            done: None,
        }
    }

    /// The decision, once it has been made.
    pub fn done(&self) -> Option<bool> {
        self.done
    }

    /// Resolves the decision at startup.
    pub fn start(&mut self) -> bool {
        self.resolve()
    }

    /// Reads the saved decision, or makes it and saves it, so the database is only checked on the first launch.
    pub fn resolve(&mut self) -> bool {
        if let Some(done) = self.done {
            return done;
        }
        let result = match (self.saved)() {
            Some(stored) => stored,
            None => {
                let onboarded = OnboardingRules::already_onboarded(
                    None,
                    (self.settings_had_values)(),
                    (self.has_user_data)(),
                );
                (self.save)(onboarded);
                onboarded
            }
        };
        self.done = Some(result);
        result
    }

    /// Marks the first run finished and saves the answer.
    pub fn finish(&mut self) {
        (self.save)(true);
        self.done = Some(true);
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;

    #[test]
    fn fresh_install_is_not_onboarded() {
        assert!(!OnboardingRules::already_onboarded(None, false, false));
    }

    #[test]
    fn data_in_the_database_counts_without_settings() {
        // The owner's phone: years of plays and likes, no settings file.
        assert!(OnboardingRules::already_onboarded(None, false, true));
    }

    #[test]
    fn any_setting_counts_without_data() {
        assert!(OnboardingRules::already_onboarded(None, true, false));
    }

    #[test]
    fn saved_decision_wins() {
        // Picking a look mid-way writes settings; an unfinished first run must still resume.
        assert!(!OnboardingRules::already_onboarded(Some(false), true, true));
        assert!(OnboardingRules::already_onboarded(Some(true), false, false));
    }

    #[derive(Default)]
    struct Store {
        value: Cell<Option<bool>>,
        data_checks: Cell<usize>,
    }

    fn gate<'a>(
        store: &'a Store,
        settings_had_values: bool,
        has_user_data: bool,
    ) -> OnboardingGate<
        impl Fn() -> Option<bool> + 'a,
        impl Fn() -> bool + 'a,
        impl Fn() -> bool + 'a,
        impl FnMut(bool) + 'a,
    > {
        OnboardingGate::new(
            || store.value.get(),
            move || settings_had_values,
            move || {
                store.data_checks.set(store.data_checks.get() + 1);
                has_user_data
            },
            |value| store.value.set(Some(value)),
        )
    }

    #[test]
    fn fresh_install_saves_that_the_first_run_is_due() {
        let store = Store::default();
        let mut gate = gate(&store, false, false);
        assert_eq!(None, gate.done());
        assert!(!gate.start());
        assert_eq!(Some(false), store.value.get());
        assert_eq!(Some(false), gate.done());
    }

    #[test]
    fn existing_install_is_marked_done_and_skips() {
        let store = Store::default();
        assert!(gate(&store, false, true).resolve());
        assert_eq!(Some(true), store.value.get());
    }

    #[test]
    fn interrupted_first_run_resumes_after_settings_were_written() {
        let store = Store::default();
        store.value.set(Some(false));
        assert!(!gate(&store, true, true).resolve());
        assert_eq!(0, store.data_checks.get());
    }

    #[test]
    fn finish_saves_done() {
        let store = Store::default();
        let mut first = gate(&store, false, false);
        first.start();
        first.finish();
        assert_eq!(Some(true), store.value.get());
        assert_eq!(Some(true), first.done());
        // The next launch reads the saved answer and never looks at the database.
        let mut next = gate(&store, false, false);
        assert!(next.resolve());
        assert_eq!(1, store.data_checks.get());
    }

    #[test]
    fn steps_run_in_order() {
        assert_eq!(Some(OnboardingStep::Look), OnboardingStep::Welcome.next());
        assert_eq!(Some(OnboardingStep::Access), OnboardingStep::Look.next());
        assert_eq!(Some(OnboardingStep::Library), OnboardingStep::Access.next());
        assert_eq!(None, OnboardingStep::Library.next());
        assert_eq!(4, OnboardingStep::count());
    }

    #[test]
    fn back_goes_to_the_previous_step_and_leaves_from_welcome() {
        assert_eq!(None, OnboardingStep::Welcome.previous());
        assert_eq!(
            Some(OnboardingStep::Welcome),
            OnboardingStep::Look.previous()
        );
        assert_eq!(
            Some(OnboardingStep::Look),
            OnboardingStep::Access.previous()
        );
        assert_eq!(
            Some(OnboardingStep::Access),
            OnboardingStep::Library.previous()
        );
    }

    #[test]
    fn only_access_waits_for_audio() {
        assert!(!OnboardingStep::Access.can_continue(false));
        assert!(OnboardingStep::Access.can_continue(true));
        assert!(OnboardingStep::Welcome.can_continue(false));
        assert!(OnboardingStep::Look.can_continue(false));
        assert!(OnboardingStep::Library.can_continue(false));
    }
}
