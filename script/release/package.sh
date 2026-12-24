#!/usr/bin/env bash
# Make the files of a release from the programs in `programs/`, one folder for each target, and put
# them in `release/`: an archive for each target, and SHA256SUMS.
#
#     package.sh VERSION
#
# It runs on Linux, and compiles nothing but `cargo xtask`.
set -euo pipefail

version=$1
cd "$(dirname "$0")/../.."
rm -rf release target/package
mkdir -p release target/package

licenses="$(mktemp)"
cargo xtask licenses >"$licenses"

for target in {aarch64,x86_64}-{apple-darwin,pc-windows-msvc,unknown-linux-musl}; do
  name="soundscape-$version-$target"
  folder="target/package/$name"
  program=soundscape
  [[ $target != *windows* ]] || program=soundscape.exe

  mkdir "$folder"
  # The artifact storage of GitHub keeps no mode.
  install -m 755 "programs/$target/$program" "$folder/$program"
  install -m 644 script/release/README.md LICENSE-APACHE LICENSE-MIT "$folder"
  install -m 644 "$licenses" "$folder/licenses.txt"
  # The parts of the standard library that have authors of their own.
  install -m 644 "$(rustc --print sysroot)/share/doc/rust/COPYRIGHT-library.html" \
    "$folder/licenses-rust.html"

  if [[ $target == *windows* ]]; then
    (cd target/package && zip --quiet --recurse-paths -X "../../release/$name.zip" "$name")
  else
    tar --create --gzip --file "release/$name.tar.gz" --owner=0 --group=0 \
      --directory target/package "$name"
  fi
done

(cd release && sha256sum -- * >SHA256SUMS && cat SHA256SUMS)
