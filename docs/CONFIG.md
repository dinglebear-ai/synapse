---
title: "Synapse settings"
created: 2026-05-22
updated: 2027-01-02
---

# Synapse settings

You don't need any settings to use Synapse on your own computer. It looks in these places.
What comes later wins:

1. The defaults below.
2. `~/.synapse/config.toml`, or `/data/config.toml` in a container. Without that file,
   `config.toml` in the folder you start Synapse from.
3. `.env` in the folder you start Synapse from.
4. `~/.synapse/.env`, or `/data/.env` in a container.
5. Environment variables.

Keep passwords in the `.env` file, and the rest in either.

## The server

| Environment variable | In `config.toml` under `[mcp]` | Default |
|---|---|---|
| `SYNAPSE_MCP_HOST` | `host` | `127.0.0.1`, this computer only. `0.0.0.0` is every network |
| `SYNAPSE_MCP_PORT` | `port` | `40080` |
| `SYNAPSE_MCP_SERVER_NAME` | `server_name` | `synapse` |
| `SYNAPSE_MCP_TOKEN` | `api_token` | empty. Apps with this password can look, but not change anything |
| `SYNAPSE_MCP_ALLOWED_HOSTS` | `allowed_hosts` | empty. Names or addresses other computers use to reach Synapse. It refuses others |
| `SYNAPSE_MCP_ALLOWED_ORIGINS` | `allowed_origins` | empty. More websites that may call Synapse |
| `SYNAPSE_MCP_NO_AUTH` | `no_auth` | `false`. Turns the password check off, only on your own computer |
| `SYNAPSE_NOAUTH` | `trusted_gateway` | `false`. `true` lets everyone in if there is no password or sign-in |
| `SYNAPSE_MCP_ALLOW_DESTRUCTIVE` | `allow_destructive` | `false`. `true` skips the questions before a change. Synapse won't start with it on a network |
| `SYNAPSE_MCP_YOLO` | none | Another name for the setting above. Don't give the two different values |
| `SYNAPSE_MCP_MAX_CONCURRENCY` | `max_concurrency` | `50`. How many calls may run at once. More get the error 429. `0` is no limit |
| `SYNAPSE_HOME` | none | `~/.synapse`. Another settings folder |
| `RUST_LOG` | none | `info` for the server, `warn` otherwise |
| `LOG_FORMAT` | none | empty. `json` writes the log in the terminal as JSON |
| `NO_COLOR`, `FORCE_COLOR` | none | empty. `1` turns colors off, or always on |

Separate several hosts or websites with commas. On a network, Synapse only starts with a
password, with sign-in, or with `SYNAPSE_NOAUTH=true`.
[Who can use it](../README.md#who-can-use-it) explains who gets in with which settings.

The log goes to the terminal, the systemd journal or `docker logs`, and to
`~/.synapse/logs/synapse.log`.

## Your servers

| Environment variable | What it is |
|---|---|
| `SYNAPSE_HOSTS_CONFIG` | Your servers as a JSON list, such as `[{"name":"nas","host":"192.168.1.20"}]` |
| `SYNAPSE_CONFIG_FILE` | A file with your servers |

Synapse uses the first list it finds:

1. `SYNAPSE_HOSTS_CONFIG`
2. The file in `SYNAPSE_CONFIG_FILE`
3. `synapse.config.json` in the folder you start Synapse from
4. `$XDG_CONFIG_HOME/synapse-mcp/config.json`
5. `~/.config/synapse-mcp/config.json`
6. `~/.synapse-mcp.json`

Then it adds the servers in `~/.ssh/config`, with the files that one includes. A server that
is already in your list stays as it is. Last, it adds `local` for this computer, unless you
have a server with that name.

A server without a `protocol` is reached over SSH, also when its address is this computer. Only
`"protocol": "local"` skips SSH. [Add your servers](../README.md#add-your-servers) shows a file
and explains every field. Check the result with `synapse scout nodes`.

## Sign-in with Google

| Environment variable | In `config.toml` under `[mcp.auth]` | Default |
|---|---|---|
| `SYNAPSE_MCP_AUTH_MODE` | `mode` | `bearer`. `oauth` turns on sign-in |
| `SYNAPSE_MCP_PUBLIC_URL` | `public_url` | empty. Must start with `https://`, except on your own computer |
| `SYNAPSE_MCP_GOOGLE_CLIENT_ID` | `google_client_id` | empty |
| `SYNAPSE_MCP_GOOGLE_CLIENT_SECRET` | `google_client_secret` | empty |
| `SYNAPSE_MCP_AUTH_ADMIN_EMAIL` | `admin_email` | empty |
| `SYNAPSE_MCP_TOKEN_ENCRYPTION_KEY` | `token_encryption_key` | empty. Sign-in doesn't start without it |
| `SYNAPSE_MCP_AUTH_SQLITE_PATH` | `sqlite_path` | `auth.db` in the settings folder. Files that an older version left in `/data` stay in use |
| `SYNAPSE_MCP_AUTH_KEY_PATH` | `key_path` | `auth-jwt.pem` in the settings folder |
| `SYNAPSE_MCP_AUTH_DISABLE_STATIC_TOKEN_WITH_OAUTH` | `disable_static_token_with_oauth` | `true`: the password stops working once sign-in is on |
| `SYNAPSE_MCP_AUTH_ALLOWED_REDIRECT_URIS` | `allowed_client_redirect_uris` | empty. More return addresses for apps |
| `SYNAPSE_MCP_AUTH_ACCESS_TOKEN_TTL_SECS` | `access_token_ttl_secs` | `3600`, one hour |
| `SYNAPSE_MCP_AUTH_REFRESH_TOKEN_TTL_SECS` | `refresh_token_ttl_secs` | `2592000`, 30 days. Then you sign in again |
| `SYNAPSE_MCP_AUTH_CODE_TTL_SECS` | `auth_code_ttl_secs` | `300`, 5 minutes to finish signing in |
| `SYNAPSE_MCP_AUTH_REGISTER_REQUESTS_PER_MINUTE` | `register_rpm` | `10` new apps a minute |
| `SYNAPSE_MCP_AUTH_AUTHORIZE_REQUESTS_PER_MINUTE` | `authorize_rpm` | `60` sign-ins a minute |

[Sign-in with Google](AUTH.md) has the steps.

## Docker

The [README](../README.md#with-docker) lists the settings that only the Docker files read,
such as `DOCKER_GID`.

## npm package

You only need these to test the package itself.

| Environment variable | What it does |
|---|---|
| `SYNAPSE_RMCP_SKIP_DOWNLOAD=1` | Skips the download during install |
| `SYNAPSE_RMCP_VERSION` or `SYNAPSE_RMCP_BINARY_VERSION` | Picks the release to download |
| `SYNAPSE_RMCP_REPO` | Downloads from another GitHub repo |
| `SYNAPSE_RMCP_RELEASE_BASE_URL` | Downloads from another address |
