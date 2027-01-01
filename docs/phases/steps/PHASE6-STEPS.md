# Phase 6 steps: Clean, Projects and Installers

**Status:** To Do

This phase fills the Clean page: caches, project build folders and old installers. Reference paths below are in `ref/mole`.

How to use this file is explained under "Working through the steps" in `AGENTS.md`. Steps marked **Risk: High** can lose data or break the PC if they are wrong. Always send the check prompt after one of those.

## Rules for every step

1. Cleaning deletes permanently, so nothing real is deleted before step 6x. Tests delete only inside a temporary folder that the test created.
2. Every removal goes through `safety::remove_item` with `Purpose::Cleaning`. Never loosen a protected path to reach a target. If `safety` refuses it, leave the target out and say so in `docs/PARITY.md`.
3. A cache is skipped while its app runs. If the list of running programs cannot be read, the app counts as running.
4. A path comes from the table, never from the UI.
5. Port names, paths, ages and limits exactly. Write down each one before coding.
6. Do one step at a time, in order. Do only the step you were asked for.
7. Write each test first and show it failing.
8. A failed read is "unknown" with a reason. It is never empty, 0, false or gone.
9. Never do anything real on the development PC. See "Never on the real machine" in `AGENTS.md`.
10. If a step seems wrong or does not fit the code, stop and ask. Do not guess.

## Overview

| Step | Functionality added | Status |
|---|---|---|
| 6a | Everything UpkeepMe can clean is described in one list. | To Do |
| 6b | UpkeepMe knows when a cache is in use. | To Do |
| 6c | Each item shows how much space it would free. | To Do |
| 6d | Temporary files, old logs and crash reports are found. | To Do |
| 6e | Browser caches are found for every profile. Passwords, history and cookies are never touched. | To Do |
| 6f | Caches of chat and office apps are found. | To Do |
| 6g | Caches of Office, OneDrive, Google Drive, Adobe and Autodesk are found. | To Do |
| 6h | Game launcher caches are found. Shader caches and recordings are offered but not ticked. | To Do |
| 6i | Caches of code editors are found. | To Do |
| 6j | UpkeepMe can ask a developer tool to clean its own cache. | To Do |
| 6k | Caches of npm, Python, uv and .NET are handled. | To Do |
| 6l | Caches of Go, mise, Rust and the smaller languages are handled. | To Do |
| 6m | Old versions that AI command-line tools leave behind are found. | To Do |
| 6n | The Clean page shows the real caches, grouped, with sizes. | To Do |
| 6o | Apps and caches can be ticked together and appear in one tray and one Review sheet. | To Do |
| 6p | The ticked caches are really cleaned, after the uninstalls. | To Do |
| 6q | Build folders such as `node_modules` and `target` are found in your projects. | To Do |
| 6r | A build folder that is tracked by Git, in use, or holds another project is kept. | To Do |
| 6s | Build folders can be reviewed, ticked and cleaned. | To Do |
| 6t | Old `.msi` files in Downloads are found and can go to the Recycle Bin. | To Do |
| 6u | Old Windows error reports, NVIDIA installer files and downloaded update parts can be cleaned with administrator rights. | To Do |
| 6v | Every cleaning target in Mole is either in UpkeepMe or has a written reason. | To Do |
| 6w | The cleaning code has been checked by someone who did not write it. | To Do |
| 6x | UpkeepMe has really cleaned this PC, and every app still works. | To Do |
| 6y | Cleaning works in the normal app. | To Do |

## Step 6a: The table of things to clean

**Status:** To Do

**Functionality added:** Everything UpkeepMe can clean is described in one list.

**Risk:** Low

**Prompt:**

