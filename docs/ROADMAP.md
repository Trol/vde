# Roadmap

Open work only. An item is cut when it lands, never ticked; what it established goes into
[`ARCHITECTURE.md`](ARCHITECTURE.md), and what it left over becomes an item of its own.

| Complexity | Meaning |
|---|---|
| `S` | one function or file, a test beside it |
| `M` | several modules of one crate, or a design choice inside it |
| `L` | several crates, a new subsystem or open-ended work |

The milestones are in order, and so are the items within each.

## 1. A picture on a screen

- [M] `vde-vk`: a device, and images with a DRM format modifier exported as dma-bufs.
- [M] `vde-seat`: devices from logind over D-Bus, given up and taken back when the console is switched.
- [M] `vde-kms`: atomic commits, planes, page flips and their times.
- [M] `vde-render`: quads through one pipeline, from the working space to the display's.
- [S] `vde-compositor`: a frame a screen by its `Clock`, and a cleared screen shown by it.

## 2. A window

- [L] `vde-compositor`: the socket it is given served with `wayland-server`; `wl_compositor`, `xdg_shell`,
  `linux-dmabuf`, explicit synchronization, `wl_seat`; windows kept by `vde-wm`.
- [M] `vde-input`: events, pointer acceleration, touchpad gestures and keymaps in pure Rust.
- [M] `vde-text`: fonts found, shaped and rasterized.
- [M] `vde-toolkit`: a window opened and drawn, input taken to `update`.
- [S] `vde-toolkit`: text fields, focus and the keyboard.

## 3. Nothing brings it down

- [M] The toolkit connects anew after the compositor is replaced, with the same windows and state.
- [M] Where windows were, kept by the session and given to the next compositor.
- [S] A lost Vulkan device built anew.
- [M] A lock that no crash opens: `vde-lock`, and the compositor and session remembering it.
- [S] A client that stops answering is told apart from one that is slow, and never holds up a frame.
- [M] A test that kills every part in turn, in a session on a virtual card, and finds the rest unharmed.

## 4. Right colours, on time

- [M] `color-management-v1` offered and spoken, with the display's description given to clients.
- [M] The correction made by plane and CRTC hardware where there is any, compared with the shader's.
- [M] HDR: the signal to the display, reference white, and SDR windows beside HDR ones.
- [S] A screen's colours, a measured ICC profile and its white chosen in the settings.
- [S] Refresh ranges from the CTA and DisplayID blocks of an EDID, where the base block has none.
- [M] Variable refresh: which windows ask for it, and no flicker as the pace changes.
- [M] Fullscreen surfaces put on a plane directly.
- [S] A measure of latency and missed beats on real hardware.

## 5. A shell

- [M] `vde-shell-v1` offered only to the session's own parts, and spoken by the toolkit.
- [M] `vde-panel`: open windows, the clock, sound, network, battery.
- [M] `vde-notifications`: the D-Bus interface applications use.
- [M] `vde-launcher`: desktop entries found and searched.
- [S] `vde-wallpaper`: a picture in its own colour space.
- [M] Portals for screenshots, screen sharing and choosing files.
- [S] Which parts the session starts, from the settings.

## 6. Logging in

- [M] Passwords checked in `vde-dm`. PAM is a C library and needs an exception to the rule on `unsafe`, or
  a helper process: to be decided.
- [M] The wire between `vde-dm` and `vde-greeter`, and the greeter under a supervisor.
- [M] A session started as its person, registered with logind.

## 7. Applications

- [M] `vde-files`: moving, copying, the bin, previews.
- [M] `vde-settings`: what it changes written to the settings file, and taken up by programs that run.
- [L] Accessibility: a tree of widgets for screen readers.
