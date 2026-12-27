#!/bin/sh
# Makes the two files of a release, the program and its installer. It publishes nothing.
#
#   scripts/release.sh           for a release
#   scripts/release.sh --trial   for a trial on this Mac, with changes that aren't committed
#
# It needs Rust, Node and cargo-about ("cargo install cargo-about --locked --features cli"). Try the files, then:
#
#   git tag v0.2.0 && git push origin v0.2.0
#   gh release create v0.2.0 --verify-tag --draft target/release-files/*
#
# Nobody sees it until you publish it on GitHub. Never mark it as a pre-release: the line in the README leads to the
# newest release that isn't one.
set -eu
cd "$(dirname "$0")/.."

stop() {
    echo "$1" >&2
    exit 1
}

if [ "${1:-}" != --trial ]; then
    [ -z "$(git status --porcelain)" ] || stop "Commit your changes first: the tag stands for what is in the program."
    releases=$(sed -n 's/^releases=//p' scripts/install.sh)
    line="curl -fsSL $releases/latest/download/install.sh | sh"
    grep -qF "$line" README.md || stop "README.md doesn't say yet how to install it: $line"
fi
command -v cargo-about >/dev/null || stop "cargo-about is missing: cargo install cargo-about --locked --features cli"

(cd web && npm ci && npm run build)

# Both lists get into the program, which shows them with "miniaturist licences". cargo-about stops if a licence isn't in
# about.toml.
licences=web/dist/licenses
libraries=$(grep '^## ' $licences/libraries.md)
if echo "$libraries" | grep -vE '\((MIT|ISC|0BSD|Apache-2\.0|BSD-[23]-Clause)\)$'; then
    stop "These libraries of the page may not come along: their licence isn't allowed."
fi
cargo about generate --locked --manifest-path crates/miniaturist/Cargo.toml --config about.toml \
    --output-file $licences/crates.txt about.hbs

# Otherwise the program would name the folder in which it was built.
export CARGO_ENCODED_RUSTFLAGS="--remap-path-prefix=$HOME=home"
cargo build --release --locked -p miniaturist
built=${CARGO_TARGET_DIR:-$PWD/target}
if LC_ALL=C grep -qaF -e "$HOME" -e "/$(basename "$HOME")/" "$built/release/miniaturist"; then
    stop "The program contains private paths. Look for them: strings $built/release/miniaturist | grep $(basename "$HOME")"
fi
# DINOv3 may only be used by programs that say so, and Candle is what computes it.
for part in "Built with DINOv3" candle-core; do
    "$built/release/miniaturist" licences | grep -qF "$part" || stop "The licences don't name $part."
done

# The archive keeps the time of the build: the engine tells one version from another by it.
out=$built/release-files
rm -rf "$out"
mkdir -p "$out"
tar -cJf "$out/miniaturist-mac.tar.xz" --options xz:compression-level=9 --no-mac-metadata \
    --uid 0 --gid 0 --uname "" --gname "" -C "$built/release" miniaturist
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml)
sha256=$(shasum -a 256 "$out/miniaturist-mac.tar.xz" | cut -d ' ' -f 1)
sed -e "s/^version=VERSION/version=$version/" -e "s/^sha256=SHA256/sha256=$sha256/" scripts/install.sh >"$out/install.sh"
ls -l "$out"
echo "To try it: MINIATURIST_FROM='file://$out' sh '$out/install.sh'"
