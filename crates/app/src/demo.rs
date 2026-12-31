//! Demo mode: owns every page's controller and connects them to the
//! window. One tray collects what is ticked on Apps, Clean and Storage;
//! Review and Run read that tray and nothing else. Nothing in the demo
//! reads or changes the real PC.

use std::cell::RefCell;
use std::rc::{Rc, Weak};
use std::time::Duration;

use slint::{ComponentHandle, Model, ModelRc, Timer, TimerMode, VecModel};
use upkeepme_core::demo::format_size;

use crate::basket::{Origin, TrayItem, breakdown};
use crate::demo_activity::ActivityPage;
use crate::demo_apps::AppsController;
use crate::demo_clean::CleanPage;
use crate::demo_home::{HomePage, Lead, Overview};
use crate::demo_review;
use crate::demo_run::{RunController, Source};
use crate::demo_settings::Settings;
use crate::demo_startup::StartupPage;
use crate::demo_state::DemoState;
use crate::demo_storage::StoragePage;
use crate::demo_tuneup::TuneUpPage;
use crate::rows::{ListPage, sync};
use crate::{ListEvent, ListItem, MainWindow, PageCommand, RunItem, SettingKey};

// Page numbers, as in ui/main.slint.
pub const HOME: i32 = 0;
pub const APPS: i32 = 1;
pub const CLEAN: i32 = 2;
pub const STORAGE: i32 = 3;
pub const TUNE_UP: i32 = 4;
pub const STARTUP: i32 = 5;
pub const ACTIVITY: i32 = 6;

const TICK: Duration = Duration::from_millis(100);
const RUN_TICK: Duration = Duration::from_millis(700);
const SECOND: Duration = Duration::from_secs(1);

pub struct Demo {
    apps: AppsController,
    clean: CleanPage,
    storage: StoragePage,
    tuneup: TuneUpPage,
    startup: StartupPage,
    activity: ActivityPage,
    home: HomePage,
    settings: Settings,
    run: RunController,
    rows: Rc<VecModel<ListItem>>,
    timers: [Timer; 3],
}

type Shared = Rc<RefCell<Demo>>;

impl Demo {
    fn list_page(&mut self, page: i32) -> Option<&mut dyn ListPage> {
        match page {
            CLEAN => Some(&mut self.clean),
            STORAGE => Some(&mut self.storage),
            TUNE_UP => Some(&mut self.tuneup),
            STARTUP => Some(&mut self.startup),
            ACTIVITY => Some(&mut self.activity),
            _ => None,
        }
    }

    fn tray_items(&self) -> Vec<TrayItem> {
        let mut items = self.clean.tray_items();
        items.extend(self.storage.tray_items());
        items
    }

    /// Draws the open list page again. Rows change in place, so the list
    /// keeps its scroll position.
    fn push_page(&mut self, window: &MainWindow) {
        let page = window.get_page();
        let model = self.rows.clone();
        let Some(list) = self.list_page(page) else {
            return;
        };
        let rows = list.rows();
        window.set_page_view(list.view(&rows));
        if window.get_page_search() != list.search() {
            window.set_page_search(list.search().into());
        }
        // The focus stays on its item, or goes to the first row when the
        // item is no longer shown.
        let at = list
            .focused()
            .and_then(|id| rows.iter().position(|row| row.id == id))
            .unwrap_or(0) as i32;
        sync(&model, rows);
        if window.get_page_cursor() != at {
            window.set_page_cursor(at);
            window.set_page_scroll(window.get_page_scroll().wrapping_add(1));
        }
        if page == STORAGE {
            self.push_map(window);
        }
    }

    fn push_map(&self, window: &MainWindow) {
        window.set_tiles(ModelRc::new(VecModel::from(self.storage.tiles())));
        let crumbs = self.storage.crumbs();
        let same = window.get_crumbs().iter().eq(crumbs.iter().cloned());
        if !same {
            window.set_crumbs(ModelRc::new(VecModel::from(crumbs)));
        }
    }

    /// Opens a page with its own rows, search and focus.
    fn open_page(&mut self, page: i32, window: &MainWindow) {
        self.rows = Rc::new(VecModel::default());
        window.set_page_rows(ModelRc::from(self.rows.clone()));
        window.set_details_note("".into());
        match page {
            HOME => self.push_home(window),
            APPS => {}
            _ => self.push_page(window),
        }
        window.set_page_scroll(window.get_page_scroll().wrapping_add(1));
    }

