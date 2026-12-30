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

## 1. What goes wrong today

Found by reading the code, not by running it: each begins with a test that shows it.

- [S] `vde-work`: a file that is replaced where there is no bin is gone for good and unasked, though the question promised
  the bin (`Clash::Replace` in `work.rs`). It is asked again before that.
- [S] `vde-work`: files moved between drives lose the rights given to single people (POSIX ACLs) and every attribute that is not `user.`,
  or is larger than 64 KiB, before the source is deleted (`dress` in `copying.rs`). What cannot be kept is told, and the source stays.
- [S] `vde-work`: two programs that throw away files of one name at once: the second deletes the `.trashinfo` the first has just written,
  and where that file came from is lost (`Bin::claimed`).
- [S] `vde-work`: a folder that was joined with another and is moved back by undoing: the folder it came from is made again first.
- [S] `vde-helper`: a name that is not UTF-8 renamed or moved as administrator ends the helper after the work was done, as `Done::Moved`
  is not written by `said::path`.
- [S] `vde-helper`: what the administrator throws away goes to root's own bin, where the person never finds it.
- [S] The compositor lives on where a card refuses to be cleared, on coming back to the console, on waking or as a screen goes: the
  error of `clear_for` ends it now, against "a screen that fails is one screen".
- [S] A pointer held over a surface that is less than a pixel large ends the compositor, by a `clamp` whose end lies before its start
  (`confined` in `pointers.rs`).
- [S] `speed = nan` below `[motion]` in the settings ends whatever moves something, the compositor among it (`Motion::lasts`).
- [S] A second program that asked to lock and was refused can still lay a surface over the lock and be typed into: `get_lock_surface` is
  only for the one that holds it.
- [S] Any program that asks for a pointer (`wl_seat.get_pointer`) takes it from the program below it: while a button is held that one hears
  no more of it, not even the release. Only the new pointer is told.
- [S] `vde-portal` looks for a file `.locked` that nobody writes, so programs are never told that the session is locked. It is the file that is there
  while the session is open.
- [S] `vde-portal`: a program that goes away while the person is still asked what to share leaves a `vde-cast` behind that films for good.
- [M] `vde-portal`: a `vde-cast` that never answers holds up every other question of every program, as all wait for one turn, and one that waits
  for its turn cannot be called off.
- [S] What was copied is read from all its pipes at once: one kind after the other loses kinds of a program that writes them in another order, and
  has files that were cut taken for copied. All kinds together get one limit, where each has 64 MiB now.
- [S] `vde-clipboard`: a program that asks for what was copied and never reads it holds a thread and a pipe for good. It is given up on as
  `transfer::send` does.
- [M] `vde-toolkit`: menus and leaves hear fingers, input methods, what is dragged over them and the scale of their own screen, and show the pointer
  of what lies below it. `Raised::hear` drops all of that.
- [S] `vde-toolkit`: menus and what is copied name the press that caused them, not whatever came last, which other compositors refuse.
- [S] `vde-toolkit`: a menu goes along when what it belongs to moves, not only when its size changes.
- [M] Another card is offered to programs, and takes the pictures of the screen, once the first one is unplugged.
- [M] A card that refuses one picture for a moment does not cost a screen its HDR, its pointer plane or its variable refresh for good, and
  a screen that fails after its first picture is not lit again without end.
- [S] A film in HDR that is brighter than the screen is rolled off when it fills the screen too, where it is shown as it is now.
- [M] Moving, resizing, dragging, copying, menus and tokens asked for with a press that never was are refused: serials are not looked at now.
- [S] Pointers that name a place and not a way, such as those of virtual machines, reach every screen and not the first alone.
- [S] Something dragged to a program with an old `wl_data_device` ends for the program it came from too.
- [S] `vde-notifications`: one clock for all notices instead of a sleeping thread for each, which a program can ask for until none is left.
- [S] `vde-notifications`: a number a program names on its own is not given to the next one too, as happens once the part was started again.
- [S] `vde-notifications`: pictures without transparency are not taken for see-through (`has_alpha` in `image-data`).
- [S] `vde-notifications`: a picture named by a program that is a pipe is not waited for, and the icons that were looked for are not kept without end.
- [M] `vde-status`: pairing over Bluetooth asks for the PIN and for each service instead of saying `0000` and yes, hears it when the other side
  calls off, and works without a search under way.
- [S] `vde-status`: a wireless network whose password is typed anew keeps its addresses and the rest of its profile.
- [S] `vde-status`: a battery that tells no voltage is still a battery.
- [S] Programs that ask for an address (`%u`, `%U`) are given one and not a path, which goes wrong with `#`, `?` and `%` in names.
- [S] Settings changed by two programs at once: neither change is lost, by a lock beside the file. What the screens were before a trial is
  written in one go, so that a full disk leaves no empty one to go back to.