> Do step 6a only, from `docs/phases/steps/PHASE6-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read `.claude/rules/clean.md`, and "Clean" in section 8 of `docs/PLAN.md`.
>
> 1. In `crates/care`, define one row: name, group, place, owning programs, lock file, age limit, how much of it goes (contents, or old files only), a risk note, and whether it starts ticked.
> 2. A place starts with a named folder, such as Local AppData, never with fixed text like `C:\Users`.
> 3. Groups are Windows, Browsers, Apps, Developer, Games and System.
> 4. Add traits for folders, running programs and the clock, each with a fake. Add no real rows yet.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 6b: Is the app running?

**Status:** To Do

**Functionality added:** UpkeepMe knows when a cache is in use.

**Risk:** High

**Prompt:**

> Do step 6b only, from `docs/phases/steps/PHASE6-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read `lib/clean/cache_guard.ps1`, and `OwnerCheck` in `crates/safety/src/removal.rs`.
>
> 1. In `platform`, list the running programs by name. A list that is not complete is an error.
> 2. Port `Test-MoleCacheOwnerIdle`: no named program runs, and the lock file, if there is one, can be opened alone.
> 3. Make it an `OwnerCheck`, so that `safety` asks again just before deleting. "Unknown" counts as running.
> 4. Test: running, not running, a held lock file, a lock file that is a folder, and an unreadable list.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 6c: Sizes and old files

**Status:** To Do

**Functionality added:** Each item shows how much space it would free.

**Risk:** Low

**Prompt:**

> Do step 6c only, from `docs/phases/steps/PHASE6-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read `Remove-OldFiles` and `Clear-DirectoryContents` in `lib/core/file_ops.ps1`; `Get-MoleCacheProfiles` in `lib/clean/cache_guard.ps1`.
>
> 1. Measure what would really go: the contents but not the folder itself, or only the files older than the limit directly in the folder.
> 2. Find browser-style profiles one level deep, at most 128 folders and 2 seconds. An incomplete list gives nothing.
> 3. Do not enter links. A size that could not be read is unknown, not 0.
> 4. Test that the measured total equals the total that a real removal in a temporary folder frees.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 6d: Windows items

**Status:** To Do

**Functionality added:** Temporary files, old logs and crash reports are found.

**Risk:** Low

**Prompt:**

> Do step 6d only, from `docs/phases/steps/PHASE6-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read `lib/clean/user.ps1`.
>
> 1. Add every target in this file as a row: temp files, Squirrel and Electron updater files, crash reports and logs. The age limit is 7 days.
> 2. Crash reports count by the newest file in the whole report.
> 3. List each Mole function next to your row in `docs/PARITY.md`.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 6e: Browsers

**Status:** To Do

**Functionality added:** Browser caches are found for every profile. Passwords, history and cookies are never touched.

**Risk:** Low

**Prompt:**

> Do step 6e only, from `docs/phases/steps/PHASE6-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read `Clear-BrowserCaches` in `lib/clean/caches.ps1`.
>
> 1. Add every browser in this function with its programs, lock file, profile folders and root folders.
> 2. Test that no row ever points at cookies, logins, history, storage or a whole profile.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 6f: App caches, part 1

**Status:** To Do

**Functionality added:** Caches of chat and office apps are found.

**Risk:** Low

**Prompt:**

> Do step 6f only, from `docs/phases/steps/PHASE6-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read `Clear-AppCaches` and `Clear-FeishuProfileCaches` in `lib/clean/caches.ps1`.
>
> 1. Add every app in these two functions. Keep Mole's program names, even where one app has two.
> 2. Logs count only from 7 days old.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 6g: App caches, part 2

**Status:** To Do

**Functionality added:** Caches of Office, OneDrive, Google Drive, Adobe and Autodesk are found.

**Risk:** Low

**Prompt:**

> Do step 6g only, from `docs/phases/steps/PHASE6-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read `Clear-OfficeCache`, `Clear-OneDriveCache`, `Clear-GoogleDriveCache`, `Clear-AdobeData` and `Clear-AutodeskData` in `lib/clean/apps.ps1`.
>
> 1. Add every target in these five functions, with its owning programs.
> 2. Adobe Team Projects is never a target.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 6h: Games

**Status:** To Do

**Functionality added:** Game launcher caches are found. Shader caches and recordings are offered but not ticked.

**Risk:** Low

**Prompt:**

> Do step 6h only, from `docs/phases/steps/PHASE6-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read `Clear-GamingPlatformCaches` and `Clear-GameMediaFiles` in `lib/clean/apps.ps1`; `Clear-GPUShaderCaches` in `lib/clean/caches.ps1`.
>
> 1. Add the launchers. They start ticked.
> 2. Add shader caches. They start unticked, with "Games will rebuild these, so the next launch may be slow".
> 3. Add recordings older than 90 days. They start unticked, with "These are your own recordings". General Pictures and Videos folders are never a target.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 6i: Editors and Git

