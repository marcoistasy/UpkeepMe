//! Demo data for the Clean page (demo mode only). Names, folders and
//! sizes are invented; nothing here reads the real machine.

/// The six groups on the Caches tab, in display order.
pub const CACHE_GROUPS: [&str; 6] = [
    "Windows",
    "Browsers",
    "Apps",
    "Developer",
    "Games",
    "System",
];

#[derive(Clone, Debug)]
pub struct DemoCache {
    pub group: usize,
    pub name: &'static str,
    pub detail: &'static str,
    /// What the user pays for cleaning this. Items with a cost are
    /// never ticked along with their group.
    pub cost: &'static str,
    /// Whether the app makes these again by itself.
    pub rebuilds: bool,
    /// The app to close first, when it is open.
    pub running: Option<&'static str>,
    pub needs_admin: bool,
    pub paths: &'static [(&'static str, u64)],
}

impl DemoCache {
    pub fn size(&self) -> u64 {
        self.paths.iter().map(|(_, size)| size).sum()
    }
}

const PLAIN: DemoCache = DemoCache {
    group: 0,
    name: "",
    detail: "",
    cost: "",
    rebuilds: true,
    running: None,
    needs_admin: false,
    paths: &[],
};

pub fn demo_caches() -> Vec<DemoCache> {
    vec![
        DemoCache {
            name: "Temporary files",
            detail: "Older than 7 days",
            paths: &[
                (r"AppData\Local\Temp", 1_640_000_000),
                (r"C:\Temp", 260_000_000),
            ],
            ..PLAIN
        },
        DemoCache {
            name: "Crash reports",
            detail: "Older than 7 days",
            paths: &[
                (r"AppData\Local\CrashDumps", 118_000_000),
                (r"AppData\Local\Microsoft\Windows\WER", 22_000_000),
            ],
            ..PLAIN
        },
        DemoCache {
            group: 1,
            name: "Browser caches",
            detail: "2 browsers",
            paths: &[
                (r"Edge\User Data\Default\Cache", 860_000_000),
                (r"Firefox\Profiles\main\cache2", 540_000_000),
            ],
            ..PLAIN
        },
        DemoCache {
            group: 1,
            name: "Chrome cache",
            detail: "1 profile",
            running: Some("Chrome"),
            paths: &[(r"Chrome\User Data\Default\Cache", 460_000_000)],
            ..PLAIN
        },
        DemoCache {
            group: 2,
            name: "Harbor Mail",
            detail: "Message previews",
            paths: &[(r"AppData\Local\Harbor Mail\Cache", 212_000_000)],
            ..PLAIN
        },
        DemoCache {
            group: 2,
            name: "Fieldnotes",
            detail: "Page previews",
            paths: &[(r"AppData\Local\Fieldnotes\Cache", 88_000_000)],
            ..PLAIN
        },
        DemoCache {
            group: 3,
            name: "Package downloads",
            detail: "3 developer tools",
            paths: &[
                (r"AppData\Local\npm-cache", 520_000_000),
                (r"AppData\Local\pip\cache", 230_000_000),
                (r".cargo\registry\cache", 150_000_000),
            ],
            ..PLAIN
        },
        DemoCache {
            group: 4,
            name: "GPU shader caches",
            detail: "2 folders",
            cost: "Games will rebuild these, so the next launch may be slow",
            paths: &[
                (r"AppData\Local\Northbridge\ShaderCache", 300_000_000),
                (r"AppData\Local\D3DSCache", 120_000_000),
            ],
            ..PLAIN
        },
        DemoCache {
            group: 4,
            name: "Game recordings",
            detail: "Starfall Tactics",
            cost: "These are your own clips. Once deleted, they cannot be put back",
            rebuilds: false,
            paths: &[(r"Starfall Tactics\Recordings", 380_000_000)],
            ..PLAIN
        },
        DemoCache {
            group: 5,
            name: "Windows Update downloads",
            detail: "Already installed",
            needs_admin: true,
            paths: &[(r"C:\Windows\SoftwareDistribution\Download", 220_000_000)],
            ..PLAIN
        },
        DemoCache {
            group: 5,
            name: "Old system logs",
            detail: "Older than 30 days",
            needs_admin: true,
            paths: &[(r"C:\Windows\Logs\CBS", 80_000_000)],
            ..PLAIN
        },
    ]
}

/// A build folder on the Projects tab.
#[derive(Clone, Debug)]
pub struct DemoProject {
    pub name: &'static str,
    pub project: &'static str,
    pub makes: &'static str,
    pub changed: &'static str,
    pub size: u64,
}

const fn project(
    name: &'static str,
    project: &'static str,
    makes: &'static str,
    changed: &'static str,
    size: u64,
) -> DemoProject {
    DemoProject {
        name,
        project,
        makes,
        changed,
        size,
    }
}

