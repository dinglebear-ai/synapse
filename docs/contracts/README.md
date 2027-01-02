# JSON contracts

`scaffold-intent.schema.json` describes a plan for a new MCP server, as JSON. It is shared by all
Dinglebear servers. Synapse itself doesn't make such plans. The plan is only a plan: it gives
nobody permission to change files.

Two plans as examples:

- `examples/scaffold-intent-upstream-client.json`
- `examples/scaffold-intent-application-platform.json`

The [notes on how it was designed](../specs/scaffold-intent-handoff.md) say more.

Check the schema and the examples with:

```bash
just scaffold-contract-check
```
