# Roadmap

Open work only. An item is cut when it lands, never ticked; what it established goes into
[`ARCHITECTURE.md`](ARCHITECTURE.md), and what it left over becomes an item of its own.

| Complexity | Meaning |
|---|---|
| `S` | one function or file, a test beside it |
| `M` | several modules of one crate, or a design choice inside it |
| `L` | several crates, a new subsystem or open-ended work |

The milestones are in order, and so are the items within each.

## 1. A window

- [M] A picture drawn by one GPU shown on the screens of another, where it is left out for now.
- [S] `vde-compositor`: `xdg-output`, for programs that ask how large a scaled screen is.
- [S] Only what a program says it changed is read anew, not its whole picture.
- [M] `vde-compositor`: dragging from one program to another, which is refused for now, and the primary selection.
- [M] `vde-input`: pointer acceleration, touchpads and their gestures in pure Rust.
- [S] The pointer on a plane of its own, so that moving it draws nothing anew.
- [S] The keyboard layout of the machine's console taken where the settings name none.
- [M] Screens, graphics cards and keyboards plugged in while the compositor runs, taken as they come, and a
  wallpaper on a screen that comes.
- [M] `vde-toolkit`: what is dragged between programs, taken and given by an application.
- [S] `vde-toolkit`: menus that reach past the edge of a small window.
- [S] `vde-toolkit`: text fields of several lines.

## 2. Nothing brings it down

- [M] The toolkit connects anew after the compositor is replaced, with the same windows and state.
- [M] Where windows were, kept by the session and given to the next compositor.
- [S] A lost Vulkan device built anew.
- [M] A lock that no crash opens: `vde-lock`, and the compositor and session remembering it.
- [S] A client that stops answering is told apart from one that is slow, and never holds up a frame.

## 3. Right colours, on time

- [M] `color-management-v1` offered and spoken, with the display's description given to clients.
- [M] The correction made by plane and CRTC hardware where there is any, compared with the shader's.
- [M] HDR: the signal to the display, reference white, and SDR windows beside HDR ones.
- [S] A screen's colours, a measured ICC profile and its white chosen in the settings.
- [S] Refresh ranges from the CTA and DisplayID blocks of an EDID, where the base block has none.
- [M] Variable refresh: which windows ask for it, and no flicker as the pace changes.
- [M] Fullscreen surfaces put on a plane directly.
- [S] A measure of latency and missed beats on real hardware.

## 4. A shell

- [M] `vde-panel`: sound, network, battery.
- [M] A program's icon on the button of its window, and a menu to close it from there.
- [S] A list of the windows, shown while they are switched by the keyboard.
- [S] The panel's screen, and the day and time as the person's language writes them.
- [S] Notifications: the picture a program sends with one, those that were missed, and quiet while asked for it.
- [M] The icons of programs in the launcher, and those used most listed first.
- [S] Programs that D-Bus starts told which display they are for.
- [S] `vde-wallpaper`: a picture of the person's, in its own colour space.
- [M] Portals for screenshots, screen sharing and choosing files.
- [S] Which parts the session starts, from the settings.

## 5. Logging in

- [M] Passwords checked in `vde-dm`. PAM is a C library and needs an exception to the rule on `unsafe`, or
  a helper process: to be decided.
- [M] The wire between `vde-dm` and `vde-greeter`, and the greeter under a supervisor.
- [M] A session started as its person, registered with logind.

## 6. Applications

- [M] `vde-files`: moving, copying, the bin, previews.
- [S] `vde-settings`: the layouts of keyboards to choose from by name.
- [M] Programs of others told whether VDE is dark or light.
- [L] Accessibility: what `Aloud` says of the widgets, told to screen readers.
