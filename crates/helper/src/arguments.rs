//! How the app starts the helper.

/// `--pipe <name> --app <process ID>`, in that order and nothing
/// else.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Arguments {
    pub pipe: String,
    pub app: u32,
}

impl Arguments {
    pub fn read(given: impl Iterator<Item = String>) -> Option<Self> {
        let given: Vec<String> = given.collect();
        let [pipe_word, pipe, app_word, app] = given.as_slice() else {
            return None;
        };
        if pipe_word != "--pipe" || app_word != "--app" || !platform::is_pipe_name(pipe) {
            return None;
        }
        Some(Self {
            pipe: pipe.clone(),
            app: app.parse().ok().filter(|id| *id != 0)?,
        })
    }
}

/// Whether the program at the other end is the app beside this
/// helper. This stops mistakes, not an attacker: a program of the
/// same user could take the app over. What protects the PC is how
/// little the helper agrees to do.
pub fn is_our_app(app: &str, helper: &str) -> bool {
    helper.rsplit_once('\\').is_some_and(|(folder, _)| {
        app.to_lowercase() == format!(r"{folder}\upkeepme.exe").to_lowercase()
    })
}

/// Whether this helper is inside a folder only administrators can
/// change. In a release build it runs only from there, so that
/// nobody else can put a helper of their own beside the app. The
/// check is the one in `platform`, shared with the app, which
/// refuses to start the helper from anywhere else before
/// Windows' prompt appears.
#[cfg(not(debug_assertions))]
pub fn in_an_admin_folder(path: &str) -> bool {
    platform::in_program_files(path)
}

/// A build for testing may sit wherever the build put it.
#[cfg(debug_assertions)]
pub fn in_an_admin_folder(_path: &str) -> bool {
    true
}
