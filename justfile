name := 'cosmic-ext-applet-mare'
standalone-name := 'mare-player'
video-window-name := 'mare-video-window'
appid := 'io.github.glima.CosmicExtAppletMare'
# The applet's name and id in versions up to 0.4.2, whose place this one
# takes (the `cosmic-` names are for COSMIC's own software). An install of one
# of those has files by these names, which installing and uninstalling remove.
replaced-name := 'cosmic-applet-mare'
replaced-appid := 'io.github.cosmic-applet-mare'
features := env('FEATURES', '--all-features')
rootdir := ''
prefix := '/usr'
bloat-target := cargo-target-dir / 'release-bloat' / name

# `install` normally runs under sudo, but the `tidal://` scheme association is
# per-user config: run that one command back as the invoking user, or it lands
# in root's home and the sign-in silently falls back to copying a URL.
as-invoking-user := if env('SUDO_USER', '') != '' { 'sudo -u ' + env('SUDO_USER', '') } else { '' }

# Installation paths

base-dir := absolute_path(clean(rootdir / prefix))
cargo-target-dir := env('CARGO_TARGET_DIR', 'target')
# What building the Flatpak makes and keeps: `just flatpak`.
flatpak-dir := cargo-target-dir / 'flatpak'
# Where the Flatpak of a release is built from, the repository COSMIC's
# applets are installed from, and the fork of that one a release is pushed
# to for its pull request: `just flatpak-branch`.
flatpak-source := 'https://github.com/glima/mare-player.git'
flatpak-upstream := 'https://github.com/pop-os/cosmic-flatpak'
flatpak-fork := 'https://github.com/glima/cosmic-flatpak'
appdata-dst := base-dir / 'share' / 'appdata' / appid + '.metainfo.xml'
bin-dst := base-dir / 'bin' / name
standalone-bin-dst := base-dir / 'bin' / standalone-name
video-window-bin-dst := base-dir / 'bin' / video-window-name
desktop-dst := base-dir / 'share' / 'applications' / appid + '.desktop'
# The entry that takes `tidal://` links: see resources/app-open.desktop.
open-desktop-dst := base-dir / 'share' / 'applications' / appid + '.open.desktop'
icon-dst := base-dir / 'share' / 'icons' / 'hicolor' / 'scalable' / 'apps' / appid + '.svg'
icon-symbolic-dst := base-dir / 'share' / 'icons' / 'hicolor' / 'symbolic' / 'apps' / appid + '-symbolic.svg'
icon-scalable-symbolic-dst := base-dir / 'share' / 'icons' / 'hicolor' / 'scalable' / 'apps' / appid + '-symbolic.svg'

default: build-release

clean:
    rm -rf {{ coverage-dir }}
    cargo clean

# Removes vendored dependencies
clean-vendor:
    rm -rf .cargo vendor vendor.tar

# `cargo clean` and removes vendored dependencies
clean-dist: clean clean-vendor

# Compiles with debug profile, and with the SIGUSR1 profiler, as every debug
# recipe does (the `profiling` feature: see Cargo.toml)
build-debug *args:
    cargo build --features profiling {{ args }}

# Compiles with release profile (applet + the mare-video-window companion that
# renders popped-out videos out of process)
build-release *args:
    cargo build --release {{ args }}
    cargo build --release -p {{ video-window-name }} {{ args }}

# Compiles release profile with vendored dependencies
build-vendored *args: vendor-extract (build-release '--frozen --offline' args)

# Compiles and packages a .deb (requires cargo-deb)
build-deb: build-release
    command -v cargo-deb || cargo install cargo-deb
    cargo deb --no-build

# Compiles and packages an .rpm (requires cargo-generate-rpm)
build-rpm: build-release
    command -v cargo-generate-rpm || cargo install cargo-generate-rpm
    strip -s {{ cargo-target-dir / 'release' / name }}
    strip -s {{ cargo-target-dir / 'release' / video-window-name }}
    cargo generate-rpm

# Prepares both vendored source RPMs for COPR (does not compile or upload)
build-srpm ref='HEAD' release='1':
    bash packaging/rpm/build-srpm.sh {{ quote(ref) }} {{ quote(release) }}

# Compiles standalone (no panel applet) with debug profile, renames binary
# The standalone top-level window can use the GPU, so it keeps the `wgpu`
# feature (the applet build omits it and renders on tiny_skia — see Cargo.toml).
build-debug-standalone *args:
    cargo build --no-default-features --features wgpu,profiling {{ args }}
    cp -f {{ cargo-target-dir / 'debug' / name }} {{ cargo-target-dir / 'debug' / standalone-name }}

# Compiles standalone (no panel applet) with release profile, renames binary
build-release-standalone *args:
    cargo build --release --no-default-features --features wgpu {{ args }}
    cp -f {{ cargo-target-dir / 'release' / name }} {{ cargo-target-dir / 'release' / standalone-name }}

# Compiles standalone release profile with vendored dependencies
build-vendored-standalone *args: vendor-extract
    cargo build --release --no-default-features --features wgpu --frozen --offline {{ args }}
    cp -f {{ cargo-target-dir / 'release' / name }} {{ cargo-target-dir / 'release' / standalone-name }}

