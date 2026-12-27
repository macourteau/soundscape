#!/usr/bin/env bash
# Check an archive of a release on the platform it is for: it is the one that SHA256SUMS beside it
# names, nothing is missing from it, and its program runs and makes music.
#
#     check.sh VERSION TARGET NOTES
#
# NOTES is the MIDI file that `render.sh` makes with the program for another platform. The sound may
# differ between processors in its last digits, and the notes may not. The archive is unpacked into
# `unpacked/`.
set -euo pipefail

version=$1 target=$2 notes=$3
name="soundscape-$version-$target"
fail() {
  echo "check: FAIL $name: $1" >&2
  exit 1
}
digest() {
  local line
  line="$(openssl dgst -sha256 -r "$1")"
  echo "${line%% *}"
}

cd "$(dirname "$0")/../.."
rm -rf unpacked
mkdir unpacked

archive="$name.tar.gz" program="unpacked/$name/soundscape"
[[ $target != *windows* ]] || archive="$name.zip" program="$program.exe"
expected="$(sed -n "s/ [ *]$archive\$//p" release/SHA256SUMS)"
[ -n "$expected" ] || fail "it is not in SHA256SUMS"
[ "$(digest "release/$archive")" = "$expected" ] || fail "it is not the file in SHA256SUMS"

case "$archive" in
  # The shell that comes with Git for Windows has no `unzip`. The `tar` of Windows itself reads zip.
  *.zip) /c/Windows/System32/tar.exe -xf "release/$archive" -C unpacked ;;
  *) tar -xzf "release/$archive" -C unpacked ;;
esac
for file in LICENSE-APACHE LICENSE-MIT README.md licenses.txt licenses-rust.html; do
  [ -s "unpacked/$name/$file" ] || fail "$file is missing"
done

# Nothing that a clean or an old system lacks. The machines that build software have more.
case "$target" in
  *linux*)
    # A program that needs any library names the loader that finds it.
    segments="$(readelf --program-headers --wide "$program")"
    [[ $segments == *LOAD* && $segments != *INTERP* ]] || fail "it is not static"
    ;;
  *windows*)
    ! grep -qaiE 'vcruntime|msvcp' "$program" || fail "it needs the Visual C++ libraries"
    ;;
  *apple*)
    libraries="$(otool -L "$program" | tail -n +2)"
    others="$(grep -vE '^[[:space:]]+/(usr/lib|System/Library)/' <<<"$libraries" || true)"
    [ -n "$libraries" ] && [ -z "$others" ] || fail "it needs $others"
    ;;
esac

says="$("$program" --version | tr -d '\r')"
[ "$says" = "soundscape $version" ] || fail "its version is '$says'"

script/release/render.sh "$program" unpacked/render
[ "$(digest unpacked/render/notes.mid)" = "$(digest "$notes")" ] || fail "it plays other notes"
# Twenty seconds at 48000 samples per second, in stereo of 24 bits, and a header.
size="$(wc -c <unpacked/render/mix.wav)"
[ "$size" -ge 5760000 ] && [ "$size" -lt 5770000 ] || fail "the mix has $size bytes"
# Silence is nothing but zeros.
sound="$(LC_ALL=C tr -d '\0' <unpacked/render/mix.wav | wc -c)"
[ "$sound" -gt $((size / 2)) ] || fail "the mix is silent"

echo "check: $name is complete, and makes the same music as elsewhere"
