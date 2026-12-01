#!/bin/sh
set -eu

PACKAGE="@pedromondek/better-claude-code-telegram"
REPOSITORY="pedromondek/better-claude-code-telegram"
REGISTRY="${BCCT_INSTALL_REGISTRY:-https://registry.npmjs.org}"
RELEASES="${BCCT_INSTALL_RELEASES:-https://github.com/$REPOSITORY/releases/download}"

language="${LC_ALL:-${LC_MESSAGES:-${LANG:-}}}"

fail() {
  printf '✗ %s\n' "$1" >&2
  exit 1
}

say_no_binary() {
  case "$language" in
    pt_BR* | pt-BR* | pt_br* | pt-br*) fail "O bcct não tem binário para $1. No Windows, rode o install.ps1 no PowerShell." ;;
    *) fail "bcct has no binary for $1. On Windows, run install.ps1 in PowerShell." ;;
  esac
}

say_no_tag() {
  case "$language" in
    pt_BR* | pt-BR* | pt_br* | pt-br*) fail "O npm não tem a tag $1 de $PACKAGE." ;;
    *) fail "npm has no $1 tag for $PACKAGE." ;;
  esac
}

say_download_failed() {
  case "$language" in
    pt_BR* | pt-BR* | pt_br* | pt-br*) fail "Não foi possível baixar $1." ;;
    *) fail "Could not download $1." ;;
  esac
}

say_no_hash() {
  case "$language" in
    pt_BR* | pt-BR* | pt_br* | pt-br*) fail "O checksums.txt da v$1 não tem o hash de $2." ;;
    *) fail "The checksums.txt of v$1 has no hash for $2." ;;
  esac
}

say_mismatch() {
  case "$language" in
    pt_BR* | pt-BR* | pt_br* | pt-br*) fail "$1 não bate com o hash do checksums.txt (esperado $2, veio $3); nada foi instalado." ;;
    *) fail "$1 does not match the hash in checksums.txt (expected $2, got $3); nothing was installed." ;;
  esac
}

platform() {
  system="$(uname -s)"
  machine="$(uname -m)"

  case "$system" in
    Linux) os=linux ;;
    Darwin) os=darwin ;;
    *) say_no_binary "$system $machine" ;;
  esac

  case "$machine" in
    x86_64 | amd64) arch=x64 ;;
    aarch64 | arm64) arch=arm64 ;;
    *) say_no_binary "$system $machine" ;;
  esac

  printf '%s-%s' "$os" "$arch"
}

download() {
  curl -fsSL "$1" -o "$2" 2>/dev/null || say_download_failed "$1"
}

version_of() {
  case "$1" in
    [0-9]*.[0-9]*.[0-9]*)
      printf '%s' "$1"
      return
      ;;
  esac

  tags_url="$REGISTRY/-/package/$PACKAGE/dist-tags"
  tags="$(curl -fsSL "$tags_url" 2>/dev/null)" || say_download_failed "$tags_url"
  version="$(printf '%s' "$tags" | sed -n "s/.*\"$1\":\"\([^\"]*\)\".*/\1/p")"

  [ -n "$version" ] || say_no_tag "$1"
  printf '%s' "$version"
}

sha256_of() {
  if command -v sha256sum >/dev/null 2>&1; then
    sha256sum "$1" | cut -d ' ' -f 1
  else
    shasum -a 256 "$1" | cut -d ' ' -f 1
  fi
}

main() {
  asset="bcct-$(platform)"
  version="$(version_of "${1:-latest}")"
  folder="$(mktemp -d)"
  trap 'rm -rf "$folder"' EXIT
  trap 'exit 129' HUP
  trap 'exit 130' INT
  trap 'exit 143' TERM

  download "$RELEASES/v$version/checksums.txt" "$folder/checksums.txt"
  expected="$(awk -v version="$version" -v asset="$asset" '$1 == version && $2 == asset { print $3 }' "$folder/checksums.txt")"
  [ -n "$expected" ] || say_no_hash "$version" "$asset"

  download "$RELEASES/v$version/$asset" "$folder/bcct"
  actual="$(sha256_of "$folder/bcct")"
  [ "$actual" = "$expected" ] || say_mismatch "$asset" "$expected" "$actual"

  chmod +x "$folder/bcct"
  "$folder/bcct" self-install "$folder/bcct" --sha256 "$expected" --from release

  if (: </dev/tty) 2>/dev/null; then
    "$folder/bcct" setup </dev/tty
  else
    "$folder/bcct" setup
  fi
}

main "$@"
