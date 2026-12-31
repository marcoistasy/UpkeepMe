//! The Steam, Scoop, Chocolatey and Windows
//! Features scanners.

use crate::helpers::text;
use crate::{
    ChocolateyApp, ChocolateySource, ScanResult, ScoopApp, ScoopSource, SteamGame, SteamSource,
    WindowsFeature, WindowsFeatureSource,
};
use upkeepme_core::app::{App, AppSource, KnownOrUnknown, SizeSource, SizeValue, UninstallerType};

/// Scan Steam games through `source`: every game that
/// reads becomes an app with BCU's `Steam App <id>`
/// rating id, and the Steam client itself becomes one
/// more app. A failed install-folder read is one
/// problem; a library or manifest that cannot be read
/// is a problem while the rest still list. Steam not
/// installed is an empty result with no problem.
///
/// Port of `SteamFactory` and `SteamHelper` (BCU,
/// Apache-2.0), reading files instead of running the
/// helper. The client size is BCU's fixed 700 MiB
/// estimate, never a measurement of the folder that
/// contains the games.
pub fn scan_steam(source: &dyn SteamSource) -> ScanResult {
    let mut result = ScanResult::default();
    let listing = match source.listing() {
        Ok(listing) => listing,
        Err(problem) => {
            result.problems.push(problem);
            return result;
        }
    };
    result.problems.extend(listing.problems);
    for game in &listing.games {
        result
            .apps
            .push(app_from_steam_game(game, listing.root.as_deref()));
    }
    if let Some(root) = &listing.root {
        result.apps.push(steam_client_app(root));
    }
    result
}

/// Scan Scoop through `source`: Scoop itself first, then
/// every app it found. Not installed is an empty result
/// with no problem; a damaged manifest is a problem in
/// the listing while the other apps still list.
///
/// Port of `ScoopFactory` (BCU, Apache-2.0), reading
/// the files instead of running `scoop export` through
/// PowerShell. Uninstall commands keep BCU's shape
/// (`powershell.exe -NoProfile -ex unrestricted
/// "<user root>\shims\scoop.ps1" uninstall <name>`,
/// `--global` for global apps); Phase 4 decides how
/// they are launched.
pub fn scan_scoop(source: &dyn ScoopSource) -> ScanResult {
    let mut result = ScanResult::default();
    let listing = source.listing();
    result.problems.extend(listing.problems);
    if !listing.installed {
        return result;
    }
    if let Some(user_root) = &listing.user_root {
        result.apps.push(scoop_client_app(user_root));
    }
    for app in &listing.apps {
        result
            .apps
            .push(app_from_scoop_app(app, listing.user_root.as_deref()));
    }
    result
}

/// Scan Chocolatey through `source`: every package that
/// reads becomes an app with BCU's `Choco <id>` rating
/// id. Not installed is an empty result with no problem;
/// a damaged `.nuspec` is a problem while the other
/// packages still list. BCU runs `choco`; this reads
/// `.nuspec` files instead (see `docs/PARITY.md`).
pub fn scan_chocolatey(source: &dyn ChocolateySource) -> ScanResult {
    let mut result = ScanResult::default();
    let listing = source.listing();
    result.problems.extend(listing.problems);
    if !listing.installed {
        return result;
    }
    for package in &listing.apps {
        result.apps.push(app_from_chocolatey_package(
            package,
            listing.executable.as_deref(),
        ));
    }
    result
}

/// Scan Windows Features through `source`: enabled
/// features only, as BCU's `WindowsFeatureFactory`
/// does, with the Dism commands from `DismTools`.
/// A failed query is one problem, not an empty list.
/// The query itself is bounded by `platform`'s
/// 40-second limit on a worker thread.
pub fn scan_features(source: &dyn WindowsFeatureSource) -> ScanResult {
    let mut result = ScanResult::default();
    let features = match source.listing() {
        Ok(features) => features,
        Err(problem) => {
            result.problems.push(problem);
            return result;
        }
    };
    for feature in features.into_iter().filter(|feature| feature.installed) {
        result.apps.push(app_from_windows_feature(&feature));
    }
    result
}

fn app_from_windows_feature(feature: &WindowsFeature) -> App {
    let rating_id = format!("WindowsFeature_{}", feature.feature_name);
    let name = feature
        .display_name
        .as_deref()
        .filter(|display| !display.trim().is_empty())
        .map(|display| KnownOrUnknown::known(display.trim().to_owned()))
        .unwrap_or_else(|| KnownOrUnknown::known(feature.feature_name.trim().to_owned()));
    let mut app = App::from_source(AppSource::WindowsFeature, &rating_id, name);
    app.rating_id = Some(rating_id);
    app.uninstaller_type = UninstallerType::WindowsFeature;
    app.publisher = KnownOrUnknown::known("Microsoft Corporation".to_owned());
    // Port of `DismTools.GetDismUninstallString`:
    // `/quiet` goes after `/norestart` for the quiet
    // command only.
    app.uninstall_command = KnownOrUnknown::known(format!(
        "Dism.exe /norestart /online /disable-feature /featurename=\"{}\"",
        feature.feature_name
    ));
    app.quiet_command = KnownOrUnknown::known(format!(
        "Dism.exe /norestart /quiet /online /disable-feature /featurename=\"{}\"",
        feature.feature_name
    ));
    app
}

