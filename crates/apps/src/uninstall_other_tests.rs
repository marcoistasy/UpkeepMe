//! Removing Store packages and turning off Windows features, on
//! the same pretend PC. Every package here is invented.

use std::time::Duration;

use upkeepme_core::app::{App, AppSource, KnownOrUnknown};

use crate::types::{StoreManifest, StorePackage};
use crate::uninstall::command::{Action, Files, How, Installer, NoLaunch, Style, plan_feature};
use crate::uninstall::one_app::{Approved, FeatureRead, NotApproved, PackageRead};
use crate::uninstall::queue::{QueueEnd, Request};
use crate::uninstall::real::feature_state;
use crate::uninstall::result::Outcome;
use crate::uninstall_command_tests::FakeFiles;
use crate::uninstall_helper_tests::helped;
use crate::uninstall_run_tests::{Act, MINUTE, NEVER, Pc, REMOVED, SECOND, act, stuck_notices};

const PLAYER: &str = "Acme.Player_1.2.3.0_x64__8wekyb3d8bbwe";
const PLAYER_NEW: &str = "Acme.Player_1.3.0.0_x64__8wekyb3d8bbwe";

fn package(full_name: &str) -> StorePackage {
    StorePackage {
        package_name: full_name.to_owned(),
        short_name: full_name.split('_').next().unwrap_or("").to_owned(),
        display_name: None,
        resolved_display_name: None,
        publisher: None,
        display_version: None,
        install_location: Some(format!(r"C:\Program Files\WindowsApps\{full_name}")),
        icon_source: None,
        uninstall_command: None,
        is_framework: false,
        is_resource_package: false,
        is_bundle: false,
        signature_system: false,
        status_unavailable: false,
        manifest: StoreManifest::Removable,
    }
}

fn add(pc: &Pc, package: StorePackage) {
    pc.packages.borrow_mut().insert(
        package.package_name.clone(),
        PackageRead::Present(Box::new(package)),
    );
}

/// A PC with the player on it, whose removal goes as `act` says.
fn store_pc(act: Act) -> Pc {
    let pc = Pc::with(&[]);
    add(&pc, package(PLAYER));
    pc.acts.borrow_mut().insert("store", Ok(act));
    pc
}

fn store_app(full_name: &str) -> App {
    App::from_package(full_name, KnownOrUnknown::known("Player".to_owned()))
}

fn review(pc: &Pc, app: &App) -> Result<Approved, NotApproved> {
    Approved::review(app, Style::Quiet, false, pc)
}

fn run_app(pc: &Pc, app: &App) -> Outcome {
    let approved = review(pc, app).expect("approved");
    pc.run_approved(&[approved]).0.remove(0)
}

#[test]
fn a_package_is_removed_by_its_exact_name() {
    let pc = store_pc(act(0, &[PLAYER]));
    let approved = review(&pc, &store_app(PLAYER)).expect("approved");
    assert_eq!(approved.action(), &Action::RemovePackage(PLAYER.to_owned()));
    assert_eq!(approved.how(), How::Quietly);
    assert!(!approved.needs_administrator());
    assert_eq!(pc.run_approved(&[approved]).0, [REMOVED]);
    assert_eq!(*pc.started.borrow(), [format!("remove {PLAYER}")]);
}

#[test]
fn a_package_that_is_still_there_was_not_removed() {
    let app = store_app(PLAYER);
    assert_eq!(
        run_app(&store_pc(act(0, &[])), &app),
        Outcome::StillInstalled
    );
    let in_use = 0x8007_3D02;
    assert_eq!(
        run_app(&store_pc(act(in_use, &[])), &app),
        Outcome::Failed { code: in_use }
    );
}

#[test]
fn an_updated_package_is_not_the_one_that_was_reviewed() {
    // One update before the run, and one while it runs.
    let pc = store_pc(act(0, &[PLAYER]));
    let approved = review(&pc, &store_app(PLAYER)).expect("approved");
    pc.packages.borrow_mut().clear();
    add(&pc, package(PLAYER_NEW));
    assert_eq!(
        pc.run_approved(&[approved]).0,
        [Outcome::ChangedSinceReview]
    );
    assert!(pc.started.borrow().is_empty());

    let pc = store_pc(act(0, &[PLAYER]));
    pc.click(Duration::from_millis(500), |pc| {
        add(pc, package(PLAYER_NEW));
    });
    assert_eq!(
        run_app(&pc, &store_app(PLAYER)),
        Outcome::StillInstalled,
        "the app is still on the PC"
    );
}

