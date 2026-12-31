# Changelog

**English** · [Español](CHANGELOG.es.md)

## 0.5.1 · 2026-12-31

Fixed: emoji from COLRv1 fonts showed up blank in 0.5.0. They are drawn in color again.

## 0.5.0 · 2026-12-31

The lock screen shows the next two calendar events with their titles. To show only when they are, untick "Calendar titles" in the settings. The player gains the cover art and previous and next buttons, and when something is holding off suspend, the status card says what it is.

In the launcher, Enter goes to the window of an app that is already open and Shift+Enter opens another one. Open apps are marked with a dot.

morgan uses less memory. At rest it goes from 198 to 22 MB of video memory and from 95 to 79 MB of RAM (measured on a 2560×1440 output with an RX 6700 XT). Drawing moved from vello to vello_gpu, from the same project.

Clicking a notification now takes you to the window it came from. If the app does not get there on its own, morgan focuses the window of the program that sent it (the terminal, for a script), and opens the app if it has no window. Apps that handle the click can now bring their window to the front, because morgan passes them the activation token. Clicking in the control center also closes it.

Fixed: on the lock and login screens, a long date ran past the clock card. It is now one size smaller.

Fixed: on the same screens, some icons sat a few pixels off the center of their box, most visibly the session one.

Fixed: on the login screen, a long session name ran over the arrow on its right. It is now cut with "…".

The password field can be edited anywhere, not only at the end, on the lock and login screens: the arrow keys, Home and End move the cursor, a click places it, and Delete removes the next character. It works with the password hidden or shown.

## 0.4.0 · 2026-12-22

Umbriel is now morgan's main compositor. Hyprland still works but is no longer actively maintained, and neither the packages nor `install.sh` require it any more.

The lock screen and the login screen are new. Cards in three columns (clock, calendar, weather, the account with its password field, status, power, player and notifications) replace the box with the wave. The pointer is visible, an eye button shows the password with its characters colored by kind, the player can be paused and resumed, and restarting or powering off takes a second click. The greeter's wheels and the `[lock]` section of the config are gone (an old section is accepted and removed on the next save).

Fixed: morgan suspended the PC even if the lock screen had not started. When idle it now locks first, and if that fails within 10 s it leaves the PC on and tells you. A suspend you ask for yourself cannot be held back: if the lock is late, it is requested again on wake-up and you are told too.

If the system refuses to suspend (for example, because the graphics driver fails), morgan tells you. When the suspend came from being idle, it tries up to three times, two minutes apart, with the screen off; pressing a key stops the attempts.

The lock screen comes back on its own if it crashes or freezes. It could be left on screen without responding, and systemd stopped restarting it after five crashes in ten seconds. The session stays locked in the meantime. `morgan-lock.service` has to be updated too (`install.sh` does it).

The lock screen starts without waiting for the data on its cards (network, keyboard, player), which show up when they arrive.

The lock and login screens leave no memory dumps if they crash, since those would contain the password, and another program of the same user cannot read their memory. morgan does the same while a password prompt or a network's QR code is on screen.

The SIGUSR1 signal no longer unlocks the session. `loginctl unlock-session` still works.

On Umbriel, `morgan-greet` no longer starts the applications' autostart (KDE Connect, portals, audio) before you log in, keeps its shader cache, and writes timestamped logs to `/var/lib/morgan-greet` (`pantalla.log` and `compositor.log`). `install` also writes `/etc/pam.d/greetd-greeter`, so the greeter session does not try to unlock a keyring it does not have. To add it to a greeter that is already installed: `sudo morgan-greet install --apply`.

Fixed: if the part of morgan that draws the bar, the dock, the on-screen notices or the launcher and control center crashed, morgan kept running without it and `morganctl` still reported success. It now exits and systemd restarts it. After five failures in a minute it is left as failed.

Fixed: Matugen ignored the Type, Mode and Contrast set in Appearance, so it always came out dark and tonal. It now reads `type`, `mode` and `contrast` from `config.toml`, and Matugen in light mode works.

Light themes. Eight official light palettes join the presets: Flexoki Light, Gruvbox Material Light, Everforest Light, Solarized Light, Kanagawa Lotus, Rosé Pine Dawn, Catppuccin Latte and Tokyo Night Day, plus a light morgan. Their colors are the authors', darkened only where they fell short of the reading contrast of the dark themes (text 7:1, secondary text 5:1, accents 5.5:1 against the background). Surfaces are also less translucent on a light theme, so the paper no longer turns gray over a dark wallpaper.