fn app_from_chocolatey_package(package: &ChocolateyApp, executable: Option<&str>) -> App {
    let rating_id = format!("Choco {}", package.id);
    let name = package
        .title
        .as_deref()
        .filter(|title| !title.trim().is_empty())
        .map(|title| KnownOrUnknown::known(title.trim().to_owned()))
        .unwrap_or_else(|| KnownOrUnknown::known(package.id.trim().to_owned()));
    let mut app = App::from_source(AppSource::Chocolatey, &rating_id, name);
    app.rating_id = Some(rating_id);
    app.uninstaller_type = UninstallerType::Chocolatey;
    app.publisher = text(package.authors.clone());
    app.version = text(package.version.clone());
    app.web_link = text(package.project_url.clone());
    app.install_folder = text(package.install_dir.clone());
    app.uninstall_command = match executable {
        Some(executable) => {
            KnownOrUnknown::known(format!("\"{executable}\" uninstall {} -y -r", package.id))
        }
        None => KnownOrUnknown::unknown("choco.exe location is unknown"),
    };
    app
}

fn scoop_uninstall_command(user_root: Option<&str>, name: &str, global: bool) -> Option<String> {
    let user_root = user_root?;
    let mut command = format!(
        "powershell.exe -NoProfile -ex unrestricted \"{user_root}\\shims\\scoop.ps1\" uninstall {name}"
    );
    if global {
        command.push_str(" --global");
    }
    Some(command)
}

fn scoop_client_app(user_root: &str) -> App {
    let mut app = App::from_source(
        AppSource::Scoop,
        "Scoop",
        KnownOrUnknown::known("Scoop".to_owned()),
    );
    app.rating_id = Some("Scoop".to_owned());
    app.uninstaller_type = UninstallerType::PowerShell;
    app.install_folder = KnownOrUnknown::known(user_root.to_owned());
    app.uninstall_command = text(scoop_uninstall_command(Some(user_root), "scoop", false));
    app.web_link = KnownOrUnknown::known("https://github.com/ScoopInstaller/Scoop".to_owned());
    app
}

fn app_from_scoop_app(record: &ScoopApp, user_root: Option<&str>) -> App {
    let rating_id = format!("Scoop {}", record.name);
    let mut app = App::from_source(
        AppSource::Scoop,
        &rating_id,
        KnownOrUnknown::known(record.name.trim().to_owned()),
    );
    app.rating_id = Some(rating_id);
    app.uninstaller_type = UninstallerType::PowerShell;
    app.version = text(record.version.clone());
    app.web_link = text(record.homepage.clone());
    app.install_folder = text(record.install_dir.clone());
    app.uninstall_command = text(scoop_uninstall_command(
        user_root,
        &record.name,
        record.global,
    ));
    app
}

fn app_from_steam_game(game: &SteamGame, root: Option<&str>) -> App {
    let rating_id = format!("Steam App {}", game.app_id);
    let name = game
        .name
        .as_deref()
        .filter(|name| !name.trim().is_empty())
        .map(|name| KnownOrUnknown::known(name.trim().to_owned()))
        .unwrap_or_else(|| KnownOrUnknown::unknown("appmanifest has no name"));
    let mut app = App::from_source(AppSource::Steam, &rating_id, name);
    app.rating_id = Some(rating_id);
    app.uninstaller_type = UninstallerType::Steam;
    app.install_folder = text(game.install_dir.clone());
    app.size = match game.size_on_disk {
        Some(bytes) => KnownOrUnknown::known(SizeValue {
            bytes,
            source: SizeSource::Estimated,
        }),
        None => KnownOrUnknown::unknown("SizeOnDisk could not be read"),
    };
    if let Some(root) = root {
        app.uninstall_command = KnownOrUnknown::known(format!(
            "\"{root}\\Steam.exe\" steam://uninstall/{}",
            game.app_id
        ));
    }
    app
}

/// BCU's Steam client entry: the install folder, its
/// `uninstall.exe`, `Valve Corporation`, the fixed
/// 700 MiB estimate and the `Steam` rating id.
fn steam_client_app(root: &str) -> App {
    let mut app = App::from_source(
        AppSource::Steam,
        "Steam",
        KnownOrUnknown::known("Steam".to_owned()),
    );
    app.rating_id = Some("Steam".to_owned());
    app.publisher = KnownOrUnknown::known("Valve Corporation".to_owned());
    app.size = KnownOrUnknown::known(SizeValue {
        bytes: 700 * 1024 * 1024,
        source: SizeSource::Estimated,
    });
    app.install_folder = KnownOrUnknown::known(root.to_owned());
    app.uninstall_command = KnownOrUnknown::known(format!("{root}\\uninstall.exe"));
    app.icon_source = KnownOrUnknown::known(format!("{root}\\Steam.exe"));
    app.web_link = KnownOrUnknown::known("http://steampowered.com/".to_owned());
    app.uninstaller_type = UninstallerType::Nsis;
    app
}
