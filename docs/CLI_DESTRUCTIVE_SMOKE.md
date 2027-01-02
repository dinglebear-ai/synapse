---
title: "Try every change by hand"
created: 2026-06-06
updated: 2027-01-02
---

# Try every change by hand

This is a list of commands that tries everything in `synapse flux` that starts, stops or deletes
something. It makes its own containers for that, and removes them after. Run it on a computer
with Docker where nothing important runs. GitHub doesn't run it.

## Before you start

The command line doesn't ask before a change. So:

- Use `--host local`, unless you want to try another server.
- Give everything you make a name that starts with `synapse-cli-`, as the steps below do.
- Be careful with `docker prune`. It doesn't know which things are yours, and cleans up the whole
  computer: `containers` removes every stopped one, `images` those without a name, `networks` and
  `volumes` those that nothing uses, `buildcache` the whole build cache, and `all` everything
  at once.

See what is there already:

```bash
docker ps -a --filter status=exited --filter status=created --filter status=dead \
  --format '{{.ID}} {{.Names}} {{.Image}}'
docker image ls --filter dangling=true --format '{{.ID}} {{.Repository}}:{{.Tag}}'
docker volume ls --filter dangling=true --format '{{.Name}}'
docker network ls --filter dangling=true --format '{{.ID}} {{.Name}}'
```

If you see something that isn't from this test, skip that `prune`.

## Make something to try it on

This makes a small image and a Compose project in `/tmp`:

```bash
ID="synapse-cli-$(date +%s)"
ROOT="/tmp/$ID"
CTX="$ROOT/buildctx"
COMPOSE_DIR="$ROOT/composeproj"
mkdir -p "$CTX" "$COMPOSE_DIR"

printf 'FROM busybox:latest\nLABEL synapse.test=%s\nCMD ["sh", "-c", "while true; do sleep 1; done"]\n' \
  "$ID" > "$CTX/Dockerfile"

printf 'name: %s\nservices:\n  app:\n    image: busybox:latest\n    command: ["sh", "-c", "while true; do sleep 1; done"]\n    labels:\n      synapse.test: %s\n  built:\n    build:\n      context: ../buildctx\n    image: %s-compose-built:latest\n    command: ["sh", "-c", "while true; do sleep 1; done"]\n    labels:\n      synapse.test: %s\n' \
  "$ID" "$ID" "$ID" "$ID" > "$COMPOSE_DIR/compose.yml"

export SYNAPSE_HOSTS_CONFIG="[{\"name\":\"local\",\"host\":\"localhost\",\"protocol\":\"local\",\"dockerSocketPath\":\"/var/run/docker.sock\",\"composeSearchPaths\":[\"$ROOT\"]}]"
```

When you are done, remove it all:

```bash
docker rm -f "$ID-container" "$ID-prune-container" 2>/dev/null || true
docker compose -f "$COMPOSE_DIR/compose.yml" down --volumes --remove-orphans 2>/dev/null || true
docker image rm -f "$ID-built:latest" "$ID-compose-built:latest" "$ID-dangling:latest" 2>/dev/null || true
docker network rm "$ID-net" 2>/dev/null || true
rm -rf "$ROOT"
```

## Run the commands

Images:

```bash
synapse flux docker pull --host local --image busybox:latest
synapse flux docker build --host local --context "$CTX" --tag "$ID-built:latest"
```

A container to work with:

```bash
docker run -d --name "$ID-container" --label synapse.test="$ID" "$ID-built:latest"
CID="$(docker ps -q --filter "name=^/${ID}-container$")"
```

Containers:

```bash
synapse flux container exec --host local --container-id "$CID" --command sh -c 'echo synapse-ok'
synapse flux container restart --host local --container-id "$CID"
synapse flux container pause --host local --container-id "$CID"
synapse flux container resume --host local --container-id "$CID"
synapse flux container stop --host local --container-id "$CID"
synapse flux container start --host local --container-id "$CID"
synapse flux container recreate --host local --container-id "$CID" --no-pull
CID="$(docker ps -q --filter "name=^/${ID}-container$")"
synapse flux container exec --host local --container-id "$CID" --command sh -c 'echo synapse-recreated'
```

`container pull` downloads the newest image of a container. That only works for an image that
comes from the internet, such as `busybox:latest`, and not for the one you just built:

```bash
docker run -d --name "$ID-pull-container" --label synapse.test="$ID" busybox:latest sh -c 'while true; do sleep 1; done'
PULL_CID="$(docker ps -q --filter "name=^/${ID}-pull-container$")"
synapse flux container pull --host local --container-id "$PULL_CID"
docker rm -f "$ID-pull-container"
```

The Compose project:

```bash
synapse flux compose refresh --host local
synapse flux compose list --host local
synapse flux compose pull --host local --project "$ID" --service app
synapse flux compose build --host local --project "$ID" --service built
synapse flux compose up --host local --project "$ID"
synapse flux compose status --host local --project "$ID"
synapse flux compose logs --host local --project "$ID" --lines 5
synapse flux compose restart --host local --project "$ID"
synapse flux compose recreate --host local --project "$ID"
synapse flux compose down --host local --project "$ID" --force
```

Cleaning up:

```bash
docker create --name "$ID-prune-container" --label synapse.test="$ID" busybox:latest true
synapse flux docker prune --host local --target containers --force

synapse flux docker rmi --host local --image "$ID-built:latest" --force

# Only if there are no other images without a name.
printf 'FROM busybox:latest\nLABEL synapse.test=%s\n' "$ID" > "$CTX/Dockerfile"
docker build -q -t "$ID-dangling:latest" "$CTX" >/dev/null
printf 'FROM busybox:latest\nLABEL synapse.test=%s-replaced\n' "$ID" > "$CTX/Dockerfile"
docker build -q -t "$ID-dangling:latest" "$CTX" >/dev/null
synapse flux docker prune --host local --target images --force

# Only if there are no other unused networks.
docker network create --label synapse.test="$ID" "$ID-net"
synapse flux docker prune --host local --target networks --force
```

These clean up the whole computer. Only run them if that is fine:

```bash
synapse flux docker prune --host local --target volumes --force
synapse flux docker prune --host local --target buildcache --force
synapse flux docker prune --host local --target all --force
```

Everything after `--command` belongs to the command, also words that look like options of
Synapse. So put `--command` last.