With Matugen in light mode, the white of the theme is no longer Material's flat white: it is a paper faintly tinted with the wallpaper's color, so it changes from one wallpaper to the next as much as the dark one does. Accents that Matugen leaves almost black (with the Content type and a dark wallpaper) are lightened until they read as accents and not as text. Papirus and Tela-circle icons switch to their light variant on a light theme.

On a light theme, the terminal colors (red, green, yellow, blue, magenta and cyan) are darkened, keeping their hue, until they read on the paper like an accent (5.5:1). With Matugen, magenta and cyan came out almost the color of the background, and several official light themes shipped terminal colors meant for dark backgrounds. The Starship prompt, bat and yazi highlighting and yazi's file-type colors use those same colors; yazi's were fixed Catppuccin Mocha values that never followed the theme.

With Matugen in light mode, the accents (primary, secondary, tertiary and error) get the same contrast floor as the light presets: a pale one is darkened, keeping its hue, until it reads on the paper. bat and yazi highlighting no longer carries fixed Catppuccin Mocha colors (comments, parameters, markdown headings) and follows the theme. On a light theme, `morganctl theme` warns when one of your own templates in `~/.config/morgan/templates` writes with a color that has no floor: a Material "fixed" role, a background used as a text color, or a hard-coded color with a hue.

Brave and the other apps that use the GTK theme turn light with a light theme: if the GTK theme is an `-a`/`-b` pair that imports a base theme with light and dark variants (such as `adw-gtk3` and `adw-gtk3-dark`), morgan switches the base with the mode.

Changing theme or wallpaper no longer swaps colors at once. The bar, dock, center and menus fade from one theme to the other in 0.8 s, and the other apps switch halfway through the wallpaper transition, all together. The fade and the wallpaper transition run at the monitor's refresh rate (the transition used to run at 60 frames per second, which looked choppy on a fast monitor).

Appearance › Theme and colors starts with a Mode row, dark or light. The preset gallery shows only the themes of the current mode (Matugen is always there), and switching mode moves to the matching theme of the other mode, or to Matugen if the current one has none. The Variant row of the Matugen section is gone: its job is now the Mode row.

Opacity moves from Shell to Appearance › Theme and colors, under Mode, and on a light theme it says how much actually shows (the shell veils a third of the chosen amount). On Umbriel it also sets the opacity of every window, written to `~/.config/umbriel/morgan-base.toml`. That file loads before `user.toml`, so a rule of your own for one app still overrides it; games stay opaque. In kitty it sets the background transparency, which keeps text sharp: morgan writes it to `~/.config/kitty/morgan-opacity.conf`, added at the end of `kitty.conf` with `include morgan-opacity.conf`. `morgan` adds the file to an existing loader, and a catch-all rule in `user.toml` that sets `opacity` wins over the control until you remove it.

On a light theme, the password field of the lock screen and the greeter is paper, and what floats over the wallpaper uses light ink.

On Umbriel, a gradient trail follows the cursor when the mouse moves fast. It turns off in game mode.

Settings can be driven further from the keyboard: the galleries move as a grid, arrows work in drop-downs, Home and End jump to the ends, Ctrl+arrows change category, Escape closes a list, Shift+Tab goes back and Page Up/Down move the selected item.

The Vesktop (Discord) template colors switches, checkboxes, sliders, mentions and reactions with the theme's accent, and hides the window buttons and the close buttons in Settings (Esc closes them).

Fixed: with several Claude Code sessions open, the saved quota no longer jumps between what each one saw.

Critical notifications that come without an icon now show a warning triangle.

Thumbnails of wallpapers that were deleted, moved or renamed are removed from the cache when the wallpaper picker opens.

Adding a calendar no longer means hunting for its address. In Shell › Weather and calendar › Calendar, Google Calendar, Outlook and iCloud open their settings page in the browser and list the steps left there. Back in morgan, if the clipboard holds a calendar address, the first row offers to add it with Enter. Pasting Outlook's HTML link, Google's embed link or Google's public address instead of the secret one gets a notice saying which one to copy.

## 0.3.7 · 2026-11-30

### AI quotas in the dock

