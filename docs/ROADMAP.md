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

- [S] `vde-panel` and `vde-editor`: no disk or share is waited for while drawing or typing: the start menu reads what was used, and the editor watches
  folders, on the thread that draws.
- [S] `vde-files`, `vde-settings` and `vde-launcher` begin without waiting for the home folder: the settings, the kinds of files, the orders of folders,
  fonts, themes and keyboard layouts are read before the first window.
- [S] `vde-files`: a preview of a large picture on a share from the small one a camera writes into it, read from its head alone.
- [S] `vde-files`: a share that stops answering holds up the previews and the counts of every other folder, as the few threads that make them wait
  for it.

## 2. What programs may do

Security comes first here. Each protocol is offered to everybody, to programs outside a sandbox or to nobody but VDE's own, and not yet to one program and not another.
A program without a sandbox runs as the person and can do what the person can, so what it is refused keeps honest programs in bounds and is no wall;
the settings say so. For one in a sandbox it is a wall.

- [L] Permissions, one by one, for each program: allowed, asked for or refused, as seeing the screen is now (`captures` in the settings, `seeing.rs` of
  `vde-portal`). They are to read the clipboard unasked, to list
  windows, to bring up, move and close those of others, to lie over the desktop, to lock it, to arrange the screens, to keep it awake, to take the keys of the desktop, to hold the pointer,
  to move it and to type for the person, to hear keys everywhere, to notify, to hang up a wallpaper and to run unseen. One table of them, read by the compositor and by `vde-portal` alike.
  What the person has not allowed is refused, for programs without a sandbox too, and a quiet notice says once for each program what was refused and leads to
  the settings. Being asked the first time instead is a choice there, off as VDE comes. What comes through a portal is asked for as it is now.
- [M] Who a program is: in a sandbox by what `security-context-v1` tells, which is thrown away now, and otherwise by the file the kernel says it runs, held by a
  pidfd so that no other process takes its number. A program run by an interpreter is told apart from it, or said not to be known.
- [S] A pass for one capture: the part that starts `vde-shot` or `vde-cast` has the compositor let it in for the screen or the window that was chosen, once, instead of
  every helper of a part seeing everything.
- [S] The administrator's file in `/etc/vde` turns off permissions too, as it does protocols now, and the settings of a person show it and cannot widen it.
- [M] The question for a permission, for who chose to be asked, by VDE itself: which program, what for, and whether once, until it ends or for good. Nothing lies over it, it takes no click in
  the moment it appears, no is what Escape says, and a program that asks again and again is refused without asking.
- [M] Settings: what each program may, when it last did, taken back at once with what is running ended by it. The permissions that `xdg-desktop-portal` keeps in its
  `PermissionStore`, such as the camera, the microphone and the place, are among them.
- [S] `vde-shot`: the window that marks a picture, opened from the notice, is no child of a part any more and counts as an ordinary program, so it cannot copy where the clipboard at
  any time is turned off.
- [S] While the session is locked nothing is filmed, listed, copied or typed by any program, with a test for each way to do it.
- [M] What one program may use up: windows, surfaces, buffers, shared memory, files held open and questions waiting. Who goes beyond is cut off alone, and
  nobody else notices.
- [M] Every service VDE offers on D-Bus and every helper that is root read as an attacker would: who may call it, how large what it takes may be, what a path may point to, and
  a test for each hole found.
- [M] Pictures, icons and documents of others are decoded in a process of their own that may open nothing and reach no network, by Landlock and seccomp, so that a file made to break
  a decoder gets nowhere.
- [S] What the parts of the shell, the greeter and the services are started with is cut to what each needs, in their systemd units.

## 3. A window

- [M] Things dragged between a program that speaks X11 and one that speaks Wayland.
- [M] Programs that speak X11 sharp on a screen with a scale above 1, and told the theme of pointers, letters and colours by XSETTINGS and `Xft.dpi`.
- [S] X11 windows that say when they have drawn a size (`_NET_WM_SYNC_REQUEST`) and are asked whether they still answer (`_NET_WM_PING`).
- [S] `xwayland-keyboard-grab-v1`, for virtual machines and remote screens that speak X11.
- [M] Steam, games, Wine and older tools that speak X11 tried for hours in a real session.
- [S] Desktops of each screen on their own seen on two real screens, and which one each screen shows kept for the compositor that comes after one that failed.
- [M] A picture drawn by one GPU shown on the screens of another, where it is left out for now.
- [S] Touchpads, touchscreens and pointers that are quicker with haste felt on real hardware, and their numbers set by it.
- [S] Two windows side by side made wider and narrower together, by the line between them.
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
- [M] `vde-toolkit`: text fields that go by whole letters as they are seen, such as an emoji of several parts, undo and do again, and put the cursor right in
  text from right to left.
- [S] `vde-toolkit`: what is marked pasted by the middle button. `vde-wayland` can do it already.
- [M] `vde-toolkit`: scrolling sideways.
- [S] `vde-toolkit`: the numbers' block of a keyboard goes through menus, questions, searches and fields too.
- [M] `vde-toolkit`: trees, dates, colours, boxes to tick, a spinner and panes with a line to drag, as elements of their own.
- [M] `vde-toolkit`: only the part of a window that changed is told to the compositor, and nothing is laid out anew where nothing did.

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

- [S] Programs started in a scope of systemd of their own, by which portals and the lists of processes know them. The keys of a program that says no name of
  its own, and of no other, are kept without one now.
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
- [S] Pictures shown in their own colour space, and turned as their camera was.
- [M] Films of the screen, taken as pictures of it are.
- [M] Marks on a picture picked up again after they were made: moved, resized, recoloured or thrown away one by one, and lines, boxes and ellipses held
  straight or square with Shift.