# Runs a formatting check, clippy check, complexity check, unused import check, and security audit
check *args:
    #!/usr/bin/env bash
    set -euo pipefail
    echo "Checking formatting..."
    cargo fmt --all -- --check
    cargo clippy --workspace --all-features {{ args }} -- -W dead_code -D warnings
    # --all-features compiles out what only the standalone build has (its
    # header menu, its window layout), so that is linted on its own.
    cargo clippy --no-default-features --features wgpu {{ args }} -- -W dead_code -D warnings
    # Clippy above deliberately omits --all-targets: the production lint set
    # (unwrap_used, indexing_slicing, …) is wrong for test code. That leaves
    # integration tests uncompiled, so build them here — a signature change in
    # the library can otherwise break `tests/` without this recipe noticing.
    echo "Checking that tests compile..."
    cargo test --no-run --all-features
    echo "Checking how tangled the functions are..."
    just complexity
    echo "Checking for unused imports..."
    if command -v cargo >/dev/null 2>&1 && cargo --list | grep -q machete; then
        cargo machete || exit 1
    else
        echo "cargo-machete not found, skipping unused import check (install with: cargo install cargo-machete)"
    fi
    echo "Checking commit messages..."
    if command -v cog >/dev/null 2>&1; then
        # Conventional Commits, from the last tag forward — the history before
        # the convention stays as it is. Types beyond the defaults are declared
        # in cog.toml, and each one has a section in cliff.toml, so a subject
        # that passes here cannot fall out of the release notes.
        cog check --from-latest-tag || exit 1
    else
        echo "cocogitto not found, skipping commit-message check (install with: cargo install cocogitto)"
    fi
    echo "Checking that the documentation builds..."
    # Fails on a doc link to an item that was renamed or removed, which is
    # what keeps the documentation from describing code that is gone.
    just doc
    echo "Checking the section links in the documentation..."
    just doc-links
    echo "Checking the diagrams in the documentation..."
    just mermaid-check
    echo "Checking dependency licences..."
    if command -v cargo-deny >/dev/null 2>&1; then
        # Allow list and exceptions live in deny.toml. The project is
        # GPL-3.0-only, so this gates what a new dependency may drag in —
        # the licence of a transitive crate is as binding as a direct one.
        cargo deny check licenses --hide-inclusion-graph || exit 1
    else
        echo "cargo-deny not found, skipping licence check (install with: cargo install cargo-deny)"
    fi
    echo "Running cargo audit for security vulnerabilities..."
    if command -v cargo-audit >/dev/null 2>&1; then
        # All ignored advisories are transitive deps from libcosmic/iced
        # that we cannot fix or upgrade ourselves.
        cargo audit \
            --ignore RUSTSEC-2024-0436 `# paste (unmaintained) — via metal (macOS-only) → wgpu-hal → wgpu → cryoglyph → iced_wgpu → libcosmic` \
            --ignore RUSTSEC-2026-0186 `# memmap2 0.8 (unsound) — via xkbcommon 0.7 → iced_winit → libcosmic. Everything else here is already on the unaffected 0.9.11; clears when iced_winit moves to xkbcommon 0.9, which asks for memmap2 ^0.9` \
            --ignore RUSTSEC-2026-0192 `# ttf-parser (unmaintained) — via fontdb → cosmic-text, owned_ttf_parser → ab_glyph → accesskit_winit, and rustybuzz → resvg; all three land in libcosmic` \
            --ignore RUSTSEC-2026-0206 `# rustybuzz (unmaintained) — via resvg/usvg → iced_tiny_skia → iced → libcosmic (SVG/text shaping)` \
            --ignore RUSTSEC-2026-0194 `# quick-xml DoS — via pprof→inferno 0.11→quick-xml 0.26; the SIGUSR1 flamegraph profiler is in builds with the profiling feature only, which no release is, and parses its own output, never untrusted input. pprof 0.15 (latest) pins inferno ^0.11, so the fixed quick-xml >=0.41 is out of reach until pprof moves to inferno 0.12` \
            --ignore RUSTSEC-2026-0195 `# quick-xml DoS — same pprof→inferno→quick-xml 0.26 path. (The old wayland-scanner path is fixed: 0.31.11 moved to quick-xml 0.41.)` \
            --ignore RUSTSEC-2026-0253 `# lru (unsound) — via cryoglyph → iced → libcosmic, which requires lru ^0.16 while the fix landed in 0.18.2, so cargo cannot reach it. The unsoundness needs a key whose Drop panics under catch_unwind; cryoglyph's single cache is keyed by cosmic-text's CacheKey, a Copy struct of integers with no Drop at all. Clears when cryoglyph moves to lru 0.18`
    else
        echo "cargo-audit not found, skipping security audit (install with: cargo install cargo-audit)"
    fi
    echo "Running npm audit for security vulnerabilities..."
    just npm-audit
    echo "Checking i18n locale completeness..."
    just i18n-check

# Reformat the whole workspace (fixes what `just check`'s rustfmt gate reports)
fmt:
    cargo fmt --all

# Run tests (override features via: just features='--no-default-features' test)
test *args:
    #!/usr/bin/env bash
    set -euo pipefail
    echo "Testing with: {{ features }}"
    if command -v cargo-nextest >/dev/null 2>&1; then
        cargo nextest run {{ features }} --no-fail-fast --status-level=skip {{ args }}
    else
        echo "cargo-nextest not found, falling back to cargo test"
        cargo test {{ features }} {{ args }}
    fi