#[test]
fn the_same_app_for_another_processor_is_another_package() {
    let pc = store_pc(act(0, &[PLAYER]));
    add(&pc, package("Acme.Player_1.2.3.0_x86__8wekyb3d8bbwe"));
    add(&pc, package("Acme.Player2_1.2.3.0_x64__8wekyb3d8bbwe"));
    assert_eq!(run_app(&pc, &store_app(PLAYER)), REMOVED);
}

#[test]
fn a_package_is_refused_when_the_windows_folder_is_not_known() {
    // Without it, whether the package is a part of Windows is
    // not known, and unknown is not removable. The package below
    // is in the Windows folder, and is only refused because the
    // folder is known here; hiding the system folder must refuse
    // it too, and refuse an ordinary package as well.
    let in_windows = |hide_windows: bool| {
        let pc = Pc::with(&[]);
        let mut one = package(PLAYER);
        one.install_location = Some(r"C:\Windows\SystemApps\Acme".to_owned());
        add(&pc, one);
        if hide_windows {
            pc.windows_unknown();
        }
        review(&pc, &store_app(PLAYER))
    };
    assert!(matches!(
        in_windows(false),
        Err(NotApproved::NoLaunch(NoLaunch::Refused { .. }))
    ));
    assert!(matches!(
        in_windows(true),
        Err(NotApproved::NoLaunch(NoLaunch::Refused { .. }))
    ));
    // An ordinary package is allowed only while the folder is known.
    assert!(review(&store_pc(act(0, &[PLAYER])), &store_app(PLAYER)).is_ok());
    let pc = Pc::with(&[]);
    add(&pc, package(PLAYER));
    pc.windows_unknown();
    assert!(matches!(
        review(&pc, &store_app(PLAYER)),
        Err(NotApproved::NoLaunch(NoLaunch::Refused { .. }))
    ));
}

#[test]
fn a_package_that_must_stay_is_refused_even_if_the_list_offered_it() {
    let refuse = |change: fn(&mut StorePackage)| {
        let pc = Pc::with(&[]);
        let mut one = package(PLAYER);
        change(&mut one);
        add(&pc, one);
        matches!(
            review(&pc, &store_app(PLAYER)),
            Err(NotApproved::NoLaunch(NoLaunch::Refused { .. }))
        )
    };
    assert!(!refuse(|_| {}), "an ordinary one is allowed");
    type Change = fn(&mut StorePackage);
    let rules: [(&str, Change); 12] = [
        ("framework", |one| one.is_framework = true),
        ("resource", |one| one.is_resource_package = true),
        ("bundle", |one| one.is_bundle = true),
        ("system", |one| one.signature_system = true),
        ("unavailable", |one| one.status_unavailable = true),
        ("the Store", |one| {
            one.short_name = "microsoft.windowsstore".to_owned();
        }),
        ("App Installer", |one| {
            one.short_name = "Microsoft.DesktopAppInstaller".to_owned();
        }),
        ("Windows' own", |one| {
            one.short_name = "Microsoft.Windows.Search".to_owned();
        }),
        ("in the Windows folder", |one| {
            one.install_location = Some(r"C:\Windows\SystemApps\Acme".to_owned());
        }),
        ("no folder", |one| one.install_location = None),
        ("a desktop app's", |one| {
            one.manifest = StoreManifest::ExternalContent;
        }),
        ("cannot tell", |one| {
            one.manifest = StoreManifest::CannotTell
        }),
    ];
    for (name, change) in rules {
        assert!(refuse(change), "{name}");
    }
}

