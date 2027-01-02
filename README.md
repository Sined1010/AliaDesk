<p align="center">
  <img src="resources/icons/hicolor/scalable/apps/io.github.sined1010.AliaDesk.svg" width="96" alt="">
</p>

<h1 align="center">AliaDesk</h1>

<p align="center">
  A shortcut manager for the COSMIC desktop on Pop!_OS, written in Rust. It works completely offline and never connects to the internet.
</p>

<p align="center">
  <a href="https://github.com/Sined1010/AliaDesk/actions/workflows/ci.yml"><img src="https://github.com/Sined1010/AliaDesk/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
</p>

<p align="center">
  <a href="https://github.com/Sined1010/AliaDesk/releases/latest"><img src="docs/download.svg" width="280" alt="Download for COSMIC"></a>
</p>

<p align="center">
  For Pop!_OS 24.04. Should also install on Ubuntu 24.04 or newer and Debian 13. <a href="#where-it-runs">Other systems</a>
</p>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/screenshot-dark.png">
  <img src="docs/screenshot-light.png" alt="AliaDesk showing the app list with filter bar, search field and On desktop switches">
</picture>

AliaDesk lists the apps installed on your system. Each app has a switch that adds or removes its desktop shortcut. You can also create desktop launchers for AppImages, programs, scripts, files, folders and web links. AppImages, programs and scripts can go into the app menu as well.

## What it does

- Lists system, Flatpak, Snap and AppImage apps and your own entries, with search and a filter for each source.
- Imports an AppImage: leaves it where it is, or moves or copies it into your AppImage folder, then adds a menu entry and a desktop shortcut. It uses the icon embedded in Type 2 AppImages.
- Finds AppImages in your AppImage folder that have no launcher yet.
- Looks for newer versions of your AppImages in the AppImage folder, next to the old file and in Downloads when it starts. It compares file names on your computer and never looks online. You can switch this off or pick another folder.
- Switches an AppImage to a new version in every launcher it made, and asks each time whether to keep or delete the old file.
- Marks launchers whose target is missing and desktop shortcuts of apps that are no longer installed. If an app update changed how the app starts, it offers to renew the desktop shortcut.
- Creates launchers for a program or script (optionally in a terminal), a file or folder, or a web link.
- Opens the filled-in form when you drag a file or folder onto the window. Nothing is created until you save.
- Edits and removes only the entries it created. Removing an AppImage asks whether to delete the menu entry only or the file as well. A file that something else still uses is kept.
- Follows the system language. The interface is in English and German.

## Follows your theme

All colors in AliaDesk come from the COSMIC theme in your settings, including light or dark mode and your accent color.

<p align="center">
  <img src="docs/themes.webp" width="900" alt="AliaDesk in four COSMIC themes, one after another: dark, light, dark with green accent, light with green accent">
</p>

## Privacy

AliaDesk only reads and writes local files.

- The dependency tree contains no HTTP, TLS or DNS crates. `deny.toml` bans reqwest, hyper, rustls, openssl, hickory and others, and CI fails if one of them appears.
- There is no telemetry, no online update check and no usage log.
- AliaDesk never starts your programs or AppImages. It writes launchers; COSMIC starts them when you click. When the window opens, the window library (`sctk-adwaita`, used by libcosmic) runs three system tools, `dbus-send`, `gsettings` and `fc-match`, to read the color scheme, the title font and the button layout.
- On COSMIC, the only connections are local Unix sockets: the D-Bus session bus (file chooser portal, COSMIC settings, single-instance start), the accessibility bus and the display server.
- It writes only where you ask it to: your desktop folder, `~/.local/share/applications`, your AppImage folder and a folder for AppImage icons. Five settings are stored in `~/.config/cosmic/io.github.sined1010.AliaDesk/`.

You can check the first and fourth points yourself:

```sh
cargo tree -i reqwest                  # error: package not in the graph
cargo deny check bans                  # bans ok
strace -f --seccomp-bpf -e trace=connect aliadesk    # only AF_UNIX, no AF_INET or AF_INET6
```

[PRIVACY.md](PRIVACY.md) lists every file AliaDesk creates and when it deletes one.

## Built with Rust