The Claude Code, Codex and Antigravity quotas leave the control center. With the dock at the bottom, they are a section at the end of the dock: each service's logo in its brand color, a small pill with the time until the 5-hour window renews and a line below that fills with what is left. With the dock in the bar, or no dock, they sit left of the tray, with the time in the date's font. Hovering one opens a bubble with the week, the other models and how old the data is. They update as soon as the program writes its quota, and the time counts down every minute. Below 20 % they turn red, and data older than an hour is dimmed. In the center, Session takes the freed spot.

Fixed: an unused Gemini window showed as renewed instead of 100 %.

### Smaller bubbles

The app name in the dock, the bar's help, the right-click menu and the tray menu use the date's font, less padding and shorter rows.

### Screen and lock

- mpv and the compositor's `idle_inhibit` rules keep the screen on again.
- Before turning the screen off or locking, a 2 s fade to black that any key or movement cancels («Fade», under Display and power).
- The caffeine cup shows among the bar's status icons whenever something keeps the screen on, and its bubble says what: caffeine, an app, logind or a window.
- morgan-greet uses the account's monitor layout, in Hyprland and Umbriel.

### Network, polkit and config

- A `config.toml` with an error no longer takes morgan down. It starts with the defaults, a notice gives file, line and column, and «Retry» reads it again. Meanwhile nothing is written from it.
- Wi-Fi passwords (WPA, WEP and 802.1x) that NetworkManager asks for appear in morgan's dialog.
- If polkit or NetworkManager restart, morgan registers again.
- A saved Wi-Fi network is shared by QR by swiping it left in the center.
- Night light has three modes (Off, On, Automatic), and automatic follows sunrise and sunset in the weather city or fixed hours. Fixed: in Umbriel, turning it off left the card on «On».

### Other fixes

- The folded tray no longer leaves its line peeking under the arrow.
- In the center, the QR and copying a notification happen on releasing the row past the threshold.

## 0.3.6 · 2026-11-28

### The dock, built into the bar

The dock menu offers three modes: standalone (the dock at the bottom), built into the bar, or no dock. Built in, each bar shows on its left the apps with windows on its monitor, in the order they were opened, with a small line under the focused one. With «Group by workspace», each app sits next to its workspace number. Whatever doesn't fit before the clock is gathered into a «+N». Clicks work as in the dock. Left goes to the next window, middle closes it and right opens the app's menu. On the right, next to the bell, come the status icons and the tray with color icons, either fixed or behind an arrow that opens it on hover.

In every mode, the status icons are set apart from the bell by a line instead of the `‹`, and the arrow is only the tray's.

### Dock

- Apps are reordered by dragging them, each section on its own (the apps and the tray). The order is saved, and «Reset the dock order» (menu, Shell) brings back the usual one.
- 85 % of the previous size: 38 px icons and a 73 px tall island.
- Shows the 12 most used apps (6 before), and the number is set in the menu, under Shell, «Pinned dock apps» (6 to 18). Without enough history, a free slot goes to the app being opened.
- Usage counts what you open from the launcher, the dock or a shortcut, not what another app opens (an image from the file manager, something launched from a terminal).
- Helper programs, such as the portal's file chooser or password prompts, are neither shown nor counted.
- The tray is shown whole even when space is short.

### Screenshots without hyprshot

`morgan-capturar` (grim, slurp and wayfreeze) replaces hyprshot in Hyprland and Umbriel, and the region is picked over a frozen screen. Ctrl+Print captures the active monitor in Hyprland too. If grim, slurp, jq or wl-clipboard is missing, the key says what to install. `morgan setup` installs wayfreeze and offers to uninstall hyprshot and hyprpicker.

### Menu, notification center and theme

- The Shell and Compositor sections are back; blur moves to Appearance, and System adds Language and region (for morgan and the apps) and Date and time.
- In Power, all profiles are listed with the checkbox on the chosen one, like Wi-Fi networks.
- In the center, closing a group of notifications makes it leave like «clear», and whatever leaves when the center closes is closed too.
- In Umbriel, the tab bar takes the theme's colors.

## 0.3.5 · 2026-11-25

### Wallpaper from the start

If no awww daemon is running when the session starts, morgan launches it and paints the last wallpaper, with no transition. Before, the screen stayed blank until the first change or the next rotation. If awww already starts on its own (from your own systemd unit, for instance), morgan doesn't launch a second one. Rotation keeps counting from the last wallpaper change.

