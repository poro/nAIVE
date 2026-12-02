# naive.dev

The static site for naive.dev: plain HTML and one stylesheet, no build step.
It was rebuilt in November 2026 from the live pages and updated for 0.1.23.

To publish a change, copy the `.html` files and `css/` to the folder the
naive.dev server serves. A preview copy can be deployed to Cloudflare Pages:

```sh
wrangler pages deploy site --project-name naive-dev --branch main
```

`naive.dev/play/` is not in this folder. A Cloudflare Worker on the routes
`naive.dev/play` and `naive.dev/play/*` serves every game in `games/` running
in the browser, with one shared web player: `scripts/build-play-site.sh`
builds it from `games/`, `site/games.html` (the game cards) and
`web/play/game.html`, and `scripts/deploy-play-site.sh` deploys it
(`web/play/wrangler.jsonc`). The pages here link to it.
