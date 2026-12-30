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

- [M] The windows switched by the keyboard shown by icons and names, or by pictures of them, as one chooses.
- [M] Title bars drawn by the compositor for programs that ask for them, as the toolkit draws its own.
- [S] Corners of windows that have none of their own rounded by the compositor.
- [M] Programs made with Qt, KDE's and GTK 3 in the colours of the desktop, their own style kept and nothing of KDE's settings
  changed, with a switch for it.
- [L] Programs that speak X11, by an Xwayland of its own that starts when one is there and takes only those along when it ends.
- [M] Desktops of each screen on their own, as a choice: the keys, the panel, the view from above and `ext-workspace-v1` follow.
- [S] The icons programs give their own windows by `xdg-toplevel-icon-v1`.
- [M] A picture drawn by one GPU shown on the screens of another, where it is left out for now.
- [S] Touchpads, touchscreens and pointers that are quicker with haste felt on real hardware, and their numbers set by it.
- [S] Two windows side by side made wider and narrower together, by the line between them.
- [S] The titles of windows seen from above, and those put away among them.
- [S] Drawing tablets by `tablet-v2`, with pressure and tilt.
- [L] Writing with an input method, for Chinese, Japanese, Korean and emoji: `text-input-v3`, `input-method-v2` and
  `virtual-keyboard-v1`, the last two not for every program.
- [S] Files made, moved and deleted for the administrator by folders that are held open, as they are read already, so that
  nobody swaps a folder of theirs for a link while that goes on.
- [S] What lies behind a window blurred, where a program asks for it by `ext-background-effect-v1`.
- [M] A headset for virtual reality lent to a program by `drm-lease-v1`.
- [S] A wheel of a mouse held down to scroll, and the stick of a laptop's keyboard.
- [S] The screen a touchscreen belongs to chosen in the settings, where it is not the built-in one.
- [S] Fingers that rest on a touchpad told to programs, which stop a page that coasts by it.
- [S] The pointer's plane used in virtual machines too, which want to know where its tip is.
- [S] Pictures taken over `wlr-screencopy-v1` of a screen that is turned, given the way the screen itself lies.
- [M] `vde-toolkit`: what is dragged between programs, taken and given by an application.
- [S] `vde-toolkit`: text fields of several lines.

## 2. Nothing brings it down

- [M] `xdg-session-management-v1`, with which a program that is started again finds its windows where they were.
- [S] A lost Vulkan device built anew.

## 3. Right colours, on time

- [S] Pictures of the toolkit's own programs described by `color-management-v1`, so that a photograph keeps its colours.
- [S] Colours of programs read from ICC profiles, and films in YUV with `color-representation-v1`.
- [M] The correction made by plane and CRTC hardware where there is any, compared with the shader's.
- [S] HDR seen on a real screen: its signal, its white, SDR windows beside HDR ones and the pointer over both.
- [S] A screen's colours, a measured ICC profile and its white chosen in the settings.
- [S] Refresh ranges from the CTA and DisplayID blocks of an EDID, where the base block has none.
- [S] Variable refresh without a flicker as the pace changes, seen on real screens.
- [S] Pictures shown without waiting for the beat, seen with games on real screens. The virtual machine has no such flips.
- [S] A picture shown as it is on a plane that lies above the rest, where it does not fill the screen.
- [S] A measure of latency and missed beats on real hardware.

## 4. A shell

- [M] Keys that a program is started with, put into the settings, taken away and changed there.
- [M] Keys that programs ask for by the portal `GlobalShortcuts`, told as they are pressed and let go of.
- [S] Keys that go straight to a desktop, with the window or without.
- [M] Every key changed but those that get one out of trouble: switching windows, Super alone, the numbers of the panel,
  pictures of the screen, loudness and brightness. Who has a key already is said before it is taken from them.
- [S] The overview in the look of the settings.
- [S] What programs can be asked for besides being opened, such as a new private window, found by the search.
- [S] A window put away goes into its own button on the panel, not only into the panel.
- [S] Notifications glide together when one between them goes, and what moves within a program keeps to the speed chosen.
- [M] What was copied kept for good where it is pinned, taken out one by one, and pasted as soon as it is chosen.
- [S] Hidden wireless networks, and those that ask for an account.
- [S] Networks where no NetworkManager runs.
- [S] The pointer captured apart from the screen, for programs that lay it over the picture themselves.
- [S] The lock opened with a finger or a card instead of a password.
- [S] Pointers that move, such as the one that waits, moving.
- [S] Pictures shown in their own colour space, and turned as their camera was.
- [S] Pictures of the screen marked and cropped after they were taken, and films of it.
- [M] A screen that is shared also controlled from afar, by the portal for it and `libei`.
- [S] The pointer told apart from a film, films in HDR, and those over `wlr-screencopy-v1` told of in the panel.
- [S] The emblems of programs one does not want to see all the time, put away behind a button of the panel.
- [S] Which parts the session starts, from the settings.

## 5. Logging in

- [M] Passwords checked in `vde-dm`. PAM is a C library and needs an exception to the rule on `unsafe`, or
  a helper process: to be decided.
- [M] The wire between `vde-dm` and `vde-greeter`, and the greeter under a supervisor.
- [M] A session started as its person, registered with logind.
- [S] The desktop to begin chosen at the login screen, among all that are installed (`wayland-sessions`, `xsessions`), KDE and others too. The last one of each person is remembered.

## 6. Applications

- [L] A program to read and write text in.
- [S] `vde-files`: folders that open while something is held over them, and the bins of other drives in one.
- [S] `vde-files`: previews of films and documents, and those kept that other programs made.
- [S] `vde-files`: the passwords of shares kept, once a keeper of secrets is spoken to.
- [S] `vde-files`: Windows computers found on the network, which do not tell of themselves over mDNS.
- [M] `vde-files`: shares over NFS and SFTP.
- [S] Programs with GTK 3, which ask no portal, told whether VDE is dark or light.
- [L] Accessibility: what `Aloud` says of the widgets, told to screen readers.
