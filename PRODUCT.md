# Product

<!-- impeccable:product-schema 1 -->
<!-- Written from the README, the code and the Aurora design system, without an interview. The principles are inferred. Correct what is wrong. -->

## Platform

web

## Users

People who run a few servers at home or for a small group, and use an AI app such as Claude or Codex. They know Docker and SSH a little. Many have never set up an MCP server.

They come to:

- Ask which containers keep restarting, or how full the disks are.
- Restart or update something on another server.
- Read logs and files without opening a terminal there.
- Look at the web page to see whether Synapse is well.

## Product Purpose

Synapse lets an AI app look after servers: Docker, Compose, SSH, logs, ZFS and files. It works when somebody can find and fix a problem on any of their servers from one chat.

## Positioning

It uses the SSH settings that a person already has, needs nothing installed on the other servers, and can't open a shell on them.

## Operating Context

- People meet it in the README on GitHub and npm, in the tool list and the answers of their AI app, in the `synapse` command, and on a small web page.
- The web page shows at `/` while `synapse serve` runs. It has 3 parts: Start, Tools and API. It is for a quick look, not for daily work.
- With sign-in through Google turned on, people also see a few small sign-in pages. They come from Labby's shared sign-in library, so their look is changed there and not here.

## Capabilities and Constraints

- Some things it does change a server. Those that can lose work ask first in the AI app, and the others happen at once.
- The web page can't ask for a confirmation, so it refuses changes that can lose work.
- Whoever can use Docker on a server can do anything there. Texts treat Synapse like a key.
- The web page is made with Next.js and becomes plain files inside the program.
- Words: server, container, project, log, disk, file, tool. `flux` and `scout` are the names of its two groups of tools.

## Brand Commitments

- The name is Synapse, and `synapse` for the command.
- The logo shows a signal jumping between two machines. Its colors are the same in every theme.
- The look and the wording follow Aurora, the design system of all Dinglebear projects.
- Plain English that someone who never ran a server understands. Whole sentences and sentence case. No emoji.

## Evidence on Hand

- `docs/WEB.md` describes the real web page, and `README.md` has real commands.
- There are no testimonials, user counts or benchmarks. Don't invent any.

## Product Principles

1. Name the server in every answer and every warning.
2. Say what can be lost before it happens.
3. Show the real state, and when it was read.
4. What the page can't do, it says, and points to what can.

## Accessibility & Inclusion

- Text has a contrast of at least 4.5:1. Icons, edges of controls and the focus ring have 3:1.
- Everything works from the keyboard, with a visible focus.
- Color never says something alone: a word or an icon says it too.
- When people ask their system for less motion, nothing moves and nothing is lost.

This is what Aurora asks for. Nobody has checked every screen here against it yet.