    fn push_home(&mut self, window: &MainWindow) {
        let seen = Overview {
            free: self.storage.free(),
            caches: self.clean.total(),
            unused_folders: self.apps.unused_folders(),
            startup: self.startup.starting(),
        };
        self.home.refresh(&seen, window);
    }

    /// The tray bar, Review and the sidebar's figures.
    fn push_tray(&self, window: &MainWindow) {
        let items = self.tray_items();
        let apps = self.apps.selected_count();
        let size: u64 = items.iter().map(|item| item.size).sum();
        window.set_tray_count_text((apps + items.len()).to_string().into());
        window.set_tray_size_text(format_size(self.apps.selected_size_bytes() + size).into());
        window.set_tray_breakdown_text(breakdown(apps, &items).into());
        window.set_tray_mode(apps + items.len() > 0);
        if apps + items.len() == 0 {
            window.set_tray_list_shown(false);
        }
        demo_review::push(&self.apps, &items, window);
        self.push_figures(window);
    }

    fn push_figures(&self, window: &MainWindow) {
        let installed = match self.apps.installed() {
            0 => String::new(),
            number => number.to_string(),
        };
        window.set_apps_figure(installed.into());
        let caches = self.clean.total();
        let figure = if caches > 0 {
            format_size(caches)
        } else {
            String::new()
        };
        window.set_clean_figure(figure.into());
    }

    fn untick(&mut self, id: i32, window: &MainWindow) {
        if let Ok(app) = usize::try_from(id) {
            self.apps.deselect(app);
            self.apps.refresh(window);
        } else if let Some(item) = self.tray_items().get((-1 - id) as usize) {
            self.origin(item.origin).untick(item.id);
        }
    }

    fn origin(&mut self, origin: Origin) -> &mut dyn ListPage {
        match origin {
            Origin::Clean => &mut self.clean,
            Origin::Storage => &mut self.storage,
        }
    }

    fn clear_ticks(&mut self, window: &MainWindow) {
        self.apps.on_clear(window);
        self.clean.clear_ticks();
        self.storage.clear_ticks();
    }

    fn start_run(&mut self, window: &MainWindow) {
        let items = self.tray_items();
        if self.run.start(&self.apps, &items) {
            self.run.push(window);
            // Run opens before Review closes, so the focus goes from one
            // to the other and not to the page underneath.
            window.set_run_shown(true);
            window.set_review_shown(false);
        }
    }

    fn finish_run(&mut self, window: &MainWindow) {
        self.run.finish();
        self.run.push_finished(window);
        window.set_finished_shown(true);
        window.set_run_shown(false);
    }

    fn step_run(&mut self, window: &MainWindow) {
        if window.get_run_shown() {
            let over = self.run.tick();
            self.run.push(window);
            if over {
                self.finish_run(window);
            }
        }
    }

    /// The user is done with Finished: take what went off the pages, save
    /// the run in Activity and empty the tray.
    fn close_finished(&mut self, record: upkeepme_core::demo_care::RunRecord, window: &MainWindow) {
        for source in self.run.removed() {
            match source {
                Source::App(index) => self.apps.removed(index),
                Source::Tray(origin, id) => self.origin(origin).removed(id),
            }
        }
        self.activity.add(record);
        self.clear_ticks(window);
        self.apps.on_details_closed();
        self.apps.refresh(window);
        self.push_page(window);
        self.push_tray(window);
        self.push_home(window);
        window.set_finished_shown(false);
    }

    fn page_list(&mut self, event: ListEvent, id: i32, window: &MainWindow) {
        let page = window.get_page();
        if let Some(list) = self.list_page(page) {
            list.list_event(event, id);
        }
        if page == ACTIVITY && event == ListEvent::Action && self.activity.leads_to_held_files(id) {
            window.set_clean_tab(2);
            self.clean.set_tab(2);
            window.set_page(CLEAN);
            return;
        }
        if page == CLEAN && event == ListEvent::SecondAction {
            self.ask_to_delete(window);
        }
        self.push_page(window);
        // Moving the focus changes nothing in the tray.
        if event != ListEvent::Moved {
            self.push_tray(window);
        }
    }

    fn ask_to_delete(&mut self, window: &MainWindow) {
        if let Some(question) = self.clean.installers().question() {
            window.set_confirm(question);
            window.set_confirm_shown(true);
        }
    }