# Run tests with verbose output
test-verbose *args:
    #!/usr/bin/env bash
    set -euo pipefail
    echo "Testing with: {{ features }}"
    if command -v cargo-nextest >/dev/null 2>&1; then
        NEXTEST_SHOW_OUTPUT=always cargo nextest run {{ features }} \
            --no-fail-fast -v --status-level=skip \
            --success-output=immediate --failure-output=immediate {{ args }}
    else
        echo "cargo-nextest not found, falling back to cargo test"
        cargo test {{ features }} -- --nocapture {{ args }}
    fi

# Run tests for both applet and standalone feature sets
test-matrix *args:
    #!/usr/bin/env bash
    set -euo pipefail
    echo "═══ Testing: panel-applet (default features) ═══"
    # The applet as released: default features, CPU renderer. `--all-features`
    # would add wgpu, which no build ships and which compiles out the
    # CPU-renderer layout tests. (`just check` still compiles --all-features.)
    just features='--features panel-applet' test --profile applet {{ args }}
    echo ""
    echo "═══ Testing: standalone (no default features) ═══"
    just features='--no-default-features --features wgpu' test --profile standalone {{ args }}
    echo ""
    echo "All feature combinations passed ✓"

# Coverage directory

coverage-dir := 'coverage'

# Run coverage analysis (HTML + LCOV) with cargo-llvm-cov
coverage:
    #!/usr/bin/env bash
    set -euo pipefail
    if ! command -v cargo-llvm-cov >/dev/null 2>&1; then
        echo "Error: cargo-llvm-cov not found. Install with: cargo install cargo-llvm-cov"
        exit 1
    fi
    THREADS=$(( $(nproc 2>/dev/null || sysctl -n hw.ncpu 2>/dev/null || echo 4) / 2 ))
    [ "$THREADS" -lt 1 ] && THREADS=1
    rm -rf {{ coverage-dir }}
    mkdir -p {{ coverage-dir }}
    echo "Generating HTML coverage report"
    cargo llvm-cov --all-features \
        --html \
        --ignore-filename-regex '/tests?/|/target/' \
        -- --test-threads="$THREADS"
    if [ -d target/llvm-cov/html ]; then
        cp -r target/llvm-cov/html {{ coverage-dir }}/html
    fi
    echo "Generating LCOV report"
    cargo llvm-cov --all-features \
        --no-clean \
        --lcov --output-path {{ coverage-dir }}/lcov.info \
        --ignore-filename-regex '/tests?/|/target/' \
        --summary-only \
        -- --test-threads="$THREADS"
    echo ""
    echo "Coverage reports:"
    echo "  HTML: {{ coverage-dir }}/html/index.html"
    echo "  LCOV: {{ coverage-dir }}/lcov.info"
    if command -v xdg-open >/dev/null 2>&1; then
        xdg-open {{ coverage-dir }}/html/index.html >/dev/null 2>&1 || true
    fi

# Print a text-only coverage summary (no HTML output)
coverage-summary:
    #!/usr/bin/env bash
    set -euo pipefail
    if ! command -v cargo-llvm-cov >/dev/null 2>&1; then
        echo "Error: cargo-llvm-cov not found. Install with: cargo install cargo-llvm-cov"
        exit 1
    fi
    THREADS=$(( $(nproc 2>/dev/null || sysctl -n hw.ncpu 2>/dev/null || echo 4) / 2 ))
    [ "$THREADS" -lt 1 ] && THREADS=1
    cargo llvm-cov --all-features --no-report \
        -- --test-threads="$THREADS"
    cargo llvm-cov report --summary-only

# What rustdoc is told when building the documentation: put the script that
# draws the diagrams in every page's head (docs/rustdoc-header.html, a path
# relative to the workspace root, where cargo runs rustdoc for both crates),
# and treat any warning, such as a link to an item that no longer exists, as
# an error.
rustdocflags := '--html-in-header docs/rustdoc-header.html -D warnings'

# Build documentation (private items included, both crates), with its diagrams drawn
doc *args:
    RUSTDOCFLAGS='{{ rustdocflags }}' cargo doc --workspace --document-private-items --no-deps {{ args }}

# Build documentation and open in browser
doc-open: (doc '--open')

# Check the links to sections (`page#section`) in the built documentation, which rustdoc does not
doc-links:
    python3 tools/doc-links/check.py "{{ cargo-target-dir / 'doc' }}" cosmic_ext_applet_mare mare_video_window

# Hold every function of both crates to a ceiling on its cyclomatic complexity (`--list N` also lists those at N or above)
complexity *args:
    #!/usr/bin/env bash
    set -euo pipefail
    if ! command -v rust-code-analysis-cli >/dev/null 2>&1; then
        echo "rust-code-analysis-cli not found, skipping the complexity check (install with: cargo install --git https://github.com/mozilla/rust-code-analysis rust-code-analysis-cli)"
        exit 0
    fi
    # What it can't parse it still puts a number to, and the number is
    # wrong. Its release on crates.io (0.0.25, which a build from its
    # repository also calls itself) takes an async closure for a mistake.
    unread="$(rust-code-analysis-cli --find ERROR --paths src --paths mare-video-window/src)"
    if [ -n "$unread" ]; then
        printf '%s\n' "$unread"
        echo "rust-code-analysis-cli could not parse what is above, so its numbers are not to be had: if it is the release from crates.io, build it from its repository instead" >&2
        exit 1
    fi
    metrics="$(mktemp -d)"
    trap 'rm -rf "$metrics"' EXIT
    rust-code-analysis-cli --metrics --paths src --paths mare-video-window/src --output-format json --output "$metrics"
    # The ceiling, and the functions that are let be: tools/complexity.
    python3 -B tools/complexity/check.py {{ args }} "$metrics"

