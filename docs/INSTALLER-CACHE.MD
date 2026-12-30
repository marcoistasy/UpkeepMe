# Addition to PLAN.md: unused Windows Installer files

This adds one feature to UpkeepMe. It has the same standing as `PLAN.md`, and all of `PLAN.md` still applies. When to build it, and the checks it must pass, are in Phase 10 of `PLAN.md`.

## What it does

Windows keeps a copy of every MSI installer (`.msi`) and patch (`.msp`) in `C:\Windows\Installer`. Some stay behind after their app is gone. This feature finds those files and moves them to a holding folder, from which they can be put back or permanently deleted.

Microsoft says this folder should not be cleaned by hand. If a needed file is missing, the app it belongs to may no longer update, repair or uninstall, and the problem may not show for months. **This is the riskiest feature in UpkeepMe. When in any doubt, keep the file.**

## Reference

`ref/patchcleaner`: PatchCleanerPS, commit `9b03119`. The only code file is `patchcleanerscript.ps1`. Read `Build-KeepSet`, `Is-Excluded` and `Run-Cleanup`.

Its README says MIT, but the repo contains no licence file. Use it to understand the behaviour and write the Rust from this document. Do not copy its code or its logo. Credit it in the About page.

## Where UpkeepMe differs from PatchCleanerPS

| Topic | PatchCleanerPS | UpkeepMe |
|---|---|---|
| A failed read of the installed list | Logs an error and carries on, so needed files can look unused | **Any failure means nothing is offered at all** |
| Proof that a file is unused | Its name is not in the registered list | Not in the list, **and** the file's own contents show its app is not installed |
| Removal | Delete, or move to a folder | Move to a holding folder only. Permanent delete is a separate, later action |
| Putting files back | By hand | One button, using a saved record |
| Empty subfolders | Deleted | Never touched |
| Acrobat files | Skipped by default | Skipped by default |
| Unattended mode | Yes | No |

## Finding unused files

Scanning needs administrator rights, because the full list covers every user on the PC. Add one read-only request to the helper: "list unused installer files". The scan starts only when the user presses Check, never by itself.

**Step 1. Build the list of files in use** from all of these together:
- the local package of every product, for all users and all install contexts, from `MsiEnumProductsEx` and `MsiGetProductInfoEx`
- the local package of every patch in **every** state (applied, superseded, obsolete and registered), from `MsiEnumPatchesEx` and `MsiGetPatchInfoEx`
- every `LocalPackage` value under `Installer\UserData` in the machine registry, for every user listed there

A file in any one of these is in use. Compare full resolved paths and also file names alone. A match on either keeps the file.

**Step 2. Stop and offer nothing if:**
- any of those reads fails, is denied or ends in anything except "no more items"
- the list is empty, or no file in the folder matches it
- another installation is running, or Windows is waiting for a restart

**Step 3. Consider only** `.msi` and `.msp` files directly inside `C:\Windows\Installer`. Ignore subfolders, transforms (`.mst`), `SourceHash` files, links and everything else.

**Step 4. Offer a file only if all of these hold:**
- it is not in the list from step 1
- it was created at least 30 days ago and is not open in another program
- it can be opened as a real installer database or patch
- for an `.msi`: its product code is not installed for any user
- for an `.msp`: none of the product codes it targets is installed for any user
- it is not an Adobe Acrobat or Reader file, by file details or signer
- it is not covered by a user exclusion

A file that is not in the list but fails any other check, or cannot be read, is shown as "Kept" with its reason and cannot be ticked.

## Removing files

- Moving happens in the elevated helper, through `safety`, as part of a normal run. The helper repeats steps 1 to 4 itself immediately before the move.
- The holding folder is `UpkeepMe\Held installers` inside ProgramData. Only administrators and the system may write to it. Check that it is a real folder and not a link.
- Move by renaming on the same drive, so permissions are kept. If that is not possible, keep the file. Never copy and then delete.
- Before each move, save a record: original full path, size, file hash, product or patch code, app name and date. If the record cannot be saved, do not move the file.
- **Put back** returns a file to its exact original path. If something is already there, stop and say so. Never overwrite.
- **Delete permanently** is offered only for held files, one confirmation per batch. Suggest it after 30 days. Never do it automatically.
- Moving a file frees no space. The app must say so, and must count space as freed only after permanent deletion.

## The safety exception

`PLAN.md` section 7, rule 3 protects the whole Windows folder. This is the second and last exception. It covers a single `.msi` or `.msp` file directly inside `C:\Windows\Installer` that has passed every check above. It allows only a move into the holding folder, or a return from it.

Express it as its own permission type that only this feature's proof can create. It must not be usable for any other path or action. Do not loosen the general rule.

## Screen

It goes in the existing **Installers** tab on Clean, not in a fourth tab. The tab gets two groups:

1. **Old downloads:** the `.msi` files in Downloads, as already planned.
2. **Unused Windows Installer files:** this feature.

The second group shows:
- Before a check: "Windows keeps installers for apps you have removed. Checking needs administrator permission." with a Check button
- After a check: file name, app name and publisher read from the file, size, date, and why it looks unused. Nothing is ticked
- A line above the list: "If one of these turns out to be needed, an app may not update or uninstall. You can put files back."
- A collapsed "Kept" list with reasons
- A "Held files" list with size, date moved, Put back and Delete permanently
- When the check stopped early: "UpkeepMe could not read the full list of installed apps, so it is not offering any files." with the reason and Check again

Ticked files join the tray. In Review they have their own section, "Move to holding folder", with the note "Frees space once you delete them permanently".