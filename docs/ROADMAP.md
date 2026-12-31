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

- [S] `vde-files`: a link in a folder that leads onto a share that stopped answering still holds up the reading of that folder, as
  it is asked what the link leads to.

## 2. What programs may do

Security comes first here. Each protocol is offered to everybody, to programs outside a sandbox or to nobody but VDE's own, and what gives power over others only to
the programs the person allowed it.
A program without a sandbox runs as the person and can do what the person can, so what it is refused keeps honest programs in bounds and is no wall;
the settings say so. For one in a sandbox it is a wall.

- [S] Notifying, hanging up a wallpaper, running unseen and hearing keys everywhere are said for each program in one place with its other permissions, where each is
  asked for or set on its own now.
- [S] Permissions seen to work with a panel, a dock and an automation tool of others, and which of them are so bound to a program that it is no use without them that they are
  asked for in one go.
- [S] A program run by an interpreter is named by what its own words say, which it can change. Named by what the kernel knows instead, where there is a way.
- [S] A pass for one capture: the part that starts `vde-shot` or `vde-cast` has the compositor let it in for the screen or the window that was chosen, once, instead of
  every helper of a part seeing everything.
- [M] The question for a permission, for who chose to be asked, by VDE itself: which program, what for, and whether once, until it ends or for good. Nothing lies over it, it takes no click in
  the moment it appears, no is what Escape says, and a program that asks again and again is refused without asking.
- [M] Settings: a program chosen and given or refused a permission before it asks, and when each last used one. The permissions that `xdg-desktop-portal` keeps in its
  `PermissionStore`, such as the camera, the microphone and the place, are among them.
- [S] `vde-shot`: the window that marks a picture, opened from the notice, is no child of a part any more and counts as an ordinary program, so it cannot copy where the clipboard at
  any time is offered to nobody.
- [S] A program that sends requests without a pause holds the compositor for as long as it does, since `wayland-backend` hears one program out before the next. Each
  heard for a share of a turn instead.
- [M] The keyring reviewed for its security by somebody who did not write it, before anyone relies on it: the file, the keys, who is let in and what is asked.
- [S] The notifications, the agent of polkit and the keyring read once more as an attacker would who is on the bus: how large what they take may be and what a path may point to.
- [M] Pictures, icons and documents of others are decoded in a process of their own that may open nothing and reach no network, by Landlock and seccomp, so that a file made to break
  a decoder gets nowhere.
- [S] What the parts of the shell, the greeter and the services are started with is cut to what each needs, in their systemd units.

## 3. A window

- [M] Things dragged between a program that speaks X11 and one that speaks Wayland.
- [S] An X11 program that draws its pointer with Xlib alone and was started with `XCURSOR_SIZE`, which a chosen pointer size sets for every program, draws
  it small on a scaled screen.
- [S] Each screen's own scale told to X11 programs that understand one for each output, which now all draw for the densest.
- [S] An X11 program that grabs the keys with a window that places itself, as some old viewers cover a screen with one, keeps the desktop's shortcuts.
- [M] Steam, games, Wine and older tools that speak X11 tried for hours in a real session.
- [S] Desktops of each screen on their own seen on two real screens, and which one each screen shows kept for the compositor that comes after one that failed.
- [M] A picture drawn by one GPU shown on the screens of another, where it is left out for now.
- [S] Touchpads, touchscreens and pointers that are quicker with haste felt on real hardware, and their numbers set by it.
- [S] Drawing tablets and pen displays of Wacom, Huion and XP-Pen tried on real hardware: tilt, rotation, the airbrush, pads with their rings,
  strips, dials and the lamps of their modes, and how long a stroke takes to be seen.
- [S] Settings: how hard a pen presses before it counts and how pressure grows from there, and what each of its buttons does.
- [S] Settings: the screen a tablet or a pen display belongs to, the part of the tablet that is used, and its proportions kept, which are stretched
  over all screens now.
