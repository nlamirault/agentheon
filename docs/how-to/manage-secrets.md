<!--
SPDX-FileCopyrightText: Copyright (C) Nicolas Lamirault <nicolas.lamirault@gmail.com>
SPDX-License-Identifier: Apache-2.0
-->

# Manage provider API keys with Bitwarden

Each Agentheon agent is a Hermes agent that loads **only its own** `.env`. A
new agent starts with a copy of the default agent's provider keys, so a key you
rotate later must reach eight places: the default agent and the seven Agentheon
agents.

This guide makes **Bitwarden Secrets Manager** the single source of those keys:
each one lives once in a vault project, and every agent pulls it when it starts.
The rationale is in [ADR-0003](../decisions/0003-secret-management.md).

This guide is for the provider keys every agent shares. Each agent's Telegram
bot token and allowlist are its own: they stay in that agent's `.env` (see
[Set up one Telegram bot per agent](set-up-telegram-bots.md)).

> Prerequisites: the pantheon installed (see
> [Install the pantheon](install-the-pantheon.md)), and a Bitwarden account with
> **Secrets Manager** enabled.

## 1. Create the project and machine account

In Bitwarden Secrets Manager:

1. Create a **project**, for example `agentheon`. Note its id (a UUID).
2. Create a **machine account** with read access to that project, and create an
   **access token**. Copy it now: it is shown once.

## 2. Add the provider keys as secrets

Name each secret after the environment variable Hermes reads: `OPENROUTER_API_KEY`,
`ANTHROPIC_API_KEY`, `XAI_API_KEY`, and so on. Hermes sets each secret's value
under its name.

Do not add `TELEGRAM_BOT_TOKEN` or `TELEGRAM_ALLOWED_USERS` to the project. Every
agent reads the same project, so a token there would give every agent the same
bot, and the gateway refuses a token that two agents share.

## 3. Configure every agent

Run the setup once for the default agent and once per Agentheon agent:

```bash
read -rs BWS_ACCESS_TOKEN && export BWS_ACCESS_TOKEN
for agent in default zeus hestia ploutos asclepios apollon athena iris; do
  hermes -p "$agent" secrets bitwarden setup \
    --access-token "$BWS_ACCESS_TOKEN" \
    --server-url https://vault.bitwarden.eu \
    --project-id <project-uuid>
done
unset BWS_ACCESS_TOKEN
```

Drop `--server-url` for the US cloud. Each run stores the token in that agent's
`.env` and the project in its `config.yaml`. `make install` and `make update`
never touch either file, so the setup survives an update.

## 4. Check it

```bash
hermes -p athena secrets bitwarden status
hermes -p athena secrets bitwarden sync     # dry run: what would be applied
```

## 5. Remove the copied keys

Once every agent reads from Bitwarden, delete the provider keys from each
agent's `.env` (`~/.hermes/profiles/<agent>/.env`). Keep `BWS_ACCESS_TOKEN`,
`TELEGRAM_BOT_TOKEN` and `TELEGRAM_ALLOWED_USERS`.
Bitwarden values win over `.env` anyway (`override_existing: true`), but a key
left on disk is a key that leaks.

## Rotate a key

Change the secret in Bitwarden. Each agent picks it up when its process next
starts, or after `cache_ttl_seconds` (300 by default).

## Rotate the access token

```bash
for agent in default zeus hestia ploutos asclepios apollon athena iris; do
  hermes -p "$agent" secrets bitwarden token
done
```