pub fn demo_projects() -> Vec<DemoProject> {
    vec![
        project(
            "target",
            r"C:\Code\tide-tables",
            "Rust build",
            "4 Mar 2026",
            4_300_000_000,
        ),
        project(
            "node_modules",
            r"C:\Code\harbor-site",
            "JavaScript packages",
            "19 Jun 2026",
            1_200_000_000,
        ),
        project(
            ".venv",
            r"C:\Code\survey-tools",
            "Python environment",
            "2 Nov 2025",
            870_000_000,
        ),
        project(
            "node_modules",
            r"C:\Code\recipe-box",
            "JavaScript packages",
            "30 Aug 2025",
            640_000_000,
        ),
        project(
            "bin and obj",
            r"C:\Code\label-printer",
            "C# build",
            "11 Dec 2025",
            96_000_000,
        ),
    ]
}

/// An `.msi` file in Downloads, 14 days old or more.
#[derive(Clone, Debug)]
pub struct DemoDownload {
    pub name: &'static str,
    pub detail: &'static str,
    pub date: &'static str,
    pub size: u64,
}

pub fn demo_downloads() -> Vec<DemoDownload> {
    let download = |name, detail, date, size| DemoDownload {
        name,
        detail,
        date,
        size,
    };
    vec![
        download(
            "cadence-studio-12-setup.msi",
            "Cadence Studio 12",
            "2 Sep 2025",
            684_000_000,
        ),
        download(
            "quarry-16.2-x64.msi",
            "Quarry Database 16",
            "30 Oct 2025",
            312_000_000,
        ),
        download(
            "tidewater-vpn-5.msi",
            "Tidewater VPN",
            "3 Dec 2026",
            74_000_000,
        ),
    ]
}

/// A file in the Windows Installer folder, as section 11 of docs/PLAN.md
/// describes it. `note` says why it looks unused, or why it is kept.
#[derive(Clone, Debug)]
pub struct DemoInstallerFile {
    pub name: &'static str,
    pub app: &'static str,
    pub publisher: &'static str,
    pub date: &'static str,
    pub size: u64,
    pub note: &'static str,
}

const fn installer(
    name: &'static str,
    app: &'static str,
    publisher: &'static str,
    date: &'static str,
    size: u64,
    note: &'static str,
) -> DemoInstallerFile {
    DemoInstallerFile {
        name,
        app,
        publisher,
        date,
        size,
        note,
    }
}

/// Files that passed every check.
pub fn demo_unused_installers() -> Vec<DemoInstallerFile> {
    vec![
        installer(
            "4f1a2c.msi",
            "Orbit Meetings 4.1",
            "Orbit Communications",
            "12 Jan 2024",
            386_000_000,
            "No longer installed for anyone on this PC",
        ),
        installer(
            "91be07.msp",
            "Quarry Database 14",
            "Quarry Project",
            "6 May 2023",
            241_000_000,
            "Updates an app that is no longer installed",
        ),
        installer(
            "c30d5e.msi",
            "SwiftZip 3",
            "Kestrel Utilities",
            "22 Feb 2022",
            58_000_000,
            "No longer installed for anyone on this PC",
        ),
    ]
}

/// Files that are not in Windows' list but failed another check.
pub fn demo_kept_installers() -> Vec<DemoInstallerFile> {
    vec![
        installer(
            "2207fa.msi",
            "Tidewater VPN 5",
            "Tidewater Networks",
            "15 Dec 2026",
            74_000_000,
            "Less than 30 days old",
        ),
        installer(
            "7ab410.msp",
            "Adobe Acrobat",
            "Adobe",
            "9 Aug 2025",
            512_000_000,
            "Acrobat files are always kept",
        ),
        installer(
            "e88c13.msi",
            "Unknown app",
            "Unknown publisher",
            "1 Mar 2024",
            33_000_000,
            "Could not be read",
        ),
    ]
}

/// Files already in the holding folder. `date` is when they were moved.
pub fn demo_held_installers() -> Vec<DemoInstallerFile> {
    vec![installer(
        "0d9e66.msi",
        "PrintHub Companion 2",
        "Marlow Printers",
        "21 Nov 2026",
        129_000_000,
        "",
    )]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn caches_add_up_to_the_sidebar_figure_in_the_pictures() {
        let total: u64 = demo_caches().iter().map(DemoCache::size).sum();
        assert_eq!(crate::demo::format_size(total), "6.2 GB");
    }

    #[test]
    fn every_group_has_something_in_it() {
        let caches = demo_caches();
        for group in 0..CACHE_GROUPS.len() {
            assert!(caches.iter().any(|cache| cache.group == group));
        }
    }
}