# Parse the Mermaid diagrams in the doc comments, which rustdoc builds without reading
mermaid-check:
    #!/usr/bin/env bash
    set -euo pipefail
    if ! command -v node >/dev/null 2>&1; then
        echo "node not found, skipping the diagram check (install Node.js 20 or newer)"
    elif [ ! -d tools/mermaid-check/node_modules ]; then
        echo "tools/mermaid-check has no node_modules, skipping the diagram check (install with: npm ci --prefix tools/mermaid-check)"
    else
        node tools/mermaid-check/check.mjs src mare-video-window/src
    fi

# Ask npm's registry for advisories against what the npm lockfiles name:
# the tools of the website (site) and of the diagram check
# (tools/mermaid-check), and any lockfile added beside them. The lockfiles
# are all that is read, so nothing has to be installed. Needs npm and the
# network.
npm-audit:
    #!/usr/bin/env bash
    set -euo pipefail
    if ! command -v npm >/dev/null 2>&1; then
        echo "npm not found, skipping the audit of the npm lockfiles (install Node.js 20 or newer)"
        exit 0
    fi
    mapfile -t lockfiles < <(git ls-files ':(glob)**/package-lock.json')
    for lockfile in "${lockfiles[@]}"; do
        echo "$lockfile"
        npm audit --prefix "$(dirname "$lockfile")" --package-lock-only
    done

# Assemble the project website (site/ plus artwork from resources/) into
# target/site, exactly as the Pages workflow publishes it: the pages, the
# scene of the first screen and three.js packed into one file, the
# documentation `just doc` builds under doc/, and the download table filled
# from the latest GitHub release when `gh` can reach it (a link to the
# release page otherwise). Needs npm. `just site-open` shows it.
site out=(cargo-target-dir / 'site'): doc
    #!/usr/bin/env bash
    set -euo pipefail
    npm ci --prefix site --omit=dev --ignore-scripts --no-audit --no-fund --silent
    rm -rf "{{ out }}"
    mkdir -p "{{ out }}/assets" "{{ out }}/scene"
    cp site/index.html site/style.css "{{ out }}/"
    cp site/scene/boot.js "{{ out }}/scene/"
    site/node_modules/.bin/esbuild site/scene/world.js --bundle --format=esm --minify \
        --target=es2022 --legal-comments=eof --log-level=warning --outfile="{{ out }}/scene/world.js"
    cp -r site/assets/models site/assets/tex site/assets/still.jpg "{{ out }}/assets/"
    cp resources/icon.svg resources/screenshot_applet.png resources/screenshot_standalone.png "{{ out }}/assets/"
    # The documentation, as rustdoc wrote it. It covers two crates and has
    # no page of its own at the top, so doc/ goes to the player's.
    cp -r "{{ cargo-target-dir / 'doc' }}" "{{ out }}/doc"
    printf '%s\n' '<!doctype html><meta charset="utf-8"><title>Maré Player documentation</title>' \
        '<meta http-equiv="refresh" content="0; url=cosmic_ext_applet_mare/index.html">' \
        '<link rel="canonical" href="cosmic_ext_applet_mare/index.html">' \
        '<a href="cosmic_ext_applet_mare/index.html">The documentation</a>' > "{{ out }}/doc/index.html"
    # The addresses the documentation has under the crate's name in versions
    # up to 0.4.2, each leading to the page it is now.
    python3 site/redirects.py "{{ out }}/doc" {{ replace(replaced-name, '-', '_') }} {{ replace(name, '-', '_') }}
    { gh release view --repo glima/mare-player --json tagName,url,assets 2>/dev/null || true; } \
        | python3 site/downloads.py "{{ out }}/index.html"
    echo "Site assembled in {{ out }}"

# Make the website scene's props again (site/assets/models, site/assets/tex,
# site/scene/rig.json, site/scene/wear.json), all of them or those named:
# SolidCraft shapes them, TextureCraft surfaces the ones that stand still,
# glTF Transform packs them. The body the dancers share (`body`) is
# fetched and fitted instead. See site/craft/README.md.
site-props *names:
    npm ci --prefix site --ignore-scripts --no-audit --no-fund --silent
    python3 site/craft/build.py {{ names }}

# Take the picture of the scene the website shows where the scene itself
# is not drawn (site/assets/still.jpg). Needs Playwright with Chromium.
site-still: site
    python3 site/craft/still.py "{{ cargo-target-dir / 'site' }}" site/assets/still.jpg