### Themes

On startup, morgan renders the active theme again if another version rendered it, so a change in the package's templates arrives without switching wallpaper or theme. In Umbriel, the overview keys take the theme's `primary` color instead of Umbriel's own blue.

## 0.3.4 · 2026-11-23

### Battery level in the control center

On a laptop, the control center shows the battery as one more level, in its own box: the level, whether it's charging or full, and the time left to empty or to full. Glyph and number turn red when UPower reports the battery as low or critical. It reads UPower's summary device, so on a desktop, or with only a mouse or UPS battery, nothing shows up. It needs `upower` running.

The levels are now split into three boxes: audio (output, apps and microphone), brightness and battery. Each one appears only when it has something to show.

### Bar

The status icons (microphone, screen sharing, recording, TV) sit apart from the bell, after a `‹`, with 11 px between each one. In the recording counter, the time keeps the same distance from its glyph.

## 0.3.3 · 2026-11-23

### English reaches everything, and the Umbriel border gets the panels' shadow

With the language set to English, everything morgan shows comes out in English, including text that used to stay in Spanish.

On Umbriel, the shadow around the focused window is the same one morgan's panels use: the black one is a thin line with a soft blur, and the glow carries the theme's two colors shifted by one pixel. It used to copy Hyprland's, and the black one was twice as heavy next to the border.

In the center, the quota bar uses the slider's track, and a quota's name shrinks when pressed, like a level's.

### Notifications clean themselves up

A new notification replaces the previous one from the same app when it says the same thing with a different number, such as "63 updates available" and "6 updates available", or "Battery at 20 %". It replaces nothing when it carries a preview (a screenshot), when it is a message, an email or a received file, or when the app is listed in `[notifications] accumulate`.

The history keeps at most 5 notifications per app (`per_app`). Whatever was seen when opening the center goes away after 24 hours (`seen_hours`), and what was never looked at still lasts `retention_days`. Critical notifications stay until closed, except the ones asking for a reboot ("Reboot recommended"), which go away after rebooting. Apps in `close_on_focus` (for example `["kitty"]`, where terminal agents notify) close their notification when you go back to the window that sent it.

### The tray moves to the dock

Tray icons now live in the dock. The icon of an app that already has a spot there (Steam, Vesktop) joins that icon, and its menu opens with a right click. What is in the dock only because of the tray (OpenRGB, Cachy-Update) goes at the end, after a divider. An app running in the background with no windows gets a hollow dot. The divider between the most used apps and the other open ones is gone.

Right-clicking any dock icon opens a menu with its windows, "New window", the app's actions (such as "New private window" in Brave), "Close all" and its tray options. It opens on press, and the dock stays visible while it is open. A middle click closes the window if there is only one. If there are several, it opens the list, and a middle click on a row closes that one. "New window" moved from the middle click to the menu.

On the bar, without the tray arrow, the recording, microphone and screen sharing indicators sit next to the bell. With the dock turned off (`[dock] show = false`), the tray goes back to the bar as before. `[dock] tray_icons` changes the dock icon of a tray item by its `Id` (for example `"Cachy-Update" = "octopi"`).

On Umbriel, if `UMBRIEL_SOCKET` points to a socket that no longer exists (a test Umbriel can leave it that way in the `systemctl --user` environment), morgan uses the session's socket and fixes the variable for the `umbriel` commands it runs. Before, the bar showed every workspace as inactive and the menu could not talk to Umbriel.

## 0.3.2 · 2026-11-22

### morgan-greet on Umbriel, and screens that no longer turn off on their own

morgan-greet now also runs on Umbriel, without depending on Hyprland, and every monitor starts at its highest refresh rate. `morgan-greet install` uses whichever compositor is installed and asks which one if both are. To set it without being asked, `sudo morgan-greet install --compositor umbriel --apply`.

The login screen logs what happens at startup to `/var/lib/morgan-greet/pantalla.log`, which is emptied on every boot. It records, for example, whether the keyboard got in.

If `morgan-lock` exited without unlocking (after a crash, for example), the session stayed marked as locked and the screens turned off after 30 seconds without input. Now morgan sees that the lock is no longer running and clears the mark.

### Umbriel without Hyprland leftovers, and apps in the theme's mode