**Status:** To Do

**Functionality added:** Caches of code editors are found.

**Risk:** Low

**Prompt:**

> Do step 6i only, from `docs/phases/steps/PHASE6-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read `Clear-NodeBuildCaches`, `Clear-EditorCaches`, `Clear-IdeCaches` and `Clear-GitCaches` in `lib/clean/dev.ps1`.
>
> 1. Add every target in these four functions. Read only these functions. The file is too long to read whole.
> 2. `.gitconfig.lock` is never deleted.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 6j: Running a tool's own clean command

**Status:** To Do

**Functionality added:** UpkeepMe can ask a developer tool to clean its own cache.

**Risk:** High

**Prompt:**

> Do step 6j only, from `docs/phases/steps/PHASE6-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read `Invoke-MoleOwnerProcess` and `Invoke-MoleOwnerCacheCleanup` in `lib/clean/dev.ps1`; `crates/safety/src/one_starter_tests.rs`.
>
> 1. Add `crates/platform/src/tool_run.rs`. It starts one `.exe` with no window, a list of arguments, a time limit and the drive root as its folder, and returns the exit code and output. Past the limit it ends the program and everything it started.
> 2. Find the tool only as an `.exe` in the folders of `PATH`. Never start a script (`.cmd`, `.bat`, `.ps1`) and never use a shell.
> 3. Only `crates/care/src/tools.rs` may call it, and only with commands from a fixed list. Extend the one-starter test to check this.
> 4. A failed or stopped command means the cache is kept. Never delete it another way instead.
> 5. Test with the test program itself: success, a failure, too slow, and too much output.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 6k: Developer tools, part 1

**Status:** To Do

**Functionality added:** Caches of npm, Python, uv and .NET are handled.

**Risk:** High

**Prompt:**

> Do step 6k only, from `docs/phases/steps/PHASE6-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read `Clear-NpmCache`, `Clear-PythonCaches`, `Clear-UvCache` and `Clear-DotNetDevCaches` in `lib/clean/dev.ps1`.
>
> 1. For each tool, port Mole's checks and time limits, and its own command through step 6j.
> 2. npm, Yarn and pnpm are scripts on Windows. Do not start them. Do only what Mole does when the tool is missing. If that is nothing, show the item as "Kept" with the reason.
> 3. Keep a folder that holds anything that is not the tool's. Poetry environments and Yarn Berry caches are never targets.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 6l: Developer tools, part 2

**Status:** To Do

**Functionality added:** Caches of Go, mise, Rust and the smaller languages are handled.

**Risk:** High

**Prompt:**

> Do step 6l only, from `docs/phases/steps/PHASE6-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read `Clear-GoCaches`, `Clear-MiseCache`, `Clear-RustCaches`, `Clear-ElixirCaches`, `Clear-HaskellCaches` and `Clear-OCamlCaches` in `lib/clean/dev.ps1`.
>
> 1. Port these six functions as in step 6k.
> 2. Maven and Gradle are left alone, as in Mole.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 6m: Docker, cloud tools and old AI tools

**Status:** To Do

**Functionality added:** Old versions that AI command-line tools leave behind are found.

**Risk:** High

**Prompt:**

> Do step 6m only, from `docs/phases/steps/PHASE6-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read `Clear-DockerCaches`, `Clear-CloudCliCaches` and everything named `Ai`, `Claude`, `Codex`, `Cursor` or `Copilot` in `lib/clean/dev.ps1`; `tests/AiCliOldVersions.Tests.ps1`.
>
> 1. Port these functions. Turn each of Mole's tests in that file into a Rust test with a temporary folder.
> 2. Any read error keeps everything. The version in use is never offered.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 6n: The Caches tab

**Status:** To Do

**Functionality added:** The Clean page shows the real caches, grouped, with sizes.

**Risk:** Low

**Prompt:**

> Do step 6n only, from `docs/phases/steps/PHASE6-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read "Clean" in section 8 of `docs/PLAN.md`, `crates/app/src/demo_clean.rs`, and `real_apps.rs` as the example for a real page.
>
> 1. Make `crates/app/src/real_clean.rs`. Scan on a worker thread, number each scan, and drop old answers.
> 2. Groups have a partial tick box, and open to show items and paths. Items whose app runs cannot be ticked, and say "Close Chrome to clean this" with Check again.
> 3. A group that failed is named. The others stay.
> 4. Nothing can be cleaned yet. Test every state, and that the demo cannot reach the real scan.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 6o: One tray for everything

