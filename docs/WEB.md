---
title: "The web page"
created: 2026-05-22
updated: 2027-01-02
---

# The web page

Open `http://127.0.0.1:40080/` while `synapse serve` runs. You get a small page with 3 parts:

| Page | What you can do |
|---|---|
| Start, `/` | See whether Synapse is well, and its last calls. It looks again every 10 seconds |
| Tools, `/tools/` | Pick one of the 14 actions that work without MCP, fill in what it needs, and see the answer |
| API, `/api/` | See every address, and a `curl` example for each |

If Synapse has a password, the page asks for it. It remembers it until you reload the page, and
never saves it. With the password you can only look. Changes that can lose work are refused
here, because the page can't ask you to confirm them.

## For builders

The page is a [Next.js](https://nextjs.org/) app in `apps/web/`. `pnpm build` turns it into
plain files in `apps/web/out/`, and Cargo puts those inside the `synapse` program. So build
the page first:

```bash
just build-web     # only the page
just build-full    # the page, then Synapse for use
just web-watch     # build again at every change
```

If you forget, Synapse works, but `/` answers 404. GitHub and the Docker image build the page
by themselves.

- The feature `web` in `Cargo.toml` is on by default. Without it, Synapse has no page.
- `src/web.rs` sends the files. Addresses without a file get the start page.
- `GET /capabilities` tells the page what the password or sign-in may do.
- Never put a password in a `NEXT_PUBLIC_*` variable. Everyone who opens the page could read
  it.

[The page's own README](../apps/web/README.md) has more.