- [S] A hand that rests on a pen display while the pen is near is not taken for fingers.
- [S] What a program calls the buttons, rings, strips and dials of a pad shown while they are used, and their keys that open settings or help.
- [S] Pads with a mode on the left and another on the right, of which only the first is followed now.
- [M] Input methods tried in a real session: fcitx5, ibus, squeekboard and wtype, what programs that do not speak
  `text-input-v3` need to be told by the session, and one that stops answering while it holds the keys.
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
- [S] The way a wheel is turned told by `wl_seat` 9.
- [S] Windows told to rest (`suspended`) while the session is on another console too.
- [S] The room there is told to a window again when it comes to another screen (`configure_bounds`).
- [S] The window below the pointer typed into without a click, as a choice.
- [S] `vde-toolkit`: the cursor of a field in a menu's search or in the settings put by a left click, and text there marked by dragging. Only keys do that
  now.
- [M] `vde-toolkit`: trees, dates, colours, boxes to tick, a spinner and panes with a line to drag, as elements of their own.

## 4. Nothing brings it down

- [S] The programs of `vde-toolkit` asking by `xdg-session-management-v1` to find their windows where they were, and their order on top of one
  another kept too.
- [S] A lost Vulkan device built anew.

## 5. Right colours, on time

- [S] Pictures of the toolkit's own programs described by `color-management-v1`, so that a photograph keeps its colours.
- [S] Colours of programs read from ICC profiles.
- [M] Films in YUV (NV12 and P010) taken from programs as they are and converted by the shader, their coefficients, range and the place of
  their colour told by `color-representation-v1`, which so far says only how RGB pictures are written.
- [M] The correction made by plane and CRTC hardware where there is any, compared with the shader's.
- [S] HDR seen on a real screen: its signal, its white, SDR windows beside HDR ones and the pointer over both.
- [S] A screen's colours, a measured ICC profile and its white chosen in the settings.
- [S] Refresh ranges from the CTA and DisplayID blocks of an EDID, where the base block has none.
- [S] Variable refresh without a flicker as the pace changes, seen on real screens.
- [S] Pictures shown without waiting for the beat, seen with games on real screens. The virtual machine has no such flips.
- [S] A picture shown as it is on a plane that lies above the rest, where it does not fill the screen.
- [S] A measure of latency and missed beats on real hardware.
- [S] The night light seen on real screens: its table on AMD, Intel and NVIDIA cards, with HDR, the pointer's plane and variable refresh, and that a
  console or another desktop gets its own colours back.
- [S] `wlr-gamma-control-v1` for programs that set the colours of a screen themselves: while one holds a screen its table is shown, and the night
  light rests there.
- [S] The night light goes by a new time zone at once, not only from its next change on.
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

## 6. A shell

- [M] A picker of emoji, by a shortcut where one types (Super+. is free): searched in the person's language, those used lately first, with tones of skin, symbols and special
  letters. What is picked goes into the field that was typed into, in programs of others and of X11 too, and is copied where that cannot be done. Designs to choose from come first.
- [M] A first start, shown once to a person who has no settings yet: a few short pages, each of which can be skipped, for the language, the keyboard, light or dark with the accent,
  the taskbar, and the network where there is none. Each choice is seen at once, and the settings open it again. Designs to choose from come first.
- [S] What programs can be asked for besides being opened, such as a new private window, found by the search.
- [S] `vde-clipboard`: a picture of the screen is said to come from the window that was typed into when it was copied, and should be said to
  come from `vde-shot`.
- [S] `vde-clipboard`: what is copied while the list is open shows in it at once, not only when it is opened next.
- [S] `vde-clipboard`: what is edited is written in the letters of the interface rather than in those of one width of the editor.
- [S] The start menu: what an icon of its rail is called shown where the pointer rests, the arrows left and right through its icons, and a
  corner it is resized by.
