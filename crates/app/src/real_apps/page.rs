//! The Apps page callbacks: search, sort, cursor, ticks and details.

use crate::MainWindow;

use super::lock;
use super::scan::filters;

impl super::RealApps {
    // ---- The page's callbacks ----

    pub fn on_filter_changed(&self, window: &MainWindow) {
        self.refresh(window, true);
    }

    pub fn on_search_changed(&self, window: &MainWindow) {
        self.refresh(window, true);
    }

    pub fn on_sort_requested(&self, key: i32, window: &MainWindow) {
        {
            let mut state = lock(&self.state);
            state.list.sort_by(key);
        }
        let state = lock(&self.state);
        window.set_sort_key(state.list.sort_key());
        window.set_sort_direction(state.list.sort_direction());
        drop(state);
        self.refresh(window, true);
    }

    pub fn on_cursor_moved(&self, visible_index: i32, window: &MainWindow) {
        {
            let mut state = lock(&self.state);
            let visible = state
                .list
                .visible(window.get_search_text().as_str(), &filters(window));
            state
                .list
                .move_cursor(visible_index.max(0) as usize, &visible);
        }
        // The page sets the cursor itself in the UI flow; when
        // the callback comes directly (tests), push it now.
        self.refresh(window, false);
    }

    pub fn on_toggle(&self, visible_index: i32, window: &MainWindow) {
        if self.run_active() {
            return;
        }
        let mut state = lock(&self.state);
        let visible = state
            .list
            .visible(window.get_search_text().as_str(), &filters(window));
        let Some(&index) = visible.get(visible_index.max(0) as usize) else {
            return;
        };
        let id = state.list.entry_at(index).unwrap().id.clone();
        state
            .list
            .move_cursor(visible_index.max(0) as usize, &visible);
        state.list.toggle(&id);
        drop(state);
        self.refresh(window, false);
        self.push_tray(window);
    }

    pub fn on_range(&self, to: i32, window: &MainWindow) {
        if self.run_active() {
            return;
        }
        let mut state = lock(&self.state);
        let visible = state
            .list
            .visible(window.get_search_text().as_str(), &filters(window));
        state.list.range(to.max(0) as usize, &visible);
        drop(state);
        self.refresh(window, false);
        self.push_tray(window);
    }

    pub fn on_select_all(&self, window: &MainWindow) {
        if self.run_active() {
            return;
        }
        let mut state = lock(&self.state);
        let visible = state
            .list
            .visible(window.get_search_text().as_str(), &filters(window));
        state.list.select_all(&visible);
        drop(state);
        self.refresh(window, false);
        self.push_tray(window);
    }

    pub fn on_invert(&self, window: &MainWindow) {
        if self.run_active() {
            return;
        }
        let mut state = lock(&self.state);
        let visible = state
            .list
            .visible(window.get_search_text().as_str(), &filters(window));
        state.list.invert(&visible);
        drop(state);
        self.refresh(window, false);
        self.push_tray(window);
    }

    pub fn on_clear(&self, window: &MainWindow) {
        if self.run_active() {
            return;
        }
        {
            let mut state = lock(&self.state);
            state.list.clear();
        }
        self.refresh(window, false);
        self.push_tray(window);
    }

    pub fn on_details_opened(&self, visible_index: i32, window: &MainWindow) {
        let mut state = lock(&self.state);
        let visible = state
            .list
            .visible(window.get_search_text().as_str(), &filters(window));
        state
            .list
            .open_details(visible_index.max(0) as usize, &visible);
    }

    pub fn on_details_closed(&self) {
        lock(&self.state).list.close_details();
    }

    /// Locks are shown and respected, but cannot be changed
    /// yet, so the button says so instead of doing nothing.
    pub fn on_lock(&self, _visible_index: i32, window: &MainWindow) {
        window.set_details_note("Locking and unlocking arrive in the next phase.".into());
    }

    pub fn on_folder(&self, _visible_index: i32, window: &MainWindow) {
        window.set_details_note("Opening install folders arrives in the next phase.".into());
    }
}
