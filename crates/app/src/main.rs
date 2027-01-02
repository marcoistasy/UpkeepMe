mod allowed;
mod apps_model;
mod basket;
mod demo;
mod demo_activity;
mod demo_apps;
mod demo_clean;
mod demo_home;
mod demo_installers;
mod demo_review;
mod demo_run;
mod demo_settings;
mod demo_startup;
mod demo_state;
mod demo_storage;
mod demo_tuneup;
mod export;
#[cfg(test)]
#[allow(clippy::disallowed_methods)]
mod export_tests;
mod finished_leftovers;
#[cfg(test)]
mod keyboard_tests;
mod leftover_capture;
mod leftover_remove;
mod leftover_search;
mod outcome_words;
#[cfg(test)]
mod page_tests;
mod real_apps;
mod real_review;
#[cfg(test)]
mod real_review_tests;
mod real_run;
#[cfg(test)]
mod real_run_tests;
#[cfg(test)]
mod real_steady_tests;
#[cfg(test)]
mod real_tests;
mod records;
mod rows;
mod treemap;

use slint::ComponentHandle;

use demo_state::DemoState;

slint::include_modules!();

fn main() -> Result<(), slint::PlatformError> {
    let args: Vec<String> = std::env::args().collect();
    let demo = args.iter().any(|arg| arg == "--demo");
    let tried = match allowed::parse_try(&args, demo) {
        Ok(tried) => tried,
        Err(problem) => {
            eprintln!("{problem}");
            std::process::exit(2);
        }
    };
    let window = MainWindow::new()?;
    window.set_demo_mode(demo);
    window.set_window_title(allowed::window_title(&tried).into());

    // The theme follows Windows by default. The demo never reads the real
    // system, so it starts light; Settings switches it.
    let dark = !demo && platform::windows_dark_mode().unwrap_or(false);
    window.set_dark_mode(dark);

    if demo {
        let state = match DemoState::from_args(std::env::args()) {
            Ok(state) => state,
            Err(problem) => {
                eprintln!("{problem}");
                std::process::exit(2);
            }
        };
        demo::wire(&window, state);
    } else {
        // The Apps page scans this PC. Every other page says it
        // is not ready yet and shows no demo data.
        let real = real_apps::RealApps::start(&window, &tried);
        real.mark_pages_not_ready(&window);
        real_apps::wire(&window, real);
    }

    window.show()?;
    apply_title_bar(&window, dark);
    window.run()
}

/// Sets the native title bar dark with the theme. The handle only
/// becomes available after the window is shown, so this runs after
/// `show()`. A missing handle leaves the system title bar, which is
/// still usable.
fn apply_title_bar(window: &MainWindow, dark: bool) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    if let Ok(handle) = window.window().window_handle().window_handle()
        && let RawWindowHandle::Win32(win32) = handle.as_raw()
    {
        // raw-window-handle 0.6 stores the HWND as a NonZero<isize>;
        // HWND is an opaque pointer, so the address is the same.
        let hwnd = windows::Win32::Foundation::HWND(win32.hwnd.get() as *mut std::ffi::c_void);
        platform::set_title_bar_dark(hwnd, dark);
    }
}
