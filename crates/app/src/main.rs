use slint::ComponentHandle;

slint::include_modules!();

fn main() -> Result<(), slint::PlatformError> {
    let demo = std::env::args().any(|arg| arg == "--demo");
    let window = MainWindow::new()?;

    window.set_demo_mode(demo);
    window.set_tray_mode(false);

    // The theme follows Windows by default. In demo mode the flag
    // never touches the real system, so the palette is left light
    // and the viewer JSON drives dark/light screenshots instead.
    let dark = if demo {
        false
    } else {
        platform::windows_dark_mode().unwrap_or(false)
    };
    window.set_dark_mode(dark);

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