- [S] Urgent notifications make way while the notification centre is open, and the programs in Settings → Notifications appear as they send one.
- [S] Notifications glide together when one between them goes, and what moves within a program keeps to the speed chosen.
- [S] A card dropped on the bell is put away into the notification centre, to be looked at later.
- [S] In the notification centre an answer typed where one is asked for, and a card dragged aside cleared.
- [S] The time of a notification that waits behind those shown stands still until it is seen.
- [S] Hidden wireless networks, and those that ask for an account.
- [S] Networks where no NetworkManager runs.
- [S] The pointer captured apart from the screen, for programs that lay it over the picture themselves.
- [M] The lock and the questions of polkit answered with a finger, a card or a security key (FIDO2) instead of a password, which always works too.
- [S] Pictures shown in their own colour space, and turned as their camera was, which only the previews of `vde-files` do.
- [M] Films of the screen on graphics cards that code no H.264 themselves, by the processor, which are not made at all now.
- [S] Films larger than the graphics card codes in H.264, often 4096 × 2176, in HEVC or AV1. They are made smaller now.
- [S] A window filmed for itself, wherever it goes, where the part of the screen it lay in is filmed now.
- [S] Films of the screen tried on Intel and NVIDIA cards, at 4K, with real microphones, and opened by the programs people send them to.
- [M] Marks on a picture picked up again after they were made: moved, resized, recoloured or thrown away one by one, and lines, boxes and ellipses held
  straight or square with Shift.
- [S] Text of several lines on a picture, and put in with an input method where it is written rather than below the picture.
- [M] A screen that is shared also controlled from afar, by the portal for it and `libei`.
- [S] Which parts the session starts, from the settings.
- [S] A sound of a notification in Opus, as a program in a sandbox may hand one over, or of more than two channels is not played.
- [S] Settings → Notifications: the sound theme chosen from those installed. Now only `sound-theme` in the settings file names one.
- [M] `vde-keyring`: what KDE's keyring holds brought into VDE's, once and when the person asks for it, beside "bring one back". Only a copy of the wallet is read and nothing
  of KDE's is ever changed. It says what was found and what would come over, asks for the password of the wallet, which may be another than that of the login, and keeps what is
  in VDE's keyring already, as `Content::takes_in` does. `kwallet-parser` (MIT, pure Rust, no `unsafe`) may be the reader once its code has been read. To find out first: whether what
  programs find their entries by lies in `kdewallet_attributes.json` alone, and whether that crate reads it. What comes over has no known owner, so no program reads it unasked.
  Tested with wallets made for it, never with a real one.
- [S] The same for the keyring of GNOME.
- [S] The keyring told by hand that a program moved to another place, whose entries it is asked about now.
- [S] Chromium and programs built on it take the keyring only of desktops they know by name: what they need to be told, and whether VDE says it for them.
- [M] An agent for SSH, and the key phrases of its keys in the keyring.
- [L] Passkeys for browsers and programs, those in a sandbox too: making one and signing in with it, asked by VDE in a window that names the program and
  the site. By `credentialsd` and `libwebauthn` of Credentials for Linux if they hold, whose portal is still a proposal: to be decided.
- [M] Passkeys on a security key over USB and NFC: which key to touch, its PIN, how many tries are left, and which account where it holds several.
- [M] Passkeys on a phone nearby, by a QR code and Bluetooth.
- [L] Passkeys kept by the machine itself, sealed by its TPM and given out only after a finger or the password, and those of a password manager offered
  beside them.
- [M] Settings: passkeys and security keys: what is kept, taken away one by one, the PIN of a key set and changed, a key emptied, and fingers added.
- [M] People who are not in `/etc/passwd`, such as those of `systemd-homed` or a company, unlock the session and are offered as administrators.
- [M] What plays is shown and paused on the lock screen. The cover is a file another program wrote, so it must be read and made
  small outside the process that takes the password, and only the title, the artist and the buttons may be given away.
- [S] Pictures of the screen after a few seconds, only into the clipboard, and into a folder and a format one chooses.
- [S] `vde-shot`: with or without the pointer, chosen in the tool before anything is taken, once the pointer can be captured apart from the screen.
- [S] `vde-shot`: the window under the pointer tagged with its icon and name, and windows still found after a wait: `vde_windows_seen_v1` says neither title nor program,
  and a helper of the shell is not told the windows at all.
