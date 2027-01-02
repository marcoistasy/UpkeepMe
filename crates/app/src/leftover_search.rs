//! Searching for leftovers after a real run (step 5l,
//! with step 5m's ownership gate).
//!
//! The run thread notes each removed app before the run
//! (step 5d) and, after it, runs every search in steps
//! 5f to 5k through `find_leftovers` with the real
//! sources. The found list is then gated by step 5m:
//! folders are checked with `safety::check_leftover_folder`,
//! which judges Program Files folders through
//! `check_program_folder` and others through `check_path`
//! plus the complete inventory. A folder that fails stays
//! listed, untickable, with the reason. A search problem
//! or a cancelled run makes the list unreadable: unknown,
//! never empty.
//!
//! The search inputs are facts read from this PC: the
//! environment, Windows' own known folders and the current
//! user's SID. `user_assist_known_folders` stays empty:
//! the GUIDs in `USER_ASSIST_GUIDS` are legacy CSIDL
//! folder IDs, not the `FOLDERID_*` values Windows
//! exposes, and guessing their paths would be a guess.
//! Without them a UserAssist name keeps its GUID prefix
//! and does not match an install folder, so that search
//! simply lists nothing — never a false match.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use apps::engine::Cancel;
use apps::leftovers::folders::DriveFolderExclusions;
use apps::leftovers::shortcuts::ShortcutRoot;
use apps::leftovers::{
    AppSnapshot, LeftoverSearchInputs, RealExecutableFiles, cleanup_rules_for, find_leftovers,
    junk_search_roots, standard_searches,
};
use apps::{PlatformLeftoverFileSystem, PlatformRegistrySearchSource, PlatformShortcutSource};
use upkeepme_core::app::{App, KnownOrUnknown};
use upkeepme_core::leftovers::Leftover;

/// One leftover search run: the merged, ownership-gated
/// list, and whether the list could not be read completely.
pub type SearchResult = (Vec<Leftover>, bool);

/// Runs the step 5l searches for `targets` (the removed
/// apps, noted before the run) against `all` (every app
/// the scan found). The real implementation reads this
/// PC; tests substitute a canned one.
pub trait LeftoverSearchRun: Send + Sync {
    fn run(&self, targets: &[AppSnapshot], all: &[AppSnapshot]) -> SearchResult;
}

/// The real search, over the platform sources.
#[derive(Debug, Default)]
pub struct RealLeftoverSearch;

impl LeftoverSearchRun for RealLeftoverSearch {
    fn run(&self, targets: &[AppSnapshot], all: &[AppSnapshot]) -> SearchResult {
        let Some(built) = build_inputs() else {
            // Windows would not name its folders: the list
            // is unknown, not empty.
            return (Vec::new(), true);
        };
        let rules = cleanup_rules_for(targets, all, built.known_folders, built.own_folder);
        let searches = standard_searches(&built.inputs);
        let progress: apps::leftovers::ProgressSink = Arc::new(|_progress| {});
        let result = find_leftovers(
            &searches,
            targets,
            all,
            &rules,
            std::thread::available_parallelism()
                .map_or(1, |count| count.get())
                .clamp(1, 4),
            &Cancel::default(),
            &progress,
        );
        let unreadable = result.cancelled || !result.problems.is_empty();
        let mut leftovers = result.leftovers;
        apply_ownership(&mut leftovers, targets);
        (leftovers, unreadable)
    }
}

/// Everything `standard_searches` starts from, plus the
/// known-folder list `cleanup_rules_for` drops and the
/// UpkeepMe folder itself.
struct BuiltInputs {
    inputs: LeftoverSearchInputs,
    known_folders: Vec<String>,
    own_folder: Option<String>,
}

