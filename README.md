# VDE

A desktop environment for Linux: its own Wayland compositor, display manager, session, shell, toolkit
and applications, drawn with Vulkan and written in Rust.

> **VDE is a skeleton.** The crates, what may reach what, and the logic that needs no screen are here.
> The compositor shows nothing yet and nobody can log in.
> [`docs/ROADMAP.md`](docs/ROADMAP.md) says what is open.

- **One crash is one crash.** Every part of the shell is a process of its own under a small supervisor.
  A panel that crashes comes back alone; the compositor can be replaced while the display stays open.
- **Colours that are right.** Every screen is corrected by what its EDID says of it.
- **Frames that are on time.** Each screen has its own clock, and variable refresh where it is offered.
- **Wayland only.** No X11, no wlroots, no Smithay, no toolkit of others.

[`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) says how it is built and why.

## Build

VDE needs a current stable Rust and a Vulkan 1.3 driver.

```sh
cargo build
cargo run -p vde-compositor -- doctor
```

`doctor` says what this machine offers: its GPUs, its screens with their colours and refresh, and its
input devices. Run in a desktop or on a console of your own.

`cargo xtask check` is the gate before a push. It needs `rust-formatter`, `cargo-nextest` and
`cargo-audit`.

## Licence

AGPL-3.0-or-later.
