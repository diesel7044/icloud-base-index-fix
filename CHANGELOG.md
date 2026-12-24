# Changelog

What changed in each version, which problems it had and how they were fixed. Newest first.

| Version | Date | In one line |
| --- | --- | --- |
| **1.3.0** | 2026-12-22 | The switch means background work; the app adds itself to both lists |
| **1.2.0** | 2026-12-22 | New name; set up once, then never seen |
| 1.1.1 | 2026-12-22 | Guided setup window (as iCloud CPU Fix) |
| 1.1.0 | 2026-12-22 | First Rust app (as iCloud CPU Fix) |
| 1.0.0 | 2026-12-12 | Shell scripts and a LaunchAgent |

## 1.3.0 (2026-12-22)

**Problem 1:** the switch said "Start at login", so the user turned it off when they only wanted to stop the start at login - and the whole program stopped.
**Cause:** the switch was named after one effect, while it really unregistered the background service.
**Fix:** it is called "Background App Activity", the same name as the list in System Settings, and a line under it says what on and off mean. Turning it off really turns the background work off, and the window says so plainly.

**Problem 2:** the app did not stand in Open at Login, and an entry added there by hand did nothing useful.
**Cause:** only the background service was registered; the app itself never was. A record made by hand also holds the code hash of the build it was made for; whether macOS still starts the app from it after an update is not proven.
**Fix:** the app adds itself to Background App Activity and to Open at Login by itself, without a button, and renews the Open at Login record after an update. The service still does all the work; the app only makes sure it runs.

**Problem 3:** after an update the background work stayed off even when the user wanted it on.
**Cause:** 1.2.0 wrote a marker `switched-off` from the misnamed switch, and later starts obeyed it.
**Fix:** the marker is now `background-off`, the old one is ignored, and an ordinary installation turns the work on again. A deliberate off - the window switch, "off" in Background App Activity, or an Open at Login entry removed in System Settings - is still respected after an update.

**Problem 4:** at every login the app repaired a healthy start and could show a window although everything was fine.
**Fix:** at login it waits a few seconds for the service to come up and ends without a window when all is well; the window appears only with a real problem, missing access or a switched-off background.

**Better:** no needless unregister before the first registration (it only wrote "Operation not permitted" to the log).
**Not tried yet:** login start, an update over a running service, a clean Mac, an Intel Mac, macOS 26.

## 1.2.0 (2026-12-22)

The program is called iCloud Base Index Fix: it repairs iCloud's database, the busy processor was only the symptom.

**Problem 1:** the background part did not start after an update, macOS reported a crash (exit 78).
**Cause:** macOS 27 ties a background item to the hash of an ad-hoc signed program, so each new version was a stranger.
**Fix:** the item names the shell of macOS, which hands over to the program. The program notices a new version on disk by itself and restarts as that version.

**Problem 2:** the window asked for Full Disk Access again and again although it was given.
**Cause:** it looked at a file that macOS 27 no longer has.
**Fix:** it opens a protected file that exists on macOS 26 and 27; a fresh child process looks, so no restart is needed.

**Problem 3:** an icon stayed in the Dock.
**Cause:** the window ran as an ordinary app and the process stayed after Done.
**Fix:** no Dock icon at any time; the process ends with the window. After the setup the window closes by itself, and an update shows no window.

**Problem 4:** opening the app restarted the healthy background part, and that restart could fail.
**Fix:** a running service is left alone; "good" means running, not only registered.

**Problem 5:** without access the background part did nothing and said nothing.
**Fix:** every outcome is recorded (in place, no access, no database, busy, error) and the window shows it; "ready" is said only when the index is there.

**Problem 6:** app in the Trash while the background part was not running: macOS tried to start it every 5 seconds for ever.
**Fix:** the item takes itself out when the app is gone.

**Better:** the index is checked every 30 seconds instead of 120; the log cannot grow without end; a copy outside Applications never registers; the build leaves no second runnable copy behind.
**Not tried yet:** a restart of the Mac, a real update, a clean Mac, an Intel Mac, macOS 26.
