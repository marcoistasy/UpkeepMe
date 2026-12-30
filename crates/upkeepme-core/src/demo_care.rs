//! Demo data for Home, Tune-up, Startup and Activity (demo mode only).
//! Everything is invented; nothing here reads the real machine.

/// A Tune-up task, after the list in PLAN.md section 4.
#[derive(Clone, Debug)]
pub struct DemoTask {
    pub name: &'static str,
    pub does: &'static str,
    pub takes: &'static str,
    pub last_ran: &'static str,
    pub needs_admin: bool,
    /// False for checks that only read.
    pub changes: bool,
    /// Slow tasks run only when ticked by hand.
    pub slow: bool,
    pub result: &'static str,
}

const TASK: DemoTask = DemoTask {
    name: "",
    does: "",
    takes: "",
    last_ran: "Never",
    needs_admin: false,
    changes: false,
    slow: false,
    result: "",
};

pub fn demo_tasks() -> Vec<DemoTask> {
    vec![
        DemoTask {
            name: "Check disk health",
            does: "Asks each drive whether it expects to fail.",
            takes: "A few seconds",
            last_ran: "16 Dec 2026",
            needs_admin: true,
            result: "Both drives report no problems",
            ..TASK
        },
        DemoTask {
            name: "Check the Windows image",
            does: "Reads whether Windows is marked damaged.",
            takes: "A few seconds",
            last_ran: "16 Dec 2026",
            needs_admin: true,
            result: "No damage recorded",
            ..TASK
        },
        DemoTask {
            name: "Check for Windows updates",
            does: "Looks for updates. It does not install them.",
            takes: "About 1 minute",
            last_ran: "22 Dec 2026",
            result: "2 updates are waiting in Windows Update",
            ..TASK
        },
        DemoTask {
            name: "Optimise drives",
            does: "Trims SSDs and defragments hard drives.",
            takes: "About 5 minutes",
            last_ran: "3 Nov 2026",
            needs_admin: true,
            changes: true,
            result: "Drive C: was trimmed",
            ..TASK
        },
        DemoTask {
            name: "Clear the DNS cache",
            does: "Helps when a site moved and your PC still looks in the old place.",
            takes: "A few seconds",
            changes: true,
            result: "The DNS cache is empty",
            ..TASK
        },
        DemoTask {
            name: "Clear the ARP cache",
            does: "Helps when a network device is unreachable.",
            takes: "A few seconds",
            needs_admin: true,
            changes: true,
            result: "The ARP cache is empty",
            ..TASK
        },
        DemoTask {
            name: "Check and repair system files",
            does: "Finds and replaces damaged Windows files.",
            takes: "15 to 30 minutes",
            last_ran: "9 Jun 2026",
            needs_admin: true,
            changes: true,
            slow: true,
            result: "Every file was intact",
        },
    ]
}

#[derive(Clone, Debug)]
pub struct DemoStartupItem {
    pub name: &'static str,
    pub publisher: &'static str,
    pub source: &'static str,
    pub on: bool,
}

pub fn demo_startup_items() -> Vec<DemoStartupItem> {
    let item = |name, publisher, source, on| DemoStartupItem {
        name,
        publisher,
        source,
        on,
    };
    vec![
        item("Orbit Meetings", "Orbit Communications", "Registry", true),
        item("Tidewater VPN", "Tidewater Networks", "Service", true),
        item("Harbor Mail", "Harbor Software", "Startup folder", true),
        item(
            "PrintHub Companion",
            "Marlow Printers",
            "Scheduled task",
            true,
        ),
        item("Marlow Ink Monitor", "Marlow Printers", "Registry", true),
        item("Kestrel Sync", "Kestrel Utilities", "Registry", false),
        item(
            "Cadence Studio updater",
            "Halden Audio",
            "Scheduled task",
            true,
        ),
        item(
            "Quarry Database 16",
            "Quarry Project",
            "Service, all users",
            true,
        ),
        item(
            "Starfall launcher",
            "Nine Lanterns Games",
            "Registry",
            false,
        ),
        item("Vectra helper", "Unknown publisher", "Startup folder", true),
    ]
}

/// How one item in a finished run turned out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Uninstalled,
    Deleted,
    InRecycleBin,
    InHoldingFolder,
    /// A registry key: removed after a backup was saved.
    BackedUp,
    Skipped,
    Failed,
}

#[derive(Clone, Debug)]
pub struct RunRecordItem {
    pub name: String,
    pub detail: String,
    pub outcome: Outcome,
    pub size: Option<u64>,
}

