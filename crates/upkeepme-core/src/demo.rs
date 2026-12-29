// Demo data for Phase 1 (demo mode only): 1,000 invented apps.
// Pure and deterministic: no Windows calls, no file access, no randomness.
// Names, publishers and sizes are invented; nothing here reads the real
// machine. The app crate turns this into the Slint model; the JSON file
// in docs/screens is generated from the same tables with a script, so
// the two never drift in count.

/// One demo app, before any Slint struct conversion.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DemoApp {
    pub name: String,
    pub publisher: String,
    pub version: String,
    pub size_bytes: u64,
    pub installed: String, // "14 Mar 2025" or "Unknown"
    pub tag: String,       // "Store", "Steam", "Not registered", "Update", "Locked" or ""
    pub source: String,    // "Registry", "Store", "Steam", "Scoop", "Chocolatey", "Folder"
    pub locked: bool,
    pub quiet: bool,
    pub system: bool,
    pub unused_folder: bool,
    pub running: bool,
    pub needs_admin: bool,
    pub icon_letter: String,
}

const BASE_APPS: &[(&str, &str, u64, &str, &str, &str, &str)] = &[
    // name, publisher, size in bytes, installed, tag, source, icon letter
    (
        "Starfall Tactics",
        "Nine Lanterns Games",
        21_400_000_000,
        "14 Mar 2025",
        "Steam",
        "Steam",
        "S",
    ),
    (
        "Cadence Studio 12",
        "Halden Audio",
        9_800_000_000,
        "2 Sep 2025",
        "",
        "Registry",
        "C",
    ),
    (
        "Lumen Photo Editor",
        "Brightwell Software",
        4_600_000_000,
        "19 Jan 2024",
        "",
        "Registry",
        "L",
    ),
    (
        "Northbridge Graphics Driver",
        "Northbridge Semiconductor",
        2_100_000_000,
        "8 Nov 2026",
        "Locked",
        "Registry",
        "N",
    ),
    (
        "Fieldnotes",
        "Papertrail Labs",
        1_900_000_000,
        "27 Jun 2026",
        "Store",
        "Store",
        "F",
    ),
    (
        "Orbit Meetings",
        "Orbit Communications",
        1_200_000_000,
        "5 Feb 2023",
        "",
        "Registry",
        "O",
    ),
    (
        "Quarry Database 16",
        "Quarry Project",
        964_000_000,
        "30 Oct 2025",
        "",
        "Registry",
        "Q",
    ),
    (
        "PrintHub Companion",
        "Marlow Printers",
        812_000_000,
        "11 Aug 2022",
        "",
        "Registry",
        "P",
    ),
    (
        "Tidewater VPN",
        "Tidewater Networks",
        604_000_000,
        "3 Dec 2026",
        "",
        "Registry",
        "T",
    ),
    (
        "Vectra Toolkit",
        "Unknown publisher",
        588_000_000,
        "Unknown",
        "Not registered",
        "Folder",
        "V",
    ),
    (
        "SwiftZip Pro",
        "Kestrel Utilities",
        236_000_000,
        "22 May 2024",
        "",
        "Scoop",
        "S",
    ),
    (
        "Harbor Mail",
        "Harbor Software",
        212_000_000,
        "16 Apr 2026",
        "",
        "Registry",
        "H",
    ),
    (
        "Marlow Ink Monitor",
        "Marlow Printers",
        148_000_000,
        "11 Aug 2022",
        "",
        "Registry",
        "M",
    ),
];

const PUBLISHERS: &[&str] = &[
    "Brightwell Software",
    "Harbor Software",
    "Marlow Printers",
    "Kestrel Utilities",
    "Orbit Communications",
    "Quarry Project",
    "Halden Audio",
    "Nine Lanterns Games",
    "Papertrail Labs",
    "Tidewater Networks",
    "Northbridge Semiconductor",
    "Fieldglass Systems",
    "Copperline Labs",
    "Juniper Works",
    "Alderbrook Digital",
    "Marlowe & Sons",
    "Sablebyte Software",
    "Redwood Computing",
    "Wrenfield Interactive",
    "Dunmore Software",
];

