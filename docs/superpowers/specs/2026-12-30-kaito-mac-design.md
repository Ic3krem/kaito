# Kaito for Mac: design

Status: reviewed against the code, approved by the owner on 2026-12-30.
Branch: `mac` (local), on top of `ui-fixes`.

## Intent

The owner wants Kaito on the Mac. On a Mac with a camera notch, Kaito should live inside that notch. On a Mac
without one (MacBook Neo, iMac, Mac mini or Studio with a monitor), Kaito brings its own, as it does on Windows.
The app has to work out which case it is in by itself.

## What the owner decided

- One project for Windows and Mac.
- Build and test on GitHub's Mac machines. The owner's Windows PC with WSM (macOS in a virtual machine) is an extra, for trying it by hand.
- No borrowed or rented Mac.

Everything else below is a proposal by Claude.

## Goals

1. One `Kaito.app` for every supported Mac. It checks each screen and picks the right mode, and re-checks when screens change.
2. Notch mode: at rest nothing sticks out of the real notch. Awake, Kaito grows out of it as one black shape.
3. Own-notch mode: the same look and behaviour as on Windows.
4. These work on the Mac: home, tasks, calendar, chat and approvals, agents, GitHub, music with lyrics, volume, battery, the menu, Ctrl+Option+K, open at login, timers, the file shelf, screenshot and screen recording (they open the Mac's own tool), CPU, memory, disk and network numbers, lock, sleep, restart and shut down.
5. The Windows app does not change for its users. Its tests keep passing.

## Not in the first version

- System tiles (Wi-Fi, Bluetooth, brightness, power mode, mic mute, keep awake), Bluetooth battery levels, GPU load, colour picker, "Antigravity" limits, switching the sound output. Their controls are hidden on the Mac, never shown broken.
- Mac App Store, automatic updates, showing Kaito on several screens at once.
- Any change to how the Windows app looks.

## Would count as failure

- Text or eyes drawn behind the camera where nobody can see them.
- Kaito covering or blocking menu bar items for longer than a glance, or taking clicks outside its own black shape.
- Claiming something was tested when it was not.

## Constraints

- **No real notch is available for testing.** GitHub's Macs and WSM have no notch. The fit is checked with a pretend notch only. The first public Mac version is therefore labelled **preview**, and the release text says so and asks owners of notched MacBooks to report.
- macOS 14 or newer (the .NET 10 backend needs it). Apple chip and Intel, in one app. Intel is needed for WSM anyway; every notched Mac has an Apple chip.
- No paid Apple Developer account for now. The app is signed "ad hoc", so macOS warns on first open and the user allows it in System Settings. macOS may ask again for Keychain access after an update; on the Mac all secrets sit in one Keychain entry so that is one question, not one per key.
- The repo is public. GitHub can only build what is pushed, so pushing `mac` publishes the branch and the commits under it (`14afd6b`, `137f609`).
- AI features need Node on the Mac, as on Windows.

## Approaches considered

| | Trade-off |
|---|---|
| **A. Reuse the Rust app, add Mac parts (picked)** | One look, one set of features and fixes. Cost: the window code must first be split into shared and per-system parts, which touches the Windows app. |
| B. New Mac app in Swift, sharing only the backend and agents | Most natural on the Mac. Cost: about 1,600 lines of notch drawing, plus chat, menu and lyrics, written and maintained twice. |
| C. Electron or a web view for the notch | Fast to start. Cost: far heavier than the 20 MB the app is known for, and a third version of the look. |

The owner was told A was the plan and accepted. For testing, GitHub's Macs were picked over WSM alone (no Apple chip,
unsigned four-week-old tool, and Apple's older macOS terms limit it to Apple computers) and over a borrowed Mac.

## How it finds the notch

No list of models. For each screen, macOS (`NSScreen`) gives:

- `safeAreaInsets.top`: above 0 means a camera notch; the value is its height.
- `auxiliaryTopLeftArea` and `auxiliaryTopRightArea`: the free strips on both sides. The gap between them is the notch, with its exact position and width.

If either strip is missing or the gap is not between 80 and 400 points wide, treat the screen as having no notch.

Which screen Kaito uses:

1. The built-in screen when it is on and has a notch.
2. Otherwise the primary screen (`NSScreen.screens[0]`, not `NSScreen.main`, which is the one being typed in), in own-notch mode.

Re-check on `didChangeScreenParameters` (lid closed, monitor plugged in, resolution changed) and after waking.

Settings shows one line so people can see what was found, for example "MacBook Pro · camera notch, 185 × 32" or
"MacBook Neo · no camera notch, Kaito draws its own". The name comes from `system_profiler`; it is a label only and decides nothing.

`KAITO_FAKE_NOTCH=185x32` pretends there is a notch of that size, centred at the top of the main screen, and paints a
marked "camera" area over it, so anything hidden by a camera is visible in screenshots. Test sizes: 185x32, 200x38 and
160x28. These are Claude's approximate values around real MacBooks, meant to cover the range, not exact model sizes.

## How it looks on a real notch

The camera hides everything drawn behind it, so content goes beside and below it. "Wings" are the black areas left and right of the camera.

```
Rest: exactly the notch, no wobble or flares (a new rest shape; today's moves and is wider)
 File  Edit  View   ██████████   Wi-Fi  10:18

Hover or a small signal: a wing on each side, eyes on the left
 File  Edit    ▐ ▮▮ ██████████    ▌  Wi-Fi  10:18

Something is on (song, meeting, timer): icon left, short value right, text line under the camera
 File  Edit   ▐ ▮▮ ♪ ██████████ 1:02 ▌   10:18
              ▐   Neon on the water    ▌
               ╰──────────────────────╯

Open: tabs split around the camera, cards below it
 ▐ ▮▮ Today Calendar Chat ██████████ Agents GitHub Music ⚙ ▌
 ▐  ┌───────────┐ ┌──────────────┐ ┌─────────────────┐     ▌
 ▐  │ 18:23     │ │ Design review│ │ Book the dentist│     ▌
 ▐  └───────────┘ └──────────────┘ └─────────────────┘     ▌
  ╰────────────────────────────────────────────────────────╯
```

- The shape has square top corners on the screen edge and the same rounded bottom as today. The black is pure black so it merges with the camera area.
- Open width is the larger of today's 560 and the camera width plus what the two tab groups need. If it still does not fit, tabs that do not fit go to a second row below the camera.
- Battery and clock are left out of the open header in notch mode; the Mac menu bar already shows them.
- Nothing to say means only the eyes: they stay in the left wing all the time (owner's choice, 2026-12-30), and one click opens Kaito. A setting hides them behind the camera until you point at it. In a full-screen app they always hide.
- Wings are about 40 points wide each, so they cover little of the menu bar. All text goes below the camera, under the menu bar.
- Lyrics keep showing for the whole song, as on Windows, but only as that strip below the menu bar with the two small wings. A double click hides them for that song, also as on Windows.
- Kaito only takes clicks on its own black shape. In own-notch mode that includes today's small drop (60 x 15) in the middle of the menu bar, which is normally empty.
- Dragging works as on Windows. In notch mode the top edge has one place, the camera, and Kaito snaps to it. On the left, right and bottom edges it uses its own notch shape. "Top" is the starting edge.
- Full-screen apps: many Mac users work full screen all day, so the Mac differs from Windows here. In notch mode Kaito stays, resting in the notch. In own-notch mode it hides. In both, Ctrl+Option+K and an approval request still bring it up. The "show stats" choice stays, without GPU.
- The bottom and side edges keep clear of the Dock by using the screen's visible area.

## Parts

**1. Split the window code (no change for Windows users).** `kaito-notch/src/host/mod.rs` mixes the app's logic (state,
timers, backend messages, clicks) with Windows calls. The logic moves to shared code. Each system gets its own files,
chosen at compile time: `host/win` (today's code) and `host/mac`. Same for `signals`, `system`, `chat`, the clipboard,
file drop, the date conversion in `calendar.rs`, opening files and the folder picker in `menu`. No plug-in layer or
generic interface: two sets of functions with the same names. `windows` and `webview2-com` become Windows-only dependencies.

**2. Mac window.** A borderless, non-activating `NSPanel` above the menu bar, on all desktops, drawn by the same Skia
code. It becomes the key window only while open, so typing works without taking over the app in front. No Dock icon
(`LSUIElement`). Menu, chat and typing shortcuts use Command where Windows uses Ctrl. Text entry must accept accents and other input methods.

**3. Notch mode.** The shape and layout code learn one new input: the camera's rectangle, or none. With none, every number
stays as today. The parity tests cover only the shape, so pictures of today's header and tabs are saved as a baseline before that code changes, and compared after.

**4. Mac signals.** Battery and volume from system interfaces. Now playing through `mediaremote-adapter`, since macOS 15.4
closed the normal way; its license is checked before it is bundled. If it stops answering, the Music tab says music is not
available on this macOS version and the rest keeps working. Lyrics already work on any system.

**5. Menu and chat windows.** The menu is Slint and runs on the Mac. The chat page opens in the Mac's own web view
(`WKWebView`) from the address `kaito-chat://app`. The backend accepts that one extra origin on the Mac only, with the
same token check as today.

**6. Backend and agents.**
- Data folder on the Mac: `~/Library/Application Support/Kaito`, the same for all three parts.
- Keys and calendar tokens in the Keychain, behind the existing `ISecretStore`.
- Mac apps do not get the Terminal's `PATH`, so `node`, `claude` and `codex` would not be found. The backend asks the user's login shell for `PATH` once, adds the Homebrew and `~/.local/bin` folders, and passes it on.
- If Node is missing, the AI page says so, with what to install.
- Approvals work as on Windows: with at least one kind ticked, every shell command asks. `brew install` is added to the commands labelled "install".

**7. Package.** `Kaito.app` with both chip types, agents and chat page inside, ad hoc signed, in a `.dmg` with an
Applications shortcut. Made by a script in `tools/` on GitHub's Mac.

## Checks

On every push to `mac` and every pull request (today's checks run only on `main` and pull requests, so the trigger is widened), on GitHub's Apple-chip and Intel Macs, next to the Windows jobs:

- all Rust, .NET and Node tests that apply
- notch detection from given screen numbers: notch, no notch, monitor only, lid closed, broken numbers
- for each pretend size and each state: no text, icon or button overlaps the camera
- an automated run of the real app: open with the shortcut, type, click a tab, drag to another edge, close
- the real app starts, stays up for 30 seconds, and its screen is captured in both modes; pictures and the `.dmg` are kept as downloads. If the machine does not allow screen capture, the pictures are drawn off-screen and marked so.

By hand, on WSM: opening, typing, dragging, the menu, chat, open at login. Before release, by whoever installs it: first
open past the macOS warning.

If WSM does not work on this PC, the preview does not wait for it by itself: the owner decides at release time, knowing nobody has used the app by hand.

Not checked before the preview: a real camera notch, real battery changes, music on a real Mac.

## Order of work

1. Split the window code; Windows tests stay green. All local.
2. Push `mac` to the public repo (the owner's yes to this design covers these pushes, not a merge or a release). Mac window in own-notch mode, building on GitHub with pictures. **First point the owner can see it.**
3. Notch detection and notch mode, with pictures for the three sizes. **Owner checks the look.**
4. Signals, menu, chat, backend and agents.
5. Package. Then WSM on this PC, on drive D:. Claude asks before installing it.
6. Preview release and website text. Claude asks before publishing.

## Left to the builder

Exact crates for the Mac interfaces, window level, how clicks pass through empty areas, timer mechanism, file names inside the split.