- [S] `vde-shot`: the seconds counted down on the screen while it waits, and Escape to stop, on a surface that takes neither keys nor clicks and is gone at once.
- [S] The language chosen for VDE handed to the other programs of the session too.
- [S] The first day of the week chosen apart from the region of dates, which Linux has no setting of its own for.
- [S] A time zone chosen in the settings is shown by the panel, the lock and the other parts at once. They take up to five minutes to see it now.
- [S] An icon of the panel carried by a finger, to put it behind the arrow, and VDE's own signs carried as programs' icons are.
- [S] A part of the panel taken off by carrying it off the panel, while it is being arranged.
- [M] Settings: addresses, DNS and proxy of a network, and a VPN made or read from a file.
- [S] Settings → People: logging in by oneself, once `vde-dm` can do it.
- [S] One's own password changed without AccountsService, which would mean driving `passwd` by the words of whatever PAM asks.
- [S] Settings → People: those who have never logged in here and are not in `/etc/passwd`, such as people of `systemd-homed` or of a company.
- [M] Settings: printers.
- [S] Which of Shift, Ctrl, Alt and Super stick is shown on the screen, for who turned that on. It is only felt now.
- [S] Colours changed for those who tell red and green or blue and yellow apart badly, and a screen in grey.
- [S] The Arabic, German and Polish of VDE read and mended by people who speak them, as a machine wrote them.
- [S] Arabic looked at on a real screen in every program of VDE, with the pointer, a finger, popups and a change of language while they run: the turning is
  known from tests alone.
- [S] Fields begin at the right where what is typed is Arabic. They begin at the left now.
- [S] Text written on a picture in `vde-shot` goes by whole letters and by what is seen from right to left, as fields of the toolkit do.
- [S] The buttons beside a copy in `vde-clipboard` are walked through with Left where they are laid out from right to left, and the paper plane of an answer, `Icon::Send`, points the other way there.
- [S] What `vde-helper` says of a failure is told in the language of the person who asked, as it is written in English now.
- [M] What the compositor draws itself, its title bars and menus among it, laid out from right to left where the language is.
- [M] Settings: sound for those who care how it is played: the rates PipeWire may switch between, chosen several at once so that music is not resampled, how
  well it resamples where it must, the length of its buffer, and the format of each device. Each of these for one program alone too, which is
  known by its desktop entry, and what a program really plays at shown beside it.
- [L] AirPods and the headphones like them at home in VDE, in place of LibrePods: how full each bud and the case are, noise cancelling, transparency and
  adaptive modes, music that pauses when a bud is taken out, what a press does, their name, and going over from another device. It
  lies in quick settings and on the page of Bluetooth, not in a program of its own, and what a model cannot do is not shown. Their protocol
  over L2CAP is spoken by a crate of ours, without root and without a patched Bluetooth daemon.

## 7. Logging in

- [S] A session that cannot be locked, as its account has run out or is not in `/etc/passwd`, says so where the person sees it, and not only in the journal.
- [M] Logging in with a security key or a finger, by VDE itself. The keyring still opens, or asks for the password once.
- [M] People who are not in `/etc/passwd`, those of a directory or of systemd-homed.
- [S] A password that has run out changed at the login screen.
- [M] Another person logs in while the session of the first one stays open, and one goes from one to the other.
- [S] One person logged in without a password when the machine starts, for who wants that.
- [S] The login screen in the colours and with the picture of who logged in last.
- [S] Nothing of the console is seen between the login screen and the desktop.
- [S] The pictures of people read by a process that never holds a password.

## 8. Applications

- [S] `vde-shot`: a sign that counts down while a picture waits, pictures kept as JPEG or WebP and the part that was taken last offered again.
- [M] `vde-editor`: text from right to left and scripts that join their letters, and emoji of several parts as one. The many-lines element
  writes letter after letter into cells now.
- [S] `vde-editor`: colours past the first 16 KiB of a line, and what such a line opens carried to the lines below.
- [S] Title bars with the window buttons on the left, as a choice, for the programs' own bars and those of the desktop.
- [S] `vde-files`: the bins of other drives in one.
- [S] `vde-files`: previews of films and documents, and those kept that other programs made.
- [M] `vde-files`: previews of the raw files of cameras, from the picture they carry.
- [S] `vde-files`: on a drive of the machine too, the small picture a camera wrote shown first, until the whole one is drawn.
- [S] `vde-keyring`: a saved copy brought back over a file that cannot be read, which the keeper refuses now, and such a file told of
  before a password is tried.
