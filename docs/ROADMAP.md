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
- [S] Touchpads, touchscreens and pointers that are quicker with haste felt on real hardware, and their numbers set by it.
- [S] Drawing tablets by `tablet-v2`, with pressure and tilt.
- [S] A wheel of a mouse held down to scroll, and the stick of a laptop's keyboard.
- [S] The screen a touchscreen belongs to chosen in the settings, where it is not the built-in one.
- [S] Fingers that rest on a touchpad told to programs, which stop a page that coasts by it.
- [S] The pointer's plane used in virtual machines too, which want to know where its tip is.
- [S] Pictures taken over `wlr-screencopy-v1` of a screen that is turned, given the way the screen itself lies.
- [S] Screens arranged by dragging them, and what cannot be seen on one taken back by itself after a while.
- [M] `vde-toolkit`: what is dragged between programs, taken and given by an application.
- [S] `vde-toolkit`: text fields of several lines.

## 2. Nothing brings it down

- [M] The toolkit connects anew after the compositor is replaced, with the same windows and state.
- [M] Where windows were, kept by the session and given to the next compositor.
- [S] A lost Vulkan device built anew.
- [S] A client that stops answering is told apart from one that is slow, and never holds up a frame.

## 3. Right colours, on time

- [S] Pictures of the toolkit's own programs described by `color-management-v1`, so that a photograph keeps its colours.
- [S] Colours of programs read from ICC profiles, and films in YUV with `color-representation-v1`.
- [M] The correction made by plane and CRTC hardware where there is any, compared with the shader's.
- [S] HDR seen on a real screen: its signal, its white, SDR windows beside HDR ones and the pointer over both.
- [S] The settings offer HDR only for a screen that takes it.
- [S] A screen's colours, a measured ICC profile and its white chosen in the settings.
- [S] Refresh ranges from the CTA and DisplayID blocks of an EDID, where the base block has none.
- [S] Variable refresh without a flicker as the pace changes, seen on real screens.
- [S] A picture shown as it is on a plane that lies above the rest, where it does not fill the screen.
- [S] A measure of latency and missed beats on real hardware.

## 4. A shell

- [S] The ports and profiles of a sound card, such as headphones and what is plugged in by HDMI, to choose from.
- [S] Hidden wireless networks, and those that ask for an account.
- [M] The same as pages of `vde-settings`.
- [S] Networks where no NetworkManager runs.
- [S] What is pinned to the panel put in another order by dragging it.
- [S] The pointer captured apart from the screen, for programs that lay it over the picture themselves.
- [S] The lock with the wallpaper behind it and a clock one sees from afar, and a finger or a card instead of a password.
- [S] Programs that ask over D-Bus that the screens stay lit, as some browsers and games do.
- [S] A window that asks to be seen and may not come to the front, told apart in the panel.
- [S] Pointers that move, such as the one that waits, moving.
- [S] A list of the windows, shown while they are switched by the keyboard.
- [S] The panel's screen, and the day and time as the person's language writes them.
- [S] What could not be started or done, said beside the panel.
- [S] Pictures shown in their own colour space, and turned as their camera was.
- [S] Programs that ask over D-Bus, by portal or as a screen saver, that the screens stay lit or the machine awake.
- [S] Pictures of the screen marked and cropped after they were taken, and films of it.
- [L] A screen or a window shared by portal, which programs take over PipeWire.
- [S] The files that tell `xdg-desktop-portal` of VDE put in place. They are in `crates/vde-portal/data` and come with packaging.
- [S] Which parts the session starts, from the settings.

## 5. Logging in

- [M] Passwords checked in `vde-dm`. PAM is a C library and needs an exception to the rule on `unsafe`, or
  a helper process: to be decided.
- [M] The wire between `vde-dm` and `vde-greeter`, and the greeter under a supervisor.
- [M] A session started as its person, registered with logind.

## 6. Applications

- [S] `vde-files`: folders that open while something is held over them, and the bins of other drives in one.
- [S] `vde-files`: previews of films and documents, and those kept that other programs made.
- [S] `vde-files`: what opens a folder for other programs, and shows a file in it when they ask.
- [S] `vde-files`: the passwords of shares kept, once a keeper of secrets is spoken to.
- [S] `vde-files`: Windows computers found on the network, which do not tell of themselves over mDNS.
- [M] `vde-files`: shares over NFS and SFTP.
- [S] A policy for polkit that lets who sits at the machine open shares without a password. It comes with packaging.
- [S] `vde-settings`: the layouts of keyboards to choose from by name.
- [S] Programs with GTK 3, which ask no portal, told whether VDE is dark or light.
- [L] Accessibility: what `Aloud` says of the widgets, told to screen readers.