const WORDS: &[&str] = &[
    "Anchor",
    "Beacon",
    "Cinder",
    "Delta",
    "Ember",
    "Fable",
    "Granite",
    "Harbor",
    "Ivory",
    "Kestrel",
    "Lumen",
    "Marlow",
    "Noble",
    "Onyx",
    "Pine",
    "Quarry",
    "Ridge",
    "Sable",
    "Tidewater",
    "Umber",
    "Vireo",
    "Willow",
    "Yarrow",
    "Zephyr",
    "Aster",
    "Birch",
    "Cobalt",
    "Drift",
    "Elm",
    "Falcon",
    "Grove",
    "Heron",
    "Inlet",
    "Juniper",
    "Kindred",
    "Larch",
    "Meadow",
    "Nettle",
    "Orchid",
    "Plover",
    "Quill",
];

const SUFFIXES: &[&str] = &[
    "Notes", "Suite", "Viewer", "Backup", "Cleaner", "Editor", "Manager", "Player", "Studio",
    "Tracker", "Utility", "Sync", "Reader", "Launcher", "Monitor", "Bridge", "Vault", "Hub",
    "Link", "Press",
];

const MONTHS: &[&str] = &[
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// Deterministic 1,000-app demo list. The first entries are the reference
/// picture's apps, verbatim; the rest are generated from fixed tables so
/// the count, sort order and filter counts are stable across runs.
pub fn demo_apps() -> Vec<DemoApp> {
    let mut apps: Vec<DemoApp> = BASE_APPS
        .iter()
        .map(
            |&(name, publisher, size_bytes, installed, tag, source, letter)| DemoApp {
                name: name.to_string(),
                publisher: publisher.to_string(),
                version: "1.0.0".to_string(),
                size_bytes,
                installed: installed.to_string(),
                tag: tag.to_string(),
                source: source.to_string(),
                locked: tag == "Locked",
                quiet: tag != "Locked",
                system: false,
                unused_folder: source == "Folder",
                running: name == "Orbit Meetings",
                needs_admin: name == "PrintHub Companion",
                icon_letter: letter.to_string(),
            },
        )
        .collect();

    // Word/suffix combinations run out before 1,000 names, so a
    // repeated combination gets a number suffix.
    let mut seen: Vec<usize> = vec![0; WORDS.len() * SUFFIXES.len()];
    for index in 0..(1000 - BASE_APPS.len()) {
        let word = WORDS[index % WORDS.len()];
        let suffix = SUFFIXES[(index / WORDS.len()) % SUFFIXES.len()];
        let combo = index % (WORDS.len() * SUFFIXES.len());
        seen[combo] += 1;
        let mut name = format!("{word} {suffix}");
        if seen[combo] > 1 {
            name.push_str(&format!(" {}", seen[combo]));
        }
        let publisher = PUBLISHERS[(index * 7 + 3) % PUBLISHERS.len()].to_string();
        // Sizes spread from a few MB to just under the base apps, so the
        // largest-first default keeps the reference apps on top.
        let size_bytes = 3_000_000 + ((index * 11_359_733) % 1_900_000_000) as u64;
        let day = (index * 13 % 28) + 1;
        let month = MONTHS[(index * 5 + 1) % MONTHS.len()];
        let year = 2019 + (index * 11 % 8);
        let installed = format!("{day} {month} {year}");
        let source = match (index * 3) % 10 {
            0 => "Steam",
            1 => "Store",
            2 => "Scoop",
            3 => "Chocolatey",
            4 => "Folder",
            _ => "Registry",
        }
        .to_string();
        let locked = index % 97 == 0;
        let tag = if locked {
            "Locked".to_string()
        } else if source == "Store" {
            "Store".to_string()
        } else if source == "Steam" {
            "Steam".to_string()
        } else if source == "Folder" {
            "Not registered".to_string()
        } else if index % 9 == 0 {
            "Update".to_string()
        } else {
            String::new()
        };
        apps.push(DemoApp {
            name,
            publisher,
            version: format!("{}.{}", 1 + index % 9, index % 12),
            size_bytes,
            installed,
            tag,
            source: source.clone(),
            locked,
            quiet: !locked && index % 4 != 0,
            system: index % 23 == 0,
            unused_folder: source == "Folder",
            running: index % 71 == 0,
            needs_admin: index % 53 == 0,
            icon_letter: word.chars().next().unwrap_or('?').to_string(),
        });
    }
    apps
}

/// One tray item that is not an app: a file to recycle or a cache to
/// delete permanently, from Clean and Storage in a later step. The
/// Review sheet groups these by `kind`. Demo data only.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DemoReviewItem {
    pub name: String,
    pub detail: String,
    pub size_bytes: u64,
    /// 0 = Move to Recycle Bin, 1 = Delete permanently
    pub kind: i32,
    pub icon_letter: String,
}