- [S] `vde-keyring`: the keys that programs in a sandbox were given for their own files, listed and forgotten.
- [S] `vde-keyring`: rows that glide when they are searched or removed, and an entry that grows open while those below it make room.
- [S] `vde-files`: Windows computers found on the network, which do not tell of themselves over mDNS.
- [M] `vde-files`: shares over NFS and SFTP.
- [L] Accessibility: what `Aloud` says of the widgets, told to screen readers.
- [S] `vde-files`: what is written in documents (ODT, DOCX, PDF) found by the search, which reads plain text only.
- [L] `vde-archive`: archives looked into, unpacked and made, as Ark does: ZIP, 7z, tar with gzip, xz, zstd and bzip2, and RAR read. Files are dragged out
  without unpacking the rest, passwords are asked for, and nothing is written outside the folder it is unpacked into. `vde-files` unpacks and packs
  from its menu by the same crate.
- [M] `vde-space`: what fills a drive or a folder, as Filelight does: rings or blocks to go down into, counted while they are seen, and what
  is found opened in `vde-files` or put in the bin.
- [L] `vde-disks`: drives and their partitions, as GNOME Disks does: made, resized, formatted, encrypted and mounted at start through UDisks, the health
  of a drive by SMART, how fast it is, and images written to and read from it. What destroys data says what is lost before it is done.
- [L] `vde-tasks`: what runs, as programs with their windows and not only as processes: processor, memory, GPU, disk and network of each and of the machine
  over time, ended or killed from there, and services of the session. It opens at once on a machine that hardly answers.
- [L] `vde-view`: pictures looked at. One opens at once and its neighbours in the folder are ready before they are asked for. It is zoomed, turned, cropped, shown one after
  another, copied, put in the bin and hung up as the wallpaper; marks are made in `vde-shot`, in whose place it opens pictures from then on. The turning of the camera is heeded,
  colours go from the profile in the file to that of the screen, HDR pictures and those of ten bits and more keep their light, moving ones (GIF, WebP, APNG) keep their pace, and
  at 100 % one pixel is one pixel on a scaled screen too. Designs to choose from come first.
- [L] `vde-play`: films and music, played right before anything else. Matrix, range, curve and primaries are as the film says (BT.601, 709, 2020, PQ, HLG), and sensible where it
  says nothing; HDR goes on to a screen that takes it and is rolled off as BT.2390 says on one that does not; where the samples of colour lie, pixels that are not square, turned
  and interlaced films are heeded. Each picture keeps step with the screen and its variable refresh, none is dropped or shown twice without need, sound and picture stay together
  over Bluetooth as well, and a jump lands on the very picture. Subtitles with their looks (SRT, ASS, PGS), several tracks of sound, chapters, speed without a changed pitch, and
  the place it was left at. Checked against known test films and measured, not by eye. Designs to choose from come first.
- [S] How `vde-play` decodes, settled before it is begun: Vulkan Video is there already, but not on every card and for every format, and decoders by the processor for H.264, HEVC,
  VP9 and AV1 hardly exist in pure Rust. The person is asked before a C library is taken in.
- [M] `vde-camera`: pictures and films from a webcam over the camera portal and PipeWire: which camera, its size and rate, a timer, the picture mirrored
  or not, light and focus where the camera has them, and a microphone chosen for films.
- [M] `vde-calculator`: sums typed as they are written, with what was reckoned before kept, a scientific and a programmer's side, units and currencies. What
  is typed is reckoned by `vde-sums`, which knows units and no currencies.
- [S] `vde-sums`: an answer is grouped as its language groups numbers, with a space in Polish, and not always by the mark that
  does not mark the decimals.
- [S] `vde-files`: what was undone done again.
- [S] `vde-files`: a terminal opened in a folder.
- [S] vibeterm is the usual terminal wherever one is asked for, by a folder, a program that runs in one, the shortcut or the start menu, if it is installed and nobody chose another.
  Today `xdg-terminal-exec` is asked before it (`vde-programs`), so that another may open though none was chosen. VDE has no terminal of its own.
- [M] `vde-files`: two folders beside each other, and several files renamed at once.
- [S] `vde-files`: checksums among what is told of a file.
- [S] `vde-files`: more in Properties: the version of a program and where it comes from, and who plays a song in MP4 or WAV.
- [M] `vde-toolkit`: a dialog that is moved by its bar, or is a window of its own that stays while the window behind it is used.
- [S] `vde-files`: a list that goes on while files are dragged to its upper or lower edge.
