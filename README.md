# iCloud Base Index Fix

On some macOS systems, iCloud Drive sync becomes slow and the `cloudd` process
uses near 100% CPU for a long time. One known cause is a missing index on the
`RecordCache` table in the per-user CloudKit cache
(`~/Library/Caches/CloudKit/cloudd_db/db`). This small macOS app keeps that
index in place.

This project is not affiliated with Apple.

## Is this your problem?

Symptom: `cloudd` uses high CPU for a long time while iCloud Drive is stuck or
very slow.

```sh
ps -Ao %cpu,comm | /usr/bin/grep '[c]loudd'
```

Optional read-only check (opens the cache in read-only mode, changes nothing).
If it prints no rows, the index is missing:

```sh
/usr/bin/sqlite3 "file:$HOME/Library/Caches/CloudKit/cloudd_db/db?mode=ro" \
  "SELECT name FROM sqlite_master WHERE type='index' AND name LIKE '%.index_containerID_recordID';"
```

If the database file does not exist, this fix does not apply to this user.

For more background, see [docs/when-macos-drops-the-index.md](docs/when-macos-drops-the-index.md).

## What it does

- Every 30 seconds it does one cheap read-only check of the CloudKit cache.
- If the `RecordCache(containerID, recordID)` index is missing, it creates the
  index `<table>.index_containerID_recordID`.
- It creates the index again when `cloudd` rebuilds the table.

## What it does not touch

- It does not touch your iCloud files or cloud data.
- It does not change Apple services, accounts, or network settings.
- It does not need a network connection or an account.
- It reads and writes only `~/Library/Caches/CloudKit/cloudd_db/db`, and only to
  add that missing index.
- It uses the system SQLite library (`/usr/lib/libsqlite3.dylib`).

## Requirements

- macOS 26 or later.
- Intel or Apple silicon.
- Full Disk Access for the app (see below).

## Install

1. Download `iCloudBaseIndexFix-1.3.0.pkg` from the Releases page of this
   repository (not from a file inside the source folder).
2. Open the PKG and follow the installer. An administrator password is needed to
   install into `/Applications`.
3. The PKG and the app are ad-hoc signed (bundle id
   `us.tolok.icloud-base-index-fix`). Because the PKG is not notarized, Gatekeeper
   may ask you to confirm opening it.

The installer installs only `/Applications/iCloud Base Index Fix.app`.
See [docs/INSTALL.md](docs/INSTALL.md) for details.

## Full Disk Access

The setup window asks for Full Disk Access once. Grant "iCloud Base Index Fix"
Full Disk Access in System Settings > Privacy & Security > Full Disk Access.

Why: the CloudKit cache is protected by macOS privacy controls. Without Full Disk
Access the app cannot read or update
`~/Library/Caches/CloudKit/cloudd_db/db`, and its status will say
"Waiting for Full Disk Access."

![Setup window, background on](docs/window-on.png)
![Setup window, background off](docs/window-off.png)

## Switch off or remove

- To stop the background work, turn off "Background App Activity" in the app
  window, or turn it off in System Settings > General > Login Items &
  Extensions.
- To remove the app, move `/Applications/iCloud Base Index Fix.app` to the Trash.
  No administrator password is needed.

When the app is moved to the Trash, the running service notices the missing app
bundle, moves its own logs and Application Support folder to `~/.Trash`,
unregisters its LaunchAgent, and exits. If an Open at Login entry remains, remove
it in System Settings.

## What is left behind

- The SQLite index stays in the CloudKit cache until `cloudd` recreates that
  cache.
- After a normal uninstall (move the app to the Trash while the service is
  running), the service moves these to `~/.Trash`:
  - `~/Library/Logs/iCloud Base Index Fix/` (`service.log`, and `index.log` when
    an index was created)
  - `~/Library/Application Support/iCloud Base Index Fix/` (status and
    background-off marker)
- If the service was not running, you can move those folders to the Trash
  yourself.

## Verify after install

```sh
"/Applications/iCloud Base Index Fix.app/Contents/MacOS/iCloud Base Index Fix" check
```

This read-only diagnostic prints the index state and local service state.

## Build from source

Requires a Rust toolchain (macOS 26 SDK). From the repository root:

```sh
export PATH="${RUSTUP_HOME:-$HOME/.rustup}/toolchains/stable-aarch64-apple-darwin/bin:/opt/homebrew/bin:$PATH"
cargo test
zsh scripts/build.sh [OUT_DIR]
```

`zsh scripts/build.sh [OUT_DIR]` builds a universal (`arm64` + `x86_64`) PKG.
By default it writes `iCloudBaseIndexFix-1.3.0.pkg` to the project root (or to
`OUT_DIR` if given). Build steps run in `tmp/`; the script installs nothing.

The source is in [src/](src/), build scripts are in [scripts/](scripts/), and
installer templates are in [assets/](assets/).

## License

MIT. See [LICENSE](LICENSE) and [THIRD-PARTY-LICENSES.md](THIRD-PARTY-LICENSES.md).

## Contact

mike@tolok.us