#[derive(Clone, Debug)]
pub struct RunRecord {
    pub day: String,
    pub time: String,
    pub title: String,
    pub items: Vec<RunRecordItem>,
}

impl RunRecord {
    /// Space that is really free now. What sits in the Recycle Bin or
    /// the holding folder does not count.
    pub fn freed(&self) -> u64 {
        self.items
            .iter()
            .filter(|item| matches!(item.outcome, Outcome::Uninstalled | Outcome::Deleted))
            .filter_map(|item| item.size)
            .sum()
    }
}

pub fn demo_runs() -> Vec<RunRecord> {
    let item = |name: &str, detail: &str, outcome, size| RunRecordItem {
        name: name.to_string(),
        detail: detail.to_string(),
        outcome,
        size,
    };
    let run = |day: &str, time: &str, title: &str, items| RunRecord {
        day: day.to_string(),
        time: time.to_string(),
        title: title.to_string(),
        items,
    };
    vec![
        run(
            "Monday 21 December",
            "18:42",
            "Uninstalled 2 apps and removed 3 items",
            vec![
                item(
                    "Meadow Launcher",
                    "",
                    Outcome::Uninstalled,
                    Some(1_340_000_000),
                ),
                item(
                    "Kindred Player",
                    "",
                    Outcome::Uninstalled,
                    Some(286_000_000),
                ),
                item(
                    r"AppData\Roaming\Kindred Player",
                    "Leftover folder",
                    Outcome::InRecycleBin,
                    Some(74_000_000),
                ),
                item(
                    r"HKCU\Software\Kindred Player",
                    "Leftover registry key",
                    Outcome::BackedUp,
                    None,
                ),
                item(
                    "Temporary files",
                    "Older than 7 days",
                    Outcome::Deleted,
                    Some(910_000_000),
                ),
            ],
        ),
        run(
            "Monday 21 December",
            "09:15",
            "Removed 2 files",
            vec![
                item(
                    "conference-2024.mov",
                    r"Videos\Projects",
                    Outcome::InRecycleBin,
                    Some(5_100_000_000),
                ),
                item(
                    "drafts-old.zip",
                    "Open in another app",
                    Outcome::Skipped,
                    Some(420_000_000),
                ),
            ],
        ),
        run(
            "Saturday 5 December",
            "21:03",
            "Uninstalled 1 app",
            vec![
                item("Birch Notes", "", Outcome::Uninstalled, Some(164_000_000)),
                item(
                    "Falcon Backup",
                    "Its uninstaller closed with error 5: access denied",
                    Outcome::Failed,
                    Some(730_000_000),
                ),
            ],
        ),
        run(
            "Sunday 22 November",
            "14:27",
            "Cleaned 2 caches",
            vec![
                item(
                    "Browser caches",
                    "2 browsers",
                    Outcome::Deleted,
                    Some(1_720_000_000),
                ),
                item(
                    "Package downloads",
                    "3 developer tools",
                    Outcome::Deleted,
                    Some(1_050_000_000),
                ),
            ],
        ),
    ]
}

/// One live reading on Home, in 0..1 of its scale, `second` seconds
/// after the start. A few fixed waves stand in for a real PC.
pub fn demo_reading(which: usize, second: u64) -> f32 {
    let t = second as f32;
    let wave = |period: f32, offset: f32| ((t / period + offset) * std::f32::consts::TAU).sin();
    let spike = |every: u64, length: u64| {
        if second % every < length { 1.0 } else { 0.0 }
    };
    let value = match which {
        0 => 0.16 + 0.06 * wave(17.0, 0.0) + 0.04 * wave(5.0, 0.3) + 0.34 * spike(41, 4),
        1 => 0.61 + 0.015 * wave(43.0, 0.1) + 0.006 * wave(7.0, 0.0),
        2 => 0.04 + 0.03 * wave(9.0, 0.2).max(0.0) + 0.45 * spike(29, 3),
        _ => 0.10 + 0.07 * wave(13.0, 0.5) + 0.05 * wave(4.0, 0.0) + 0.3 * spike(53, 6),
    };
    value.clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_space_that_is_free_counts_as_freed() {
        let run = &demo_runs()[0];
        assert_eq!(run.freed(), 1_340_000_000 + 286_000_000 + 910_000_000);
        assert_eq!(demo_runs()[1].freed(), 0, "the Recycle Bin frees nothing");
    }

    #[test]
    fn the_slow_task_is_the_system_file_check() {
        let slow: Vec<_> = demo_tasks().into_iter().filter(|task| task.slow).collect();
        assert_eq!(slow.len(), 1);
        assert_eq!(slow[0].name, "Check and repair system files");
    }
}
