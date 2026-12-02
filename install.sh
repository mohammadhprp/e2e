#!/bin/sh
set -eu

usage() {
    cat <<'EOF'
Install e2e from GitHub Releases.

Usage:
  curl -fsSL https://raw.githubusercontent.com/mohammadhprp/e2e/main/install.sh | sh
  sh install.sh [--dir <directory>] [release-tag]

Options:
  --dir <directory>  Install directory (default: $HOME/.local/bin)
  -h, --help         Show this help

Environment:
  E2E_VERSION       Release tag to install (default: latest)
  E2E_INSTALL_DIR   Install directory (alternative to --dir)
EOF
}

install_e2e() {
    releases=https://github.com/mohammadhprp/e2e/releases
    bin_dir=${E2E_INSTALL_DIR:-}
    tag=

    while [ "$#" -gt 0 ]; do
        case "$1" in
            --dir)
                if [ "$#" -lt 2 ] || [ -z "$2" ]; then
                    printf '%s\n' '--dir requires a directory.' >&2
                    exit 2
                fi
                bin_dir=$2
                shift
                ;;
            --dir=?*) bin_dir=${1#--dir=} ;;
            --dir=) printf '%s\n' '--dir requires a directory.' >&2; exit 2 ;;
            -h|--help) usage; exit 0 ;;
            -*)
                printf 'Unknown option: %s\n' "$1" >&2
                usage >&2
                exit 2
                ;;
            *)
                if [ -n "$tag" ]; then
                    printf 'Unexpected argument: %s\n' "$1" >&2
                    exit 2
                fi
                tag=$1
                ;;
        esac
        shift
    done
    bin_dir=${bin_dir:-"${HOME:?Set HOME or pass --dir}/.local/bin"}
    case "$bin_dir" in
        /*) ;;
        *) bin_dir=$PWD/$bin_dir ;;
    esac

    case "$(uname -s)/$(uname -m)" in
        Darwin/arm64) asset=e2e-macos-arm64 ;;
        Darwin/x86_64|Darwin/amd64) asset=e2e-macos-x86_64 ;;
        Linux/aarch64|Linux/arm64) asset=e2e-linux-arm64 ;;
        Linux/x86_64|Linux/amd64) asset=e2e-linux-x86_64 ;;
        *) printf 'Unsupported platform: %s\n' "$(uname -sm)" >&2; exit 1 ;;
    esac

    tag=${tag:-${E2E_VERSION:-}}
    if [ -z "$tag" ]; then
        release_url=$(curl -fsSLI -o /dev/null -w '%{url_effective}' "$releases/latest")
        case "$release_url" in
            "$releases/tag/"?*) tag=${release_url#"$releases/tag/"} ;;
            *) printf 'Could not resolve the latest e2e release.\n' >&2; exit 1 ;;
        esac
    else
        case "$tag" in
            .|..|*[!a-zA-Z0-9._+-]*)
                printf 'Invalid release tag: %s\n' "$tag" >&2
                exit 1
                ;;
        esac
    fi
    download="$releases/download/$tag"

    mkdir -p "$bin_dir"
    if [ -d "$bin_dir/e2e" ]; then
        printf 'Install destination is a directory: %s/e2e\n' "$bin_dir" >&2
        exit 1
    fi
    tmp=$(mktemp -d "$bin_dir/.e2e.XXXXXXXX")
    trap 'rm -rf "$tmp"' EXIT
    trap 'exit 1' HUP INT TERM

    printf 'Downloading %s (%s)...\n' "$asset" "$tag"
    curl -fsSL "$download/$asset" -o "$tmp/$asset"
    curl -fsSL "$download/$asset.sha256" -o "$tmp/$asset.sha256"

    expected=$(cat "$tmp/$asset.sha256")
    if command -v sha256sum >/dev/null 2>&1; then
        actual=$(sha256sum < "$tmp/$asset")
    else
        actual=$(shasum -a 256 < "$tmp/$asset")
    fi
    if [ "${actual%% *}" != "$expected" ]; then
        printf 'SHA-256 verification failed for %s (%s).\n' "$asset" "$tag" >&2
        exit 1
    fi

    printf 'Checksum verified.\n'
    chmod 755 "$tmp/$asset"
    mv -f "$tmp/$asset" "$bin_dir/e2e"
    printf 'Installed e2e %s to %s/e2e\n' "$tag" "$bin_dir"
    case ":$PATH:" in
        *":$bin_dir:"*) ;;
        *) printf 'Add %s to PATH to run e2e by name.\n' "$bin_dir" ;;
    esac
}

install_e2e "$@"
