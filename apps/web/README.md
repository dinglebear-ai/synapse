# Synapse web page

The small web page that `synapse serve` shows at `/`. [The web page](../../docs/WEB.md) says what
it can do. This README is for people who change it.

It is made with Next.js 16, React 19, TypeScript, Tailwind CSS 4 and
[Aurora](https://github.com/dinglebear-ai/aurora), the design system of all Dinglebear apps.

## Work on it

```bash
pnpm install
pnpm dev         # http://localhost:3000, and changes show at once
pnpm validate    # lint, types, tests and build: run this before a pull request
```

To try it with a real Synapse, start one with `just dev`. Then copy `.env.example` to
`.env.local` and set:

```bash
NEXT_PUBLIC_SYNAPSE_API_BASE_URL=http://localhost:40080
```

Leave that empty otherwise. In the finished program, the page and Synapse share one address.

| Command | What it does |
|---|---|
| `pnpm build` | Makes plain files in `out/`. Cargo puts them in the `synapse` program |
| `pnpm start` | Shows what is in `out/` |
| `pnpm check`, `pnpm lint` | Checks the style of the code |
| `pnpm typecheck` | Checks the types |
| `pnpm test` | Runs the tests |

## Files

| File | What is in it |
|---|---|
| `app/page.tsx` | The start page |
| `app/tools/page.tsx` | The page to run an action |
| `app/api/page.tsx` | The page with all addresses |
| `app/globals.css`, `components/aurora.css` | Colors, sizes and type |
| `components/ui/` | Parts from Aurora |
| `lib/api.ts` | All calls to Synapse |
| `lib/template.ts` | Names, addresses and the list of actions |
| `next.config.ts` | Makes the build plain files |

## Rules

- There is no server behind the page, so no server actions and no API routes.
- Call Synapse only through `lib/api.ts`.
- Use the colors from `aurora.css`, never a color code of your own. The page is always dark.
- Join class names with `cn()` from `lib/utils.ts`.
- Add a part from Aurora with `pnpm dlx shadcn@latest add @aurora/aurora-dialog`. It lands in
  `components/ui/`.

## When an action changes

The list in `lib/template.ts` must match `docs/generated/openapi.json`. A test compares them.

1. Make that file again with `just openapi`.
2. Change `ACTIONS` in `lib/template.ts`.
3. Run `pnpm validate`.
