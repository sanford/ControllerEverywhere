<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/logo/dark.svg">
    <img src="assets/logo/light.svg" width="560" alt="ControllerEverywhere">
  </picture>
</h1>

<p align="center">Use your whole computer with a game controller.<br>Made for the couch, and for anyone who finds a mouse challenging to use.<br><a href="https://www.controllereverywhere.com">www.controllereverywhere.com</a></p>

Pick up a controller and the left stick moves the pointer, A clicks, and the right stick scrolls, in every app. Press the left stick and you can type, too. It's free and open source, for macOS and Windows.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/settings-dark.png">
    <img src="docs/images/settings-light.png" width="760" alt="The settings window, on its Buttons tab: a choice of both hands, left hand or right hand, above a list of what each button does">
  </picture>
</p>

<p align="center">
  <img src="docs/images/keys-letters.png" width="760" alt="The on-screen keyboard: the alphabet in two rows with H lit, numbers and symbols below, and above them the letters typed so far, th, with the suggestions the, that, this and that's">
</p>

> **Early days.** Pointing, clicking, scrolling, typing, pausing for games and changing the buttons work.

## Install

| | Download | To install |
|---|---|---|
| **Windows** | [ControllerEverywhere-Setup.exe](https://github.com/sanford/ControllerEverywhere/releases/latest/download/ControllerEverywhere-Setup.exe) | Run it. It installs just for you, with no administrator rights |
| **macOS 13 or later**, Apple silicon | [ControllerEverywhere.dmg](https://github.com/sanford/ControllerEverywhere/releases/latest/download/ControllerEverywhere.dmg) | Open it, and drag the app to Applications |
| **Homebrew**, on a Mac | | `brew install --cask sanford/tap/controllereverywhere` |

Both are signed by Awesome Machinery, LLC. It's new, so Windows may still say it doesn't recognize it.

Setup opens the first time you start it. Leave **Start when you sign in** on there, and the controller is ready whenever the computer is.

**To remove it** on Windows, uninstall it in Settings › Apps, which removes its settings too. On a Mac, turn off Start when you sign in, quit it, and drag it to the Trash.

**It updates itself,** from version 0.4. New versions install without asking, once you haven't used the controller for five minutes. [What that sends, and how to turn it off](#privacy). To update from an older version, install the newer one over it. Your settings stay. On a Mac, if it says the app is in use, quit it from the menu bar first.

## What it does

- **Works in any app.** It moves the real pointer and presses real keys, so apps need no support for controllers.
- **Types, with nothing to learn.** The alphabet, numbers and symbols are all on screen. Move to a letter and press A.
- **Suggests words.** Finish a long word in a few presses, or fix a slip. Nothing you type changes unless you select a suggestion, and there are none in password boxes.
- **Slows down for small targets.** Hold the left trigger for precise pointing. Hold the stick all the way over to cross a big screen quickly.
- **Fits your hands.** Set the pointer, scrolling and slow speeds, and how far a stick has to move before it counts. That last one helps with worn sticks and shaky hands. Every setting has big buttons you can press with the controller itself.
- **Steps aside for games.** It pauses when a game comes to the front, and comes back when you leave. A long buzz means paused, and a short one means it's back.
- **Pauses when you say so.** Press View and Menu together, and again to resume.
- **Never leaves a button stuck.** If the app crashes with something held down, a small second process lets go of it.
- **Keeps what you type to itself.** Suggestions come from a word list inside the app. Nothing you type is saved or sent anywhere.
- **Stays quiet.** It lives in the menu bar or tray, and settings use nothing while they're closed.

## Privacy

There's no account, no ads and no trackers, and what you press and type stays on your computer.

**Updating is the only thing it uses the internet for,** and it's on when you install it. About a minute after it starts, and then about every six hours, it asks GitHub whether there's a newer version. GitHub sees your IP address, as with any download, and that the request came from ControllerEverywhere. Nothing is added about you, your computer or how you use it. Only versions signed by Awesome Machinery, LLC are installed, and if a new one doesn't run, the one you had comes back.

To turn it off, go to settings, **General**, and turn off **Update automatically**. It then doesn't go online at all.

More is on the [privacy page](https://www.controllereverywhere.com/privacy).

## For people with disabilities

If a mouse is a challenge to control, a controller may suit you better. It may help with repetitive strain, arthritis, a tremor, or limited strength or reach. You can hold it in your lap, in bed or in a wheelchair, with no desk and no reaching.

- **Ignore movements you didn't mean.** Raise the stick dead zone until small ones don't count.
- **Slow everything down.** The pointer, scrolling and slow speeds each have their own setting.
- **Learn it once.** It works the same way in every app.

Before you count on it:

- **Typing is new,** and slower than a keyboard. Dictation works well alongside it.
- **One-handed layouts are new,** and haven't been tried by people who need them. If that's you, please [tell us how it goes](https://github.com/sanford/ControllerEverywhere/issues).
- **It hasn't been tried with adaptive controllers,** such as the Xbox Adaptive Controller.

If something stops you from using it, please [open an issue](https://github.com/sanford/ControllerEverywhere/issues). It helps us decide what to build next.

## Controls

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/controls-dark.svg">
    <img src="docs/images/controls-light.svg" width="860" alt="An Xbox-style controller with a line from each part to what it does. The table below says the same.">
  </picture>
</p>

In settings, the D-pad moves from one control to the next, A chooses, B goes back, and LB and RB go through the tabs. Moving the pointer with the stick works there too.

To change what a button does, choose it in settings, or choose **Choose by Pressing It** and press the button itself. Three things stay: something always clicks, View + Menu always pauses, and while you're typing only the back buttons follow your choices.

These are the names on an Xbox controller. On a PlayStation or Switch controller, press the button in the same spot.

| Control | Does |
|---|---|
| Left stick | Moves the pointer. Hold it all the way over to go faster |
| Press the left stick | Opens the keyboard, and closes it |
| Right stick | Scrolls |
| A, or right trigger | Clicks. Hold to drag |
| B | Right-clicks |
| X | Enter |
| Left trigger | Slows the pointer |
| D-pad | Arrow keys |
| LB and RB | Back and forward |
| Press the right stick | Middle-clicks |
| View (Back) | Escape |
| Menu (Start) | Start menu, or Spotlight on a Mac |
| View + Menu | Pauses and resumes |
| Y | Nothing, until you choose something |
| Upper back buttons | Left one clicks, right one right-clicks |
| Lower back buttons | Left one opens the keyboard, right one is Enter |

On Windows, an Xbox Elite 2 connected by USB doesn't report its back buttons to the app yet.

### With one hand

Choose **Left hand** or **Right hand** in settings, or at the end of setup. Everything moves to that half of the controller, one press at a time. The other half does nothing, so it can rest on a leg or a table.

| Left hand | Right hand | Does | While typing |
|---|---|---|---|
| Left stick | Right stick | Moves the pointer | Moves between letters |
| LT | RT | Clicks. Hold to drag | Types the letter, or selects the word |
| LB | RB | Right-clicks | Space |
| D-pad up and down | Y and A | Scrolls | Moves along the suggestions |
| D-pad left | X | Goes back | Deletes |
| D-pad right | B | Enter | Enter |
| View | Menu | Escape. Hold for a second to pause or resume | A capital, or a rarer symbol. Hold for caps lock |
| Press the stick | Press the stick | Opens the keyboard | Closes it |
| Upper back button | Upper back button | Clicks | Types the letter |
| Lower back button | Lower back button | Opens the keyboard | Closes it |

These can be changed too, and each way of holding the controller keeps its own changes.

### While you're typing

Click into a text box, then press the left stick.

| Control | Does |
|---|---|
| Left stick or D-pad | Moves between letters |
| A | Types the letter, or selects the word |
| X | Deletes. Hold to keep going |
| Y | Space |
| B | Back from the words, then closes the keyboard |
| LB and RB | Move along the suggestions. So does going up from the top row |
| LT and RT | Jump to numbers and symbols, and back |
| Press the right stick | A capital, or a rarer symbol. Hold for caps lock |
| Right stick | Scrolls, as always |
| Menu | Enter |
| Upper back buttons | Left one types the letter, right one is Space |
| Lower back buttons | Left one closes the keyboard, right one is Enter |
| Hold View, and push the right stick | Moves the keyboard |

After you select a word, the space comes by itself with the next one. You can also click any of it with a mouse, and drag it out of the way.

On Windows, click the tray icon for settings and right-click it for the menu. On a Mac, both are in the menu bar icon.

## Good to know

- **Games** from Steam, Epic, GOG and Xbox are known by where they're installed, and on a Mac, any app that says it's a game and fills the screen. So far it's been tried with a Steam game on Windows.
- **Other games and emulators:** press View and Menu once while one fills the screen, and it remembers. It stays on in browsers and video players.
- **With Steam open,** Steam may move the pointer with the same controller, so one press does two things. If it does, the app shows you how to turn that off in Steam. Steam may also use View and Menu, to leave a game and go back to it.
- **On a Mac,** it needs your permission in System Settings › Privacy & Security: **Accessibility** to move the pointer and type (**System & App Protection Override** from macOS 27.3), and **Input Monitoring** too for a Steam controller. Setup takes you to both the first time.
- **On Windows,** it can't yet work in admin prompts, or in programs run as administrator. We've tested a way to do admin prompts, and it's on the way.
- **Controllers:** used so far with an Xbox Elite 2 on Windows. Others that [SDL](https://www.libsdl.org) knows should work. If yours doesn't, please open an issue.
- **Suggestions** are in English for now. You can turn them off in settings.
- **Linux** is planned.

## What's next

1. Admin prompts on Windows
2. Linux

The whole plan, with how each part is tested, is in [docs/PLAN.md](docs/PLAN.md).

## Build it

You need [Rust](https://rustup.rs) 1.100 or later, and CMake.

**macOS**

```sh
scripts/bundle-mac.sh
open "target/bundle/ControllerEverywhere.app"
```

**Windows**, with the Visual Studio C++ build tools:

```powershell
cargo build --release
target\release\ControllerEverywhere.exe
```

The installers are made as part of a release. [docs/RELEASING.md](docs/RELEASING.md) says how.

`--dry-run` prints what it would do and sends nothing.

| Folder | Job |
|---|---|
| `crates/core` | What each input does. No operating system, no clock |
| `crates/input` | Controllers, through SDL |
| `crates/platform` | Pointer, keys and permissions |
| `crates/app` | The app, its menu and settings, made with [GPUI](https://github.com/zed-industries/gpui) and [GPUI Kit](https://github.com/longbridge/gpui-kit) |
| `spikes` | Test programs that settled the risky questions. Not part of the app |

## License

[AGPL-3.0](LICENSE). The word list is made from other people's work, under licenses of its own: [LICENSES/words.txt](LICENSES/words.txt).

Made by [Awesome Machinery](https://www.awesomemachinery.com).
