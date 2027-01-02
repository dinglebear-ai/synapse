---
title: "Sign-in with Google"
created: 2026-05-22
updated: 2027-01-02
---

# Sign-in with Google

With this, people sign in to Synapse with their Google account instead of sharing one
password. They can also get permission to change things, which the password never gives. If
only you use Synapse, on one computer, you don't need it: use `synapse mcp`.

## Set it up

1. Give Synapse an `https://` address through a reverse proxy, such as
   `https://synapse.example.com`.
2. Create an OAuth client at Google, of the type "Web application". Register exactly the
   return address that Synapse uses: your address followed by `/auth/google/callback`.
3. Set these as environment variables or in `~/.synapse/.env`:

   ```bash
   SYNAPSE_MCP_HOST=0.0.0.0
   SYNAPSE_MCP_AUTH_MODE=oauth
   SYNAPSE_MCP_PUBLIC_URL=https://synapse.example.com
   SYNAPSE_MCP_GOOGLE_CLIENT_ID=...
   SYNAPSE_MCP_GOOGLE_CLIENT_SECRET=...
   SYNAPSE_MCP_AUTH_ADMIN_EMAIL=admin@example.com
   SYNAPSE_MCP_TOKEN_ENCRYPTION_KEY=...
   ```

   Make the last one with `openssl rand -hex 32`. Store it with your secrets and don't
   change it later.
4. If you don't use Docker, also say where sign-ins are kept. The default is the folder
   `/data`, which most computers don't have:

   ```bash
   SYNAPSE_MCP_AUTH_SQLITE_PATH=/home/you/.synapse/auth.db
   SYNAPSE_MCP_AUTH_KEY_PATH=/home/you/.synapse/auth-jwt.pem
   ```

   Keep both files when you update, or everyone has to sign in again.
5. Start `synapse serve` and connect a test app before you rely on it.

With `SYNAPSE_MCP_HOST=127.0.0.1` there is no sign-in, and everyone who reaches Synapse gets
in. So keep `0.0.0.0` when a proxy stands in front of it, and use a firewall or a Docker
network to make sure that people only come in through the proxy.

## Who gets in

- The Google account in `SYNAPSE_MCP_AUTH_ADMIN_EMAIL` may sign in.
- The password in `SYNAPSE_MCP_TOKEN` stops working once sign-in is on. To use both, set
  `SYNAPSE_MCP_AUTH_DISABLE_STATIC_TOKEN_WITH_OAUTH=false`. The password still only lets apps
  look.
- Looking needs the permission `synapse:read`. Changes need `synapse:write`, which your app
  asks for when you sign in.

## Only use a password

Without sign-in, set a password:

```bash
SYNAPSE_MCP_TOKEN=...
```

Make a long random one with `openssl rand -hex 32`. Apps send it in the header
`Authorization: Bearer <token>`. They can look at everything, but change nothing.

If a proxy or [Labby](https://github.com/dinglebear-ai/labby) already checks who gets in, you
can leave the password empty and set `SYNAPSE_NOAUTH=true`. Everyone who reaches Synapse can
then do everything, so make sure that only that proxy can reach it.

## Only one copy

Run one Synapse at an address when you use sign-in. The list of sign-ins and the key that
signs them are files on that computer. Two copies would not know each other's sign-ins.

## Addresses

Apps find the sign-in pages by themselves. Synapse describes them at the standard addresses,
and also under `/mcp`:

```text
/mcp/.well-known/oauth-authorization-server
/mcp/.well-known/openid-configuration
/mcp/.well-known/oauth-protected-resource
```

The address your app connects to is your public address followed by `/mcp`. The sign-in itself
comes from the `labby-auth` library, at a fixed version.
