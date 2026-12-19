name := 'aliadesk'
appid := 'io.github.sined1010.AliaDesk'

# Path to root file system, which defaults to `/`.
rootdir := ''
# The prefix for the `/usr` directory.
prefix := '/usr'
cargo-target-dir := env('CARGO_TARGET_DIR', 'target')

appdata := appid + '.metainfo.xml'
desktop := appid + '.desktop'
icon-svg := appid + '.svg'

base-dir := absolute_path(clean(rootdir / prefix))
appdata-dst := base-dir / 'share' / 'metainfo' / appdata
bin-dst := base-dir / 'bin' / name
desktop-dst := base-dir / 'share' / 'applications' / desktop
icon-svg-dst := base-dir / 'share' / 'icons' / 'hicolor' / 'scalable' / 'apps' / icon-svg
notice-dst := base-dir / 'share' / 'doc' / name / 'filter-icons.txt'

default: build-release

build-release:
    cargo build --release --locked

run *args:
    cargo run --release --locked -- {{args}}

# fmt, clippy, tests
check:
    cargo fmt --check && cargo clippy --all-targets --locked -- -D warnings && cargo test --locked

# licenses, bans (no network crates), sources, advisories
audit:
    cargo deny check

deb:
    cargo deb --locked

# Does not build: run `just build-release` first, then `sudo just install`.
install:
    install -Dm0755 {{ cargo-target-dir / 'release' / name }} {{bin-dst}}
    install -Dm0644 {{ 'resources' / desktop }} {{desktop-dst}}
    install -Dm0644 {{ 'resources' / appdata }} {{appdata-dst}}
    install -Dm0644 {{ 'resources' / 'icons' / 'hicolor' / 'scalable' / 'apps' / icon-svg }} {{icon-svg-dst}}
    install -Dm0644 resources/filters/NOTICE {{notice-dst}}

uninstall:
    rm -f {{bin-dst}} {{desktop-dst}} {{appdata-dst}} {{icon-svg-dst}} {{notice-dst}}