#[test]
fn a_package_that_became_a_desktop_apps_own_is_not_removed() {
    let pc = store_pc(act(0, &[PLAYER]));
    let approved = review(&pc, &store_app(PLAYER)).expect("approved");
    let mut now = package(PLAYER);
    now.manifest = StoreManifest::ExternalContent;
    add(&pc, now);
    let outcome = pc.run_approved(&[approved]).0.remove(0);
    assert!(matches!(outcome, Outcome::CannotStart(_)), "{outcome:?}");
    assert!(pc.started.borrow().is_empty());
}

#[test]
fn a_package_list_that_cannot_be_read_says_nothing_about_the_package() {
    let unreadable = || PackageRead::Unreadable("denied".to_owned());
    let pc = store_pc(act(0, &[]));
    let approved = review(&pc, &store_app(PLAYER)).expect("approved");
    let set = |pc: &Pc| {
        pc.packages
            .borrow_mut()
            .insert(PLAYER.to_owned(), unreadable());
    };
    set(&pc);
    assert!(matches!(
        review(&pc, &store_app(PLAYER)),
        Err(NotApproved::Unreadable(_))
    ));
    let outcome = pc.run_approved(&[approved]).0.remove(0);
    assert!(matches!(outcome, Outcome::Unreadable { .. }));
    assert!(pc.started.borrow().is_empty());
}

#[test]
fn a_package_removal_can_be_skipped_but_never_looks_stuck() {
    let mut slow = act(0, &[PLAYER]);
    (slow.ends, slow.busy) = (2 * MINUTE, false);
    slow.removes[0].1 = 2 * MINUTE;
    let pc = store_pc(slow.clone());
    let approved = review(&pc, &store_app(PLAYER)).expect("approved");
    assert!(approved.can_be_skipped() && !approved.can_be_ended());
    let (outcomes, _, events) = pc.run_approved(&[approved]);
    assert_eq!(outcomes, [REMOVED]);
    assert_eq!(stuck_notices(&events), [false; 0]);

    slow.ends = NEVER;
    let pc = store_pc(slow);
    pc.click(SECOND, |pc| pc.controls.ask(Request::Skip));
    assert_eq!(run_app(&pc, &store_app(PLAYER)), Outcome::Skipped);
}

#[test]
fn a_package_locked_for_good_cannot_be_unlocked() {
    let pc = store_pc(act(0, &[PLAYER]));
    let mut app = store_app(PLAYER);
    (app.protected, app.protected_never_unlock) = (true, true);
    assert_eq!(
        Approved::review(&app, Style::Quiet, true, &pc),
        Err(NotApproved::NeverUnlocks)
    );
}

// ---- Windows features ----

const DISM: &str = r"C:\Windows\System32\Dism.exe";

fn feature_app() -> App {
    App::from_source(
        AppSource::WindowsFeature,
        "WindowsFeature_Acme-Viewer.1",
        KnownOrUnknown::known("Acme Viewer".to_owned()),
    )
}

fn feature_pc(act: Act) -> Pc {
    let pc = Pc::with(&[]);
    *pc.feature.borrow_mut() = Some(FeatureRead::On);
    pc.acts.borrow_mut().insert("windows", Ok(act));
    pc
}

#[test]
fn a_feature_is_turned_off_by_name_and_keeps_its_files() {
    let pc = feature_pc(act(0, &["the feature"]));
    let approved = review(&pc, &feature_app()).expect("approved");
    assert_eq!(approved.installer(), Installer::Feature);
    assert!(approved.needs_administrator(), "only the helper may do it");
    assert!(!approved.can_be_skipped() && approved.can_be_ended());
    let (outcomes, started) = helped(
        &pc,
        || feature_pc(act(0, &["the feature"])),
        || pc.run_approved(&[approved]).0,
    );
    assert_eq!(outcomes, [REMOVED]);
    assert!(pc.started.borrow().is_empty(), "the app itself ran nothing");
    // `/remove` would delete its files from the PC.
    assert_eq!(
        started,
        [format!(
            "{DISM} /online /disable-feature /featurename:Acme-Viewer.1 /norestart /quiet"
        )]
    );
}

