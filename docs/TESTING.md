# Testing on the real PC

The user decided on 2027-01-01 that there is no virtual machine. Real tests run on the user's own PC, with Windows restore points. This page is for the user. The model never does any of it.

## What a restore point brings back

| | Comes back? |
|---|---|
| Registry, Windows settings, drivers, system files | Yes |
| Programs, as they were on that day | Mostly |
| Programs and updates installed **after** the restore point | No. Restoring removes them |
| Documents, pictures, projects and other files of your own | **No** |
| Caches and settings that a program keeps in your user folder | Do not count on it |
| Anything on a drive where protection is off. Usually only C: is on | **No** |

So a restore point is enough for uninstalling and startup changes. For anything that UpkeepMe deletes itself, you also need a copy of the files.

## Before every test

1. Push your code to GitHub.
2. Close your other programs and save your work.
3. Search the Start menu for "Create a restore point". Check that protection is **On** for C:. Press **Create** and name it after the step, such as "Before 5v".
4. Press **System Restore** in the same window and check that the new point is in the list. No point in the list means no test.
5. Make the copies that the step asks for, on another drive.
6. Run `cargo build --release`. Copy `upkeepme.exe` and `upkeepme-helper.exe` to `C:\Program Files\UpkeepMe`, and start the app from there.

Do this once before the first test, when nothing is wrong: restore to a fresh point, and check that Windows really does it. A safety net that was never tried may not hold.

## During every test

- Start with test apps that you installed only for this, never with one you need.
- Do **one** item first. Check the result. Then do a few, then the rest.
- Read the Review sheet before every run. If one line looks wrong, stop.
- Make a new restore point before each larger round.

## If something goes wrong

1. Stop. Do not clean or uninstall anything else.
2. Look in the Recycle Bin, then in `%LOCALAPPDATA%\UpkeepMe\Registry backups`. Both are quicker and safer than a restore.
3. Copy your own missing files back from your copy.
4. Only if Windows or a program is still broken, restore to the point.
5. Write down what UpkeepMe said, and give it to the model in the step's prompt.