AliaDesk uses [libcosmic](https://github.com/pop-os/libcosmic), the toolkit of the COSMIC desktop.

- AliaDesk's own code forbids `unsafe` (`#![forbid(unsafe_code)]`). Dependencies such as libcosmic are not covered by this.
- The Rust toolchain is pinned in `rust-toolchain.toml` (1.101.0, edition 2024). Every direct dependency has an exact version, and all builds use `--locked`.
- `squashfs_reader` is a local copy in `vendor/` with one added line: version 0.1.1 panicked on symlinks, so icons of real AppImages were never found. Reported upstream as [Macdu/squashfs_reader#1](https://github.com/Macdu/squashfs_reader/issues/1).
- CI runs `cargo fmt`, `cargo clippy -D warnings`, the tests and `cargo deny` (licenses, banned crates, sources, security advisories). GitHub Actions are pinned to commit hashes.
- Files are written through a temporary file and a link or rename, so a shortcut is never half written. Existing files are only overwritten after you confirm.

## Install

Open a terminal and run this line; `sudo` asks for your password. It adds the AliaDesk package source, so new versions arrive with your system updates, in the COSMIC Store or through `apt`. It also works if you already installed the `.deb`. AliaDesk itself stays offline; your system contacts GitHub for the updates ([details](PRIVACY.md#updates-through-apt)).

```sh
sudo curl -fsSLo /etc/apt/sources.list.d/aliadesk.sources https://github.com/Sined1010/AliaDesk/releases/latest/download/aliadesk.sources && sudo apt update && sudo apt install aliadesk
```

To remove the package source again, run `sudo rm /etc/apt/sources.list.d/aliadesk.sources`. AliaDesk stays installed but gets no more updates.

To install without updates, download the `.deb` and `SHA256SUMS` from the [latest release](https://github.com/Sined1010/AliaDesk/releases/latest), check the file and install it yourself:

```sh
sha256sum -c SHA256SUMS
sudo apt install ./aliadesk_*.deb
```

### Where it runs

AliaDesk is made for the COSMIC desktop.

| System | Does it work? |
| --- | --- |
| Pop!_OS 24.04 with COSMIC | Yes, tested with COSMIC 1.12 |
| Ubuntu 24.04 or newer, Debian 13 | The package should install, but this is untested |
| Pop!_OS 22.04, Ubuntu 22.04, Debian 12 | No, these systems are too old for the package |
| Fedora, Arch, openSUSE, NixOS with COSMIC | There is no package. You can try to build it from source, which is untested |
| GNOME, KDE and other desktops | Untested. Launchers that open in a terminal need the COSMIC terminal |

The package is for 64-bit PCs with an Intel or AMD processor (`amd64`) and needs glibc 2.39 or newer; there is no ARM build yet. The graphics card does not matter. AliaDesk draws through wgpu, which supports NVIDIA, AMD and Intel graphics, and falls back to drawing on the CPU when the graphics card cannot be used. It has only been tested with AMD graphics so far.

Desktop shortcuts only appear if COSMIC shows the content of the desktop folder. In COSMIC Files, open the desktop view options and switch on "Desktop folder content" under "Show on Desktop".

## Build from source

```sh
sudo apt install libxkbcommon-dev libexpat1-dev libfontconfig-dev libfreetype-dev pkg-config cmake just
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh   # rust-toolchain.toml selects the version
just build-release
sudo just install     # installs to /usr; for your user only: just prefix=$HOME/.local install
```

`just install` only copies files, so build as your normal user first. Other targets: `just run`, `just check` (fmt, clippy, tests), `just audit` (cargo-deny), `just deb`.

## Kurz auf Deutsch

AliaDesk zeigt die installierten Programme und legt mit einem Schalter eine Verknüpfung auf den Desktop. Für AppImages, Programme, Dateien, Ordner und Web-Links legt es Verknüpfungen auf dem Desktop an, für AppImages und Programme auch im App-Menü. Liegt eine neue Version einer AppImage auf dem Rechner, bietet AliaDesk an, alle eigenen Verknüpfungen darauf umzustellen. Die App ist in Rust geschrieben, arbeitet komplett offline, verbindet sich nie mit dem Internet und startet selbst nie deine Programme. Die Oberfläche gibt es auf Deutsch und Englisch. Das Paket läuft auf 64-Bit-PCs mit Intel- oder AMD-Prozessor, egal welche Grafikkarte eingebaut ist (getestet bisher nur mit AMD-Grafik). Getestet ist AliaDesk bisher nur auf Pop!_OS 24.04 mit COSMIC 1.12. Der Befehl zum Installieren steht oben unter [Install](#install).

## Security and contributing

Report security problems privately, see [SECURITY.md](SECURITY.md). For bugs and ideas, open an issue.

## License

GPL-3.0-or-later, see [LICENSE](LICENSE).