#[test]
fn a_feature_already_off_is_not_removed_again() {
    // The feature went off between Review and the run, so the
    // helper's own re-read must not start `Dism.exe` for it.
    let pc = feature_pc(act(0, &[]));
    let approved = review(&pc, &feature_app()).expect("approved");
    let (outcomes, started) = helped(
        &pc,
        || {
            let pc = feature_pc(act(0, &[]));
            *pc.feature.borrow_mut() = Some(FeatureRead::Off);
            pc
        },
        || pc.run_approved(&[approved]).0,
    );
    assert_eq!(outcomes, [Outcome::NoLongerRegistered]);
    assert!(started.is_empty(), "nothing was started");
    assert!(pc.started.borrow().is_empty(), "the app itself ran nothing");
}

#[test]
fn the_state_of_the_feature_decides_not_the_exit_code() {
    let end = |code, goes: &'static [&'static str]| {
        let pc = feature_pc(act(0, &[]));
        let build = move || feature_pc(act(code, goes));
        helped(&pc, build, || run_app(&pc, &feature_app())).0
    };
    assert_eq!(end(0, &[]), Outcome::StillInstalled);
    assert_eq!(end(3010, &[]), Outcome::RestartToFinish);
    assert_eq!(
        end(3010, &["the feature"]),
        Outcome::Removed {
            restart_needed: true
        }
    );
    assert_eq!(end(740, &[]), Outcome::NeedsAdministrator);
    assert_eq!(end(87, &[]), Outcome::Failed { code: 87 });
}

#[test]
fn a_feature_that_windows_does_not_list_is_not_off() {
    let feature = |name: &str, enabled| platform::WindowsFeatureRecord {
        feature_name: name.to_owned(),
        display_name: None,
        enabled,
    };
    let list = [feature("One", true), feature("Two", false)];
    assert_eq!(feature_state("one", &list), FeatureRead::On);
    assert_eq!(feature_state("Two", &list), FeatureRead::Off);
    for missing in ["Three", "On", ""] {
        let state = feature_state(missing, &list);
        assert!(matches!(state, FeatureRead::Unreadable(_)), "{missing}");
    }
}

#[test]
fn an_odd_feature_name_never_reaches_a_command() {
    let files = FakeFiles::with(&[DISM]);
    let plan = |name: &str| plan_feature(name, Style::Quiet, &files as &dyn Files);
    assert!(plan("Acme-Viewer_1.0").is_ok());
    for name in ["", "a b", "a\" /remove", "a/remove", "a:b", "é", "a\0"] {
        assert!(
            matches!(plan(name), Err(NoLaunch::Refused { .. })),
            "{name:?}"
        );
    }
    let own = plan_feature("Acme", Style::OwnWindow, &files).expect("a launch");
    assert!(!own.arguments.contains("/quiet") && own.arguments.contains("/norestart"));
    let without = plan_feature("Acme", Style::Quiet, &FakeFiles::with(&[]));
    assert!(matches!(without, Err(NoLaunch::ProgramMissing { .. })));
}

#[test]
fn kinds_that_cannot_be_removed_yet_say_so() {
    let pc = Pc::with(&[]);
    for source in [AppSource::Scoop, AppSource::Chocolatey] {
        let app = App::from_source(source, "Acme", KnownOrUnknown::known("Acme".to_owned()));
        assert_eq!(review(&pc, &app), Err(NotApproved::NotSupportedYet));
    }
    // A folder nobody registered is for `safety`, in Phase 5.
    let loose = App::from_source(
        AppSource::Unregistered,
        r"C:\Program Files\Acme",
        KnownOrUnknown::known("Acme".to_owned()),
    );
    assert_eq!(review(&pc, &loose), Err(NotApproved::NoEntry));
    let odd = store_app("Acme.*");
    assert_eq!(review(&pc, &odd), Err(NotApproved::NoEntry));
}

#[test]
fn different_kinds_run_in_one_queue() {
    let pc = store_pc(act(0, &[PLAYER]));
    *pc.feature.borrow_mut() = Some(FeatureRead::On);
    let approved = [
        review(&pc, &store_app(PLAYER)).expect("approved"),
        review(&pc, &feature_app()).expect("approved"),
    ];
    let build = || feature_pc(act(0, &["the feature"]));
    let (outcomes, end, _) = helped(&pc, build, || pc.run_approved(&approved)).0;
    assert_eq!((outcomes, end), (vec![REMOVED, REMOVED], QueueEnd::Done));
}
