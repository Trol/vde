# Roadmap

Open work only. An item is cut when it lands, never ticked; what it established goes into
[`ARCHITECTURE.md`](ARCHITECTURE.md), and what it left over becomes an item of its own.

| Complexity | Meaning |
|---|---|
| `S` | one function or file, a test beside it |
| `M` | several modules of one crate, or a design choice inside it |
| `L` | several crates, a new subsystem or open-ended work |

The milestones are in order, and so are the items within each. Where two compete, the one that makes what is
seen answer sooner goes first.

## 1. A window

- [M] A picture drawn by one GPU shown on the screens of another, where it is left out for now.
- [S] `vde-compositor`: `xdg-output`, for programs that ask how large a scaled screen is.
- [M] `vde-compositor`: dragging from one program to another, which is refused for now, and the primary selection.
- [M] `vde-input`: pointer acceleration, touchpads and their gestures in pure Rust.
- [S] The pointer's plane used in virtual machines too, which want to know where its tip is.
- [S] The keyboard layout of the machine's console taken where the settings name none.
- [M] Screens, graphics cards and keyboards plugged in while the compositor runs, taken as they come, and a
  wallpaper on a screen that comes.
- [M] `vde-toolkit`: what is dragged between programs, taken and given by an application.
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

- [S] The keys of a keyboard that make it louder, quieter, silent and brighter.
- [M] What opens from the sound's sign in the panel: how loud each program is, where sound goes and comes from.
- [M] What opens from the network's: the wireless networks here, joining one and leaving it.
- [M] Bluetooth: what is paired, what is near, pairing, joining and leaving.
- [M] The same as pages of `vde-settings`.
- [S] Networks where no NetworkManager runs.
- [M] A start menu: programs by kind, those pinned and those used most, a search, and leaving or turning off;
  what it shows, how large it is and where it opens chosen in the settings.
- [S] What the panel shows, in which order, and how thick it is, chosen in the settings.
- [S] The corner notifications appear in, how many and for how long, chosen in the settings.
- [M] Screen capture for programs: `ext-image-copy-capture-v1` with outputs and windows as its sources, and
  `wlr-screencopy-v1` for older ones.
- [S] `ext-foreign-toplevel-list-v1`, `ext-idle-notify-v1`, `idle-inhibit-v1`, `ext-session-lock-v1` and
  `ext-data-control-v1`, for tools of others.
- [M] `relative-pointer-v1` and `pointer-constraints-v1`, for games, and `cursor-shape-v1`, for everyone.
- [S] `presentation-time`, `single-pixel-buffer-v1`, `alpha-modifier-v1`, `content-type-v1`, `xdg-activation-v1`
  and `xdg-decoration-v1`.
- [S] A list of the windows, shown while they are switched by the keyboard.
- [S] The panel's screen, and the day and time as the person's language writes them.
- [M] A notification centre: those that were missed, by program, cleared one by one or all, and quiet while asked
  for it.
- [S] The programs used most listed first in the launcher.
- [S] The font of the system, its size, and the theme of icons chosen in the settings.
- [M] The panel with icons alone, windows of one program stacked under one of them, and programs pinned there.
- [S] Programs that D-Bus starts told which display they are for.
- [S] Pictures shown in their own colour space, and turned as their camera was.
- [M] Portals for screenshots, screen sharing and choosing files.
- [S] Which parts the session starts, from the settings.

## 5. Logging in

- [M] Passwords checked in `vde-dm`. PAM is a C library and needs an exception to the rule on `unsafe`, or
  a helper process: to be decided.
- [M] The wire between `vde-dm` and `vde-greeter`, and the greeter under a supervisor.
- [M] A session started as its person, registered with logind.

## 6. Applications

- [M] `vde-files`: moving, copying, renaming, new folders and the bin, each told how far it is and undone.
- [M] `vde-files`: sorting, hidden files, icons or a list, what is done with several at once, and previews.
- [M] `vde-files`: favourites, and the drives of the machine, mounted and let go through `udisks2`.
- [M] `vde-files`: a file's properties: what it is, how large, whose, who may do what with it, and what opens it.
- [L] `vde-files`: files of the machine itself, changed by a small helper that polkit lets in; never as root.
- [L] `vde-files`: shares of the network, SMB first.
- [S] `vde-settings`: the layouts of keyboards to choose from by name.
- [M] Programs of others told whether VDE is dark or light.
- [L] Accessibility: what `Aloud` says of the widgets, told to screen readers.
