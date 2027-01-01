# Privacy

AliaDesk works offline. It reads and writes local files and talks to other programs on your computer only over local Unix sockets.

## What it does not do

- It contains no HTTP, TLS or DNS library. The crates for that (reqwest, hyper, rustls, openssl, hickory and others) are banned in `deny.toml`, and CI fails if one of them appears in the dependency tree.
- It has no telemetry, analytics or online update check. It writes no log files and nothing about how you use it. A localization error may print one line to stderr.
- It never starts your programs or AppImages. It writes launchers, and COSMIC starts them when you click one. When the window opens, the window library (`sctk-adwaita`, used by libcosmic) runs three system tools, `dbus-send`, `gsettings` and `fc-match`, to read the color scheme, the title font and the button layout.

## What it connects to

Local Unix sockets only:

- the D-Bus session bus, for the XDG file chooser portal, `cosmic-settings-daemon`, and the name `io.github.sined1010.AliaDesk`, so a second start is handed to the running window instead of opening another;
- the accessibility bus;
- the display server, which also passes on the path of a file you drag onto the window. AliaDesk then reads the first 16 bytes to see what kind of file it is.

These are connections between programs on your computer, not network traffic. The libraries follow the addresses your system gives them: if you set `DBUS_SESSION_BUS_ADDRESS` or an X11 `DISPLAY` to another computer yourself, they connect to that one.

## What it stores

- Five settings in cosmic-config, under `~/.config/cosmic/io.github.sined1010.AliaDesk/`: `appimage_dir`, `show_hidden`, `filter`, `skip_update_search` and `download_dir`.
- `.desktop` files, only where you ask for them: your desktop folder and `~/.local/share/applications`. If an app now starts in another way than its desktop shortcut, AliaDesk says so and rewrites the shortcut when you click "Renew".
- Icons of Type 2 AppImages: AliaDesk can save the embedded PNG in `$XDG_DATA_HOME/aliadesk-icons` (normally `~/.local/share/aliadesk-icons`). Several shortcuts can share one file. It is deleted as soon as no shortcut uses it any more. For older shortcuts with the default icon, AliaDesk shows a preview from memory and leaves their files unchanged until you edit and save them.
- AppImage files, in the AppImage folder you chose. Nothing else goes into that folder.
  - They are copied or moved there and made executable only if you choose that. If you update an AppImage from the list, the new version is moved there and made executable, unless it already lies in that folder or beside the old file. The question says which of the two will happen. Copies and moves drop setuid/setgid and the write permission for group and others.
  - "Move" deletes the original after copying. If the original cannot be deleted, for example on a read-only stick, the move stops with an error and nothing in the AppImage folder is replaced.
  - A file owned by another account is always copied, never moved as it is.
  - If creating the shortcuts fails after a move, the AppImage is moved back, or kept in the AppImage folder and the error message says where. It is never deleted.
  - A `%` or `=` in the file name becomes `_`.
  - An AppImage is deleted in two cases, both only after you choose it, and only inside the AppImage folder: "Remove everything", and "Delete old" when you switch to a new version. The old version is deleted last, after every launcher uses the new file. In both cases the AppImage stays if another launcher, an autostart entry or a link in the AppImage folder, `~/.local/bin` or `~/bin` still uses it. Your own scripts are not checked.
- A program or script you pick for a shortcut is made executable only if you tick "Make executable". Then only the execute bit is added where read access already exists (0600 becomes 0700, 0644 becomes 0755). Otherwise its permissions stay as they are.
- Short-lived hidden helper files in the folders AliaDesk writes to: `.aliadesk-probe-<pid>` checks that the desktop folder is writable, and `.aliadesk-tmp-*` is a file being written before it is renamed or linked into place. Both are removed right away. A probe file left behind by a crash is removed on the next start.

## The search for new versions

When AliaDesk starts, when you reload the list, after you save an entry and after you change the folders or the switch for this search, it looks for newer files of the AppImages it manages. It lists the AppImage folder, the folder of the old file and your download folder, without subfolders. It reads file names, sizes and dates, and the first 16 bytes of a file whose name fits. Files changed in the last ten seconds are skipped, because they may still be downloading. The result stays in memory.

A newer version is recognized by its file name. AliaDesk does not check where the file came from or whether it is safe, and it changes nothing until you confirm. You can switch the search off or choose another folder in the settings. If it is off, none of these folders is searched.

## Updates through apt

AliaDesk never looks for updates of itself. If you add its package source, your system does that: apt then contacts GitHub whenever it refreshes its package lists or downloads an update, even when AliaDesk is not running. GitHub sees your IP address and the apt version, as with any download. Nothing is added unless you do it yourself. To stop it, delete `/etc/apt/sources.list.d/aliadesk.sources`.

## Check it yourself

```sh
cargo tree -i reqwest                  # error: the package is not in the graph
cargo deny check bans                  # bans ok
strace -f --seccomp-bpf -e trace=connect aliadesk    # only AF_UNIX, no AF_INET or AF_INET6
```
