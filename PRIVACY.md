# Privacy

AliaDesk is built to work strictly offline.

## What it does not do

- It contains no HTTP, TLS or DNS code. The crates needed for that (reqwest, hyper, rustls, openssl, hickory and others) are banned in `deny.toml`, and CI fails if one appears in the dependency tree.
- No telemetry, no analytics, no update checks, no log files, no caches; nothing is written to disk about your usage (a localization error may print one line to stderr).
- It never executes anything, AppImages included.

## What it does use

- **Local Unix sockets only:** the D-Bus session bus (XDG file-chooser portal, `cosmic-settings-daemon`, and the name `io.github.sined1010.AliaDesk`, so a second start is handed to the running window instead of opening another) and the accessibility bus. These are local inter-process connections, not network traffic.

## What it stores

- Three settings in cosmic-config, under `~/.config/cosmic/io.github.sined1010.AliaDesk/`: `appimage_dir`, `show_hidden`, `filter`.
- For Type 2 AppImages, AliaDesk can save an embedded PNG in `$XDG_DATA_HOME/aliadesk-icons` (normally `~/.local/share/aliadesk-icons`). Shortcuts can share these files; a file is deleted when the last shortcut using it is removed. Older shortcuts with the default icon are previewed in memory without changing their files.
- AppImage files: copied or moved into your AppImage folder and made executable only if you choose that. Copies and moves drop setuid/setgid and group/other write permissions. "Move" deletes the original after copying; if the original cannot be deleted (e.g. a read-only stick), the move stops with an error and nothing in the AppImage folder is replaced. A file owned by another account is always copied, never moved as it is. If creating the shortcuts fails after a move, the AppImage is moved back, or kept in the AppImage folder with its location in the error message; it is never deleted. A `%` or `=` in the file name becomes `_`. Removal deletes only what you confirm (and only an AppImage inside the AppImage folder).
- A program or script you pick for a shortcut: made executable only if you tick "Make executable", and then only the execute bit is added where read access already exists (0600 becomes 0700, 0644 becomes 0755); otherwise its permissions stay as they are.
- `.desktop` files, only where you ask for them: your desktop folder and `~/.local/share/applications`. Only AppImage files go into the AppImage folder you chose.
- Short-lived hidden helper files in the folders AliaDesk writes to: `.aliadesk-probe-<pid>` (checks that the desktop folder is writable) and `.aliadesk-tmp-*` (a file being written, renamed or linked into place). Both are removed right away; a probe file left behind by a crash is removed on the next start.

## Check it yourself

```sh
cargo tree -i reqwest        # expected: an error saying the package is not in the graph / nothing to print
cargo deny check bans        # expected: bans ok
strace -f -e trace=connect aliadesk   # expected: only AF_UNIX connects, no AF_INET / AF_INET6
```