- [S] `vde-dates`: the year first where the language has it so, such as in Hungarian and Lithuanian.
- [S] `vde-files`: names that are not UTF-8, or nearly 255 bytes long, renamed, doubled and thrown away without being changed otherwise.
- [S] `vde-files`: files with holes, such as disks of virtual machines, copied with them.
- [S] `vde-files`: files that were cut stay cut until they were moved, also where the question about a clash is called off.
- [S] `vde-files`: a file left half copied by a crash is seen with the hidden ones, so that it can be deleted.
- [S] `vde-files`: a share opened by a name without a password, which is taken for a guest now, and by the next address of a computer where the
  first does not answer.
- [M] `vde-files`, `vde-settings` and `vde-launcher`: no disk or share is waited for while drawing or typing: what a file is, whether a folder is far away,
  settings saved with every step of a slider, programs read anew each time.
- [S] `vde-files`: previews of pictures on shares only where they are small, as each is read whole now.
- [S] `vde-settings`: a screen that is off marks no other one on the map.
- [S] `vde-shot`: the notice of a picture works after something else was copied, and nobody waits for it once it is gone.
- [S] Passwords of the lock, of polkit, of shares and of drives are a `Secret` that is wiped, as those of the login are.

## 2. A window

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
- [S] Windows that are put away or on another desktop told so (`xdg-shell` 6, `suspended`), so that browsers rest, and the way a wheel is
  turned told by `wl_seat` 9.
- [S] The room there is told to a window again when it comes to another screen (`configure_bounds`).
- [M] Panels and docks of others that list, bring up and close windows by `wlr-foreign-toplevel-management-v1`, not for programs in a sandbox.
- [S] Older tools for the clipboard by `wlr-data-control-v1`, beside `ext-data-control-v1`.
- [M] Screens put to rest by programs of others (`wlr-output-power-management-v1`), and a pointer moved by them (`wlr-virtual-pointer-v1`), not
  for programs in a sandbox.
- [S] The window below the pointer typed into without a click, as a choice.
- [M] `vde-toolkit`: text fields that go by whole letters as they are seen, such as an emoji of several parts, undo and do again, and put the cursor right in
  text from right to left.
- [S] `vde-toolkit`: what is marked pasted by the middle button. `vde-wayland` can do it already.
- [M] `vde-toolkit`: scrolling sideways.
- [S] `vde-toolkit`: the numbers' block of a keyboard goes through menus, questions, searches and fields too.
- [M] `vde-toolkit`: trees, dates, colours, boxes to tick, a spinner and panes with a line to drag, as elements of their own.
- [M] `vde-toolkit`: only the part of a window that changed is told to the compositor, and nothing is laid out anew where nothing did.

## 3. Nothing brings it down

- [M] `xdg-session-management-v1`, with which a program that is started again finds its windows where they were.
- [S] A lost Vulkan device built anew.

## 4. Right colours, on time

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
- [M] Warmer light in the evening, by the hour or by the sun, and `wlr-gamma-control-v1` for programs that do it themselves.
- [M] One screen shown on another too, for talks.
- [S] Eight bits dithered, so that dark gradients show no steps.
- [M] The brightness of screens on a cable, over DDC/CI, and the range of colours over HDMI where a television gets it wrong.
- [S] Pictures of the screen taken without the two images nothing is drawn into, and thrown away without waiting for the whole GPU.
- [L] A screen or window that is shared keeps its colours and its light. Everything filmed goes through sRGB in eight bits now (`Display::SRGB` in
  `captures.rs`, `Depth::Eight` in `lender.rs`, `BGRx` alone in `said.rs`). It is drawn from the working space instead, straight into what the other program
  takes: PQ in BT.2020 with ten bits for HDR, ten bits for wide gamuts, and half floats for who wants light as it is.
- [M] What a film is written in told over PipeWire: the best is offered first and eight bits in sRGB last, each with its corners, curve, matrix and range, so
  that nothing is washed out or guessed. How bright white and the brightest light are is told too, as far as PipeWire has a way to.
- [M] Who takes no HDR gets a picture made for it: rolled off as BT.2390 says and dithered, never cut off, with white as bright as on any screen. Two who
  look at one screen each get their own, and one of them never makes it worse for the other.
- [S] Pictures in ten bits and their colours offered to capturing programs by `ext-image-copy-capture-v1`, with a way for `vde-cast` to be told what they are, as
  that protocol says nothing of colours.
- [S] A film goes on without a break when HDR is turned on or off, a window goes to another screen or its size changes: what it is written in is agreed on anew.
- [S] Films as quick as the screen, at 144 Hz and more, and in step with variable refresh, each picture with the time it was shown. The game that is filmed
  loses no picture by it, and none is copied by the processor.
