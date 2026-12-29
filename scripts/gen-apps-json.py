"""Generate the 1,000-app demo data as slint-viewer --load-data JSON.

Mirrors crates/upkeepme-core/src/demo.rs exactly: same base apps,
same generation tables, same sizes. The JSON goes to
docs/screens/apps-data.json and drives the Apps screenshots, so the
picture shows the same list the Rust demo feeds the app.
"""

import json

BASE_APPS = [
    # name, publisher, size, installed, tag, source, letter
    ("Starfall Tactics", "Nine Lanterns Games", 21_400_000_000, "14 Mar 2025", "Steam", "Steam", "S"),
    ("Cadence Studio 12", "Halden Audio", 9_800_000_000, "2 Sep 2025", "", "Registry", "C"),
    ("Lumen Photo Editor", "Brightwell Software", 4_600_000_000, "19 Jan 2024", "", "Registry", "L"),
    ("Northbridge Graphics Driver", "Northbridge Semiconductor", 2_100_000_000, "8 Nov 2026", "Locked", "Registry", "N"),
    ("Fieldnotes", "Papertrail Labs", 1_900_000_000, "27 Jun 2026", "Store", "Store", "F"),
    ("Orbit Meetings", "Orbit Communications", 1_200_000_000, "5 Feb 2023", "", "Registry", "O"),
    ("Quarry Database 16", "Quarry Project", 964_000_000, "30 Oct 2025", "", "Registry", "Q"),
    ("PrintHub Companion", "Marlow Printers", 812_000_000, "11 Aug 2022", "", "Registry", "P"),
    ("Tidewater VPN", "Tidewater Networks", 604_000_000, "3 Dec 2026", "", "Registry", "T"),
    ("Vectra Toolkit", "Unknown publisher", 588_000_000, "Unknown", "Not registered", "Folder", "V"),
    ("SwiftZip Pro", "Kestrel Utilities", 236_000_000, "22 May 2024", "", "Scoop", "S"),
    ("Harbor Mail", "Harbor Software", 212_000_000, "16 Apr 2026", "", "Registry", "H"),
    ("Marlow Ink Monitor", "Marlow Printers", 148_000_000, "11 Aug 2022", "", "Registry", "M"),
]

PUBLISHERS = [
    "Brightwell Software", "Harbor Software", "Marlow Printers",
    "Kestrel Utilities", "Orbit Communications", "Quarry Project",
    "Halden Audio", "Nine Lanterns Games", "Papertrail Labs",
    "Tidewater Networks", "Northbridge Semiconductor",
    "Fieldglass Systems", "Copperline Labs", "Juniper Works",
    "Alderbrook Digital", "Marlowe & Sons", "Sablebyte Software",
    "Redwood Computing", "Wrenfield Interactive", "Dunmore Software",
]

WORDS = [
    "Anchor", "Beacon", "Cinder", "Delta", "Ember", "Fable", "Granite",
    "Harbor", "Ivory", "Kestrel", "Lumen", "Marlow", "Noble", "Onyx",
    "Pine", "Quarry", "Ridge", "Sable", "Tidewater", "Umber", "Vireo",
    "Willow", "Yarrow", "Zephyr", "Aster", "Birch", "Cobalt", "Drift",
    "Elm", "Falcon", "Grove", "Heron", "Inlet", "Juniper", "Kindred",
    "Larch", "Meadow", "Nettle", "Orchid", "Plover", "Quill",
]

SUFFIXES = [
    "Notes", "Suite", "Viewer", "Backup", "Cleaner", "Editor", "Manager",
    "Player", "Studio", "Tracker", "Utility", "Sync", "Reader",
    "Launcher", "Monitor", "Bridge", "Vault", "Hub", "Link", "Press",
]

MONTHS = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"]


def format_size(bytes_):
    if bytes_ >= 1_000_000_000:
        return f"{bytes_ / 1_000_000_000:.1f} GB"
    if bytes_ >= 1_000_000:
        return f"{bytes_ // 1_000_000} MB"
    if bytes_ >= 1_000:
        return f"{bytes_ // 1_000} KB"
    return f"{bytes_} B"


