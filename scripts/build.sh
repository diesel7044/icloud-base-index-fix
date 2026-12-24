#!/bin/zsh
# Build <NameWithoutSpaces>-<version>.pkg; every build step stays in tmp/.
# Installs nothing. The app is assembled on a disk image that is detached on exit,
# so no runnable copy of the app is ever left on the Mac.
# The finished PKG is copied to OUT_DIR (default: this project's root);
# OUT_DIR is unchanged if the build fails.
#
#   zsh scripts/build.sh [OUT_DIR]      example: zsh scripts/build.sh tmp/out
set -euo pipefail
here=${0:A:h}
repo=${here:h}
out_dir=${1:-$repo}
export PATH="${RUSTUP_HOME:-$HOME/.rustup}/toolchains/stable-aarch64-apple-darwin/bin:/opt/homebrew/bin:$PATH"
export COPYFILE_DISABLE=1
mkdir -p "$repo/tmp"
export TMPDIR="$repo/tmp"

names="$repo/src/names.rs"
default_of() {
  /usr/bin/sed -n "/^pub const $1: /,/^};/ {s/.*None => *\"\([^\"]*\)\".*/\1/p;}" "$names" | /usr/bin/head -1
}
version=$(/usr/bin/sed -n 's/^version *= *"\(.*\)"/\1/p' "$repo/Cargo.toml" | /usr/bin/head -1)
bin=$(/usr/bin/sed -n '/^\[\[bin\]\]/,$ {s/^name *= *"\(.*\)"/\1/p;}' "$repo/Cargo.toml" | /usr/bin/head -1)
name=$(default_of NAME)
id=$(default_of ID)
service=$(default_of SERVICE)
plist=$(default_of PLIST)
install_location="/"
pkg_name=${name// /}
[[ -n $name && -n $id && -n $service && -n $plist && -n $version && -n $bin ]] || { print -u2 "build: cannot read NAME, ID, SERVICE, PLIST, version or bin"; exit 1; }
/bin/mkdir -p "$out_dir"

export CARGO_TARGET_DIR="$repo/tmp/target"
# Keep build-machine paths out of the installed binary (panic/file! strings).
cargo_home=${CARGO_HOME:-$HOME/.cargo}
home_cargo="$HOME/.cargo"
home_cargo_registry="$home_cargo/registry"
cargo_home_registry="$cargo_home/registry"
typeset -a remap_pairs remap_flags
remap_pairs=(
  "$home_cargo_registry:/cargo/registry"
  "${home_cargo_registry:A}:/cargo/registry"
  "$cargo_home_registry:/cargo/registry"
  "${cargo_home_registry:A}:/cargo/registry"
  "$home_cargo:/cargo"
  "${home_cargo:A}:/cargo"
  "$cargo_home:/cargo"
  "${cargo_home:A}:/cargo"
  "$repo:/src"
  "${repo:A}:/src"
)
typeset -A seen_remap
remap_flags=()
for pair in $remap_pairs; do
  from=${pair%%:*}
  to=${pair#*:}
  [[ -n $from ]] || continue
  [[ -n ${seen_remap[$from]:-} ]] && continue
  seen_remap[$from]=1
  remap_flags+=("--remap-path-prefix=$from=$to")
done
export RUSTFLAGS="${(j: :)remap_flags}"
image="$CARGO_TARGET_DIR/build.dmg"
mkdir -p "$CARGO_TARGET_DIR"
zsh "$repo/scripts/check-ascii.sh"

/usr/bin/hdiutil create -quiet -ov -size 300m -fs APFS -volname IndexFixBuild "$image"
out=$(/usr/bin/hdiutil attach -nobrowse "$image" 2>/dev/null | /usr/bin/sed -n 's|.*\(/Volumes/.*\)|\1|p')
[[ -d $out ]] || { print -u2 "build: build image did not attach"; exit 1; }
detach() { /usr/bin/hdiutil detach -quiet "$out" >/dev/null 2>&1 || true; }
trap detach EXIT

zsh "$repo/scripts/build-universal.sh"
universal="$CARGO_TARGET_DIR/universal/$bin"
archs=$(/usr/bin/lipo -archs "$universal")
[[ $archs == *arm64* && $archs == *x86_64* ]] || { print -u2 "build: not universal: $archs"; exit 1; }

app="$out/root/Applications/$name.app"
/bin/mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources" "$app/Contents/Library/LaunchAgents"
/bin/mkdir -p "$out/scripts" "$out/resources"
macos="$app/Contents/MacOS/$name"
/usr/bin/ditto --noqtn --noacl "$universal" "$macos"
/bin/chmod 755 "$macos"
subst() { /usr/bin/sed -e "s/__NAME__/$1/g" -e "s/__ID__/$2/g" -e "s/__SERVICE__/$3/g" -e "s/__VERSION__/$4/g"; }
subst "$name" "$id" "$service" "$version" < "$repo/assets/installer/Info.plist" > "$app/Contents/Info.plist"
subst "$name" "$id" "$service" "$version" < "$repo/assets/installer/__ID__.plist" > "$app/Contents/Library/LaunchAgents/$plist"
/bin/chmod 644 "$app/Contents/Library/LaunchAgents/$plist"
/bin/sh "$repo/scripts/mkicon.sh" "$out/$name.icns"
/usr/bin/ditto --noqtn --noacl "$out/$name.icns" "$app/Contents/Resources/$name.icns"
/usr/bin/ditto --noqtn --noacl "$repo/LICENSE" "$app/Contents/Resources/LICENSE"
/usr/bin/ditto --noqtn --noacl "$repo/THIRD-PARTY-LICENSES.md" "$app/Contents/Resources/THIRD-PARTY-LICENSES.md"
# Only postinstall; no preinstall, no scripts inside the bundle.
subst "$name" "$id" "$service" "$version" < "$repo/scripts/installer/postinstall" > "$out/scripts/postinstall"
/bin/chmod 755 "$out/scripts/postinstall"
subst "$name" "$id" "$service" "$version" < "$repo/assets/installer/component.plist" > "$out/component.plist"
subst "$name" "$id" "$service" "$version" < "$repo/assets/installer/conclusion.html" > "$out/resources/conclusion.html"
subst "$name" "$id" "$service" "$version" < "$repo/assets/installer/distribution.xml" > "$out/distribution.xml"

req="designated => identifier \"$id\""
/usr/bin/codesign --force -s - -i "$id" -r="$req" "$macos"
/usr/bin/codesign --force --deep -s - -i "$id" -r="$req" "$app"
/usr/bin/codesign -v --deep --strict "$app"
/usr/bin/codesign -d -r- "$app"
/usr/bin/plutil -lint "$app/Contents/Info.plist" "$app/Contents/Library/LaunchAgents/$plist"

# No extended attributes, .DS_Store or AppleDouble files in the payload.
/usr/bin/find "$out/root" -type f -print0 | /usr/bin/xargs -0 -n 1 /usr/bin/xattr -c >/dev/null 2>&1 || true
junk=$(/usr/bin/find "$out/root" \( -name '.DS_Store' -o -name '._*' \) -print)
[[ -z $junk ]] || { print -u2 "build: unwanted files:\n$junk"; exit 1; }

/usr/bin/pkgbuild \
  --root "$out/root" \
  --identifier "$id" \
  --version "$version" \
  --scripts "$out/scripts" \
  --filter '(^|/)\._' \
  --filter '(^|/)\.DS_Store' \
  --component-plist "$out/component.plist" \
  --install-location "$install_location" \
  "$out/$id-component.pkg"

# On macOS 27 every file in Documents carries com.apple.provenance, which pkgbuild
# turns into AppleDouble (._) entries in the Bom and Payload. Rebuild both without
# them so the installer never writes sidecars that break the app signature.
comp="$out/expand-comp"
/usr/sbin/pkgutil --expand-full "$out/$id-component.pkg" "$comp"
/usr/bin/lsbom "$comp/Bom" | /usr/bin/grep -v -E '(^|/)\._' > "$out/bom.txt"
/usr/bin/mkbom -i "$out/bom.txt" "$comp/Bom"
/bin/mv "$comp/Payload" "$out/payload-tree"
(cd "$out/payload-tree" && /usr/bin/tar --format cpio --no-xattrs --owner 0 --group 0 -cf - . | /usr/bin/gzip -c > "$comp/Payload")
/bin/mv "$comp/Scripts" "$out/scripts-tree"
(cd "$out/scripts-tree" && /usr/bin/tar --format cpio --no-xattrs --owner 0 --group 0 -cf - . | /usr/bin/gzip -c > "$comp/Scripts")
(cd "$comp" && /usr/bin/xar --compression none --prop-exclude com.apple.provenance -c -f "$out/$id-component.pkg" Bom Payload Scripts PackageInfo)

pkg="$out/$pkg_name-$version.pkg"
/usr/bin/productbuild \
  --distribution "$out/distribution.xml" \
  --package-path "$out" \
  --resources "$out/resources" \
  "$pkg"
if /usr/sbin/pkgutil --payload-files "$pkg" | /usr/bin/grep -E '(^|/)\._|(^|/)\.DS_Store'; then
  print -u2 "build: PKG holds unwanted files"
  exit 1
fi

# The finished installer is copied to OUT_DIR; older installers are left in place.
final="$out_dir/$pkg_name-$version.pkg"
/bin/cp "$pkg" "$final"
print "pkg: $final"
print "name: $name"
print "id: $id"
print "service: $service"
print "plist: $plist"
print "install location: $install_location"
print "version: $version"
print "archs: $archs"
print "size: $(/usr/bin/stat -f '%z' "$final") bytes"
print "sha256: $(/usr/bin/shasum -a 256 "$final" | /usr/bin/cut -c1-64)"