/// The five non-app items from the Review reference picture
/// (`docs/reference-screens/2-review-light.png`). The demo tray
/// pre-selects these in addition to the six apps of step 4a, so the
/// Review sheet shows all three sections. Demo data only.
pub fn demo_review_extras() -> Vec<DemoReviewItem> {
    vec![
        DemoReviewItem {
            name: "field-recording-raw.wav".to_string(),
            detail: "Videos\\Projects".to_string(),
            size_bytes: 3_600_000_000,
            kind: 0,
            icon_letter: "f".to_string(),
        },
        DemoReviewItem {
            name: "old-laptop-backup.zip".to_string(),
            detail: "Downloads".to_string(),
            size_bytes: 2_200_000_000,
            kind: 0,
            icon_letter: "o".to_string(),
        },
        DemoReviewItem {
            name: "Temporary files".to_string(),
            detail: "Older than 7 days".to_string(),
            size_bytes: 1_900_000_000,
            kind: 1,
            icon_letter: "T".to_string(),
        },
        DemoReviewItem {
            name: "Browser caches".to_string(),
            detail: "2 browsers".to_string(),
            size_bytes: 1_400_000_000,
            kind: 1,
            icon_letter: "B".to_string(),
        },
        DemoReviewItem {
            name: "Package downloads".to_string(),
            detail: "3 developer tools".to_string(),
            size_bytes: 900_000_000,
            kind: 1,
            icon_letter: "P".to_string(),
        },
    ]
}

/// One item in the demo run plan, from section 8, Run: uninstalls
/// first, then the caches and files. `app` rows carry a lettered
/// icon square; file and folder rows carry a plain glyph. The run
/// state itself is derived from the row's position in the plan, so
/// the demo script can fail one row and stall one row without
/// extra data. Demo data only.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DemoRunItem {
    pub name: String,
    pub size_bytes: u64,
    pub icon_letter: String,
    pub app: bool,
}

/// The run plan behind the reference Run picture
/// (`docs/reference-screens/3-run-light.png`): the six apps from
/// the Review picture, then the three caches and two files. Order
/// is the run order from section 8: uninstalls, leftover search,
/// caches, files. Demo data only.
pub fn demo_run_plan() -> (Vec<DemoRunItem>, Vec<DemoRunItem>) {
    let apps = vec![
        DemoRunItem {
            name: "PrintHub Companion".to_string(),
            size_bytes: 812_000_000,
            icon_letter: "P".to_string(),
            app: true,
        },
        DemoRunItem {
            name: "Starfall Tactics".to_string(),
            size_bytes: 21_400_000_000,
            icon_letter: "S".to_string(),
            app: true,
        },
        DemoRunItem {
            name: "Lumen Photo Editor".to_string(),
            size_bytes: 4_600_000_000,
            icon_letter: "L".to_string(),
            app: true,
        },
        DemoRunItem {
            name: "Orbit Meetings".to_string(),
            size_bytes: 1_200_000_000,
            icon_letter: "O".to_string(),
            app: true,
        },
        DemoRunItem {
            name: "SwiftZip Pro".to_string(),
            size_bytes: 236_000_000,
            icon_letter: "S".to_string(),
            app: true,
        },
        DemoRunItem {
            name: "Marlow Ink Monitor".to_string(),
            size_bytes: 148_000_000,
            icon_letter: "M".to_string(),
            app: true,
        },
    ];
    // First letters stand in for folder and file icons, as the
    // Review extras do.
    let rest = vec![
        DemoRunItem {
            name: "Temporary files".to_string(),
            size_bytes: 1_900_000_000,
            icon_letter: "T".to_string(),
            app: false,
        },
        DemoRunItem {
            name: "Browser caches".to_string(),
            size_bytes: 1_400_000_000,
            icon_letter: "B".to_string(),
            app: false,
        },
        DemoRunItem {
            name: "Package downloads".to_string(),
            size_bytes: 900_000_000,
            icon_letter: "P".to_string(),
            app: false,
        },
        DemoRunItem {
            name: "field-recording-raw.wav".to_string(),
            size_bytes: 3_600_000_000,
            icon_letter: "f".to_string(),
            app: false,
        },
        DemoRunItem {
            name: "old-laptop-backup.zip".to_string(),
            size_bytes: 2_200_000_000,
            icon_letter: "o".to_string(),
            app: false,
        },
    ];
    (apps, rest)
}

