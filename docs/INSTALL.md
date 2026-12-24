# Installing iCloud Base Index Fix 1.3.0

`iCloud Base Index Fix` is one macOS app that keeps the index `<table>.index_containerID_recordID` on `RecordCache(containerID, recordID)` in the per-user CloudKit cache (`~/Library/Caches/CloudKit/cloudd_db/db`). Without an index on `RecordCache(containerID)`, `cloudd` reads the whole table again and again on container updates and iCloud Drive sync crawls. The app creates the index when it is missing and adds it again whenever `cloudd` rebuilds the table.

## The PKG

Download `iCloudBaseIndexFix-1.3.0.pkg` from the Releases page of the GitHub repository. It is a universal binary (`arm64` + `x86_64`) for macOS 26 or later, ad-hoc signed with designated requirement `identifier "us.tolok.icloud-base-index-fix"`.

Open the PKG and follow the installer; an administrator password is needed to install into `/Applications`. The only thing installed is `/Applications/iCloud Base Index Fix.app`, owned by the console user. There is no preinstall or uninstall script and nothing in `/usr/local` or `/Library/LaunchAgents`.

## Setup, once

Postinstall gives the console user ownership of the app, quits earlier copies and opens the installed app once with `installed`. Its setup window asks for **Full Disk Access** once and closes. Grant "iCloud Base Index Fix" Full Disk Access in System Settings > Privacy & Security > Full Disk Access: without it `open()` on the cache returns "Operation not permitted" and the status reads "Waiting for Full Disk Access." On macOS 27 `~/Library/Application Support/com.apple.TCC` does not exist, so do not look for a TCC database there.

The app adds itself to both lists in System Settings > General > Login Items & Extensions, without a button: **Open at Login** (the app) and **Background App Activity** (the service). On macOS 26 the second list is called "App Background Activity". The switch in the app's window is called "Background App Activity", like the list: on means the background work runs; off unregisters the service and removes the app from Open at Login too, because it would do nothing there. When it is off the window says so plainly instead of "Everything is ready".

What you switch off stays off, also after an update: the window switch, "off" in Background App Activity (the window then shows the status RequiresApproval), and an Open at Login entry that you removed yourself in System Settings.

From then on nothing is ever seen: no Dock icon, no dialogs, no questions. No account, key or network access is required, and SQLite is accessed through the system library `/usr/lib/libsqlite3.dylib`.

## What runs in the background

Two items, one worker: the background service does all the work (launchd restarts it after a crash), and the app itself stands in Open at Login, starts at login, makes sure the service runs and ends without a window when all is well. At login with the background switched off the window comes up and says that it is off; when everything is fine there is no window, even if the service needs a few seconds to come up. Only the service does the work: one copy, no Dock icon.

The app's LaunchAgent lives inside the bundle at `Contents/Library/LaunchAgents/us.tolok.icloud-base-index-fix.background.plist` (bundle id `us.tolok.icloud-base-index-fix`, service label `us.tolok.icloud-base-index-fix.background`, version 1.3.0, one executable `Contents/MacOS/iCloud Base Index Fix`). The LaunchAgent starts `/bin/sh`, which execs the executable's `service` command, and takes its own job out of launchd if the app is gone. On macOS 27 a background item is tied to the hash of an ad-hoc signed program; naming `/bin/sh` lets a new version replace the old one without the update being refused (exit 78).

Every 30 seconds `service` makes one cheap read-only check and creates the index only when it is missing. It writes a line to `service.log` only when the outcome changes, and always when an index is created. Safety checks: the database defaults to `~/Library/Caches/CloudKit/cloudd_db/db` (override with `CLOUDD_DB`), only a numeric `dbTableName` from `TOC` for `RecordCache` is used, the index is `<T>.index_containerID_recordID` on `(containerID, recordID)`, and writes use a 15-second busy timeout and touch nothing else.

Logs are in `~/Library/Logs/iCloud Base Index Fix/`: `service.log` (service start, outcome changes, registration and self-removal) and `index.log` (only when an index is actually created). The last outcome is in `~/Library/Application Support/iCloud Base Index Fix/status`, and an explicit switch-off is remembered in `~/Library/Application Support/iCloud Base Index Fix/background-off`. The marker of 1.2.0, `switched-off`, is ignored, so an ordinary installation turns the work on again.

## Verify

```sh
"/Applications/iCloud Base Index Fix.app/Contents/MacOS/iCloud Base Index Fix" check
```

This read-only diagnostic prints the index state; the binary also accepts `index`, `service`, `probe fulldisk`, and `app register | unregister | status`. From a source checkout, `zsh scripts/pkg-check.sh --lists` prints the two lists (Open at Login and Background App Activity) as two lines, read from `/private/var/db/com.apple.backgroundtaskmanagement/`; the full `zsh scripts/pkg-check.sh` verifies an installed app and its service.

## Update

Run the new PKG over the old one. The app bundle is replaced, both login items are renewed (their records hold the code hash of the app), the `/bin/sh` LaunchAgent starts the new executable, and the existing SQLite index is kept. What you switched off stays off.

## Uninstall

Move `/Applications/iCloud Base Index Fix.app` to the Trash; no administrator password is needed. The running service notices the missing bundle, moves its own logs and Application Support folder to `~/.Trash`, unregisters its LaunchAgent and exits. If an entry for the app still stands in Open at Login, remove it there. The SQLite index stays until `cloudd` recreates its cache.