On Umbriel, the Shortcuts page of the menu, the launcher's Shortcuts mode and recording a new key read Umbriel's own keybinds. They used to ask Hyprland and came up empty. Per-app rules in Desktop are written for Umbriel, except "No animation", which Umbriel doesn't have. The cursor picked in Appearance changes right away, and System info shows the Umbriel version.

Apps follow the theme's mode. morgan sets GNOME's `color-scheme` and `gtk-application-prefer-dark-theme` to dark with dark themes and to light with light ones, Matugen's light variant included. Browsers and Electron apps read it through `xdg-desktop-portal-gtk`, which `morgan setup` now offers. It's turned off with `disabled = ["color-scheme"]` in `themes.toml`.

If Bluetooth is soft-blocked (rfkill), turning it on from the control center unblocks it. If a hardware switch blocks it, the tile says so instead of bouncing back. `morgan-greet install` warns when greetd is missing or another login manager is in charge, with the command to switch.

### Window shortcuts, and fewer broken first runs

`morgan setup` now offers the window shortcuts morgan was built with: focus and column movement, workspaces, monitors, scrolling layout, apps that cycle and screen recording. It writes them for Hyprland (`morgan-atajos.lua`) and for Umbriel (`morgan-atajos.toml`) from one table, as separate files you can edit. Keys you already use are left alone. `morgan setup --undo` moves them aside as `.bak`. On Umbriel, the cycling keys use the new `umbriel-ciclar` script, which needs `jq`.

The icons are glyphs from JetBrainsMono Nerd Font, and without it they showed as empty boxes. `morgan-bin` and `morgan-git` now depend on `ttf-jetbrains-mono-nerd`, `install.sh` warns when it's missing and `morgan setup` offers it. The README also says that the Bluetooth switch needs `bluez` and its service, which `morgan setup` installs and enables.

## 0.3.1 · 2026-11-20

### `morgan setup` gets your system ready

`morgan setup` no longer just warns about what competes with morgan. It looks for 21 programs (bars, notification daemons, idle daemons, lockers, full shells, polkit agents, wallpaper and night light tools), running or set to start, and offers to stop them. It disables their systemd unit, comments out the Hyprland config line that starts them (keeping a copy of the file next to it) or removes them from your startup apps.

It also offers to install whatever is missing from the recommended programs, with pacman, and `papirus-folders` with yay or paru. If you have Bluetooth or no power profiles, those join the list. Switching what manages your network, audio or power is never done on its own: with iwd, PulseAudio or TLP, for example, it writes out the steps to move to NetworkManager, PipeWire or power-profiles-daemon.

Everything is shown in a list before it happens. `morgan setup --dry-run` shows what it would do without doing it, and `morgan setup --undo` brings back what was stopped and removes morgan from startup.

## 0.3.0 · 2026-11-20

### A screen to log in: morgan-greet