/// One leftover found after the uninstalls, from section 8,
/// Finished: a path, the reason it was flagged, a confidence
/// rating and a size. `rating` is 0 Very good, 1 Good, 2
/// Questionable, 3 In use. Demo data only.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DemoLeftover {
    pub path: String,
    pub reason: String,
    /// "folder", "registry" or "file".
    pub kind: String,
    pub rating: i32,
    pub size_bytes: Option<u64>,
    pub selected: bool,
    pub locked: bool,
    /// Letter standing in for the folder or registry icon, as in
    /// the Review sheet.
    pub icon_letter: String,
}

/// The five leftovers from the Finished reference picture
/// (`docs/reference-screens/4-finished-light.png`). Demo data only.
pub fn demo_leftovers() -> Vec<DemoLeftover> {
    vec![
        DemoLeftover {
            path: r"C:\Program Files\PrintHub Companion".to_string(),
            reason: "Name matches exactly. No other app uses this folder.".to_string(),
            kind: "folder".to_string(),
            rating: 0,
            size_bytes: Some(64_000_000),
            selected: true,
            locked: false,
            icon_letter: "C".to_string(),
        },
        DemoLeftover {
            path: r"AppData\Roaming\Orbit Meetings".to_string(),
            reason: "Name matches exactly. No other app uses this folder.".to_string(),
            kind: "folder".to_string(),
            rating: 0,
            size_bytes: Some(212_000_000),
            selected: true,
            locked: false,
            icon_letter: "A".to_string(),
        },
        DemoLeftover {
            path: r"HKCU\Software\Kestrel Utilities\SwiftZip Pro".to_string(),
            reason: "Registry key. Name matches and sits under its publisher.".to_string(),
            kind: "registry".to_string(),
            rating: 1,
            size_bytes: None,
            selected: true,
            locked: false,
            icon_letter: "R".to_string(),
        },
        DemoLeftover {
            path: r"C:\ProgramData\Marlow Printers".to_string(),
            reason: "Matches the publisher, not the app itself.".to_string(),
            kind: "folder".to_string(),
            rating: 2,
            size_bytes: Some(18_000_000),
            selected: false,
            locked: false,
            icon_letter: "C".to_string(),
        },
        DemoLeftover {
            path: r"C:\Program Files\Kestrel Shared".to_string(),
            reason: "Still used by Kestrel Sync, so it stays.".to_string(),
            kind: "folder".to_string(),
            rating: 3,
            size_bytes: Some(41_000_000),
            selected: false,
            locked: true,
            icon_letter: "C".to_string(),
        },
    ]
}