def make_apps():
    apps = []
    for i, (name, publisher, size, installed, tag, source, letter) in enumerate(BASE_APPS):
        apps.append({
            "id": i,
            "name": name,
            "publisher": publisher,
            "version": "1.0.0",
            "size": format_size(size),
            "installed": installed,
            "tag": tag,
            "source": source,
            "folder": f"C:\\Program Files\\{name}",
            "removal": "Locked. Unlock from its details to change this." if tag == "Locked"
            else ("Handled by Steam" if source == "Steam" else "Quietly"),
            "locked": tag == "Locked",
            "quiet": tag != "Locked",
            "icon-letter": letter,
            "selected": False,
        })
    seen = [0] * (len(WORDS) * len(SUFFIXES))
    for index in range(1000 - len(BASE_APPS)):
        word = WORDS[index % len(WORDS)]
        suffix = SUFFIXES[(index // len(WORDS)) % len(SUFFIXES)]
        combo = index % (len(WORDS) * len(SUFFIXES))
        seen[combo] += 1
        name = f"{word} {suffix}"
        if seen[combo] > 1:
            name += f" {seen[combo]}"
        publisher = PUBLISHERS[(index * 7 + 3) % len(PUBLISHERS)]
        size = 3_000_000 + ((index * 11_359_733) % 1_900_000_000)
        installed = f"{index * 13 % 28 + 1} {MONTHS[(index * 5 + 1) % 12]} {2019 + index * 11 % 8}"
        source = ["Steam", "Store", "Scoop", "Chocolatey", "Folder", "Registry"][
            (index * 3) % 10 if (index * 3) % 10 < 5 else 5]
        locked = index % 97 == 0
        tag = ("Locked" if locked else
               "Store" if source == "Store" else
               "Steam" if source == "Steam" else
               "Not registered" if source == "Folder" else
               "Update" if index % 9 == 0 else "")
        quiet = not locked and index % 4 != 0
        apps.append({
            "id": len(BASE_APPS) + index,
            "name": name,
            "publisher": publisher,
            "version": f"{1 + index % 9}.{index % 12}",
            "size": format_size(size),
            "installed": installed,
            "tag": tag,
            "source": source,
            "folder": f"C:\\Program Files\\{name}",
            "removal": "Locked. Unlock from its details to change this." if locked
            else ("Handled by Steam" if source == "Steam"
                  else "Quietly" if quiet else "Opens its own window"),
            "locked": locked,
            "quiet": quiet,
            "icon-letter": word[0],
            "selected": False,
        })
    return apps


RUN_APPS = [
    # name, size, icon letter (the Review reference picture's six apps)
    ("PrintHub Companion", 812_000_000, "P"),
    ("Starfall Tactics", 21_400_000_000, "S"),
    ("Lumen Photo Editor", 4_600_000_000, "L"),
    ("Orbit Meetings", 1_200_000_000, "O"),
    ("SwiftZip Pro", 236_000_000, "S"),
    ("Marlow Ink Monitor", 148_000_000, "M"),
]

RUN_REST = [
    # name, size, icon letter (caches and files, after the leftover search)
    ("Temporary files", 1_900_000_000, "T"),
    ("Browser caches", 1_400_000_000, "B"),
    ("Package downloads", 900_000_000, "P"),
    ("field-recording-raw.wav", 3_600_000_000, "f"),
    ("old-laptop-backup.zip", 2_200_000_000, "o"),
]

LEFTOVERS = [
    # path, reason, kind, rating (0 Very good, 1 Good, 2 Questionable, 3 In use), size, selected, locked, icon letter
    (r"C:\Program Files\PrintHub Companion", "Name matches exactly. No other app uses this folder.", "folder", 0, 64_000_000, True, False, "C"),
    (r"AppData\Roaming\Orbit Meetings", "Name matches exactly. No other app uses this folder.", "folder", 0, 212_000_000, True, False, "A"),
    (r"HKCU\Software\Kestrel Utilities\SwiftZip Pro", "Registry key. Name matches and sits under its publisher.", "registry", 1, None, True, False, "R"),
    (r"C:\ProgramData\Marlow Printers", "Matches the publisher, not the app itself.", "folder", 2, 18_000_000, False, False, "C"),
    (r"C:\Program Files\Kestrel Shared", "Still used by Kestrel Sync, so it stays.", "folder", 3, 41_000_000, False, True, "C"),
]


def run_item(name, size, letter, app):
    return {
        "name": name,
        "size": format_size(size),
        "icon-letter": letter,
        "app": app,
    }


def make_run_data():
    # The reference Run picture: item 4 of 11 (the current row is
    # the 4th app, Orbit Meetings, flagged as Looks stuck), 2 done,
    # 1 failed, 3 Waiting behind it.
    return {
        "run-app-items": [run_item(*entry, True) for entry in RUN_APPS],
        "run-rest-items": [run_item(*entry, False) for entry in RUN_REST],
        "run-current": 3,
        "run-done-count": 2,
        "run-failed-count": 1,
        "run-skipped-count": 0,
        "run-phase": 0,
        "run-demo-step": 1,
        "run-stuck-flag": True,
        "run-shown": True,
        "tray-mode": False,
    }


def make_finished_data():
    # The reference Finished picture: 5 apps removed, 1 failed, 5
    # leftovers with 3 picked and the In use one locked.
    return {
        "finished-summary": "Removed 5 apps and freed 28.0 GB",
        "finished-recycle-note": "Another 276 MB is in the Recycle Bin. That space is freed when you empty it.",
        "finished-leftovers": [
            {
                "path": path,
                "reason": reason,
                "kind": kind,
                "rating": rating,
                "size": format_size(size) if size is not None else "Unknown",
                "selected": selected,
                "locked": locked,
                "icon-letter": letter,
            }
            for path, reason, kind, rating, size, selected, locked, letter in LEFTOVERS
        ],
        "finished-leftovers-title": "These apps left 5 things behind",
        "finished-leftovers-note": "Nothing here is removed until you choose. The rating shows how sure UpkeepMe is that an item belongs to a removed app.",
        "finished-footer-note": "Folders go to the Recycle Bin. The registry key is backed up first.",
        "finished-remove-label": "Remove 3 leftovers",
        "finished-shown": True,
        "tray-mode": False,
    }


def write(name, extra, apps=None):
    data = {"apps": apps if apps is not None else make_apps()}
    data.update(extra)
    with open(f"docs/screens/{name}", "w", encoding="utf-8") as handle:
        json.dump(data, handle, indent=1)
    print(f"wrote docs/screens/{name} ({len(data['apps'])} apps)")


def main():
    apps = make_apps()
    assert len(apps) == 1000
    assert apps[0]["name"] == "Starfall Tactics"
    assert apps[3]["locked"] is True
    assert apps[9]["tag"] == "Not registered"
    write("apps-data.json", {})
    write("apps-data-dark.json", {"dark-mode": True, "demo-mode": True})
    write("apps-data-menu.json", {"filter-menu-shown": True})
    write("apps-data-scanning.json",
          {"scan-state": 0, "scan-message": "Scanning for apps..."})
    write("apps-data-empty.json", {"scan-state": 2, "apps": []})
    write("apps-data-nomatch.json", {"scan-state": 3, "apps": []})
    write("apps-data-partial.json",
          {"scan-state": 4, "scan-message": "The Steam source could not be read. 987 apps shown."})
    write("apps-data-failed.json", {"scan-state": 5, "apps": []})
    write("apps-data-admin.json", {"scan-state": 6, "apps": []})
    write("apps-data-details.json", {
        "details-index": 0, "dark-mode": False, "demo-mode": True,
        "selected-summary": "6 selected, 28.4 GB", "selected-count": 6,
        "tray-mode": True, "tray-count-text": "11", "tray-size-text": "38.4 GB",
        "tray-breakdown-text": "6 apps, 3 caches, 2 files",
    })

    # The six selected apps of the Review reference picture (by demo
    # index), with the warnings the demo controller derives from
    # running / needs-admin / same-publisher state.
    review_apps = [
        {
            "id": 7, "name": "PrintHub Companion", "size": "812 MB",
            "method": "Opens its own window", "warning": "Needs administrator rights",
            "icon-letter": "P", "app": True,
        },
        {
            "id": 0, "name": "Starfall Tactics", "size": "21.4 GB",
            "method": "Handled by Steam", "warning": "Steam will ask you to confirm",
            "icon-letter": "S", "app": True,
        },
        {
            "id": 2, "name": "Lumen Photo Editor", "size": "4.6 GB",
            "method": "Quietly", "warning": "", "icon-letter": "L", "app": True,
        },
        {
            "id": 5, "name": "Orbit Meetings", "size": "1.2 GB",
            "method": "Quietly",
            "warning": "Open now. Save your work and close it first",
            "icon-letter": "O", "app": True,
        },
        {
            "id": 10, "name": "SwiftZip Pro", "size": "236 MB",
            "method": "Quietly", "warning": "", "icon-letter": "S", "app": True,
        },
        {
            "id": 12, "name": "Marlow Ink Monitor", "size": "148 MB",
            "method": "Quietly",
            "warning": "Also from Marlow Printers, like PrintHub Companion",
            "icon-letter": "M", "app": True,
        },
    ]
    review_extras = [
        {
            "name": "field-recording-raw.wav", "size": "3.6 GB",
            "method": "Videos\\Projects", "warning": "", "icon-letter": "f", "app": False, "id": -1,
        },
        {
            "name": "old-laptop-backup.zip", "size": "2.2 GB",
            "method": "Downloads", "warning": "", "icon-letter": "o", "app": False, "id": -2,
        },
        {
            "name": "Temporary files", "size": "1.9 GB",
            "method": "Older than 7 days", "warning": "", "icon-letter": "T", "app": False, "id": -3,
        },
        {
            "name": "Browser caches", "size": "1.4 GB",
            "method": "2 browsers", "warning": "", "icon-letter": "B", "app": False, "id": -4,
        },
        {
            "name": "Package downloads", "size": "0.9 GB",
            "method": "3 developer tools", "warning": "", "icon-letter": "P", "app": False, "id": -5,
        },
    ]
    review_data = {
        "uninstall-items": review_apps,
        "recycle-items": review_extras[:2],
        "permanent-items": review_extras[2:],
        "review-total": "38.4 GB",
        "review-uninstall-total": "28.4 GB",
        "review-recycle-total": "5.8 GB",
        "review-permanent-total": "4.2 GB",
        "review-run-label": "Uninstall 6 apps and remove 5 items",
        "review-needs-admin": True,
        "review-shown": True,
        "review-restore-point": False,
        "dark-mode": False, "demo-mode": True,
        "tray-mode": True, "tray-count-text": "11", "tray-size-text": "38.4 GB",
        "tray-breakdown-text": "6 apps, 3 caches, 2 files",
    }
    with open("docs/screens/review-data.json", "w", encoding="utf-8") as handle:
        json.dump(review_data, handle, indent=1)
    dark_review = dict(review_data, **{"dark-mode": True})
    with open("docs/screens/review-data-dark.json", "w", encoding="utf-8") as handle:
        json.dump(dark_review, handle, indent=1)
    print("wrote docs/screens/review-data.json and review-data-dark.json")

    # Run and Finished: the same data the Rust demo controller
    # builds from upkeepme_core::demo, frozen mid-run and finished.
    run_data = make_run_data()
    with open("docs/screens/run-data.json", "w", encoding="utf-8") as handle:
        json.dump(run_data, handle, indent=1)
    dark_run = dict(run_data, **{"dark-mode": True})
    with open("docs/screens/run-data-dark.json", "w", encoding="utf-8") as handle:
        json.dump(dark_run, handle, indent=1)
    finished_data = make_finished_data()
    with open("docs/screens/finished-data.json", "w", encoding="utf-8") as handle:
        json.dump(finished_data, handle, indent=1)
    dark_finished = dict(finished_data, **{"dark-mode": True})
    with open("docs/screens/finished-data-dark.json", "w", encoding="utf-8") as handle:
        json.dump(dark_finished, handle, indent=1)
    print("wrote docs/screens/run-data.json and finished-data.json")


if __name__ == "__main__":
    main()