morgan now has its own login screen. It's the lock screen, with the same clock, wallpaper and
theme, but for logging in: it runs on [greetd](https://sr.ht/~kennylevinsen/greetd/) and lets
you pick the user and the session one thing at a time, with the password last. Every monitor
starts at its highest refresh rate, and the password also unlocks the GNOME keyring if it's
installed.

It's **optional** and doesn't install itself. `sudo morgan-greet install` shows what it would
change without touching anything; with `--apply` it does it, backing up greetd's config and
its PAM file first. It takes effect on the next boot. To go back: `sudo morgan-greet restore
--apply`, also from a text login (Ctrl+Alt+F2) if the greeter ever fails to start. Each
account's theme and wallpaper are copied to `/var/lib/morgan-greet` whenever they change;
nothing else leaves the account.

### Beyond Hyprland: Umbriel (experimental)

Everything morgan asked of Hyprland now goes through a common layer with one driver per
compositor. The first one besides Hyprland is
[Umbriel](https://github.com/noctalia-dev/umbriel): workspaces, windows, idle and screens,
night light (no hyprsunset needed outside Hyprland), thumbnails, screen sharing, and the
theme's colors, borders, shadows and animations. `morgan setup` writes its config. In the
system menu, Hyprland-only settings show as disabled and say why. With a compositor that has
its own overview, the key and the hot corner open that one.

Hyprland is still the main compositor; on Umbriel morgan works, but may still have gaps.

### New

- **Dock**: at the bottom, with your most used and open apps, a dot per window and a tooltip
  with the titles on hover. It can auto-hide and never shows over a game.
- **Window overview from the corner**: moving the mouse to the top-left corner opens it, with
  an animation that unfolds from the middle. Pick a window with a click. Turn it off in
  General › Preferences.
- **Hear myself**: in the control center's microphone list, listen to your own mic, with your
  voice level on the slider.
- **Lock screen**: with several monitors, the field follows the pointer and the others show
  only the wallpaper. The field no longer has text in it: a failed attempt shows as a shake,
  red, and a notch per attempt.
- **Menus**: the tray menu and the bar and dock tooltips share one look, fit their content and
  get the bar's blur.

### Fixed

- A monitor that reconnects while idle has the screens off is turned off again.
- Picking a window from the overview (or with Mod+Tab) takes you to that window, not just its
  workspace.
- Grey thumbnails without icons in the window overview (a vello bug that affected every
  surface).
- The dock no longer moves the pointer when jumping to a window.

## 0.2.0 · 2026-10-25

### Goodbye, GTK4

morgan no longer uses GTK4 or gtk4-layer-shell. Between October 22 and 24, one surface at a
time, everything moved to an engine of its own: [vello](https://github.com/linebender/vello)
on wgpu for drawing, [parley](https://github.com/linebender/parley) for text and
smithay-client-toolkit for Wayland. The order was the lock screen, the OSD, the bar with the
calendar, the control center with the tray menu, the notifications, the launcher, the system
menu, the calculator, the wallpaper picker, the window overview, and finally startup itself,
which now runs on a plain glib main loop.

Why: GTK draws on the same thread that does the work, so anything slow (reading a
config, talking to D-Bus) froze the animation. Now each group of surfaces has its own thread
and its own Wayland connection, and draws without waiting for the rest of morgan. With the
main thread stuck for 1.5 seconds on purpose, the control center keeps animating without
dropping a frame. The lock screen, measured against its GTK version, locks faster (70 ms
instead of about 100), uses about 40% less memory, and keeps animating while the rest is busy
instead of freezing.

Also replaced along the way: icons are looked up following the freedesktop spec (SVG through
resvg), the wallpaper folder is chosen through the desktop portal, the same file picker every
app uses, and the theme no longer loads a CSS stylesheet.

What it means for you:

- **gtk4 and gtk4-layer-shell are no longer needed.** If nothing else uses them, you can
  remove them.
- **morgan needs a GPU with a working Vulkan driver** (Mesa or NVIDIA).
- Each change redraws only the layer that shows it, so a ticking clock doesn't repaint the
  whole panel.

### New

- **Password prompts (polkit)**: morgan asks for the administrator password itself, in a box
  like the launcher's, and replaces hyprpolkitagent. Cancelling doesn't count as a failed
  attempt.
- **Control center**: connect to new Wi-Fi networks, with the password typed right there (a
  wrong one shakes and turns red); forget a saved network by swiping it right, copy its
  password by swiping it left; pair Bluetooth devices, with the code confirmation in place.
- **System menu**: monitors (resolution, refresh rate, scale, rotation, position, on/off, a
  name of your own, arranged by dragging them); date and time; your own keybinds and per-app
  rules; your own modes (Hyprland submaps); game mode as a section of Notifications.
- **Launcher**: emoji from Unicode and CLDR built in, with Spanish names, in one folder per
  group. rofimoji is no longer needed.
- **Sounds**: themes are read the way the spec says (`Directories`, `Inherits`, aliases), and
  Listen tells you, for each sound, whether the theme has its own or uses the default.
- **Looks**: the soft glow of the calendar on every panel, toast, OSD, lock screen and window;
  workspaces cross-fade with a slight vertical slide.
- **`morgan setup`** also warns about Quickshell, AGS, eww, swayidle, swaylock and Noctalia v5.

### Fixed

- A notification's `replaces_id` only replaces a notification from the same app.
- Idle timers only count keyboard and mouse input, and only input wakes the screens.
- The wallpaper picker gives its memory back when it closes (it used to keep hundreds of MB of
  thumbnails).
- Forgetting a network no longer leaves an empty gap in the list.
- The lock screen fades in over the desktop, and a restarted `morgan-lock` takes over the
  lock it left behind.

### Removed

- Per-app notes.

## 0.1.1 and earlier

See the [releases](https://github.com/ImJustDoingMyPart/morgan/releases).