/// The real search inputs, or `None` when Windows' own
/// folder list cannot be read.
fn build_inputs() -> Option<BuiltInputs> {
    let env: apps::leftovers::manager_searches::EnvLookup = Arc::new(|name| {
        std::env::var(name)
            .ok()
            .filter(|value| !value.trim().is_empty())
    });
    let fs = Arc::new(PlatformLeftoverFileSystem) as Arc<dyn apps::LeftoverFileSystem>;
    let places = platform::known_places().ok()?;
    let programs = platform::programs_folder();
    let common_programs = platform::common_programs_folder();
    let drive_roots = junk_search_roots(
        &|name| env(name),
        fs.as_ref(),
        programs.as_deref(),
        common_programs.as_deref(),
        &[],
    );
    let downloads = platform::downloads_folder();
    let mut known_folders: Vec<String> = vec![places.windows.clone(), places.program_data.clone()];
    known_folders.extend(places.program_files.iter().cloned());
    for folder in [
        programs,
        common_programs,
        platform::desktop_folder(),
        platform::common_desktop_folder(),
        downloads.clone(),
    ]
    .into_iter()
    .flatten()
    {
        if !known_folders
            .iter()
            .any(|kept| kept.eq_ignore_ascii_case(&folder))
        {
            known_folders.push(folder);
        }
    }
    let windows = places.windows.clone();
    let prefetch_dir = Path::new(&windows)
        .join("Prefetch")
        .to_string_lossy()
        .into_owned();
    let wer_archives = wer_archives(&env);
    let shortcut_roots = shortcut_roots();
    let own_folder = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf))
        .filter(|folder| !folder.as_os_str().is_empty())
        .map(|folder| folder.to_string_lossy().into_owned());
    Some(BuiltInputs {
        inputs: LeftoverSearchInputs {
            fs,
            registry: Arc::new(PlatformRegistrySearchSource),
            shortcuts: Arc::new(PlatformShortcutSource),
            drive_roots,
            drive_exclusions: DriveFolderExclusions {
                windows_directory: Some(windows),
                downloads_directory: downloads,
                known_folders: known_folders.clone(),
            },
            program_files: places.program_files,
            windows_directory: Some(places.windows),
            prefetch_dir: Some(prefetch_dir),
            wer_archives,
            shortcut_roots,
            include_32_bit: true,
            current_user_sid: platform::current_user_sid().ok(),
            env_lookup: env,
            user_assist_known_folders: Vec::new(),
        },
        known_folders,
        own_folder,
    })
}

/// `Microsoft\Windows\WER\ReportArchive` and `ReportQueue`
/// under both the common and the current user's AppData
/// folders, as the WER search's documentation names.
fn wer_archives(env: &apps::leftovers::manager_searches::EnvLookup) -> Vec<String> {
    let mut archives = Vec::new();
    for base in [env("ProgramData"), env("APPDATA"), env("LOCALAPPDATA")]
        .into_iter()
        .flatten()
    {
        for kind in ["ReportArchive", "ReportQueue"] {
            archives.push(
                Path::new(&base)
                    .join("Microsoft")
                    .join("Windows")
                    .join("WER")
                    .join(kind)
                    .to_string_lossy()
                    .into_owned(),
            );
        }
    }
    archives
}

/// The Start Menu folders (recursive) and the Desktop
/// folders (top level only), as the shortcut search
/// documents.
fn shortcut_roots() -> Vec<ShortcutRoot> {
    let mut roots = Vec::new();
    for (folder, recursive) in [
        (platform::programs_folder(), true),
        (platform::common_programs_folder(), true),
        (platform::desktop_folder(), false),
        (platform::common_desktop_folder(), false),
    ] {
        if let Some(path) = folder {
            roots.push(ShortcutRoot { path, recursive });
        }
    }
    roots
}

/// A lightweight snapshot for an app that is not being
/// removed: name, publisher, install folder and identity
/// only. The searches use `all` apps only for similar-name
/// and still-used penalties, which need the name and the
/// install folder; the executable list stays unknown, so
/// the WER shared-name penalty does not apply to others.
pub fn light_snapshot(app: &App) -> AppSnapshot {
    AppSnapshot {
        app: app.clone(),
        registry_keys: app.registry_keys.clone(),
        package_names: app.package_names.clone(),
        install_folder: app.install_folder.clone(),
        uninstaller_path: KnownOrUnknown::unknown("not noted for a still-installed app"),
        executables: KnownOrUnknown::unknown("not noted for a still-installed app"),
    }
}

/// Apply step 5m to every folder in `leftovers`, using
/// each item's app uninstall key from `targets`. The check
/// reads the real inventory on every call. When the
/// removal context cannot be built, every folder is
/// untickable: ownership is unknown, never assumed.
fn apply_ownership(leftovers: &mut [Leftover], targets: &[AppSnapshot]) {
    let Some(context) = removal_context() else {
        for leftover in leftovers.iter_mut() {
            if leftover.kind == upkeepme_core::leftovers::LeftoverKind::Folder && leftover.tickable
            {
                leftover.mark_untickable("ownership could not be checked");
            }
        }
        return;
    };
    apply_ownership_with(leftovers, targets, |path, key| {
        safety::check_leftover_folder(&context, path, key).map_err(|err| err.to_string())
    });
}

/// The ownership pass with the folder check supplied, so
/// tests can refuse a folder without the real PC. A folder
/// that fails stays listed, untickable, with the reason;
/// other kinds are never checked.
fn apply_ownership_with<F>(leftovers: &mut [Leftover], targets: &[AppSnapshot], check: F)
where
    F: Fn(&str, Option<&platform::UninstallKey>) -> Result<(), String>,
{
    for leftover in leftovers.iter_mut() {
        if leftover.kind != upkeepme_core::leftovers::LeftoverKind::Folder {
            continue;
        }
        let key = uninstall_key_for(targets, &leftover.app_id);
        if let Err(reason) = check(&leftover.location, key.as_ref()) {
            leftover.mark_untickable(reason);
        }
    }
}

