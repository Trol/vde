---
name: vde-design
description: The look, movement and wording of VDE. Use before you design, build, change or review anything a person sees in VDE - a panel, menu, dialog, notification, settings page, program window, icon, pointer, animation, mock-up or a sentence in the interface.
---

# Designing for VDE

1. Read `docs/DESIGN.md` whole. It is the only source of the rules; nothing here replaces it.
2. Look at what exists: `crates/vde-toolkit/examples/gallery.rs`, `crates/vde-toolkit/src/element.rs` and `quick.rs`, and the surface that is nearest to
   yours. Build from those parts. The look of other projects is no source, not even of ones that share our crates.
3. Decide which of these it is.

## A new surface, or a new look for one

The person chooses before it is built.

- Make two or three designs that truly differ in how they are laid out, not only in colour or corners.
- Draw them outside the program with the colours of the usual theme in `docs/DESIGN.md`, the font Inter and the Phosphor signs in
  `crates/vde-widgets/assets/phosphor`, at the size they will really have.
- Show the same states in each: at rest, pointed at, chosen, empty, very full with long names, failed, dark and light.
- Believable names and content, made up. Never those of the person or of their computer.
- Say which one you would take and why, in two sentences.

## A change to what exists

- Change the shared part, so that every place that uses it changes with it. Look for the others: `rg "Element::Name" crates`.
- Colours come from `Wear` and lengths from `Measure::of`. If a number is new, ask whether one in `docs/DESIGN.md` would do.
- What the person reads follows "Words" in `docs/DESIGN.md`.

## A review

Go through the ten rules and the list "Before it is done" with pictures of the running program, not with the code alone. Say what breaks which rule,
worst first, and what would mend it.

## Before you say it is done

Tick every line of "Before it is done". Look at real pictures of it, never at the code alone: `cargo xtask vm` for the desktop, the gallery for a part. Where the
work sets a new rule or number, change `docs/DESIGN.md` in the same commit.