**Status:** To Do

**Functionality added:** Apps and caches can be ticked together and appear in one tray and one Review sheet.

**Risk:** High

**Prompt:**

> Do step 6o only, from `docs/phases/steps/PHASE6-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read section 3 of `docs/PLAN.md`, `crates/app/src/basket.rs` and `real_review.rs`.
>
> 1. Let the real tray hold items from more than one page. Each item keeps its page, its stable ID, its size and how it will go.
> 2. Ticks survive moving between pages and rescans. An item that is gone leaves the tray.
> 3. Review shows "Delete permanently" with its total and the word "permanently".
> 4. Test two pages together, removing an item in Review, and a rescan.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 6p: Cleaning

**Status:** To Do

**Functionality added:** The ticked caches are really cleaned, after the uninstalls.

**Risk:** High

**Prompt:**

> Do step 6p only, from `docs/phases/steps/PHASE6-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read `crates/app/src/real_run.rs`, `crates/safety/src/removal.rs`, and steps 6b and 6o.
>
> 1. Add `Feature::Clean`, written `clean`. It is off by default.
> 2. Make one plan from the tray: uninstalls, then leftover search, then caches, then files. Pause and Stop work between items.
> 3. Each cache goes through `safety::remove_item`, or through its tool's own command. Check the owner again just before.
> 4. Locked files are skipped and counted, and do not fail the run.
> 5. Show freed space as measured, never as estimated. Test everything in a temporary folder.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 6q: Finding project folders

**Status:** To Do

**Functionality added:** Build folders such as `node_modules` and `target` are found in your projects.

**Risk:** Low

**Prompt:**

> Do step 6q only, from `docs/phases/steps/PHASE6-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read `Get-SearchPaths`, `Get-PurgeProjectDirectories`, `Find-Projects`, `Find-ProjectArtifacts` and `$script:ArtifactPatterns` in `bin/purge.ps1`.
>
> 1. Port the search folders, the names and the limits. `.idea` is never one.
> 2. Port `Test-PurgeArtifactKind`: `target` needs `Cargo.toml` or `pom.xml` beside it, `bin` and `obj` need a project file, and so on.
> 3. Test every name with its proof, and without it.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 6r: Proof that a project folder may go

**Status:** To Do

**Functionality added:** A build folder that is tracked by Git, in use, or holds another project is kept.

**Risk:** High

**Prompt:**

> Do step 6r only, from `docs/phases/steps/PHASE6-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read `Test-PurgeNestedGit`, `Test-PurgeArtifactContent`, `Invoke-PurgeGit` and `Get-PurgeArtifactHold` in `bin/purge.ps1`; `.claude/rules/purge.md`; `tests/PurgeBoundary.Tests.ps1`.
>
> 1. Port the four functions. Git runs through step 6j, with the two read-only commands Mole uses and its clean environment.
> 2. Every failed check keeps the folder, with a reason.
> 3. Turn Mole's tests for these functions into Rust tests with temporary folders.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 6s: The Projects tab

**Status:** To Do

**Functionality added:** Build folders can be reviewed, ticked and cleaned.

**Risk:** Low

**Prompt:**

> Do step 6s only, from `docs/phases/steps/PHASE6-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read `crates/app/src/demo_clean.rs` (Projects), `real_clean.rs`, and steps 6o to 6r.
>
> 1. Show the real projects. Nothing starts ticked. A kept folder is listed with its reason and no tick box.
> 2. Add `Feature::Projects`, written `projects`, off by default. Removal is permanent, through `safety`, after the proof of step 6r is repeated.
> 3. Test in a temporary folder that a folder changed after the scan is kept.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 6t: Old installers

**Status:** To Do

**Functionality added:** Old `.msi` files in Downloads are found and can go to the Recycle Bin.

**Risk:** Low

**Prompt:**

> Do step 6t only, from `docs/phases/steps/PHASE6-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read `bin/installer.ps1`, `tests/InstallerBoundary.Tests.ps1`, and `crates/app/src/demo_installers.rs`.
>
> 1. Port the search: `.msi` files directly in Downloads, there for at least 14 days, at most 4,096 entries read and 128 files opened. An `.exe` is never offered.
> 2. Port `Test-InstallerMsiStream`, so that the name alone is not enough. A file that is open elsewhere is kept.
> 3. Show them in "Old downloads" with nothing ticked. The other group says it arrives later.
> 4. Add `Feature::Installers`, written `installers`, off by default. Recycle through `safety`, and repeat every check first.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 6u: System items

