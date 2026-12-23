#!/bin/sh

set -eu

error() {
  printf 'error: %s\n' "$*" >&2
  exit 1
}

need() {
  command -v "$1" >/dev/null 2>&1 || error "required command not found: $1"
}

need curl
need mktemp
need tar
need uname

if command -v sha256sum >/dev/null 2>&1; then
  checksum_command=sha256sum
elif command -v shasum >/dev/null 2>&1; then
  checksum_command=shasum
else
  error 'SHA-256 verification requires sha256sum or shasum'
fi

case "$(uname -s)" in
  Darwin) os=apple-darwin ;;
  Linux) os=unknown-linux-gnu ;;
  *) error "unsupported operating system: $(uname -s). Use the PowerShell installer on Windows." ;;
esac

case "$(uname -m)" in
  x86_64|amd64) architecture=x86_64 ;;
  arm64|aarch64) architecture=aarch64 ;;
  *) error "unsupported CPU architecture: $(uname -m)" ;;
esac

target="${architecture}-${os}"
archive_name="ferriscope-${target}.tar.gz"
release_base=${FERRISCOPE_RELEASE_BASE_URL:-}

if [ -z "$release_base" ]; then
  if [ -n "${FERRISCOPE_VERSION:-}" ]; then
    version=$FERRISCOPE_VERSION
    case "$version" in
      ''|*[!A-Za-z0-9._-]*) error 'FERRISCOPE_VERSION contains unsupported characters' ;;
    esac
    case "$version" in
      v*) tag=$version ;;
      *) tag="v${version}" ;;
    esac
    release_base="https://github.com/ferriscopedev/cli/releases/download/${tag}"
  else
    release_base='https://github.com/ferriscopedev/cli/releases/latest/download'
  fi
else
  release_base=${release_base%/}
fi

case "$release_base" in
  https://*) ;;
  http://*)
    authority=${release_base#http://}
    authority=${authority%%/*}
    host=${authority%%:*}
    port=${authority#*:}
    case "$host" in
      127.0.0.1|localhost) ;;
      *) error 'release downloads must use HTTPS (HTTP is allowed only for local testing)' ;;
    esac
    if [ "$authority" != "$host" ]; then
      case "$port" in
        ''|*[!0-9]*) error 'local release URL has an invalid port' ;;
      esac
    fi
    ;;
  *) error 'release downloads must use HTTPS (HTTP is allowed only for local testing)' ;;
esac

install_dir=${FERRISCOPE_INSTALL_DIR:-"${HOME:?HOME is not set}/.local/bin"}
tmp_dir=$(mktemp -d "${TMPDIR:-/tmp}/ferriscope-install.XXXXXX")
staging=

cleanup() {
  rm -rf "$tmp_dir"
  if [ -n "$staging" ]; then
    rm -f "$staging"
  fi
}
trap cleanup EXIT HUP INT TERM

case "$release_base" in
  http://*)
    download() {
      curl -fsSL --retry 3 --proto '=http,https' --proto-redir '=http,https' "$1" -o "$2"
    }
    ;;
  *)
    download() {
      curl -fsSL --retry 3 --tlsv1.2 --proto '=https' --proto-redir '=https' "$1" -o "$2"
    }
    ;;
esac

archive="${tmp_dir}/${archive_name}"
checksums="${tmp_dir}/SHA256SUMS"
printf 'Downloading Ferriscope CLI for %s...\n' "$target"
download "${release_base}/SHA256SUMS" "$checksums" || error 'could not download SHA256SUMS from the release'
download "${release_base}/${archive_name}" "$archive" || error "could not download ${archive_name} from the release"

expected=
cr=$(printf '\r')
while read -r hash name; do
  name=${name%"$cr"}
  if [ "$name" = "$archive_name" ] || [ "$name" = "*${archive_name}" ]; then
    expected=$hash
    break
  fi
done < "$checksums"

case "$expected" in
  ''|*[!0-9A-Fa-f]*) error "SHA256SUMS has no valid entry for ${archive_name}" ;;
esac
if [ "${#expected}" -ne 64 ]; then
  error "SHA256SUMS has no valid entry for ${archive_name}"
fi

if [ "$checksum_command" = sha256sum ]; then
  actual=$(sha256sum "$archive")
else
  actual=$(shasum -a 256 "$archive")
fi
actual=${actual%%[[:space:]]*}
expected=$(printf '%s' "$expected" | tr 'A-F' 'a-f')
[ "$actual" = "$expected" ] || error 'archive checksum mismatch; the download may be corrupt or tampered with'

mkdir "${tmp_dir}/extract"
tar -xzf "$archive" -C "${tmp_dir}/extract" || error 'could not extract the release archive'
extracted="${tmp_dir}/extract/ferriscope"
[ -f "$extracted" ] || error 'the release archive does not contain ferriscope'
chmod 0755 "$extracted"
"$extracted" version >/dev/null 2>&1 || error 'the downloaded binary could not run on this system'

mkdir -p "$install_dir"
staging=$(mktemp "${install_dir}/.ferriscope.XXXXXX")
cp "$extracted" "$staging"
chmod 0755 "$staging"
mv -f "$staging" "${install_dir}/ferriscope"
staging=

printf 'Installed Ferriscope CLI: '
"${install_dir}/ferriscope" version
case ":${PATH}:" in
  *":${install_dir}:"*) ;;
  *)
    printf '\nAdd Ferriscope to your current shell with:\n  export PATH="%s:$PATH"\n' "$install_dir"
    printf 'Add that line to your shell startup file to make it permanent.\n'
    ;;
esac
