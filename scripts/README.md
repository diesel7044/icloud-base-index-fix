# scripts/ - build and verification

- `build.sh` - builds the universal installer `iCloudBaseIndexFix-<version>.pkg`
  on a temporary disk image (build steps in `tmp/target/`); the optional
  `OUT_DIR` (default: the project folder) gets the finished PKG; installs
  nothing.
- `build-universal.sh` - builds the universal (arm64 + x86_64) release
  executable in `tmp/target/universal/`.
- `check-ascii.sh` - checks that source, packaging and scripts are strict ASCII.
- `mkicon.sh` - draws the app icon (`icns`) with system tools.
- `pkg-check.sh` - read-only verification of an installed app; `--lists` prints
  only the two login item lists, `--full` adds the destructive checks.
- `installer/postinstall` - PKG postinstall script: fixes ownership for the
  console user, quits earlier copies, and opens the installed app once.

Names and version come from `../src/names.rs` and `../Cargo.toml`;
`../assets/installer/` holds the installer templates (`__NAME__`, `__ID__`,
`__VERSION__`) and `installer/postinstall` is the postinstall script.