/// Formats a byte count the way the Apps page shows it: "21.4 GB",
/// "964 MB", "148 MB", "3 MB". Demo data only.
pub fn format_size(bytes: u64) -> String {
    const GB: u64 = 1_000_000_000;
    const MB: u64 = 1_000_000;
    if bytes >= GB {
        format!("{:.1} GB", bytes as f64 / GB as f64)
    } else if bytes >= MB {
        format!("{} MB", bytes / MB)
    } else if bytes >= 1_000 {
        format!("{} KB", bytes / 1_000)
    } else {
        format!("{bytes} B")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn demo_apps_is_1000_and_starts_with_reference_apps() {
        let apps = demo_apps();
        assert_eq!(apps.len(), 1000);
        assert_eq!(apps[0].name, "Starfall Tactics");
        assert_eq!(apps[0].size_bytes, 21_400_000_000);
        assert_eq!(apps[3].name, "Northbridge Graphics Driver");
        assert!(apps[3].locked);
        assert_eq!(apps[9].tag, "Not registered");
    }

    #[test]
    fn demo_apps_are_deterministic() {
        assert_eq!(demo_apps(), demo_apps());
    }

    #[test]
    fn generated_names_are_unique() {
        let apps = demo_apps();
        let mut names: Vec<&str> = apps.iter().map(|app| app.name.as_str()).collect();
        names.sort_unstable();
        let mut duplicates: Vec<&str> = vec![];
        for pair in names.windows(2) {
            if pair[0] == pair[1] {
                duplicates.push(pair[0]);
            }
        }
        duplicates.sort_unstable();
        duplicates.dedup();
        assert!(duplicates.is_empty(), "duplicate names: {duplicates:?}");
        assert_eq!(apps.len(), 1000);
    }

    #[test]
    fn review_extras_match_the_reference_picture() {
        let extras = demo_review_extras();
        assert_eq!(extras.len(), 5);
        assert_eq!(extras[0].name, "field-recording-raw.wav");
        assert_eq!(extras[0].kind, 0);
        assert_eq!(extras[1].size_bytes, 2_200_000_000);
        assert_eq!(extras[2].name, "Temporary files");
        assert_eq!(extras[2].kind, 1);
        assert_eq!(extras[4].size_bytes, 900_000_000);
        let total: u64 = extras.iter().map(|item| item.size_bytes).sum();
        assert_eq!(format_size(total), "10.0 GB");
    }

    #[test]
    fn base_apps_carry_the_review_warnings() {
        let apps = demo_apps();
        assert!(apps[5].running);
        assert!(!apps[5].needs_admin);
        assert!(apps[7].needs_admin);
        assert_eq!(apps[7].publisher, apps[12].publisher);
        assert!(!apps[0].running);
    }

    #[test]
    fn run_plan_matches_the_run_reference_picture() {
        let (apps, rest) = demo_run_plan();
        assert_eq!(apps.len(), 6);
        assert_eq!(rest.len(), 5);
        assert_eq!(apps[0].name, "PrintHub Companion");
        assert_eq!(apps[2].name, "Lumen Photo Editor");
        assert_eq!(apps[3].name, "Orbit Meetings");
        assert!(apps.iter().all(|item| item.app));
        assert!(rest.iter().all(|item| !item.app));
        assert_eq!(rest[4].name, "old-laptop-backup.zip");
    }

    #[test]
    fn leftovers_match_the_finished_reference_picture() {
        let leftovers = demo_leftovers();
        assert_eq!(leftovers.len(), 5);
        assert_eq!(leftovers[0].rating, 0);
        assert!(leftovers[0].selected);
        assert_eq!(leftovers[2].kind, "registry");
        // Unknown sizes stay unknown, not zero.
        assert_eq!(leftovers[2].size_bytes, None);
        assert_eq!(leftovers[3].rating, 2);
        assert!(!leftovers[3].selected);
        assert_eq!(leftovers[4].rating, 3);
        assert!(leftovers[4].locked);
        assert_eq!(leftovers.iter().filter(|item| item.selected).count(), 3);
    }

    #[test]
    fn format_size_uses_the_page_units() {
        assert_eq!(format_size(21_400_000_000), "21.4 GB");
        assert_eq!(format_size(9_800_000_000), "9.8 GB");
        assert_eq!(format_size(964_000_000), "964 MB");
        assert_eq!(format_size(148_000_000), "148 MB");
        assert_eq!(format_size(3_000_000), "3 MB");
        assert_eq!(format_size(500), "500 B");
    }
}