# Assemble the website, serve it on this machine and open it in the
# browser, with the scene on (`just site-open ''` opens it as a visitor
# gets it: the scene only where it would run well). Ctrl+C stops serving.
site-open query='?mode=hifi' port='8000': site
    #!/usr/bin/env python3
    import functools, http.server, subprocess, sys

    handler = functools.partial(http.server.SimpleHTTPRequestHandler, directory="{{ cargo-target-dir / 'site' }}")
    try:
        # Bound before the browser is sent there, so it finds it listening.
        server = http.server.ThreadingHTTPServer(("127.0.0.1", {{ port }}), handler)
    except OSError as error:
        sys.exit(f"could not serve on port {{ port }} ({error.strerror}): try `just site-open '{{ query }}' 8001`")
    url = "http://127.0.0.1:{{ port }}/{{ query }}"
    print(f"Serving {url} (Ctrl+C stops)")
    subprocess.run(["xdg-open", url], check=False)
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        pass

# Run the application for testing purposes
run *args:
    env RUST_BACKTRACE=full cargo run --release {{ args }}

# Run standalone (no panel applet) for testing purposes
run-standalone *args: build-release-standalone
    env RUST_BACKTRACE=full {{ cargo-target-dir / 'release' / standalone-name }} {{ args }}

# Run the application for testing purposes
run-debug *args:
    env RUST_BACKTRACE=full cargo run --features profiling {{ args }}

# Run standalone (no panel applet) for testing purposes
run-standalone-debug *args: build-debug-standalone
    env RUST_BACKTRACE=full {{ cargo-target-dir / 'debug' / standalone-name }} {{ args }}

# Internal: removes the files of an install of a version this one takes the
# place of (see `replaced-name`). The standalone's entry and icons are among
# them: they go by the applet's id. With those files left, the panel is
# offered two applets.
[private]
_remove-replaced:
    rm -f {{ base-dir / 'bin' / replaced-name }} \
        {{ base-dir / 'share' / 'applications' / replaced-appid + '.desktop' }} \
        {{ base-dir / 'share' / 'appdata' / replaced-appid + '.metainfo.xml' }} \
        {{ base-dir / 'share' / 'icons' / 'hicolor' / 'scalable' / 'apps' / replaced-appid + '.svg' }} \
        {{ base-dir / 'share' / 'icons' / 'hicolor' / 'symbolic' / 'apps' / replaced-appid + '-symbolic.svg' }} \
        {{ base-dir / 'share' / 'icons' / 'hicolor' / 'scalable' / 'apps' / replaced-appid + '-symbolic.svg' }}

# Internal: install binary from the given profile plus shared resources.
#
# Installed onto this machine (no `rootdir`, which is a package being put
# together), the applet the panel runs is told to end last, and the panel
# starts the one just installed in its place (see `tools/restart-applet.sh`):
# the panel itself, and whatever else is on it, goes on as it was. What was
# playing stops. Best-effort, like the `tidal://` association before it.
[private]
_install profile: _remove-replaced
    install -Dm0755 {{ cargo-target-dir / profile / name }} {{ bin-dst }}
    install -Dm0755 {{ cargo-target-dir / profile / video-window-name }} {{ video-window-bin-dst }}
    install -Dm0644 resources/app.desktop {{ desktop-dst }}
    install -Dm0644 resources/app-open.desktop {{ open-desktop-dst }}
    install -Dm0644 resources/app.metainfo.xml {{ appdata-dst }}
    install -Dm0644 resources/icon.svg {{ icon-dst }}
    install -Dm0644 resources/icon.svg {{ icon-symbolic-dst }}
    install -Dm0644 resources/icon.svg {{ icon-scalable-symbolic-dst }}

    # Route `tidal://login/auth?code=…` to the player, so the TIDAL sign-in
    # returns by itself instead of asking for the URL to be copied.
    #
    # The association is per-user while this recipe usually runs under sudo, so
    # it has to be set as the invoking user — as root it lands in /root and the
    # sign-in silently falls back to the paste box. Best-effort either way.
    -update-desktop-database {{ base-dir }}/share/applications 2>/dev/null
    -{{ as-invoking-user }} xdg-mime default {{ appid }}.open.desktop x-scheme-handler/tidal
    -{{ if rootdir == '' { 'sh tools/restart-applet.sh ' + bin-dst + ' ' + appid + ' ' + replaced-appid } else { 'true' } }}

# Build the applet as a Flatpak from this tree and install it for this
# user: packaging/flatpak, and its README. What the manifest names is
# fetched first, the runtime and the SDK from Flathub among it; the build
# itself has no network. Needs flatpak-builder.
#
# flatpak-builder sets Git LFS up wherever it unpacks a Git source, which
# writes to the Git configuration and the hooks of whoever builds, and
# fails on hooks it did not put there. So its Git is given a
# configuration of its own.
flatpak: flatpak-sources
    GIT_CONFIG_GLOBAL="{{ absolute_path(flatpak-dir / 'gitconfig') }}" \
        flatpak-builder --user --install --force-clean --install-deps-from=flathub \
        --state-dir="{{ flatpak-dir / 'state' }}" "{{ flatpak-dir / 'build' }}" \
        "packaging/flatpak/{{ appid }}.json"

