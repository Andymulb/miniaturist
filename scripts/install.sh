#!/bin/sh
# Installs Miniaturist or updates it, for the person who runs this. It needs no administrator.
#
# It writes one program, ~/.local/bin/miniaturist, and one line in ~/.zshrc, so that Terminal finds it.
# "miniaturist uninstall" removes both. scripts/release.sh fills in version and sha256.
set -eu

releases=https://github.com/Andymulb/miniaturist/releases
version=VERSION
sha256=SHA256
# Another place for the download, for a trial before anything is published.
from=${MINIATURIST_FROM:-$releases/download/v$version}

stop() {
    echo "$1" >&2
    exit 1
}

# In a function, so that nothing happens if this script arrives only in part.
install() {
    [ "$(/usr/sbin/sysctl -n hw.optional.arm64 2>/dev/null)" = 1 ] || stop "Miniaturist needs a Mac with an Apple chip."
    [ "$(sw_vers -productVersion | cut -d . -f 1)" -ge 14 ] || stop "Miniaturist needs macOS 14 or newer."

    # Beside the old program, so that the new one takes its place in one step, even if the disk is full.
    folder=$HOME/.local/bin
    mkdir -p "$folder" && new=$(mktemp -d "$folder/.miniaturist.XXXXXX") ||
        stop "Nothing can be written to $folder. Nothing was changed."
    trap 'rm -rf "$new"' EXIT
    trap 'exit 1' HUP INT TERM
    echo "Loading Miniaturist $version ..."
    curl -fL --progress-bar -o "$new/archive" "$from/miniaturist-mac.tar.xz" ||
        stop "The download failed. Nothing was changed."
    echo "$sha256  $new/archive" | shasum -a 256 -c - >/dev/null 2>&1 ||
        stop "The download is damaged. Nothing was changed."
    tar -xf "$new/archive" -C "$new" miniaturist || stop "The program can't be unpacked. Nothing was changed."
    "$new/miniaturist" --version >/dev/null || stop "This Mac doesn't start the program. Nothing was changed."

    # Moved, never copied onto the old file: macOS kills a running program whose file is overwritten.
    mv -f "$new/miniaturist" "$folder/miniaturist"
    echo "Miniaturist $version is in $folder."
    find_it

    # Opens the app, unless another program runs this script.
    if [ -t 1 ]; then "$folder/miniaturist" </dev/null; fi
}

# Makes sure that Terminal finds the program, or says how.
find_it() {
    case :$PATH: in *":$folder:"*) return ;; esac
    line='export PATH="$HOME/.local/bin:$PATH" # for Miniaturist'
    profile=${ZDOTDIR:-$HOME}/.zshrc
    case ${SHELL:-} in
    */zsh)
        if grep -qsF "$line" "$profile" || printf '\n%s\n' "$line" 2>/dev/null >>"$profile"; then
            echo "From the next Terminal window on, the command \"miniaturist\" opens it."
            return
        fi
        ;;
    */bash) profile=$HOME/.bash_profile ;;
    */fish) line="fish_add_path ~/.local/bin" profile=$HOME/.config/fish/config.fish ;;
    *) profile="the settings of your shell" ;;
    esac
    echo "Add this line to $profile, and the command \"miniaturist\" opens it:"
    echo "  $line"
}

install