- [M] Films ready for the encoder: P010 and NV12 drawn by the GPU, where who looks takes them, so that a stream needs no other conversion.
- [S] HDR in films seen from end to end: known patches of colour and light sent through `vde-cast` and measured where they arrive, then OBS and a browser
  tried, and written down what each of them takes.
- [S] What changed in a film told to who looks (`SPA_META_VideoDamage`), and films of windows with what is see-through.

## 5. A shell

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
- [M] The lock and the questions of polkit answered with a finger, a card or a security key (FIDO2) instead of a password, which always works too.
- [S] Pointers that move, such as the one that waits, moving.
- [S] Pictures shown in their own colour space, and turned as their camera was.
- [S] Pictures of the screen marked and cropped after they were taken, and films of it.
- [M] A screen that is shared also controlled from afar, by the portal for it and `libei`.
- [S] The pointer told apart from a film, and those over `wlr-screencopy-v1` told of in the panel.
- [S] The emblems of programs one does not want to see all the time, put away behind a button of the panel.
- [S] Which parts the session starts, from the settings.
- [L] Power: a warning when the battery runs low and sleep before it is empty, what closing the lid does, hibernation, sleep after a while
  that nobody was here, and the profiles of `power-profiles-daemon`.
- [M] A click on a notification brings up its window, by a token told with `ActivationToken`, and notices with a sound.
- [S] Notifications of single programs silenced.
- [M] The portals `Notification` and `Background`, so that programs in a sandbox need no portal of another desktop for them.
- [L] A keeper of secrets (`org.freedesktop.secrets`) and the portal `Secret`, or one of others started and opened with the session.
- [L] Passkeys for browsers and programs, those in a sandbox too: making one and signing in with it, asked by VDE in a window that names the program and
  the site. By `credentialsd` and `libwebauthn` of Credentials for Linux if they hold, whose portal is still a proposal: to be decided.
- [M] Passkeys on a security key over USB and NFC: which key to touch, its PIN, how many tries are left, and which account where it holds several.
- [M] Passkeys on a phone nearby, by a QR code and Bluetooth.
- [L] Passkeys kept by the machine itself, sealed by its TPM and given out only after a finger or the password, and those of a password manager offered
  beside them.
- [M] Settings: passkeys and security keys: what is kept, taken away one by one, the PIN of a key set and changed, a key emptied, and fingers added.
- [M] People who are not in `/etc/passwd`, such as those of `systemd-homed` or a company, unlock the session and are offered as administrators.
- [M] The search does sums, runs a command, finds single settings and files, and locks, sleeps and turns off.
- [S] Pictures of the screen after a few seconds, only into the clipboard, and into a folder and a format one chooses.
- [S] The wallpaper fitted, centred or tiled, and another one on each screen.
- [M] Settings: the programs that open the web, mail, text, pictures and films by default.
- [M] Settings: language, region, time zone and the clock set by the network.
- [M] Settings: addresses, DNS and proxy of a network, and a VPN made or read from a file.
- [S] Settings: a page about the machine and the version of VDE.
- [M] Settings: people, their names, pictures and passwords.
- [M] Settings: printers.
- [M] For those who see or type with difficulty: a magnifier of the screen, high contrast, and keys that stick, wait or do not repeat.
- [L] VDE in other languages than English, and numbers written and read as `LC_NUMERIC` has them.

## 6. Logging in

- [M] Passwords checked in `vde-dm`. PAM is a C library and needs an exception to the rule on `unsafe`, or
  a helper process: to be decided.
- [M] The wire between `vde-dm` and `vde-greeter`, and the greeter under a supervisor.
- [M] Logging in with a security key or a finger, once passwords work. The keeper of secrets still opens, or asks for the password once.
- [M] A session started as its person, registered with logind.
- [S] The desktop to begin chosen at the login screen, among all that are installed (`wayland-sessions`, `xsessions`), KDE and others too. The last one of each person is remembered.

## 7. Applications

- [L] A program to read and write text in.
- [S] `vde-files`: folders that open while something is held over them, and the bins of other drives in one.
- [S] `vde-files`: previews of films and documents, and those kept that other programs made.
- [S] `vde-files`: the passwords of shares kept, once a keeper of secrets is spoken to.
- [S] `vde-files`: Windows computers found on the network, which do not tell of themselves over mDNS.
- [M] `vde-files`: shares over NFS and SFTP.
- [S] Programs with GTK 3, which ask no portal, told whether VDE is dark or light.
- [L] Accessibility: what `Aloud` says of the widgets, told to screen readers.
- [M] `vde-files`: files found in the folders below too, and by what is in them.
- [M] `vde-files`: archives opened, unpacked and made.
- [S] `vde-files`: what was undone done again.
- [S] `vde-files`: a terminal opened in a folder.
- [M] `vde-files`: two folders beside each other, and several files renamed at once.
- [S] `vde-files`: checksums among what is told of a file.