# List the crates of `lock` as sources a Flatpak build fetches, in `out`:
# what the manifest takes for `cargo-sources.json`. Needs uv, or python3
# with aiohttp and tomlkit.
#
# The list is made by flatpak-cargo-generator.py, a script of
# https://github.com/flatpak/flatpak-builder-tools, which is fetched and
# run here. It is taken at one commit of that repository
# (`generator_commit`), where it cannot change, and run only if it is the
# file expected (`generator_sha256`, its SHA-256 at that commit). For a
# newer one, change the two together.
flatpak-sources lock='Cargo.lock' out='packaging/flatpak/cargo-sources.json':
    #!/usr/bin/env bash
    set -euo pipefail
    generator_commit=41c20aa10819cdb2a4f3ca171758a96d1955c018
    generator_sha256=0a2db6be87d75910facef28ab46d4d6460802e8419ab850d0caa6a364d26b380
    generator="{{ flatpak-dir }}/flatpak-cargo-generator-$generator_commit.py"
    if ! echo "$generator_sha256  $generator" | sha256sum --check --status 2>/dev/null; then
        mkdir -p "{{ flatpak-dir }}"
        curl -fsSL -o "$generator" \
            "https://raw.githubusercontent.com/flatpak/flatpak-builder-tools/$generator_commit/cargo/flatpak-cargo-generator.py"
        echo "$generator_sha256  $generator" | sha256sum --check --quiet
    fi
    if command -v uv >/dev/null 2>&1; then
        uv run --quiet --script "$generator" "{{ lock }}" -o "{{ out }}"
    else
        python3 "$generator" "{{ lock }}" -o "{{ out }}"
    fi

# Write what https://github.com/pop-os/cosmic-flatpak takes for the release
# `tag`, under `app/` in the target directory: the manifest of that tag,
# with the tag for the source it builds, and that tag's cargo-sources.json.
flatpak-release tag:
    #!/usr/bin/env bash
    set -euo pipefail
    out="{{ flatpak-dir / 'app' / appid }}"
    commit=$(git rev-parse --verify --quiet "{{ tag }}^{commit}") || { echo "{{ tag }}: no such tag" >&2; exit 1; }
    git cat-file -e "$commit:packaging/flatpak/{{ appid }}.json" 2>/dev/null \
        || { echo "{{ tag }} has no packaging/flatpak/{{ appid }}.json" >&2; exit 1; }
    mkdir -p "$out"
    git show "$commit:Cargo.lock" > "{{ flatpak-dir }}/Cargo.lock"
    just flatpak-sources "{{ flatpak-dir }}/Cargo.lock" "$out/cargo-sources.json"
    git show "$commit:packaging/flatpak/{{ appid }}.json" | python3 -c '
    import json, sys
    manifest = json.load(sys.stdin)
    url, tag, commit = sys.argv[1:]
    # In the tree the source is the tree itself; of a release, its tag.
    manifest["modules"][0]["sources"][0] = {
        "type": "git",
        "url": url,
        "tag": tag,
        "commit": commit,
    }
    json.dump(manifest, sys.stdout, indent=2, ensure_ascii=False)
    print()
    ' "{{ flatpak-source }}" "{{ tag }}" "$commit" > "$out/{{ appid }}.json"
    echo "Written to $out"

# Push the release `tag` to the fork of cosmic-flatpak (`flatpak-fork`) as
# the branch `mare-<tag>`: cosmic-flatpak as it is, and one commit on it
# with what `just flatpak-release` writes, under `app/`. The pull request
# is opened from that branch, at the address printed; its text and its
# checklist are the submitter's. Run again, the branch is made anew, from
# cosmic-flatpak as it is by then.
#
# The push is this machine's Git and its credentials for the fork.
flatpak-branch tag: (flatpak-release tag)
    #!/usr/bin/env bash
    set -euo pipefail
    clone="{{ flatpak-dir / 'cosmic-flatpak' }}"
    branch="mare-{{ tag }}"
    # The build of the pull request fetches the tag from where it is published.
    git ls-remote --exit-code --tags "{{ flatpak-source }}" "refs/tags/{{ tag }}" >/dev/null \
        || { echo "{{ tag }} is not at {{ flatpak-source }}" >&2; exit 1; }
    [ -d "$clone/.git" ] || git clone --quiet "{{ flatpak-upstream }}" "$clone"
    git -C "$clone" fetch --quiet origin
    base=$(git -C "$clone" rev-parse --abbrev-ref origin/HEAD)
    git -C "$clone" checkout --quiet --force -B "$branch" "$base"
    if [ -d "$clone/app/{{ appid }}" ]; then
        subject="Update {{ appid }} to {{ tag }}"
    else
        subject="Add {{ appid }} ({{ tag }})"
    fi
    rm -rf "$clone/app/{{ appid }}"
    cp -r "{{ flatpak-dir / 'app' / appid }}" "$clone/app/"
    git -C "$clone" add --all "app/{{ appid }}"
    if git -C "$clone" diff --cached --quiet; then
        echo "cosmic-flatpak has {{ tag }} as it is"
        exit 0
    fi
    git -C "$clone" commit --quiet -m "$subject"
    git -C "$clone" push --quiet --force "{{ flatpak-fork }}" "$branch"
    fork="{{ trim_end_match(flatpak-fork, '.git') }}"
    owner=$(basename "$(dirname "$fork")")
    echo "Pushed $branch: $subject"
    echo "Open the pull request: {{ flatpak-upstream }}/compare/${base#origin/}...$owner:$(basename "$fork"):$branch?expand=1"

# Has the panel swap the applet it runs for the installed one, the panel itself left running (`install` ends with it)
restart:
    sh tools/restart-applet.sh {{ bin-dst }} {{ appid }} {{ replaced-appid }}