- [S] Text of several lines on a picture, and put in with an input method where it is written rather than below the picture.
- [M] A screen that is shared also controlled from afar, by the portal for it and `libei`.
- [S] How far a download is, and how much is unread, on the tile of a program that tells it (`com.canonical.Unity.LauncherEntry`).
- [S] The emblems of programs one does not want to see all the time, put away behind a button of the panel.
- [S] Which parts the session starts, from the settings.
- [M] A click on a notification brings up its window, by a token told with `ActivationToken`, and notices with a sound.
- [M] The portals `Notification` and `Background`, so that programs in a sandbox need no portal of another desktop for them.
- [M] The keyring: what a program kept in KWallet or the keyring of GNOME brought over, once and when the person asks for it.
- [S] The keyring told by hand that a program moved to another place, whose entries it is asked about now, and scripts told apart, which all are the
  program that runs them.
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
- [M] Settings: the region where it differs from the language, the time zone and the clock set by the network. The language chosen for VDE handed to the
  other programs of the session too.
- [M] Settings: addresses, DNS and proxy of a network, and a VPN made or read from a file.
- [M] Settings: people, their names, pictures and passwords.
- [M] Settings: printers.
- [M] For those who see or type with difficulty: a magnifier of the screen, high contrast, and keys that stick, wait or do not repeat.
- [S] The Arabic, German and Polish of VDE read and mended by people who speak them, as a machine wrote them.
- [S] Arabic looked at on a real screen in every program of VDE, with the pointer, a finger, popups and a change of language while they run: the turning is
  known from tests alone.
- [M] Fields begin at the right where what is typed is Arabic, and the cursor and the arrows go through such text as it is read. They begin at the left now.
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
- [M] `vde-shot`: a film of the screen or of a part kept as a file.
- [M] `vde-editor`: what was open and not saved comes back after the program or the session ended without asking.
- [M] `vde-editor`: text from right to left and scripts that join their letters, and emoji of several parts as one. The many-lines element
  writes letter after letter into cells now.
- [S] `vde-editor`: colours past the first 16 KiB of a line, and what such a line opens carried to the lines below.
- [S] `vde-editor`: files that are not UTF-8 or UTF-16, such as Latin-1, read and written once the person says what they are.
- [S] `vde-editor`: the start screen when the last tab is closed, where the window closes now.
- [S] Title bars with the window buttons on the left, as a choice, for the programs' own bars and those of the desktop.
- [S] `vde-files`: folders that open while something is held over them, and the bins of other drives in one.
- [S] `vde-files`: previews of films and documents, and those kept that other programs made.
- [S] `vde-files`: the passwords of shares kept, in the keyring.
- [S] `vde-keyring`: a saved copy brought back over a file that cannot be read, which the keeper refuses now, and such a file told of
  before a password is tried.
- [S] `vde-keyring`: the keys that programs in a sandbox were given for their own files, listed and forgotten.
- [S] `vde-keyring`: rows that glide when they are searched or removed, and an entry that grows open while those below it make room.
- [S] `vde-files`: Windows computers found on the network, which do not tell of themselves over mDNS.
- [M] `vde-files`: shares over NFS and SFTP.
- [L] Accessibility: what `Aloud` says of the widgets, told to screen readers.
- [M] `vde-files`: files found in the folders below too, and by what is in them.
- [L] `vde-archive`: archives looked into, unpacked and made, as Ark does: ZIP, 7z, tar with gzip, xz, zstd and bzip2, and RAR read. Files are dragged out
  without unpacking the rest, passwords are asked for, and nothing is written outside the folder it is unpacked into. `vde-files` unpacks and packs
  from its menu by the same crate.
- [M] `vde-space`: what fills a drive or a folder, as Filelight does: rings or blocks to go down into, counted while they are seen, and what
  is found opened in `vde-files` or put in the bin.
- [L] `vde-disks`: drives and their partitions, as GNOME Disks does: made, resized, formatted, encrypted and mounted at start through UDisks, the health
  of a drive by SMART, how fast it is, and images written to and read from it. What destroys data says what is lost before it is done.
- [L] `vde-tasks`: what runs, as programs with their windows and not only as processes: processor, memory, GPU, disk and network of each and of the machine
  over time, ended or killed from there, and services of the session. It opens at once on a machine that hardly answers.
- [M] `vde-camera`: pictures and films from a webcam over the camera portal and PipeWire: which camera, its size and rate, a timer, the picture mirrored
  or not, light and focus where the camera has them, and a microphone chosen for films.
- [M] `vde-calculator`: sums typed as they are written, with what was reckoned before kept, a scientific and a programmer's side, units and currencies. What
  is typed is reckoned by `vde-sums`, which knows units and no currencies.
- [S] `vde-sums`: an answer is grouped as its language groups numbers, with a space in Polish, and not always by the mark that
  does not mark the decimals.
- [S] `vde-files`: what was undone done again.
- [S] `vde-files`: a terminal opened in a folder.
- [M] `vde-files`: two folders beside each other, and several files renamed at once.
- [S] `vde-files`: checksums among what is told of a file.
- [S] `vde-files`: more in Properties: the version of a program and where it comes from, and who plays a song in MP4 or WAV.
- [M] `vde-toolkit`: a dialog that is moved by its bar, or is a window of its own that stays while the window behind it is used.
- [S] `vde-files`: a list that goes on while files are dragged to its upper or lower edge.
