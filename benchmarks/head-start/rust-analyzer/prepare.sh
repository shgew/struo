#!/usr/bin/env bash
# Prepare pristine rust-analyzer checkouts for run.py and fetch every
# dependency outside the timer:
#   WORK/base/plain   upstream at the pinned revision (Cargo, sccache, Struo)
#   WORK/base/bazel   plus generated rules_rust BUILD files and MODULE.bazel.lock
#   WORK/base/buck2   plus reindeer-vendored crates and generated BUCK files
# Cargo's registry is filled in CARGO_HOME, Bazel's in its repository cache.
# Needs cargo/rustc 1.100.1, bazelisk, buck2 and reindeer on PATH.
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
work="${WORK:-/home/user/bench/work}"
bazel_state="${BAZEL_STATE:-/workspace/amp/bench}"
revision=271bcc0ad9d89541511fbd9288e8a613b53bafc5
source="${RA_SOURCE:-https://github.com/rust-lang/rust-analyzer}"
export USE_BAZEL_VERSION=9.3.3 BAZELISK_HOME="$bazel_state/bazelisk"

rm -rf "$work/base"
mkdir -p "$work/base"
git clone --quiet "$source" "$work/base/plain"
git -C "$work/base/plain" checkout --quiet "$revision"
(cd "$work/base/plain" && cargo fetch --locked)

metadata="$work/base/metadata.json"
(cd "$work/base/plain" && cargo metadata --locked --offline --format-version 1 \
  --filter-platform x86_64-unknown-linux-gnu) > "$metadata"

cp -a "$work/base/plain" "$work/base/bazel"
python3 "$here/bazel/generate.py" "$work/base/bazel" "$metadata"
output_base="$(mktemp -d)"
(cd "$work/base/bazel" && bazelisk --install_base="$bazel_state/bazel-install" --output_base="$output_base" \
  fetch --repository_cache="$bazel_state/bazel-repos" //:rust-analyzer &&
  bazelisk --install_base="$bazel_state/bazel-install" --output_base="$output_base" shutdown)
chmod -R u+w "$output_base" && rm -rf "$output_base"

cp -a "$work/base/plain" "$work/base/buck2"
buck="$work/base/buck2"
sed "s|@CHECKOUT@|$buck|" "$here/buck2/reindeer.toml.in" > "$buck/reindeer.toml"
mkdir -p "$buck/third-party"
cp -r "$here/buck2/fixups" "$buck/third-party/fixups"
# rust-analyzer ignores every vendor/ directory; reindeer globs vendored sources
# through .gitignore.
printf '!/third-party/vendor/\n' >> "$buck/.gitignore"
(cd "$buck" && reindeer vendor && reindeer buckify)
python3 "$here/buck2/generate.py" "$buck" "$metadata"
