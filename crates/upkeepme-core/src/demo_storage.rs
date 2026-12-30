//! Demo data for the Storage page (demo mode only): one invented drive
//! as a flat list of folders and files. Nothing here reads a real drive.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileKind {
    Media,
    Apps,
    Archives,
    Documents,
    System,
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Protection {
    None,
    /// This folder itself stays, but what is inside may be picked, as
    /// with Videos or Downloads.
    Itself,
    /// The folder and everything below it stays, as with Windows.
    Tree,
}

#[derive(Clone, Debug)]
pub struct DemoNode {
    pub parent: Option<usize>,
    pub name: String,
    pub folder: bool,
    pub kind: FileKind,
    pub protection: Protection,
    pub size: u64,
    pub files: u32,
    pub changed: &'static str,
}

/// The folder whose name is left off paths, as `Videos\Projects` in the
/// Review picture.
pub const PROFILE: &str = "Sam";
/// Space on the invented drive, and how much is in use.
pub const DRIVE_TOTAL: u64 = 256_000_000_000;

const DATES: [&str; 6] = [
    "14 Dec 2026",
    "2 Oct 2026",
    "19 Jul 2026",
    "5 Mar 2026",
    "28 Nov 2025",
    "11 May 2024",
];

struct Builder {
    nodes: Vec<DemoNode>,
}

impl Builder {
    fn add(&mut self, parent: usize, name: &str, folder: bool, kind: FileKind, size: u64) -> usize {
        let index = self.nodes.len();
        // Everything below a protected tree is protected too.
        let inherited = match self.nodes[parent].protection {
            Protection::Tree => Protection::Tree,
            _ => Protection::None,
        };
        self.nodes.push(DemoNode {
            parent: Some(parent),
            name: name.to_string(),
            folder,
            kind,
            protection: inherited,
            size,
            files: u32::from(!folder),
            changed: DATES[index * 7 % DATES.len()],
        });
        index
    }

    fn folder(&mut self, parent: usize, name: &str, kind: FileKind, keep: Protection) -> usize {
        let index = self.add(parent, name, true, kind, 0);
        if keep != Protection::None {
            self.nodes[index].protection = keep;
        }
        index
    }

    /// A folder with `count` invented files that add up to `size`.
    fn filled(
        &mut self,
        parent: usize,
        name: &str,
        kind: FileKind,
        size: u64,
        count: u64,
        file: &str,
    ) -> usize {
        let folder = self.folder(parent, name, kind, Protection::None);
        self.fill(folder, kind, size, count, file);
        folder
    }

    /// Adds `count` files. Each is a little smaller than the last, so
    /// lists and maps have something to show. `#` becomes a number.
    fn fill(&mut self, folder: usize, kind: FileKind, size: u64, count: u64, file: &str) {
        let weight = count * (count + 1) / 2 + count * 4;
        let mut left = size;
        for number in 0..count {
            let share = if number + 1 == count {
                left
            } else {
                size / weight * (count - number + 4)
            };
            left -= share;
            let name = file.replace('#', &format!("{:03}", number + 1));
            self.add(folder, &name, false, kind, share);
        }
    }
}

const GB: u64 = 1_000_000_000;
const MB: u64 = 1_000_000;

/// The drive. Node 0 is `C:`. Folder sizes and file counts are the sums
/// of what is inside them.
pub fn demo_drive() -> Vec<DemoNode> {
    let mut tree = Builder {
        nodes: vec![DemoNode {
            parent: None,
            name: "C:".to_string(),
            folder: true,
            kind: FileKind::Other,
            protection: Protection::Itself,
            size: 0,
            files: 0,
            changed: DATES[0],
        }],
    };
    add_system(&mut tree);
    add_programs(&mut tree);
    add_profile(&mut tree);
    let mut nodes = tree.nodes;
    // Children always come after their parent, so one pass from the end
    // adds every folder up.
    for index in (1..nodes.len()).rev() {
        let (size, files) = (nodes[index].size, nodes[index].files);
        if let Some(parent) = nodes[index].parent {
            nodes[parent].size += size;
            nodes[parent].files += files;
        }
    }
    nodes
}

