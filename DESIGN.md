---
name: Synapse
description: "Synapse's small web page, its tool icons and its wording."
---

# Design System: Synapse

## Overview

Synapse is used mostly from a chat, so its words matter more than its page. The page is small and calm: is it well, try one thing, and how to call it.

The look is [Aurora](https://github.com/dinglebear-ai/aurora), which all Dinglebear projects share. This file says only what is special here. If the two disagree, Aurora is right.

| For | Read |
| --- | --- |
| The rules of the design | [Aurora's design guide](https://github.com/dinglebear-ai/aurora/blob/main/DESIGN.md) |
| Every color and its job | [Aurora's color list](https://github.com/dinglebear-ai/aurora/blob/main/design/colors.json) |
| Logos, tool icons, banners | [Logos and icons](https://github.com/dinglebear-ai/aurora/blob/main/docs/logos-and-icons.md) |
| How to write | [How we write](https://github.com/dinglebear-ai/aurora/blob/main/docs/writing.md) |

## Where it stands today

The page uses Aurora's names, but older values. `apps/web/components/aurora.css` and a second list in `apps/web/app/globals.css` have darker blue-green surfaces, a blue main button, and the fonts Inter and JetBrains Mono. Aurora has since moved to navy surfaces, a pink main button, IBM Plex Sans and Geist Mono. The page is fixed to the dark theme.

To bring it up to date, install Aurora's new colors and parts together, and remove the second list from `globals.css`, in a change of its own. `apps/web/CLAUDE.md` still describes the older look, so update it then too.

Until that change is made, a small fix keeps to what is on the screen. Don't restyle half a page in passing, and don't type a new color by hand.

## Colors

The logo has 4 colors of its own: navy `#0f2a3d`, white `#eaf6fc`, blue `#29b6f6` and pink `#f9a8c4`. They stay the same in every theme and are for the logo only.

Use the `--aurora-*` names and never a value. The names stay when the values change.

## Typography

Use Aurora's font names. Code type is for commands, addresses and container names, and not for sentences.

## Layout

One bar at the top with the 3 pages. Each page starts with a title and one sentence, then shows one thing. It has to work in a narrow window.

## Components

- **Logo.** It shows a signal jumping between two machines. `assets/brand/icon.svg` is the source, and `assets/README.md` lists every size.
- **Parts.** They come from Aurora and are in `apps/web/components/ui/`. Install one before you make one.
- **State.** A word with an icon or a dot, and the time it was read.
- **Result of a tool.** The answer as it came, in code type, with a sentence above it that says whether it worked.
- **Tool icons.** One [Lucide](https://lucide.dev) icon per kind of tool, in `assets/icons/`. `src/mcp/icons.rs` picks one. AI apps load them from `main`, so don't rename or delete one that a release still uses.
- **Tool names and descriptions.** The first sentence says what the tool does for the person, and a tool that changes something says so.
- **Banner and GitHub preview.** `assets/brand/banner.png` and `.github/social-preview.png`. The second one is uploaded by hand in the repository settings.

## Words

Write for someone who has never run a server. If a friend would ask "what's that?", pick another word.

- Say what happened, then what to do about it.
- Sentence case for headings. Numerals for counts. No exclamation marks, no emoji and no slogans.
- Don't use operator, upstream, endpoint, credential, capability, expose, provision, invalid or execute. Say admin or you, server or the name of the service, address, key or password, what it can do, offer, set up, not right, and run.
- Keep a technical word where it is a real name, such as a command, a setting or a file, and show it in code type.

## Do's and Don'ts

- Do look at all 3 pages after a change, also without a connection.
- Do use the same words on the page, in the tools and in the command line.
- Don't mix parts of the new Aurora with the old values on one page.
- Don't show a color without a word or an icon that says the same.
- Don't add a number, a quote or a made-up result that looks real.
