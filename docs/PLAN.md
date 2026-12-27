# Plan: drive your computer with a game controller

Working title only; the name is still open. Written 2026-12-25.

## What we're building

A free, open source app for Windows, macOS and Linux that lets a game controller do everything a mouse and keyboard does on the desktop, then gets out of the way when a game starts.

It's for two groups, and neither is an afterthought:

- **People who can't comfortably use a mouse and keyboard.** For them this is how they use the computer. It has to be dependable, work with one hand, and never leave them stuck.
- **People on a couch.** For them it has to be instant, readable from across a room, and need no setup.

### Principles

1. **Never strand the user.** No stuck keys, no dead ends. Everything, including our own settings, works with only a controller.
2. **Out of the way in games.** A false "on" in a game is worse than a false "off" on the desktop. Turning it back on is always one chord.
3. **Works before it's configured.** Plug in, press a button, go.
4. **Actions, not keystrokes.** Users pick "Switch window", not `Alt+Tab`. Each OS supplies its own way of doing it.
5. **Private.** No account, no telemetry, no typed text in logs. The update check is the only network use, and it can be turned off.

## What we learned from Lounger

From reading [Lounger](https://github.com/divyanshchandhok/lounger) v0.1.0 (MIT or Apache-2.0). We haven't run it, so behavior described here comes from its code and its dependencies' documentation.

### Worth reusing, with its notices kept

| Part | Why |
|---|---|
| `bindings.rs` | Clean press/hold/release model. Handles auto-repeat, layers, and sticks used as buttons |
| `profile.rs` | Controller Companion profile reader and writer |
| `keyboard.rs` | Turns stick angle into continuous rotation. The basis of the spiral |
| `output/uinput.rs` | Linux output with high-resolution scrolling |
| `window.rs` | Focused-app detection on Windows, Hyprland, Sway and X11 |
| Overlay as its own process | A crash or stall in drawing can't stop input |

### Gaps to avoid inheriting

| Gap | Effect | Phase |
|---|---|---|
| Uses gilrs' default Windows backend, which gilrs' README says needs a focused window | Controller input likely stops when another app has focus, which is the whole job | 0 |
| macOS always reports "not fullscreen" | Never pauses for games on a Mac | 4 |
| Linux typing assumes a US layout and ASCII | Wrong or missing characters elsewhere | 3 |
| Windows shortcuts reused on macOS (`Alt+Tab`, `Win+M`) | Task switching and "show desktop" don't do what they say | 1 |
| Whole-notch scrolling on Windows and macOS; no horizontal scroll | Coarse, jumpy scrolling | 1 |
| Straight-line stick response, with acceleration only past 95% tilt | Hard to be both fast and precise | 1 |
| Loops at about 120 Hz even when nothing is touched | Wasted battery and CPU | 1 |
| No watchdog for held keys | A crash could leave Ctrl or a mouse button down | 1 |
| Imported profiles can launch programs without approval | A shared profile can run anything | 6 |
| No tray icon, start at login, installer or signing | Not a finished product | 2 |
| No tests for the engine, input or output modules | Regressions go unseen | 1 |

## Beyond Controller Companion

What would make this better, not just open source:

1. **Easier typing.** A plain alphabet with word suggestions, and nothing to learn.
2. **Jump to controls.** Move the pointer straight to the next button or link instead of steering to it. Probably the biggest gain for anyone with limited fine control.
3. **Action ring.** Hold a button and flick to snap windows, change volume, launch apps, take a screenshot or start dictation.
4. **Smarter game detection.** It knows a video from a game, so it stays on for movies.
5. **Any controller.** PlayStation, Switch and Steam controllers without wrappers, plus gyro and touchpad pointing.
6. **Real accessibility options.** One-handed layouts, sticky buttons, dwell click and tremor smoothing.
7. **Feel.** Light rumble ticks as you move through letters, and quiet sounds. Both optional.

## Typing, the signature feature

### A plain alphabet, and words to choose from

Decided 2026-12-26, after building two others: easy to understand the first time beats fast after practice. Petals (point at one of eight, then press one of four buttons) were too much to learn, and a spiral with everything on it was too much to look at. They're on the `petals` and `spiral` branches.

- Y opens a strip along the bottom of the screen, or the top while the pointer is down there. The alphabet is in two rows of 13, with numbers and symbols below. Two rows halve the travel of one: 3.4 moves a letter against 6.7, measured on our own docs.
- One place is lit, and **A takes whatever is lit**. A flick or a d-pad press moves one, holding goes on, and further is faster.
- Words are in a row above: the word as typed, then up to four that go on from it or fix a slip. Up from the top row goes to the word as typed, whatever it is, and A finishes it. The space comes with the next word, as on a phone, and never before a comma. The bumpers go straight to the suggestions.
- Pressing the left stick opens it and closes it, as in Controller Companion. The right stick always scrolls, and pressing it turns capitals on for one letter, or off. Holding it is caps lock. Y isn't used until buttons can be changed.
- It opens at the top, or at the bottom if the text cursor is near the top. Holding View and pushing the right stick moves it between nine places, and dragging it does too. It then opens there until the app is quit. Windows only so far for finding the text cursor.
- Everything on it can be clicked with a mouse too, without taking focus from what's being typed into. An X to close it shows only while a mouse is over it.
- **Nothing typed ever changes unless a word is selected**, and then what was typed is offered beside it. X only ever deletes one letter.
- X deletes, Y is space, B steps back and then closes, Menu is Enter. LT and RT jump to the numbers and symbols. Pressing the left stick is Shift: held, tapped for one, or tapped twice to lock.
- Sentences after the first start with a capital by themselves.
- No suggestions in password boxes, or until it's known not to be one. What's typed is kept only in memory, and only while the keyboard is open.

Next: guessing the next word, more languages and layouts, accents, and learning words for those who turn it on.

### Around it

- **Suggestions:** run on the device from a bundled word list, and learns only if turned on.
- **Your layout:** characters come from the active system layout, including accents and dead keys.
- **Placement:** appears near the text cursor without covering it, and falls back to the lower center.
- **Passwords:** suggestions and learning are off in password fields. When we can't tell, a button turns them off.
- **Look:** dark glass, one accent color, large type, motion that follows the thumb. Honors reduced motion, high contrast and size settings.

### How we'll know it's better

Published studies give a rough scale. A standard selection keyboard ran from 5.6 to 12.9 words per minute over 20 sessions, against 4.3 to 14.9 for [TwoStick](https://deco.inso.tuwien.ac.at/wp-content/uploads/2009/05/twostick.pdf). A two-stick circular keyboard in VR, [PizzaText](https://xuwenge.github.io/pdf/18/18_PizzaText.pdf), went from 8.6 (novices) to 15.9 (after two hours).

We'll build a small typing test into the app and use it to choose the default. Targets, which are goals and not predictions:

| | First 10 minutes | After 2 hours |
|---|---|---|
| Typing | 6 wpm | 11 wpm |
| Uncorrected errors | under 2% | under 1% |

## Architecture

```text
 controller ─► input ─► engine ─► actions ─► platform output
                          ▲  │
   focused app, game? ────┘  ├─► overlay process   keyboard, ring, hints
                             ├─► tray
                             └─► settings process  only while open

 Windows only, optional: secure helper (SYSTEM) for admin prompts
```

| Crate | Job |
|---|---|
| `core` | Engine, bindings, profiles, typing. No OS calls and no clock: input and time go in, actions come out |
| `input` | Controllers |
| `platform` | Pointer, keys, focused app, game detection, active keyboard layout |
| `overlay` | Draws the keyboard, ring and hints |
| `app` | Tray, lifecycle, updates |
| `settings` | Settings window |
| `secure-win` | The Windows admin-prompt helper |

### Decisions

| Decision | Choice | Reason |
|---|---|---|
| Controller library | SDL3, confirmed in Phase 0 | Wide controller support and a documented background-input option. Fallback: gilrs with XInput on Windows |
| UI toolkit | [GPUI](https://github.com/zed-industries/gpui) with [GPUI Kit](https://github.com/longbridge/gpui-kit), both Apache-2.0, plus our `gpui-plus` patches | Native Rust, already used in alto. Kit brings 75+ controls, screen reader support through AccessKit, and UI tests that run without a display |
| Settings window | GPUI Kit's styled controls, in a separate process | Costs nothing while closed. Controller navigation is ours to add |
| Overlay | GPUI, custom drawn, confirmed in Phase 0 | It has transparent windows, pop-ups above other windows, and layer-shell on Wayland. Phase 0 must show it never takes focus and lets clicks through on every OS; gaps get patched in `gpui-plus` |
| Drawing on the admin prompt | Minimal native drawing inside the helper | Keeps the code running as SYSTEM small; no UI toolkit there |
| Versions | `gpui` 0.3.0 pinned, as GPUI Kit 1.1 and `gpui-plus` do | All three must move together |
| Core loop | Sleeps when idle, 250 Hz while a stick moves | Smooth when used, free when not |
| Profile format | Our own TOML, plus Controller Companion import | Named actions don't fit the old format |
| License | AGPL-3.0, decided 2026-12-25 | Matches alto, so its code can be used directly. Lounger's MIT/Apache code can be included with its notices kept |

### Reuse from alto

| Need | In alto |
|---|---|
| Reaching the admin prompt | `crates/screen/src/system/native/launcher.rs`, `crates/screen/src/worker/native.rs` |
| Locked-down install and rollback | `crates/screen/src/system/native/install.rs`, `protected.rs` |
| Pointer and keys | `crates/screen/src/{windows,mac,linux}.rs` |
| Windows signing and installer | `.github/workflows/release.yml` (Azure Artifact Signing, Velopack) |
| GPUI app setup and patches | `Cargo.toml`, `crates/app`, and the `gpui-plus` repo |
| Mac signing and notarization | `scripts/bundle-mac.sh`, `scripts/release-build.sh` |

Alto and this project have the same owner and license (AGPL-3.0), so these pieces can be copied or shared as crates. Keep Lounger's notices in `THIRD-PARTY.md` when its code comes in.

## Phases

Each phase ends with something usable and a gate. **Auto** checks run in CI. **Hands-on** checks need a real controller and are recorded in `docs/test-runs/`.

### Phase 0: Settle the risky questions

Small throwaway programs. No product code.

| # | Question | Pass | If it fails |
|---|---|---|---|
| 0.1 | Can we read controllers while another app has focus? | 10 minutes on each OS with every controller on hand, USB and Bluetooth, no lost input | gilrs with XInput, or raw HID |
| 0.2 | Can a SYSTEM helper read a controller and click on a real admin prompt? | Yes and No both work, 20 out of 20 | Try raw HID in the helper; else offer Windows' own setting that keeps prompts on the normal desktop, with its risk explained |
| 0.3 | Can a transparent GPUI overlay stay on top without taking focus? | Typing reaches the app underneath on Windows, macOS, GNOME, KDE and Hyprland | Patch GPUI in `gpui-plus`; else a native window for that desktop |
| 0.4 | What can we do at macOS password and permission prompts? | A written list of what works | Try an optional DriverKit virtual mouse and keyboard, as USB Overdrive does, for only the prompts that need it; else state the limit in onboarding |
| 0.5 | Can we stop Windows menus also reacting to the controller? | Start menu moves once per press | Microsoft's registry switch (admin, reported broken); else detect it and guide the user; no kernel driver by default |
| 0.6 | Are petals promising? | 5 people try a rough petal and spiral; petals win for at least 3 | Refine once, then lead with the spiral |

**Gate:** 0.1 and 0.3 pass. Every other result is written down with a decision.

### Phase 1: Engine

A command-line build that moves the pointer, clicks, scrolls and sends keys.

- Pointer with a tunable response curve, precision trigger, and correct dragging
- Smooth scrolling, vertical and horizontal
- Named actions with a version for each OS
- Layers, tap versus hold, double tap and chords
- Our own Switch 2 Pro wake-up on macOS, since SDL's needs admin rights there. Working in `spikes/pad-probe`
- D-pad keeps the first direction until release, for menus and arrow keys, and changes only once another direction has been held alone for about 80 ms (adjustable). Diagonals stay available as a setting
- Defaults that fit the controller's own controls. An N64 pad has no right stick, stick clicks or ABXY diamond, so scrolling needs another way in
- Notice a controller that connects but never sends anything, and say what to try. An 8BitDo Pro 2 in S mode does this over USB; D mode works
- Triggers that learn their real range, per controller and per trigger. An Elite 2 on hand tops out at 12% on one profile
- Works with several controllers, hot-plugging, sleep and wake
- Watchdog: a separate process releases everything if the engine dies
- Record and replay of controller input

**Auto**
- [ ] Replaying a recording gives identical actions every time, on all three OSes
- [ ] For 10,000 random inputs with disconnects, pauses and profile switches, nothing is ever left held
- [ ] Every default action has a mapping on every OS
- [ ] Replaying `docs/test-runs/0.1-switch2-dpad-raw.txt` gives exactly one direction for each of its 21 d-pad presses
- [ ] A controller that drops out mid-press, twice within seconds, leaves no key or mouse button held, and works again without restarting the app or repeating setup
- [ ] A trigger that only reaches 10% still clicks once per pull, and one resting at up to 5% never clicks
- [ ] All sample Controller Companion profiles import, and unsupported lines are reported

**Hands-on**
- [ ] Kill the engine while Ctrl and left click are held: both release within 250 ms
- [ ] Button to click under 15 ms at the 95th percentile
- [ ] Idle CPU under 0.1%; under 2% while moving
- [ ] Hit 20 small targets as fast as Controller Companion or faster

### Phase 2: A real app, signed and installable

Early on purpose: signing, permissions and updates hide surprises.

- Tray or menu bar icon showing on, paused or no controller
- Start at login, single instance, clean quit
- Back+Start to pause, with a brief on-screen message and optional sound
- Help overlay of the current buttons, using the right glyphs for the controller
- First-run guide, including the macOS Accessibility and Linux device permissions
- Windows installer (signed), macOS DMG (notarized, Intel and Apple silicon), Linux deb, rpm and AppImage
- Signed updates that can roll back
- One-click diagnostics file with nothing typed in it

**Auto**
- [ ] CI builds, signs and verifies every package
- [ ] Install, update, roll back and uninstall on clean machines leaves nothing behind

**Hands-on**
- [ ] A new user goes from download to clicking a link in under 2 minutes, using only a controller after install
- [ ] No unknown-developer block from Gatekeeper; SmartScreen result recorded
- [ ] One full day of normal use on each OS without a restart

**Release: private alpha.**

### Phase 3: Typing

- The alphabet and its words
- Suggestions, active system layout, accents, symbols, emoji
- Placement near the text cursor, themes, rumble ticks
- Built-in typing test, with results kept on the device

**Auto**
- [ ] Every character on US, UK, German, French, Danish, Spanish and Russian layouts types correctly on each OS
- [ ] Image tests for every theme and size
- [ ] Suggestions appear within 30 ms
- [ ] Typed text never appears in logs or diagnostics

**Hands-on**
- [ ] At least 8 people, including 2 or more with a motor disability, meet the first-10-minutes targets
- [ ] Readable from 3 meters on a 1080p TV

**Release: public alpha.**

### Phase 4: Knows when to step aside

- Combines signals: fullscreen state, installed game libraries (Steam, Epic, GOG, Xbox), known video apps, Steam Big Picture
- Always on, always off or automatic, for each app, remembered
- Says why it paused, with one press to override
- Profiles that switch with the focused app
- Detects Steam's own desktop controls and helps turn off the double input (built 2026-12-27, not yet tried with Steam. It goes by what Steam does: on Windows, clicks and movement another program sent, and on a Mac, the program macOS says sent them, only while the controller is used, and only if they stop when it does. Keys aren't looked at)
- Focused-app support on GNOME through a small extension

**Auto**
- [ ] The decision logic passes a table of recorded window states, including borderless games, fullscreen browsers, video players, screen sharing and multiple monitors
- [ ] Switching apps with a button held never leaks a press into the new app

**Hands-on**
- [ ] 20 games per OS where available: off before the menu appears, back on after quitting, at least 19 correct
- [ ] 10 video cases, including browser fullscreen and Discord: stays on in all 10
- [ ] No input reaches a game while paused

### Phase 5: Windows admin prompts

An optional install, off by default. The security rules come first:

- The helper **reads the controller itself**. It accepts no clicks, keys or bindings from the normal app, so malware running as you can't use it to press Yes
- Fixed controls on the prompt: move, click, type, cancel. No custom actions, no launching
- Yes needs a deliberate press after the prompt has settled, and all buttons must be released first
- Runs only from a folder that only administrators can change, with signed files
- Only acts on Windows' own `consent.exe`, and stops when the prompt closes
- Standard accounts can type an administrator's password; the overlay keeps nothing
- The lock screen comes later, as its own switch
- Apps running as administrator are handled with a signed UIAccess build

Known limit to document: software that can create a virtual controller could still feed the helper. Installing such a driver normally needs administrator rights. We'll test ignoring virtual devices.

**Auto**
- [ ] The helper refuses to start if its folder, signature or parent process is wrong
- [ ] Fuzzing its only inputs never causes a crash or a click

**Hands-on**
- [ ] Yes, No and password entry work on Windows 10 and 11, at both usual prompt settings
- [ ] A program running as the user tries every channel we can think of and can't answer a prompt
- [ ] Outside security review finished before it leaves beta
- [ ] Uninstalling removes the service and everything it changed

### Phase 6: Settings people enjoy using

**Back buttons and changing buttons**, set by the user 2026-12-26. Next after 0.3.1, in this order:

1. **Back buttons work on the desktop** (built 2026-12-27, not yet tried by hand)**.** To start with: the upper two are left and right click, and the lower two open the keyboard and press Enter. While typing they're the letter, a space, close and Enter.
2. **Every button can be changed**, back buttons included (built 2026-12-27: choose it in settings, then choose an action. In settings and setup the D-pad moves the pointer from control to control, and back and forward go through the tabs. A button can also be chosen by pressing it on the controller). There's always a way to pause and to reach settings, whatever's been changed.

3. **One-handed layouts** (built 2026-12-27, not yet tried by hand). Left and right are the same layout by position, one press at a time, and the other half does nothing. To find out from people who need it: whether pressing the stick to open the keyboard is too much of a challenge, and whether holding View or Menu for a second gets in the way in games.

**Updates and Homebrew**, asked for by the user 2026-12-27, and in 0.4.0. Updating is tried end to end on both with test builds; the first real one will be the version after 0.4.0. The same way as Alto, whose releases already do it, and simpler where one app allows:

1. **Packages.** Windows' installer is made with Velopack already; the release keeps its update package too. On a Mac, Velopack packs our own `.app` with no installer of its own (`--noInst`), which puts its updater inside, and the DMG is made from what comes out.
2. **Looking.** Soon after starting and every few hours, the app reads the newest release from GitHub. Settings has a switch, and nothing else uses the network.
3. **Trusting.** Before anything is put in place, the program inside must be signed by Awesome Machinery, by Apple's certificate on a Mac and Microsoft's on Windows, and be newer than this one. So a changed release on GitHub alone isn't enough.
4. **Installing.** Never while the controller is in use, a game is on or the keyboard is open. Velopack's updater replaces the app and starts it again. A new one that keeps stopping in its first minute is swapped back.
5. **Homebrew.** Our own tap, written by the release script with the version and checksum, with `auto_updates true`. Homebrew's main list wants 225 stars when the owner submits, and a repository over 30 days old, so that's for later.

- Fully usable with a controller, from the couch
- Press a button on the controller to select it, then choose an action by name and category
- Try changes live, with undo
- Setup by goal: couch, one-handed left, one-handed right, low fine control, media
- Profiles as files you can share. Any that launch programs must be approved, with the exact command shown

**Auto**
- [ ] A scripted controller can reach and change every setting, in GPUI Kit's headless tests
- [ ] Every control in the accessibility tree has a role and a name
- [ ] An imported profile can't launch anything before approval

**Hands-on**
- [ ] 5 new users remap a button and add an app profile without help
- [ ] Usable with NVDA, VoiceOver and Orca

**Release: beta.**

### Phase 7: Precision and accessibility

- **Jump to controls:** flick to the next button, link or field, using each system's accessibility information. Falls back to the plain pointer
- **Action ring:** hold and flick; editable
- **Dwell click**, sticky buttons, click lock for dragging
- **Tremor smoothing**, separate sensitivity by direction, adjustable hold times
- Complete one-handed layouts for each hand, including typing and pausing
- Gyro and touchpad pointing where the controller has them
- Start the system's dictation and magnifier
- Spoken letters and actions as an option

**Auto**
- [ ] Jumping picks the expected control in a set of saved screen layouts
- [ ] Every feature is reachable in each one-handed layout

**Hands-on**
- [ ] Jumping reaches a target at least 30% faster than the stick in the top browsers, file managers and settings apps
- [ ] At least 3 people with different motor disabilities use it as their main input for a week. Anything that stops them blocks release

### Phase 8: 1.0

- Every open crash and stuck-input bug fixed
- Translations, starting with the languages Controller Companion had: Russian and Simplified Chinese
- Website, guides, demo video, and winget, Homebrew and Flathub listings where their rules allow it
- Contribution guide, security policy, reproducible test recordings

**Gate**
- [ ] 30 days of beta with no stuck-input reports
- [ ] 99.5% of opted-in beta testers' reported sessions end without a crash
- [ ] All earlier gates pass again on the release build

## Test setup

- **Recordings:** real controller sessions saved as files and replayed through `core`. Most bugs should become a recording and a test.
- **Fake controllers:** a virtual pad on Linux in CI. Windows and macOS need real hardware for the last step.
- **Controllers on hand:** Xbox Elite 2, Steam Controller, PlayStation, 8BitDo, Switch Pro 1 and Switch Pro 2.
- **Controllers to find:** Xbox Adaptive Controller (important for accessibility), Xbox 360.
- **Systems:** Windows 10 and 11, current and previous macOS, and Linux with GNOME, KDE and Hyprland, plus X11.

## Not in 1.0

- Mapping controllers for playing games, back buttons included: Steam Input and AntiMicroX do this well
- Xbox 360 Chatpad: needs a custom driver
- Kernel drivers of any kind
- Phone as a controller
- An online profile store; sharing files comes first

## Open decisions

1. The name: **ControllerEverywhere**, chosen by the user 2026-12-26. Websites, package names and stores looked free that day. Still to do: a trademark check, and registering the websites and GitHub name. One word, set in Baloo 2 (`scripts/make-logo.py`). The logo, chosen the same day: a smiling white controller on coral (`scripts/make-icons.py`).
2. Whether to approach Lounger's author about joining forces.
3. Who can help test, especially people with motor disabilities. Worth starting now, since Phases 0, 3 and 7 depend on them.

## Next

**Building the real app since 2026-12-26**, Mac and Windows first, in this order: pointer, clicks and scrolling with a menu bar or tray icon (built, being tried by hand); installers, settings and starting at sign-in (built; installing, replacing a running copy and uninstalling tried on Windows, unsigned); a signed v0.1.0 (published 2026-12-26); then an alphabet that types, pausing for games, and a newer copy taking over from an older one (built, tried on Windows); a first-start setup that leads through macOS 27.3's permissions (0.3.1); back buttons, changing what buttons do, one-handed layouts and automatic updates (0.4.0); then a message when Steam drives the desktop too, and admin prompts.

**Admin prompts are a separate, optional install:** a switch in settings, "Work at admin prompts", puts a small signed helper in Program Files after one admin prompt. The app itself never needs admin rights.

Linux waits for a PC with a screen. The code is in `crates/`; `README.md` says how to run it.

Phase 0 results:

`spikes/pad-probe` is the test for 0.1. It builds and runs on macOS, and has seen a Steam Controller (28de:1302, wired) with gyro, two touchpads and four paddles. Button input is still to be tested there, and everything on Windows and Linux.

**0.3 passed on macOS** (see-through, never takes focus, 120 frames a second), and picking petals with an Elite 2 felt excellent to the user; typing underneath works, and it shows over true full-screen windows. One small check left: a mouse click through a petal. Test: `spikes/overlay`. Results: `docs/test-runs/0.3-macos.md`.

**0.3 on Windows:** the automated part passes; still to be tried by hand. Results: `docs/test-runs/0.3-windows.md`.

**Elite 2 paddles over USB on Windows (required):** they work without a driver, through `Windows.Gaming.Input.Custom`. In the background that needs a program running as administrator, so the 0.2 helper also reads the paddles. It sends out only button presses, and still accepts no input commands from ordinary programs. The paddles have to be switched on again each time another app comes to the front. The helper's risks rise with each job it has, so keep this part small. Test: `spikes/gameinput-probe/paddle-probe.cpp`. Results: `docs/test-runs/0.1-windows.md`.

**0.2 passed on Windows, by a better route:** register as a Windows accessibility program, as Controller Companion does and Microsoft documents. Windows then starts a small separate program of ours on admin prompts and the lock screen, so we may not need a SYSTEM service at all. **Chosen: it works.** **20 out of 20 with the Elite 2 over USB**, with no service of ours: Windows starts our program at each prompt, ready in about 0.2 s. The first prompt after a restart works too, and a controller turned on while the prompt is open is picked up. It missed the first prompt after installing, which the installer must fix. Windows itself answered 4 of 4 prompts with an Elite 2 and nothing of ours running, moving the highlight and not the pointer. **Decided by the user: the pointer must keep working at prompts**, because switching to a highlight there would confuse everyone. Solved in a first 4 of 4 run: a small window of ours takes the front spot at the prompt, which stops Windows' highlight from moving and also shows what the controls do. Clicks are sent when A is released, so that a held A can't press the highlighted button. The first UAC runs don't count, because Controller Companion was running. The app must notice other controller programs and say so. Results: `docs/test-runs/0.2-windows.md`.

**0.5 passed on Windows:** a keyboard hook that swallows Windows' gamepad keys (no admin rights) stopped the double input with a real controller. Only while driving the desktop; removed for games. Windows running as administrator still need the 0.2 helper. Results: `docs/test-runs/0.5-windows.md`.

**0.4 passed on macOS 27.3.1:** clicks and typing reached the administrator, keychain and lock screen password prompts, and clicks worked at the privacy prompt and in System Settings, all without a driver. So there's no Mac driver in the plan. Test: `spikes/mac-prompts`. Results: `docs/test-runs/0.4-macos.md`.

Results go in `docs/test-runs/`. Start with 0.1 and 0.2. If 0.1 fails, the input layer changes. If 0.2 fails, the admin-prompt feature does.