fn add_system(tree: &mut Builder) {
    use FileKind::System;
    let windows = tree.folder(0, "Windows", System, Protection::Tree);
    for (name, size, count, file) in [
        ("System32", 14 * GB, 40, "system-#.dll"),
        ("WinSxS", 11 * GB, 40, "component-#.cab"),
        ("Installer", 3 * GB, 12, "package-#.msi"),
        ("Fonts", 900 * MB, 20, "font-#.ttf"),
    ] {
        tree.filled(windows, name, System, size, count, file);
    }
    let page_file = tree.add(0, "pagefile.sys", false, System, 8 * GB);
    tree.nodes[page_file].protection = Protection::Tree;
    let data = tree.folder(0, "ProgramData", FileKind::Other, Protection::Tree);
    tree.filled(
        data,
        "Marlow Printers",
        FileKind::Other,
        18 * MB,
        4,
        "profile-#.dat",
    );
    tree.filled(
        data,
        "Package Cache",
        FileKind::Apps,
        2 * GB,
        16,
        "bundle-#.exe",
    );
}

fn add_programs(tree: &mut Builder) {
    use FileKind::Apps;
    let programs = tree.folder(0, "Program Files", Apps, Protection::Tree);
    for (name, size) in [
        ("Cadence Studio 12", 9_800 * MB),
        ("Lumen Photo Editor", 4_600 * MB),
        ("Northbridge Graphics Driver", 2_100 * MB),
        ("Quarry Database 16", 964 * MB),
        ("PrintHub Companion", 812 * MB),
        ("Tidewater VPN", 604 * MB),
        ("Harbor Mail", 212 * MB),
    ] {
        tree.filled(programs, name, Apps, size, 14, "module-#.dll");
    }
    let games = tree.folder(0, "Games", Apps, Protection::None);
    tree.filled(
        games,
        "Starfall Tactics",
        Apps,
        21_400 * MB,
        60,
        "world-#.pak",
    );
    tree.filled(games, "Old mods", Apps, 1_300 * MB, 25, "mod-#.pak");
}

fn add_profile(tree: &mut Builder) {
    use FileKind::{Archives, Documents, Media, Other};
    let users = tree.folder(0, "Users", Media, Protection::Itself);
    let home = tree.folder(users, PROFILE, Media, Protection::Itself);

    let videos = tree.folder(home, "Videos", Media, Protection::Itself);
    let projects = tree.folder(videos, "Projects", Media, Protection::None);
    tree.add(
        projects,
        "field-recording-raw.wav",
        false,
        Media,
        3_600 * MB,
    );
    tree.fill(projects, Media, 24 * GB, 18, "interview-#.mov");
    tree.filled(
        videos,
        "Screen recordings",
        Media,
        7 * GB,
        30,
        "capture-#.mp4",
    );

    // More files than the map draws, so "Smaller items" has a use.
    let pictures = tree.folder(home, "Pictures", Media, Protection::Itself);
    tree.filled(pictures, "Camera", Media, 46 * GB, 900, "IMG_#.dng");
    tree.filled(pictures, "Exports", Media, 5 * GB, 60, "print-#.tif");

    let downloads = tree.folder(home, "Downloads", Archives, Protection::Itself);
    tree.add(
        downloads,
        "old-laptop-backup.zip",
        false,
        Archives,
        2_200 * MB,
    );
    tree.add(downloads, "map-tiles.7z", false, Archives, 1_400 * MB);
    tree.add(
        downloads,
        "cadence-studio-12-setup.msi",
        false,
        FileKind::Apps,
        684 * MB,
    );
    tree.fill(downloads, Archives, 1_100 * MB, 14, "download-#.zip");

    let documents = tree.folder(home, "Documents", Documents, Protection::Itself);
    tree.filled(documents, "Scans", Documents, 3_400 * MB, 80, "scan-#.pdf");
    tree.filled(
        documents,
        "Course notes",
        Documents,
        720 * MB,
        45,
        "week-#.docx",
    );

    let data = tree.folder(home, "AppData", Other, Protection::Tree);
    tree.filled(data, "Local", Other, 9 * GB, 30, "store-#.db");
    tree.filled(data, "Roaming", Other, 2 * GB, 20, "settings-#.dat");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folders_are_the_sum_of_what_is_inside() {
        let nodes = demo_drive();
        for (index, node) in nodes.iter().enumerate().filter(|(_, node)| node.folder) {
            let inside: u64 = nodes
                .iter()
                .filter(|child| child.parent == Some(index))
                .map(|child| child.size)
                .sum();
            assert_eq!(node.size, inside, "{}", node.name);
        }
        assert!(nodes[0].size < DRIVE_TOTAL);
    }

    #[test]
    fn everything_inside_a_protected_tree_is_protected() {
        let nodes = demo_drive();
        for node in &nodes {
            if let Some(parent) = node.parent
                && nodes[parent].protection == Protection::Tree
            {
                assert_eq!(node.protection, Protection::Tree, "{}", node.name);
            }
        }
    }
}
