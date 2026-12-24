#!/bin/zsh
# Verify the installed app on any Mac, without changing anything.
# With --full, also run the destructive checks (kill, unregister, move to Trash).
#
#   zsh scripts/pkg-check.sh [--full]
set -euo pipefail

full=0
[[ ${1:-} == --full ]] && full=1
lists_only=0
[[ ${1:-} == --lists ]] && lists_only=1
here=${0:A:h}
repo=${here:h}
names="$repo/src/names.rs"
const() {
  /usr/bin/sed -n "/^pub const $1: /,/^};/ {s/.*None => *\"\([^\"]*\)\".*/\1/p;}" "$names" | /usr/bin/head -1
}
name=$(const NAME)
id=$(const ID)
service=$(const SERVICE)
plist=$(const PLIST)
version=$(/usr/bin/sed -n 's/^version *= *"\(.*\)"/\1/p' "$repo/Cargo.toml" | /usr/bin/head -1)
[[ -n $name && -n $id && -n $service && -n $plist && -n $version ]] || { print -u2 "pkg-check: cannot read NAME, ID, SERVICE, PLIST or version"; exit 1; }

# The two login item lists of this user, read from the BackgroundItems store.
# Prints one line per list; returns 0 when each record exists once and is
# enabled, 1 when one is missing, repeated or switched off. An unreadable file
# is reported as "not checked" and is not a failure.
lists() {
  local guid file out rc=0
  guid=$(/usr/bin/dscl . -read "/Users/$(/usr/bin/id -un)" GeneratedUID 2>/dev/null | /usr/bin/awk '{print $2}')
  local -a files
  files=()
  if [[ -n ${guid:-} ]]; then
    files=(/private/var/db/com.apple.backgroundtaskmanagement/BackgroundItems-v*-"$guid".btm(N))
  fi
  if [[ ${#files} -eq 0 ]]; then
    print "Open at Login: not checked (no BackgroundItems file)"
    print "Background App Activity: not checked (no BackgroundItems file)"
    return 0
  fi
  file=${${(on)files}[-1]} # highest version number, e.g. v18 over v16
  out=$(/usr/bin/python3 - "$file" "$id" "$service" <<'PY'
import plistlib, sys

path, bundle_id, service = sys.argv[1:4]
wanted = [
    ("Open at Login", "2." + bundle_id),
    ("Background App Activity", "8." + service),
]
BITS = ((1, "enabled"), (2, "allowed"), (8, "notified"))

def load(path):
    with open(path, "rb") as f:
        data = plistlib.load(f)
    objects = data["$objects"]
    def resolve(value):
        return objects[value.data] if isinstance(value, plistlib.UID) else value
    root = resolve(data["$top"]["userStore"])
    return [resolve(r) for r in resolve(root["records"])["NS.objects"]], resolve

try:
    records, resolve = load(path)
except Exception as error:
    for label, _ in wanted:
        print(f"{label}: not checked ({error})")
    sys.exit(0)

bad = 0
for label, identifier in wanted:
    found = [r for r in records if resolve(r.get("identifier")) == identifier]
    if len(found) != 1:
        print(f"{label}: {len(found)} records for {identifier}, wanted exactly one")
        bad = 1
        continue
    disposition = int(found[0].get("disposition", 0))
    names = ", ".join(name for bit, name in BITS if disposition & bit) or "none"
    print(f"{label}: {'on' if disposition & 1 else 'off'} - {identifier}, disposition {disposition} ({names})")
    if not disposition & 1:
        bad = 1
sys.exit(bad)
PY
) || rc=$?
  if [[ -z $out ]]; then
    print "Open at Login: not checked (could not read the BackgroundItems file)"
    print "Background App Activity: not checked (could not read the BackgroundItems file)"
    return 0
  fi
  print -r -- "$out"
  return $rc
}

if [[ $lists_only == 1 ]]; then
  lists
  exit $?
fi

APP="/Applications/$name.app"
BIN="$APP/Contents/MacOS/$name"
PLIST="$APP/Contents/Library/LaunchAgents/$plist"
check_log="$HOME/Library/Logs/$name-check.log"
mkdir -p "$HOME/Library/Logs"
log() { print -r -- "$(date -u '+%Y-%m-%dT%H:%M:%SZ') $1" | /usr/bin/tee -a "$check_log"; }
fail() { log "FAIL: $1"; print -u2 -- "pkg-check: $1"; exit 1; }
uid=$(/usr/bin/id -u)
log "start: name=$name id=$id service=$service version=$version full=$full"

# 1. Files, signature, one universal executable, plists, no Dock icon.
for f in "$BIN" "$APP/Contents/Info.plist" "$APP/Contents/Resources/$name.icns" "$PLIST"; do
  [[ -e $f ]] || fail "bundle file missing: $f"
done
files=$(/usr/sbin/pkgutil --files "$id" 2>/dev/null || true)
[[ -n $files ]] || fail "pkgutil found no installed files for $id"
for f in ${(f)files}; do
  [[ $f == "Applications" || $f == "Applications/$name.app"* ]] || fail "PKG installed something outside the app: $f"
done
execs=$(/usr/bin/find "$APP/Contents/MacOS" -type f -perm +111 | /usr/bin/wc -l | /usr/bin/tr -d ' ')
[[ $execs == 1 ]] || fail "expected one executable in Contents/MacOS, found $execs"
archs=$(/usr/bin/lipo -archs "$BIN")
[[ $archs == *arm64* && $archs == *x86_64* ]] || fail "binary not universal: $archs"
/usr/bin/codesign -v --deep --strict "$APP" || fail "app signature invalid"
req=$(/usr/bin/codesign -d -r- "$APP" 2>&1)
[[ $req == *"identifier \"$id\""* ]] || fail "designated requirement missing: $req"
/usr/bin/plutil -lint "$APP/Contents/Info.plist" "$PLIST" >/dev/null || fail "plist lint failed"
[[ $(/usr/bin/plutil -extract CFBundleShortVersionString raw -o - "$APP/Contents/Info.plist") == "$version" ]] || fail "bundle version mismatch"
[[ $(/usr/bin/plutil -extract LSUIElement raw -o - "$APP/Contents/Info.plist") == "true" ]] || fail "LSUIElement is not true"
[[ $(/usr/bin/plutil -extract Label raw -o - "$PLIST") == "$service" ]] || fail "LaunchAgent label mismatch"
[[ $(/usr/bin/plutil -extract AssociatedBundleIdentifiers.0 raw -o - "$PLIST") == "$id" ]] || fail "LaunchAgent associated bundle id mismatch"
[[ $(/usr/bin/plutil -extract ProcessType raw -o - "$PLIST") == "Background" ]] || fail "LaunchAgent ProcessType mismatch"
[[ $(/usr/bin/plutil -extract ProgramArguments.0 raw -o - "$PLIST") == "/bin/sh" ]] || fail "LaunchAgent does not start with /bin/sh"
shell=$(/usr/bin/plutil -extract ProgramArguments.2 raw -o - "$PLIST")
[[ $shell == *'/bin/launchctl bootout "gui/$(/usr/bin/id -u)/'"$service"'"'* && $shell == *'exec "$0" service'* ]] || fail "LaunchAgent shell command mismatch"
[[ $(/usr/bin/plutil -extract ProgramArguments.3 raw -o - "$PLIST") == "$BIN" ]] || fail "LaunchAgent program path mismatch"
if /usr/bin/plutil -extract BundleProgram raw -o - "$PLIST" >/dev/null 2>&1; then
  fail "LaunchAgent still has BundleProgram"
fi
log "bundle: files, one universal executable ($archs), signature, requirement and plists OK"

# 2. Service registered and running.
state() { /bin/launchctl print "gui/$uid/$service" 2>/dev/null || true; }
pid_of() { print -r -- "$1" | /usr/bin/awk '/pid = / {print $3; exit}'; }
s=$(state)
[[ $s == *'state = running'* ]] || fail "service not running: ${s:-not loaded}"
pid=$(pid_of "$s")
[[ -n ${pid:-} ]] || fail "no service pid"
log "service running: pid=$pid"

# 3. Index present (read-only diagnostics, no database modification).
check_out=$("$BIN" check 2>&1) || fail "check failed: $check_out"
while IFS= read -r line; do log "check: $line"; done <<< "$check_out"
[[ $check_out == *'Index on (containerID, recordID): present'* ]] || fail "index not present"

# 4. Exactly one copy known to LaunchServices, and it is the installed app.
ls_dump=$(/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister -dump 2>/dev/null || true)
copies=$(print -r -- "$ls_dump" | /usr/bin/awk -v id="$id" '
  /^-----/ { p = ""; next }
  /^path:/ {
    p = $0; sub(/^path:[[:space:]]*/, "", p);
    sub(/[[:space:]]*\(0x[0-9a-fA-F]+\)[[:space:]]*$/, "", p); next
  }
  /^identifier:/ { if ($2 == id && p != "") print p   }' | /usr/bin/sort -u)
count=$(print -r -- "$copies" | /usr/bin/sed '/^$/d' | /usr/bin/wc -l | /usr/bin/tr -d ' ')
[[ $count == 1 ]] || fail "expected one LaunchServices copy of $id, found $count: ${copies//$'\n'/; }"
[[ $copies == "$APP" ]] || fail "LaunchServices copy is $copies, expected $APP"
log "LaunchServices knows one copy: $copies"

# 5. No setup window process (the service command ends in " service").
windows=()
for line in ${(f)"$(/usr/bin/pgrep -U "$uid" -fl "$BIN" 2>/dev/null || true)"}; do
  cmd=${line#* }
  if [[ $cmd == "$BIN" ]]; then
    windows+=("$line")
  fi
done
[[ ${#windows} -eq 0 ]] || fail "window process still running: ${windows[*]}"
log "no window process"

# 6. No new crash report since the app was installed.
reports="$HOME/Library/Logs/DiagnosticReports"
if [[ -d $reports ]]; then
  crashes=$(/usr/bin/find "$reports" -maxdepth 1 -type f -newer "$APP/Contents/Info.plist" \
    \( -name "$name*" -o -name "${name// /-}*" -o -name "*$id*" \) -print || true)
  [[ -z $crashes ]] || fail "new crash report: ${crashes//$'\n'/; }"
fi
log "no new crash report"

# 7. Both lists: the app in Open at Login and the service in Background App Activity.
lists_out=$(lists) || lists_rc=$?
while IFS= read -r line; do log "lists: $line"; done <<< "$lists_out"
[[ ${lists_rc:-0} == 0 ]] || fail "Open at Login and Background App Activity are not both on (see above)"

if [[ $full == 1 ]]; then
  # Destructive checks only on request.
  /bin/kill "$pid" || fail "cannot kill service pid $pid"
  newpid=""
  for i in $(/usr/bin/seq 1 30); do
    s=$(state)
    if [[ $s == *'state = running'* ]]; then
      cand=$(pid_of "$s")
      if [[ -n ${cand:-} && $cand != "$pid" ]]; then newpid=$cand; break; fi
    fi
    /bin/sleep 0.5
  done
  [[ -n $newpid ]] || fail "service did not come back after kill"
  log "crash recovery: $pid -> $newpid"
  "$BIN" app unregister || fail "app unregister failed"
  for i in $(/usr/bin/seq 1 30); do
    [[ $(state) != *'state = running'* ]] && break
    /bin/sleep 0.5
  done
  [[ $(state) != *'state = running'* ]] || fail "service still running after app unregister"
  "$BIN" app register || fail "app register failed"
  for i in $(/usr/bin/seq 1 30); do
    [[ $(state) == *'state = running'* ]] && break
    /bin/sleep 0.5
  done
  [[ $(state) == *'state = running'* ]] || fail "service did not return after app register"
  log "app unregister and register OK"
  mkdir -p "$HOME/.Trash"
  /bin/mv "$APP" "$HOME/.Trash/$name.app-$$" || fail "could not move app to Trash"
  log "moved app to Trash; waiting for self-removal"
  gone=0
  for i in $(/usr/bin/seq 1 120); do
    running=$(/usr/bin/pgrep -fl "$APP" || true)
    s=$(state)
    if [[ -z $running && -z $s && ! -e "$HOME/Library/Logs/$name" ]]; then
      gone=1
      break
    fi
    /bin/sleep 1
  done
  [[ $gone == 1 ]] || fail "self-removal left a process, launchd job or log folder"
  log "self-removal complete"
fi
log "OK"
