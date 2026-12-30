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

- [M] `vde-compositor`: `linux-dmabuf` and explicit synchronization, for programs that draw with the GPU.
- [M] `vde-compositor`: popups, which are dismissed at once for now.
- [S] `vde-compositor`: fractional scale, and pictures cut, scaled and turned by `wp_viewporter` and `wl_surface`.
- [S] Only what a program says it changed is read anew, not its whole picture.
- [M] `vde-compositor`: dragging from one program to another, which is refused for now, and the primary selection.
- [M] `vde-input`: pointer acceleration, touchpads and their gestures in pure Rust.
- [S] The pointer on a plane of its own, so that moving it draws nothing anew.
- [S] The keyboard layout of the machine's console taken where the settings name none.
- [M] Screens, graphics cards and keyboards plugged in while the compositor runs, taken as they come.
- [M] `vde-text`: fonts found, shaped and rasterized, and drawn by `vde-render`, which leaves words out.
- [M] `vde-toolkit`: a window opened and drawn, input taken to `update`.
- [S] `vde-toolkit`: text fields, focus and the keyboard.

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

- [M] `vde-shell-v1` offered only to the session's own parts, and spoken by the toolkit.
- [M] `vde-panel`: open windows, the clock, sound, network, battery.
- [M] `vde-notifications`: the D-Bus interface applications use.
- [M] `vde-launcher`: desktop entries found and searched.
- [S] `vde-wallpaper`: a picture in its own colour space.
- [M] Portals for screenshots, screen sharing and choosing files.
- [S] Which parts the session starts, from the settings.

## 5. Logging in

- [M] Passwords checked in `vde-dm`. PAM is a C library and needs an exception to the rule on `unsafe`, or
  a helper process: to be decided.
- [M] The wire between `vde-dm` and `vde-greeter`, and the greeter under a supervisor.
- [M] A session started as its person, registered with logind.

## 6. Applications

- [M] `vde-files`: moving, copying, the bin, previews.
- [M] `vde-settings`: what it changes written to the settings file, and taken up by programs that run.
- [L] Accessibility: a tree of widgets for screen readers.
