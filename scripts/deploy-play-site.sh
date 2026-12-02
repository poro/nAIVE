#!/usr/bin/env bash
# Build naive.dev/play (scripts/build-play-site.sh) and deploy it to the
# Cloudflare Worker in web/play/wrangler.jsonc, which serves /play on
# naive.dev. Needs wrangler signed in to the account that owns naive.dev.
#
# Usage: scripts/deploy-play-site.sh   (build the web player and naive first)
set -euo pipefail
cd "$(dirname "$0")/.."
scripts/build-play-site.sh
npx --yes wrangler@4 deploy --config web/play/wrangler.jsonc
