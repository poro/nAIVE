#!/usr/bin/env bash
# Point the Homebrew formula at a published release: the source tarball's
# url/sha256 and the web-player resource's url/sha256, read from the
# release's SHA256SUMS. Commits "naive X.Y.Z" in the tap checkout and, with
# --push, pushes it. The release workflow runs this after publishing; run it
# by hand to catch the tap up with a release.
#
# Usage: scripts/update-homebrew-tap.sh X.Y.Z <tap checkout> [--push]
#   e.g. scripts/update-homebrew-tap.sh 0.1.29 ../homebrew-tap --push
# NAIVE_REPO (default poro/nAIVE) names the repository the release is in.
set -euo pipefail

if [ $# -lt 2 ] || [ $# -gt 3 ] || { [ $# -eq 3 ] && [ "$3" != "--push" ]; }; then
  echo "Usage: $0 X.Y.Z <tap checkout> [--push]" >&2
  exit 2
fi
version=$1
tap=$2
push=${3:-}
repo=${NAIVE_REPO:-poro/nAIVE}
formula="$tap/Formula/naive.rb"

if ! [[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
  echo "Version must look like 1.2.3, not '$version'" >&2
  exit 2
fi
if [ ! -f "$formula" ]; then
  echo "No formula at $formula" >&2
  exit 1
fi

base="https://github.com/${repo}/releases/download/v${version}"
source_name="nAIVE-${version}-source.tar.gz"
web_name="naive-web-player-${version}.tar.gz"

sums=$(curl -fsSL --retry 3 "${base}/SHA256SUMS") || {
  echo "Could not download ${base}/SHA256SUMS; is v${version} published?" >&2
  exit 1
}
sha_of() {
  local sha
  sha=$(awk -v name="$1" '$2 == name || $2 == "*" name { print $1 }' <<< "$sums")
  if ! [[ $sha =~ ^[0-9a-f]{64}$ ]]; then
    echo "SHA256SUMS for v${version} has no checksum for $1" >&2
    exit 1
  fi
  echo "$sha"
}
source_sha=$(sha_of "$source_name")
web_sha=$(sha_of "$web_name")

python3 - "$formula" "${base}/${source_name}" "$source_sha" "${base}/${web_name}" "$web_sha" <<'EOF'
import re
import sys

path, source_url, source_sha, web_url, web_sha = sys.argv[1:]
text = open(path, encoding="utf-8").read()


def replace(pattern, lines, what):
    global text
    text, count = re.subn(pattern, lambda m: m.group(1) + lines, text, count=1, flags=re.M)
    if count != 1:
        sys.exit(f"{path} has no {what} to update; has the formula's layout changed?")


# The formula's own url and sha256, at two-space indent before any block.
replace(
    r'^(  )url "[^"]*-source\.tar\.gz"\n  sha256 "[0-9a-f]{64}"',
    f'url "{source_url}"\n  sha256 "{source_sha}"',
    "source tarball url/sha256",
)
replace(
    r'^(  resource "web-player" do\n    )url "[^"]*"\n    sha256 "[0-9a-f]{64}"',
    f'url "{web_url}"\n    sha256 "{web_sha}"',
    'resource "web-player" url/sha256',
)
open(path, "w", encoding="utf-8").write(text)
EOF

if command -v ruby > /dev/null; then
  ruby -c "$formula" > /dev/null
fi

if git -C "$tap" diff --quiet -- Formula/naive.rb; then
  echo "The formula already points at v${version}."
  exit 0
fi
git -C "$tap" diff -- Formula/naive.rb
git -C "$tap" commit -q -m "naive ${version}" -- Formula/naive.rb
echo "Committed \"naive ${version}\" in $tap."
if [ "$push" = "--push" ]; then
  git -C "$tap" push -q origin HEAD
  echo "Pushed it."
fi
