<img src="assets/icon/app.svg" width="96" alt="">

# Controller Everywhere

Use your whole computer with a game controller. From the couch, or because it's easier on your hands.

Early days: it moves the pointer, clicks, scrolls and sends a few keys on macOS and Windows. On-screen typing is next. The plan is in [docs/PLAN.md](docs/PLAN.md).

## Controls

Named as on an Xbox controller. Other controllers use the button in the same place.

| Control | Does |
|---|---|
| Left stick | Moves the pointer. Hold it all the way over to go faster |
| Right stick | Scrolls |
| A, or right trigger | Clicks. Hold to drag |
| B | Right-clicks |
| X | Enter |
| Left trigger | Slows the pointer, for small targets |
| D-pad | Arrow keys |
| LB, RB | Back and forward |
| Press the right stick | Middle-clicks |
| Back (View) | Escape |
| Start (Menu) | Spotlight, or the Start menu |
| Back + Start together | Pauses and resumes, with a buzz |

It doesn't notice games yet, so pause it before playing.

## Running it

- **macOS:** `scripts/bundle-mac.sh`, then open `target/bundle/Controller Everywhere.app` and allow it under Accessibility.
- **Windows:** `cargo build --release`, then run `target\release\ControllerEverywhere.exe`. It needs the Visual Studio C++ tools and CMake.
- `--dry-run` prints what it would do and sends nothing.

If the app crashes or hangs with something held down, a small second process lets go of it.

## Code

| Folder | Job |
|---|---|
| `crates/core` | What each input does. No operating system, no clock |
| `crates/input` | Controllers, through SDL |
| `crates/platform` | Pointer, keys and permissions |
| `crates/app` | The app and its menu |
| `spikes` | Test programs that settled the risky questions. Not part of the app |

Licensed under [AGPL-3.0](LICENSE).
