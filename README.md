# AliaDesk

Offline shortcut manager for the COSMIC desktop (Pop!_OS 24.04). Lists installed apps, puts a shortcut on your desktop or into the app menu, and creates launchers for AppImages. It never executes anything and contains no network code.

**Kurzfassung auf Deutsch:** AliaDesk ist eine Offline-App für den COSMIC-Desktop (Pop!_OS).
Sie zeigt die installierten Programme und legt auf Wunsch eine Verknüpfung auf den Desktop
oder ins App-Menü. Auch für AppImage-Dateien lassen sich Starter anlegen.
Die App startet nie ein Programm und enthält keinen Netzwerkcode (per `cargo deny` geprüft).
Details zum Datenschutz stehen in [PRIVACY.md](PRIVACY.md). Die Oberfläche gibt es auf Deutsch und Englisch.

## Install (Pop!_OS COSMIC)

Download the `.deb` and `SHA256SUMS` from the GitHub release, then:

```sh
sha256sum -c SHA256SUMS
sudo apt install ./aliadesk_*.deb
```

Desktop shortcuts only show up if COSMIC displays the content of the desktop folder: in the desktop view options of COSMIC Files, under "Show on Desktop", switch on "Desktop folder content" (German: „Auf Desktop anzeigen“ → „Inhalt des Desktop-Ordners“).

## Build from source

```sh
sudo apt install libxkbcommon-dev libexpat1-dev libfontconfig-dev libfreetype-dev pkg-config cmake just
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh   # the pinned toolchain is picked up from rust-toolchain.toml
just build-release
sudo just install     # to /usr; user install: `just prefix=$HOME/.local install`
```

`just install` and `just uninstall` only copy or remove files and never rebuild, so run `just build-release` as your normal user first (otherwise sudo would build as root).

Other targets: `just run`, `just check` (fmt, clippy, tests), `just audit` (cargo-deny), `just deb`.

## Privacy and security

See [PRIVACY.md](PRIVACY.md) and [SECURITY.md](SECURITY.md).

## License

GPL-3.0-or-later, see [LICENSE](LICENSE).
