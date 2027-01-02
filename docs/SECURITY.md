---
title: "Security"
created: 2026-07-28
updated: 2027-01-02
---

# Security

Whoever can use Docker on a computer can do anything on it. Synapse can use Docker on all your
servers, so look after it like a key to all of them. This page says what Synapse checks, and
what is up to you.

## Who gets in

- On your own computer, Synapse trusts every program that can reach it.
- On a network it won't start without a password, sign-in, or `SYNAPSE_NOAUTH=true`, with which
  you say that a proxy checks everyone.
- The password only lets apps look. Changes need sign-in or that proxy.
- The public address must use `https://`, except on your own computer.
- The questions before a change can't be turned off on a network.

[Who can use it](../README.md#who-can-use-it) has the table.

## Connections over SSH

- Synapse uses the `ssh` program and your SSH settings. It only connects to a server whose key
  is already in `~/.ssh/known_hosts`, or in the file that your `~/.ssh/config` names for that server with
  `UserKnownHostsFile`. Connect by hand once to add it.
- If `known_hosts` has an entry with `*`, Synapse warns you when it starts. Such an entry
  accepts a key for many servers, so another computer could pretend to be yours. Replace it
  with one entry for each server.
- It keeps connections open to be faster. Their files are in a folder that only you can open.
- A server in your list is only treated as this computer if you say `"protocol": "local"`.

## Files

- Synapse only reads in `scoutReadRoots` and `composeSearchPaths`. Keep these short.
- It refuses paths with `..` and links to other places.
- It refuses files and folders whose names say that they hold secrets: SSH keys, `.env` files,
  PEM files and other keys, saved sign-ins of tools such as AWS, Docker, Git and npm, password
  stores, shell histories, `/etc/shadow`, and names such as `db_password.txt` or `api_key`. `src/secrets.rs` has the whole list. Examples such as
  `.env.example` are fine.
- It doesn't know every secret: a password inside an ordinary settings file is shown. Don't add
  `/`, `/etc` or a home folder.
- Apps that can show folders see only `scoutReadRoots`, not `composeSearchPaths`. They can read,
  never change or delete. A file with a private key inside is refused there, whatever its name.
  Everyone with the scope `synapse:read` sees the same files.
- A second name for the same file (a hard link) can't be told from the file, so a `.env` that is
  also called `notes.txt` is shown as `notes.txt`.
- `scout beam` follows the same rules on both servers, and copies at most 64 MiB at a time.

## Commands

- `scout exec` and `scout emit` know 18 commands, with options that only read. Your
  own `execAllowlist` adds commands without arguments.
- Synapse never gives your text to a shell.
- `container exec` runs any command inside a container. It asks first.

## Limits

Calls, answers and files have limits on time and size, and at most 50 calls run at once. Past
that, apps get the error 429 and can try again. `/health`, `/ready` and `/status` keep
answering.

## In a container

The image has no Docker of its own. It uses the one of your computer, through
`/var/run/docker.sock`. Remove that line from `docker-compose.prod.yml` if you only need the
`scout` tools. Synapse reads your `~/.ssh`, but can't change it. After the start it runs as
user 1000, not as root.

## On GitHub

This repo runs checks on its own machines, so a pull request from outside waits until someone
approves it. Read the changes before you do, above all scripts and workflows. This shows the
setting:

```bash
gh api repos/dinglebear-ai/synapse/actions/permissions/fork-pr-contributor-approval
```

It must say `all_external_contributors`.

## Check your server

```bash
synapse doctor
curl -fsS http://127.0.0.1:40080/ready
```

To see that a wrong password is refused, run `scripts/test-mcp-auth.sh` from this repo.