/// The uninstall key for `app_id`, preferring a
/// machine-wide key: a Program Files folder needs a key to
/// prove the entry gone, and a current-user key cannot
/// prove a machine-wide entry gone.
fn uninstall_key_for(targets: &[AppSnapshot], app_id: &str) -> Option<platform::UninstallKey> {
    let snapshot = targets.iter().find(|target| target.app.id == app_id)?;
    let keys: Vec<platform::UninstallKey> =
        snapshot.registry_keys.iter().map(convert_key).collect();
    keys.iter()
        .find(|key| key.hive == platform::RegistryHive::LocalMachine)
        .or_else(|| keys.first())
        .cloned()
}

/// One `RegistryKeyRef` as the platform's `UninstallKey`.
pub fn convert_key(key: &upkeepme_core::app::RegistryKeyRef) -> platform::UninstallKey {
    platform::UninstallKey {
        hive: match key.hive {
            upkeepme_core::app::RegistryHive::LocalMachine => platform::RegistryHive::LocalMachine,
            upkeepme_core::app::RegistryHive::CurrentUser => platform::RegistryHive::CurrentUser,
        },
        view: match key.view {
            upkeepme_core::app::RegistryView::View64 => platform::RegistryView::View64,
            upkeepme_core::app::RegistryView::View32 => platform::RegistryView::View32,
        },
        subkey: key.subkey.clone(),
    }
}

/// The uninstall keys for `targets`, by app ID: what
/// `FinishedLeftovers::from_leftovers_with_keys` carries.
pub fn uninstall_keys_for(
    targets: &[AppSnapshot],
) -> Vec<(String, Option<platform::UninstallKey>)> {
    targets
        .iter()
        .map(|target| {
            (
                target.app.id.clone(),
                uninstall_key_for(targets, &target.app.id),
            )
        })
        .collect()
}

/// A removal context for the real PC, from the user
/// exclusions beside the operation log when the file
/// exists. The same file the helper's leftover door uses.
fn removal_context() -> Option<safety::RemovalContext> {
    let profile = std::env::var_os("USERPROFILE").filter(|value| !value.is_empty())?;
    let exclusion_file = PathBuf::from(profile)
        .join(".config")
        .join("upkeepme")
        .join("exclusions.txt");
    safety::RemovalContext::from_real(&exclusion_file).ok()
}

/// The executable listing used to note removed apps
/// before a run (step 5d).
pub fn capture_targets(apps: &[App]) -> Vec<AppSnapshot> {
    apps::leftovers::capture_before_run(apps, Arc::new(RealExecutableFiles)).apps
}

#[cfg(test)]
mod tests {
    use super::*;
    use upkeepme_core::leftovers::LeftoverKind;

    #[test]
    fn a_folder_that_fails_ownership_stays_listed_untickable_with_the_reason() {
        let mut leftovers = vec![
            Leftover::new(
                LeftoverKind::Folder,
                r"C:\Apps\Acme\App",
                "app-1",
                Vec::<upkeepme_core::leftovers::ConfidenceReason>::new(),
            ),
            Leftover::new(
                LeftoverKind::Folder,
                r"C:\Apps\Owned\App",
                "app-1",
                Vec::<upkeepme_core::leftovers::ConfidenceReason>::new(),
            ),
            Leftover::new(
                LeftoverKind::RegistryKey,
                r"HKEY_CURRENT_USER\SOFTWARE\Acme",
                "app-1",
                Vec::<upkeepme_core::leftovers::ConfidenceReason>::new(),
            ),
        ];
        let checked = std::sync::Mutex::new(Vec::new());
        apply_ownership_with(&mut leftovers, &[], |path, _key| {
            checked.lock().expect("lock checked").push(path.to_owned());
            if path.contains("Owned") {
                Err("owned by another app".to_owned())
            } else {
                Ok(())
            }
        });
        assert_eq!(
            *checked.lock().expect("lock checked"),
            vec![
                r"C:\Apps\Acme\App".to_owned(),
                r"C:\Apps\Owned\App".to_owned()
            ],
            "only folders are ownership-checked"
        );
        assert!(leftovers[0].tickable);
        assert_eq!(leftovers[0].untickable_reason, None);
        assert!(!leftovers[1].tickable);
        assert_eq!(
            leftovers[1].untickable_reason.as_deref(),
            Some("owned by another app")
        );
        assert!(leftovers[2].tickable, "registry items are not folders");
    }
}
