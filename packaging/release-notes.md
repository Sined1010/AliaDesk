AliaDesk for Pop!_OS 24.04 with COSMIC.

### Install with updates (recommended)

```sh
sudo curl -fsSLo /etc/apt/sources.list.d/aliadesk.sources https://github.com/Sined1010/AliaDesk/releases/latest/download/aliadesk.sources && sudo apt update && sudo apt install aliadesk
```

This adds the AliaDesk package source, so new versions arrive with your system updates. You don't need to download any of the files below.

### Install without updates

Download the `.deb` and `SHA256SUMS` into the same folder, then run there:

```sh
sha256sum -c SHA256SUMS
sudo apt install ./aliadesk_*.deb
```