    fn page_command(&mut self, command: PageCommand, window: &MainWindow) {
        let page = window.get_page();
        let tab = match page {
            CLEAN => window.get_clean_tab(),
            _ => window.get_storage_tab(),
        };
        let search = window.get_page_search();
        let Some(list) = self.list_page(page) else {
            return;
        };
        match command {
            PageCommand::Search => list.set_search(search.into()),
            PageCommand::Tab => {
                list.set_tab(tab);
                self.open_page(page, window);
                return;
            }
            command => list.command(command),
        }
        self.push_page(window);
        self.push_figures(window);
    }

    /// A suggestion on Home opens its page, already set up.
    fn follow(&mut self, lead: Lead, window: &MainWindow) {
        let page = match lead {
            Lead::Caches => {
                window.set_clean_tab(0);
                self.clean.set_tab(0);
                CLEAN
            }
            Lead::LargestFiles => {
                window.set_storage_tab(1);
                self.storage.set_tab(1);
                STORAGE
            }
            Lead::Startup => STARTUP,
            Lead::UnusedFolders => {
                window.set_filter_unused_folders(true);
                APPS
            }
        };
        window.set_page(page);
    }

    fn setting(&mut self, key: SettingKey, value: i32, window: &MainWindow) {
        self.settings.change(key, value);
        match key {
            SettingKey::Theme => {
                // The demo does not read the Windows theme, so "Same as
                // Windows" is light here.
                let dark = self.settings.theme == 2;
                window.set_dark_mode(dark);
                crate::apply_title_bar(window, dark);
            }
            SettingKey::RestorePoint => {
                window.set_review_restore_point(self.settings.restore_point);
            }
            _ => {}
        }
        self.settings.push(window);
    }
}

/// Changes the run list in place, so finished rows do not flicker.
pub fn sync_runs(window: &MainWindow, rows: Vec<RunItem>) {
    let model = window.get_run_items();
    if model.row_count() != rows.len() {
        window.set_run_items(ModelRc::new(VecModel::from(rows)));
        return;
    }
    for (at, row) in rows.into_iter().enumerate() {
        if model.row_data(at).as_ref() != Some(&row) {
            model.set_row_data(at, row);
        }
    }
}

/// Connects the demo to the window. Handlers hold weak references to the
/// window; the window's handlers keep the demo alive.
pub fn wire(window: &MainWindow, state: DemoState) {
    let demo: Shared = Rc::new(RefCell::new(Demo {
        apps: AppsController::new(state),
        clean: CleanPage::new(state),
        storage: StoragePage::new(state),
        tuneup: TuneUpPage::new(),
        startup: StartupPage::new(state),
        activity: ActivityPage::new(state),
        home: HomePage::new(state),
        settings: Settings::new(),
        run: RunController::default(),
        rows: Rc::new(VecModel::default()),
        timers: Default::default(),
    }));
    {
        let mut demo = demo.borrow_mut();
        demo.apps.refresh(window);
        demo.settings.push(window);
        demo.push_tray(window);
        demo.open_page(window.get_page(), window);
    }
    wire_apps(window, &demo);
    wire_pages(window, &demo);
    wire_run(window, &demo);
    start_timers(window, &demo);
}

/// `on!(window, demo, on_event, |demo, window, argument| ...)`
macro_rules! on {
    ($window:expr, $demo:expr, $event:ident, |$d:ident, $w:ident $(, $argument:ident)*| $body:expr) => {{
        let demo = $demo.clone();
        let weak = $window.as_weak();
        $window.$event(move |$($argument),*| {
            if let Some($w) = weak.upgrade() {
                let $w = &$w;
                let $d = &mut *demo.borrow_mut();
                $body;
            }
        });
    }};
}

fn wire_apps(window: &MainWindow, demo: &Shared) {
    on!(window, demo, on_rescan_requested, |d, w| {
        d.apps.on_rescan_requested(w);
        d.push_figures(w);
    });
    on!(window, demo, on_export_requested, |d, w| d
        .apps
        .on_export(w));
    on!(window, demo, on_filter_changed, |d, w| d
        .apps
        .on_filter_changed(w));
    on!(window, demo, on_search_changed, |d, w, _text| d
        .apps
        .on_search_changed(w));
    on!(window, demo, on_sort_requested, |d, w, key| d
        .apps
        .on_sort_requested(key, w));
    on!(window, demo, on_cursor_moved, |d, w, at| {
        w.set_details_note("".into());
        d.apps.on_cursor_moved(at, w);
    });
    on!(window, demo, on_details_requested, |d, w, at| d
        .apps
        .on_details_opened(at, w));
    on!(window, demo, on_details_closed, |d, _w| d
        .apps
        .on_details_closed());
    on!(window, demo, on_admin_required, |d, w| d.apps.on_admin(w));
    on!(window, demo, on_folder_requested, |_d, w, _at| {
        w.set_details_note("The demo does not open folders.".into());
    });
    on!(window, demo, on_toggle_requested, |d, w, at| {
        d.apps.on_toggle(at, w);
        d.push_tray(w);
    });
    on!(window, demo, on_range_requested, |d, w, to| {
        d.apps.on_range(to, w);
        d.push_tray(w);
    });
    on!(window, demo, on_select_all_requested, |d, w| {
        d.apps.on_select_all(w);
        d.push_tray(w);
    });
    on!(window, demo, on_invert_requested, |d, w| {
        d.apps.on_invert(w);
        d.push_tray(w);
    });
    on!(window, demo, on_clear_requested, |d, w| {
        d.apps.on_clear(w);
        d.push_tray(w);
    });
    on!(window, demo, on_lock_requested, |d, w, at| {
        d.apps.on_lock(at, w);
        d.push_tray(w);
    });
}

