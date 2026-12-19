# Privacy

AliaDesk works offline. It reads and writes local files and talks to other programs on your computer only over local Unix sockets.

## What it does not do

- It contains no HTTP, TLS or DNS code. The crates for that (reqwest, hyper, rustls, openssl, hickory and others) are banned in `deny.toml`, and CI fails if one of them appears in the dependency tree.
- It has no telemetry, analytics or update check. It writes no log files and nothing about how you use it. A localization error may print one line to stderr.
- It never executes anything, AppImages included. It writes launchers, and COSMIC starts them when you click one.

## What it connects to

Local Unix sockets only:

- the D-Bus session bus, for the XDG file chooser portal, `cosmic-settings-daemon`, and the name `io.github.sined1010.AliaDesk`, so a second start is handed to the running window instead of opening another;
- the accessibility bus.

These are connections between programs on your computer, not network traffic.

## What it stores

- Three settings in cosmic-config, under `~/.config/cosmic/io.github.sined1010.AliaDesk/`: `appimage_dir`, `show_hidden` and `filter`.
- `.desktop` files, only where you ask for them: your desktop folder and `~/.local/share/applications`.
- Icons of Type 2 AppImages: AliaDesk can save the embedded PNG in `$XDG_DATA_HOME/aliadesk-icons` (normally `~/.local/share/aliadesk-icons`). Several shortcuts can share one file. It is deleted when the last shortcut using it is removed. For older shortcuts with the default icon, AliaDesk shows a preview from memory and leaves their files unchanged.
- AppImage files, in the AppImage folder you chose. Nothing else goes into that folder.
  - They are copied or moved there and made executable only if you choose that. Copies and moves drop setuid/setgid and the write permission for group and others.
  - "Move" deletes the original after copying. If the original cannot be deleted, for example on a read-only stick, the move stops with an error and nothing in the AppImage folder is replaced.
  - A file owned by another account is always copied, never moved as it is.
  - If creating the shortcuts fails after a move, the AppImage is moved back, or kept in the AppImage folder and the error message says where. It is never deleted.
  - A `%` or `=` in the file name becomes `_`.
  - Removing deletes only what you confirm, and only an AppImage inside the AppImage folder.
- A program or script you pick for a shortcut is made executable only if you tick "Make executable". Then only the execute bit is added where read access already exists (0600 becomes 0700, 0644 becomes 0755). Otherwise its permissions stay as they are.
- Short-lived hidden helper files in the folders AliaDesk writes to: `.aliadesk-probe-<pid>` checks that the desktop folder is writable, and `.aliadesk-tmp-*` is a file being written before it is renamed or linked into place. Both are removed right away. A probe file left behind by a crash is removed on the next start.

## Check it yourself

```sh
cargo tree -i reqwest                  # error: the package is not in the graph
cargo deny check bans                  # bans ok
strace -f -e trace=connect aliadesk    # only AF_UNIX, no AF_INET or AF_INET6
```
