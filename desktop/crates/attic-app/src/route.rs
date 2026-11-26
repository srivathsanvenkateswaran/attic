//! Where the app can go: Android's `Tab` and `Destination` (ui/AppRoot.kt, ui/model/UiModel.kt)
//! plus the routes AppRoot registers, as one enum.

#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub enum Tab {
    #[default]
    Home,
    Search,
    Library,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Route {
    Tab(Tab),
    Album(String),
    Artist(String),
    Folder(String),
    Playlist(i64),
    Genre(String),
    Mood(String),
    Interests,
    Liked,
    Settings,
    Wrapped,
    Licences,
    Licence(String),
    Equaliser,
}

/// A back stack per tab, like the Android app's navigation.
#[derive(Debug, Clone)]
pub struct Router {
    pub tab: Tab,
    stack: Vec<Route>,
}

impl Default for Router {
    fn default() -> Self {
        Self {
            tab: Tab::Home,
            stack: vec![Route::Tab(Tab::Home)],
        }
    }
}

impl Router {
    pub fn current(&self) -> &Route {
        self.stack.last().expect("the stack always holds its tab")
    }
    pub fn go(&mut self, route: Route) {
        if self.current() != &route {
            self.stack.push(route);
        }
    }
    pub fn select_tab(&mut self, tab: Tab) {
        self.tab = tab.clone();
        self.stack = vec![Route::Tab(tab)];
    }
    /// Returns false when already at the tab's root.
    pub fn back(&mut self) -> bool {
        if self.stack.len() > 1 {
            self.stack.pop();
            true
        } else {
            false
        }
    }
    pub fn can_go_back(&self) -> bool {
        self.stack.len() > 1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn back_stops_at_the_tab() {
        let mut r = Router::default();
        r.go(Route::Album("a".into()));
        r.go(Route::Album("a".into()));
        assert!(r.back());
        assert!(!r.back());
        assert_eq!(r.current(), &Route::Tab(Tab::Home));
    }
}
