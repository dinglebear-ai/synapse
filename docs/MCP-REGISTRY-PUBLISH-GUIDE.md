---
title: "MCP Registry Publishing Guide"
created: 2026-05-22
updated: 2026-07-30
---

---
title: "MCP Registry Publishing Guide"
doc_type: "guide"
status: "active"
owner: "synapse"
audience:
  - "contributors"
  - "agents"
scope: "service"
source_of_truth: false
upstream_refs:
  - "server.json"
last_reviewed: "2026-06-13"
---

# MCP Registry Publishing Guide

Synapse publishes its checked-in `server.json` to the
[official MCP Registry](https://modelcontextprotocol.io/registry/quickstart).
The manifest uses the `ai.dinglebear/synapse` namespace and the npm launcher
`@dinglebear/synapse`. The launcher downloads a checksummed release binary.

## Automated publication

1. Merge the versioned release PR after all checks pass.
2. Release Please creates an immutable tag and draft GitHub Release.
3. The release workflow builds Linux x86_64 and Apple Silicon macOS arm64
   artifacts, verifies their checksums and promotes the complete draft.
4. The npm workflow publishes the exact version and smoke-tests the launcher.
5. Only then does the release workflow call the pinned reusable MCP Registry
   publisher with the exact tag commit and expected version. It uses the existing
   DNS publication credential scoped to the registry publication environment.

The Docker image release is built from the same tag, but it is not the npm
package declared in the Registry manifest. Registry publication does not
modify the checked-in manifest or substitute a different tag.

## Retry Registry publication

If only Registry publication fails after the release and npm gates succeed,
use the `MCP Registry` workflow's manual dispatch with the verified release
commit as `ref` and its exact release tag as `expected-version`. Do not retry
against mutable `main`.

Confirm the GitHub Release and npm package version agree, and that the Registry
workflow published the same checked-in manifest. A successful GitHub Release or
npm publication alone is not evidence that MCP Registry publication succeeded.
