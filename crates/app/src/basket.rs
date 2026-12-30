//! The tray: one list of everything ticked on Clean and Storage, next to
//! the apps ticked on Apps. Review, Run and the tray bar all read it.

use upkeepme_core::demo::format_size;

use crate::IconName;
use crate::rows::count;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    Clean,
    Storage,
}

/// What kind of thing it is, for the tray's summary and the run order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Group {
    Cache,
    Project,
    File,
    Folder,
    InstallerFile,
}

/// Where it goes, from PLAN.md section 5: caches and projects are
/// deleted, files go to the Recycle Bin, and Windows Installer files only
/// ever move to the holding folder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fate {
    Permanent,
    RecycleBin,
    Holding,
}

#[derive(Clone, Debug)]
pub struct TrayItem {
    pub origin: Origin,
    pub id: i32,
    pub group: Group,
    pub fate: Fate,
    pub name: String,
    pub detail: String,
    pub warning: String,
    pub size: u64,
    pub icon: IconName,
    /// False when nothing brings it back, such as a game recording.
    pub rebuilds: bool,
}

/// "6 apps, 3 caches, 2 files".
pub fn breakdown(apps: usize, items: &[TrayItem]) -> String {
    let of = |group| items.iter().filter(|item| item.group == group).count();
    [
        (apps, "app", "apps"),
        (of(Group::Cache), "cache", "caches"),
        (of(Group::Project), "build folder", "build folders"),
        (of(Group::File), "file", "files"),
        (of(Group::Folder), "folder", "folders"),
        (
            of(Group::InstallerFile),
            "installer file",
            "installer files",
        ),
    ]
    .into_iter()
    .filter(|(number, _, _)| *number > 0)
    .map(|(number, one, many)| count(number, one, many))
    .collect::<Vec<_>>()
    .join(", ")
}

/// The Review button. It names what will happen, never "OK".
pub fn run_label(apps: usize, items: &[TrayItem]) -> String {
    let all = |fate| items.iter().all(|item| item.fate == fate);
    let size = || format_size(items.iter().map(|item| item.size).sum());
    let others = if items.is_empty() {
        String::new()
    } else if apps > 0 {
        format!("remove {}", count(items.len(), "item", "items"))
    } else if all(Fate::Permanent) {
        format!("Permanently delete {}", size())
    } else if all(Fate::RecycleBin) {
        format!("Move {} to the Recycle Bin", size())
    } else if all(Fate::Holding) {
        format!(
            "Move {} to the holding folder",
            count(items.len(), "file", "files")
        )
    } else {
        format!("Remove {}", count(items.len(), "item", "items"))
    };
    match (apps, others.is_empty()) {
        (0, true) => "Nothing to remove".to_string(),
        (0, false) => others,
        (_, true) => format!("Uninstall {}", count(apps, "app", "apps")),
        (_, false) => format!("Uninstall {} and {others}", count(apps, "app", "apps")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(fate: Fate, group: Group, size: u64) -> TrayItem {
        TrayItem {
            origin: Origin::Clean,
            id: 0,
            group,
            fate,
            name: String::new(),
            detail: String::new(),
            warning: String::new(),
            size,
            icon: IconName::File,
            rebuilds: true,
        }
    }

    #[test]
    fn the_button_names_the_action() {
        let cache = item(Fate::Permanent, Group::Cache, 1_900_000_000);
        let file = item(Fate::RecycleBin, Group::File, 3_600_000_000);
        assert_eq!(run_label(1, &[]), "Uninstall 1 app");
        assert_eq!(
            run_label(6, &[cache.clone(), file.clone()]),
            "Uninstall 6 apps and remove 2 items"
        );
        assert_eq!(
            run_label(0, std::slice::from_ref(&cache)),
            "Permanently delete 1.9 GB"
        );
        assert_eq!(run_label(0, &[cache, file]), "Remove 2 items");
    }

    #[test]
    fn the_summary_leaves_out_what_is_not_there() {
        let cache = item(Fate::Permanent, Group::Cache, 1);
        assert_eq!(breakdown(6, &[cache.clone(), cache]), "6 apps, 2 caches");
    }
}