# Internal: install standalone binary from the given profile plus shared resources.

# The desktop entry and metainfo come from packaging/standalone-resources.sh,
# the same rule the release packages and the COPR spec use.
[private]
_install-standalone profile: _remove-replaced
    install -Dm0755 {{ cargo-target-dir / profile / standalone-name }} {{ standalone-bin-dst }}
    # A temporary directory, not target/: this usually runs under sudo.
    d=$(mktemp -d) && sh packaging/standalone-resources.sh resources "$d" \
        && install -Dm0644 "$d/app.desktop" {{ desktop-dst }} \
        && install -Dm0644 "$d/app-open.desktop" {{ open-desktop-dst }} \
        && install -Dm0644 "$d/app.metainfo.xml" {{ appdata-dst }}; s=$?; rm -rf "$d"; exit $s
    install -Dm0644 resources/icon.svg {{ icon-dst }}
    install -Dm0644 resources/icon.svg {{ icon-symbolic-dst }}
    install -Dm0644 resources/icon.svg {{ icon-scalable-symbolic-dst }}

    # Same `tidal://` handler registration as the applet install — see there.
    -update-desktop-database {{ base-dir }}/share/applications 2>/dev/null
    -{{ as-invoking-user }} xdg-mime default {{ appid }}.open.desktop x-scheme-handler/tidal

# Installs release build
install: (_install 'release')

# Installs debug build (unstripped, unoptimised — useful for debugging)
install-debug: (_install 'debug')

# Installs standalone release build
install-standalone: (_install-standalone 'release')

# Installs standalone debug build
install-standalone-debug: (_install-standalone 'debug')

# Uninstalls installed files
uninstall: _remove-replaced
    rm -f {{ bin-dst }} {{ video-window-bin-dst }} {{ standalone-bin-dst }} {{ desktop-dst }} {{ open-desktop-dst }} {{ appdata-dst }} {{ icon-dst }} {{ icon-symbolic-dst }} {{ icon-scalable-symbolic-dst }}

