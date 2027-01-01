use apps::uninstall::result::Outcome;

#[test]
fn queue_end_text_says_why_each_kind_of_end_happened() {
    use crate::real_run::queue_end_text;
    use apps::uninstall::queue::QueueEnd;
    assert_eq!(queue_end_text(QueueEnd::Done), "");
    assert_eq!(queue_end_text(QueueEnd::Stopped), "You stopped the run.");
    assert_eq!(
        queue_end_text(QueueEnd::TookTooLong),
        "The run stopped, because an uninstaller is still running."
    );
    assert_eq!(
        queue_end_text(QueueEnd::HelperLost),
        "The run stopped, because the administrator helper closed. An uninstaller may still be running."
    );
}

#[test]
fn log_action_maps_removed_failed_and_the_rest() {
    use crate::real_run::log_action;
    assert_eq!(
        log_action(&Outcome::Removed {
            restart_needed: false
        }),
        safety::LogAction::Uninstalled
    );
    assert_eq!(
        log_action(&Outcome::RemovedWithAnother),
        safety::LogAction::Uninstalled
    );
    assert_eq!(
        log_action(&Outcome::Failed { code: 5 }),
        safety::LogAction::Failed
    );
    assert_eq!(
        log_action(&Outcome::StillInstalled),
        safety::LogAction::Failed
    );
    assert_eq!(log_action(&Outcome::Skipped), safety::LogAction::Skipped);
    assert_eq!(log_action(&Outcome::NotStarted), safety::LogAction::Skipped);
    assert_eq!(
        log_action(&Outcome::PromptDeclined),
        safety::LogAction::Skipped
    );
}

#[test]
fn this_pc_for_window_only_in_real_apps() {
    let needle = ["ThisPc::for", "_window"].concat();
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let allowed = dir.join("real_apps.rs");
    let mut checked = 0;
    for entry in walkdir(&dir) {
        checked += 1;
        if entry == allowed {
            continue;
        }
        let text = std::fs::read_to_string(&entry).expect("source file");
        assert!(
            !text.contains(&needle),
            "{} must not build a ThisPc for a window; only real_apps.rs may",
            entry.display()
        );
    }
    assert!(checked > 0);
    // The one place that may build it is `run_factory_for` in
    // real_apps.rs, reached from `RealApps::start` only when
    // Feature::Uninstall is on.
    let real = std::fs::read_to_string(&allowed).expect("real_apps");
    assert!(real.contains(&needle), "real_apps.rs builds the run PC");
    assert!(
        real.contains("fn run_factory_for"),
        "the choice is a small function"
    );
    let start = &real[real.find("pub fn start").expect("start")..];
    let start = &start[..start.find("\n    }").expect("start ends")];
    assert!(
        start.contains("with_engine_and_dialog_and_factories"),
        "start uses the two-factory constructor"
    );
    assert!(
        start.contains("run_factory_for(is_on(Feature::Uninstall"),
        "start passes a run factory only when uninstalling is on: {start}"
    );
}

fn walkdir(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut out = Vec::new();
    for entry in std::fs::read_dir(dir).expect("source folder") {
        let path = entry.expect("entry").path();
        if path.is_dir() {
            out.extend(walkdir(&path));
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            out.push(path);
        }
    }
    out
}