fn wire_pages(window: &MainWindow, demo: &Shared) {
    on!(window, demo, on_page_opened, |d, w, page| d
        .open_page(page, w));
    on!(window, demo, on_page_list, |d, w, event, id| d
        .page_list(event, id, w));
    on!(window, demo, on_page_command, |d, w, command| d
        .page_command(command, w));
    on!(window, demo, on_crumb_chosen, |d, w, id| {
        d.storage.open_folder(id);
        d.push_page(w);
    });
    on!(window, demo, on_map_resized, |d, w, width, height| {
        if d.storage.resized(width, height) {
            d.push_map(w);
        }
    });
    on!(window, demo, on_suggestion_chosen, |d, w, index| {
        if let Some(lead) = d.home.lead(index) {
            d.follow(lead, w);
        }
    });
    on!(window, demo, on_setting_changed, |d, w, key, value| d
        .setting(key, value, w));
    on!(window, demo, on_folder_added, |d, w, key, path| {
        d.settings.add_folder(key, &path);
        d.settings.push(w);
    });
    on!(window, demo, on_folder_removed, |d, w, key, index| {
        d.settings.remove_folder(key, index);
        d.settings.push(w);
    });
    on!(window, demo, on_confirmed, |d, w| {
        d.clean.installers().delete_confirmed();
        w.set_confirm_shown(false);
        d.push_page(w);
    });
}

fn wire_run(window: &MainWindow, demo: &Shared) {
    on!(window, demo, on_tray_cleared, |d, w| {
        d.clear_ticks(w);
        d.push_page(w);
        d.push_tray(w);
    });
    on!(window, demo, on_review_requested, |d, w| {
        if w.get_tray_mode() {
            d.push_tray(w);
            w.set_review_shown(true);
            w.set_tray_list_shown(false);
        }
    });
    on!(window, demo, on_remove_review_item, |d, w, id| {
        d.untick(id, w);
        d.push_page(w);
        d.push_tray(w);
    });
    on!(window, demo, on_review_run_requested, |d, w| d.start_run(w));
    on!(window, demo, on_run_command, |d, w, command, row| {
        let over = d.run.command(command, row);
        d.run.push(w);
        if over {
            d.finish_run(w);
        }
    });
    on!(window, demo, on_finished_command, |d, w, command, row| {
        match d.run.finished_command(command, row) {
            Some(record) => d.close_finished(record, w),
            None => d.run.push_finished(w),
        }
    });
}

fn start_timers(window: &MainWindow, demo: &Shared) {
    let every = |timer: &Timer, gap, step: fn(&mut Demo, &MainWindow)| {
        let weak = window.as_weak();
        let demo: Weak<RefCell<Demo>> = Rc::downgrade(demo);
        timer.start(TimerMode::Repeated, gap, move || {
            if let (Some(window), Some(demo)) = (weak.upgrade(), demo.upgrade()) {
                step(&mut demo.borrow_mut(), &window);
            }
        });
    };
    let demo = demo.borrow();
    every(&demo.timers[0], TICK, |demo, window| {
        let page = window.get_page();
        let mut redraw = false;
        for other in [CLEAN, STORAGE, TUNE_UP, STARTUP] {
            let changed = demo.list_page(other).is_some_and(|list| list.tick());
            redraw |= changed && other == page;
        }
        if redraw {
            demo.push_page(window);
            demo.push_figures(window);
        }
    });
    every(&demo.timers[1], RUN_TICK, Demo::step_run);
    every(&demo.timers[2], SECOND, |demo, window| {
        if window.get_page() == HOME {
            demo.home.tick(window);
        }
    });
}