# Check that all locale .ftl files have the same keys as the English reference
i18n-check:
    #!/usr/bin/env bash
    set -euo pipefail
    ref="i18n/en/cosmic_ext_applet_mare.ftl"
    en_keys=$(grep -oP '^[a-z][-a-z0-9]*' "$ref" | sort)
    en_count=$(echo "$en_keys" | wc -l)
    echo "Reference: en ($en_count keys)"
    echo ""
    fail=0
    for dir in i18n/*/; do
        lang=$(basename "$dir")
        [ "$lang" = "en" ] && continue
        ftl="$dir/cosmic_ext_applet_mare.ftl"
        lang_keys=$(grep -oP '^[a-z][-a-z0-9]*' "$ftl" | sort)
        missing=$(comm -23 <(echo "$en_keys") <(echo "$lang_keys"))
        extra=$(comm -13 <(echo "$en_keys") <(echo "$lang_keys"))
        m=$(echo "$missing" | grep -c . || true)
        e=$(echo "$extra"   | grep -c . || true)
        if [ "$m" -gt 0 ] || [ "$e" -gt 0 ]; then
            echo "$lang: missing=$m extra=$e"
            [ "$m" -gt 0 ] && echo "  missing: $missing" | tr '\n' ' ' && echo
            [ "$e" -gt 0 ] && echo "  extra:   $extra"   | tr '\n' ' ' && echo
            fail=1
        fi
    done
    if [ "$fail" -eq 0 ]; then
        echo "All locales up to date ✓"
    else
        echo ""
        echo "Some locales are out of sync ✗"
        exit 1
    fi

# Vendor dependencies locally
vendor:
    mkdir -p .cargo
    cargo vendor --sync Cargo.toml | head -n -1 > .cargo/config.toml
    echo 'directory = "vendor"' >> .cargo/config.toml
    echo >> .cargo/config.toml
    rm -rf .cargo vendor

# Extracts vendored dependencies
vendor-extract:
    rm -rf vendor
    tar pxf vendor.tar

# Analyze binary size by crate and function using cargo-bloat
bloat-check:
    #!/usr/bin/env bash
    set -euo pipefail
    if ! command -v cargo-bloat >/dev/null 2>&1; then
        echo "Error: cargo-bloat not found. Install with: cargo install cargo-bloat"
        exit 1
    fi
    echo ""
    echo "Building with release-bloat profile (preserves symbols)"
    cargo build --profile release-bloat
    echo ""
    echo "Binary Size Overview"
    echo "Analysis binary size (with symbols):"
    ls -lh {{ bloat-target }} | awk '{print "  " $5}'
    echo "Stripped size (production equivalent):"
    TEMP_STRIPPED=$(mktemp)
    cp {{ bloat-target }} "$TEMP_STRIPPED"
    strip "$TEMP_STRIPPED"
    ls -lh "$TEMP_STRIPPED" | awk '{print "  " $5}'
    rm "$TEMP_STRIPPED"
    echo ""
    echo "Section breakdown:"
    size {{ bloat-target }}
    echo ""
    echo "Top 30 Crates by Size"
    cargo bloat --profile release-bloat --crates -n 30
    echo ""
    echo "Top 20 Functions by Size"
    cargo bloat --profile release-bloat -n 20
    echo ""
    echo "Tip: Run 'just build-release' to create production binary with symbols stripped"

# For the standalone window: just bloat-shares --no-default-features --features wgpu
# The code by what it is for, as the guide's table of what the program weighs
bloat-shares *args:
    cargo bloat --profile release-bloat {{ args }} --crates -n 0 --message-format json | python3 tools/bloat-shares/shares.py

# Code statistics via tokei
stats:
    #!/usr/bin/env bash
    set -euo pipefail
    if ! command -v tokei >/dev/null 2>&1; then
        echo "Error: tokei not found. Install with: cargo install tokei"
        exit 1
    fi
    tokei .

# Fuzz-test parsing targets (requires nightly: rustup toolchain install nightly)
# Usage: just fuzz              — run all targets for 60s each
#        just fuzz dash_parse   — run a single target

# just fuzz dash_parse 0 — run until interrupted (Ctrl-C)
fuzz target="" duration="60":
    #!/usr/bin/env bash
    set -euo pipefail
    if ! command -v cargo-fuzz >/dev/null 2>&1; then
        echo "Error: cargo-fuzz not found. Install with: cargo install cargo-fuzz"
        exit 1
    fi
    if [ -n "{{ target }}" ]; then
        echo "═══ Fuzzing: {{ target }} ═══"
        if [ "{{ duration }}" = "0" ]; then
            cargo +nightly fuzz run "fuzz_{{ target }}"
        else
            cargo +nightly fuzz run "fuzz_{{ target }}" -- -max_total_time="{{ duration }}"
        fi
    else
        for t in $(cargo +nightly fuzz list 2>/dev/null); do
            echo ""
            echo "═══ Fuzzing: ${t} ({{ duration }}s) ═══"
            cargo +nightly fuzz run "$t" -- -max_total_time="{{ duration }}"
        done
        echo ""
        echo "All fuzz targets passed ✓"
    fi

# Update Nostr mirrors from origin/main and tags (requires nak, a signer in NOSTR_SECRET_KEY, and local nip34.json)
mirror-nostr:
    #!/usr/bin/env bash
    set -euo pipefail
    if [[ -z "${NOSTR_SECRET_KEY:-}" ]]; then
        echo 'Missing signer: set NOSTR_SECRET_KEY to anything nak accepts as --sec.' >&2
        exit 1
    fi
    if ! command -v nak >/dev/null 2>&1; then
        echo 'Missing nak; install the Nostr CLI before mirroring.' >&2
        exit 1
    fi
    if [[ ! -f nip34.json ]]; then
        echo 'Missing local nip34.json; configure this checkout with nak git init first.' >&2
        exit 1
    fi
    git fetch origin --tags
    nak git push --tags --no-announcement origin/main:main

# Bump cargo version, create git commit, and create tag (usage: just tag v0.1.0 "Ocean Breeze")
tag version name="":
    #!/usr/bin/env bash
    set -euo pipefail
    cargo_version="{{ trim_start_match(version, "v") }}"
    tag="v${cargo_version}"
    # Every tracked manifest, from git rather than a filesystem search, which
    # would also reach untracked copies (e.g. Delta worktrees under .delta/).
    mapfile -t manifests < <(git ls-files ':(glob)**/Cargo.toml')
    # Only the [package] version: the first `version` line could belong to a
    # dependency table.
    for manifest in "${manifests[@]}"; do
        sed -i "/^\[package\]/,/^\[/s/^version = \".*\"/version = \"${cargo_version}\"/" "$manifest"
    done
    for manifest in "${manifests[@]}"; do
        if ! sed -n '/^\[package\]/,/^\[/p' "$manifest" | grep -qx "version = \"${cargo_version}\""; then
            echo "error: ${manifest} has no [package] version ${cargo_version}" >&2
            exit 1
        fi
    done
    # Each workspace has its own lockfile; fuzz/ is a separate workspace.
    mapfile -t lockfiles < <(git ls-files ':(glob)**/Cargo.lock')
    for lockfile in "${lockfiles[@]}"; do
        cargo update --workspace --manifest-path "$(dirname "$lockfile")/Cargo.toml"
    done
    cargo check
    cargo clean
    git add "${manifests[@]}" "${lockfiles[@]}"
    git commit -m "release: ${tag}"
    git tag -a "${tag}" -m '{{ name }}'

# Cut a release: bump version, tag, and push (usage: just release v0.1.7 "Ocean Breeze")
release version name="":
    #!/usr/bin/env bash
    set -euo pipefail
    tag="v{{ trim_start_match(version, "v") }}"
    if [ -n "{{ name }}" ]; then
        echo "🌊 Release: ${tag} — {{ name }}"
    else
        echo "🌊 Release: ${tag}"
    fi
    echo ""
    read -rp "Proceed? [y/N] " confirm
    [[ "$confirm" =~ ^[Yy]$ ]] || { echo "Aborted."; exit 1; }
    just tag "{{ version }}" '{{ name }}'
    git push origin main
    git push origin "${tag}"
    # The branch the release's pull request to
    # https://github.com/pop-os/cosmic-flatpak is opened from
    # (packaging/flatpak). The release is out by now, whatever comes of
    # this.
    just flatpak-branch "${tag}" || {
        echo "The release is pushed. Its branch for cosmic-flatpak was not: just flatpak-branch ${tag}" >&2
        exit 1
    }