**Status:** To Do

**Functionality added:** Old Windows error reports, NVIDIA installer files and downloaded update parts can be cleaned with administrator rights.

**Risk:** High

**Prompt:**

> Do step 6u only, from `docs/phases/steps/PHASE6-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read `lib/clean/system.ps1`, and `crates/apps/src/uninstall/message.rs`.
>
> 1. Add one helper request: clean one row of the System group, named by its place in the table. It never takes a path.
> 2. Port `Clear-WindowsLogs`, `Clear-NvidiaDriverInstallers` and `Clear-NvidiaOtaArtifacts` with their checks. The helper repeats every check.
> 3. Port Delivery Optimization: ask Windows' own service through WMI, and never delete its files.
> 4. Show system items without a size until the user presses "Check as administrator".
> 5. Test with a pretend line and temporary folders.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 6v: Nothing forgotten

**Status:** To Do

**Functionality added:** Every cleaning target in Mole is either in UpkeepMe or has a written reason.

**Risk:** Low

**Prompt:**

> Do step 6v only, from `docs/phases/steps/PHASE6-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read `docs/PARITY.md`, and the function lists in `lib/clean/*.ps1`.
>
> 1. List every function in `lib/clean` whose name starts with `Clear-`. Write next to each: the row or function in UpkeepMe, or the reason it is missing.
> 2. Test that every row's place passes `safety`, or is marked as needing the helper.
> 3. Put the differences in `docs/PARITY.md`. Ask me before leaving out more.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 6w: Phase 6 review

**Status:** To Do

**Functionality added:** The cleaning code has been checked by someone who did not write it.

**Risk:** Low

**Prompt:** use the prompts in `docs/phases/review/PHASE6-REVIEW.md`, one after the other, each in a new chat. This step is Done when every part there is Done.

## Step 6x: Cleaning on the real PC

**Status:** To Do

**Functionality added:** UpkeepMe has really cleaned this PC, and every app still works.

**Risk:** High

**First, you do this yourself:**

1. Do everything under "Before every test" in `docs/TESTING.md`.
2. **Cleaning deletes for good. A restore point does not bring it back.** Copy these to another drive: your browsers' profile folders, your project folders, and the settings of every chat app and code editor you use.
3. Start with `upkeepme.exe --try clean --try projects --try installers`.
4. Keep one browser open. Check that its cache cannot be ticked.
5. Clean **one** small cache. Check that the program still opens with its settings. Then do one group at a time: Windows, Browsers, Apps, Developer, Games, System. After each group, open the programs in it.
6. After Browsers, check that you are still signed in and that your bookmarks and passwords are there.
7. Under Projects, clean one build folder of a project that is pushed to GitHub, and build that project again.
8. Under Installers, recycle one old file and put it back.
9. Restart, and open your programs once more. Then send the prompt below.

**Prompt:**

> Do step 6x only, from `docs/phases/steps/PHASE6-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file.
>
> 1. Here are the results of my test: (paste them).
> 2. Put them in the results part of `docs/phases/review/PHASE6-REVIEW.md`.
> 3. For each problem, find the cause. Write a failing test, then fix it.
> 4. If a sign-in, a setting or a personal file was lost, do not set this step to Done. Tell me to test again.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 6y: Switch cleaning on

**Status:** To Do

**Functionality added:** Cleaning works in the normal app.

**Risk:** High

**Prompt:**

> Do step 6y only, from `docs/phases/steps/PHASE6-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read step 6x in `docs/phases/review/PHASE6-REVIEW.md`, and `crates/app/src/allowed.rs`.
>
> 1. Check that step 6x is Done. If not, stop.
> 2. Add `Clean`, `Projects` and `Installers` to `ON_BY_DEFAULT`, and change its test.
> 3. Set Phase 6 to Done here and in `docs/PROGRESS.md`. Ask me to approve it.
>
> Then finish the step as `AGENTS.md` says, and stop.
