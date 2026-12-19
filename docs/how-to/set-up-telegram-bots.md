<!--
SPDX-FileCopyrightText: Copyright (C) Nicolas Lamirault <nicolas.lamirault@gmail.com>
SPDX-License-Identifier: Apache-2.0
-->

# Set up one Telegram bot per agent

This guide gives each Agentheon agent its own Telegram bot, restricted to you.
Write to Hestia's bot about the household and to Ploutos' bot about the bills:
the bot you pick is the agent you talk to.

> Prerequisites: the agents installed (see
> [Install the pantheon](install-the-pantheon.md)), the Telegram app, and the
> host's gateway running (`hermes gateway status`).

The Hermes facts below were checked against the Hermes Agent v1.0.7
documentation (Telegram, Running many gateways at once, Agents) and source.

## 1. Create one bot per agent

In Telegram, open [@BotFather](https://t.me/BotFather) and send `/newbot` once
per agent. Give each bot a display name and a unique username ending in `bot`,
for example `My Hestia` and a username of your own that ends in `_bot`.

BotFather answers each time with a token like
`123456789:ABCdefGHIjklMNOpqrSTUvwxYZ`. Keep it secret: anyone with the token
controls the bot. If one leaks, revoke it with `/revoke` in BotFather.

Use a different bot, and so a different token, for every agent. The gateway
refuses a token that a second agent uses: that agent is not started, with a
`duplicate_credential` error.

## 2. Find your Telegram user ID

Message [@userinfobot](https://t.me/userinfobot). It replies with your numeric
user ID, for example `123456789`. This is not your username.

## 3. Put the token and your ID in the agent's `.env`

Each agent reads only its own `.env`, at `~/.hermes/profiles/<slug>/.env`. Open
it in an editor, so the token never lands in your shell history:

```bash
"${EDITOR:-nano}" ~/.hermes/profiles/hestia/.env
```

Add two lines:

```bash
TELEGRAM_BOT_TOKEN=<the token BotFather gave for this agent>
TELEGRAM_ALLOWED_USERS=<your user ID>
```

Repeat for each agent you want on Telegram: `zeus`, `hestia`, `ploutos`,
`asclepios`, `apollon`, `athena`, `iris`.

`TELEGRAM_ALLOWED_USERS` restricts the bot to your ID. Put only your own ID
there: never `*`, which lets anyone in, and never `GATEWAY_ALLOW_ALL_USERS`.
Without an allowlist the gateway denies everyone by default, so a missing line
locks you out rather than letting others in.

The `.env` file is yours, not the distribution's: `make install` and
`make update` never touch it, and a distribution cannot claim it.

To be asked for both values instead of editing the file, run
`hermes -p <slug> gateway setup` and pick **Telegram**.

## 4. Let the gateway pick up the bots

One gateway per host serves every agent: the default agent's gateway brings
up each agent's bots under that agent's own credentials, and picks up a token
you add without a restart of the host. Check it:

```bash
hermes gateway status
hermes -p hestia gateway status
```

If a bot stays silent, reconnect that agent alone; the others keep running:

```bash
hermes -p hestia gateway restart
```

Do not start a gateway per agent. `hermes -p <slug> gateway start` only brings
back an agent you parked with `gateway stop`; it never starts a second gateway.

## 5. Say hello

Send a message to each bot. It should answer as its agent. If it answers
"unauthorized", your ID is not in that agent's `TELEGRAM_ALLOWED_USERS`.

## Keep the bots private

- **Talk to them one to one.** Do not add the agents' bots to a group. Hestia
  in particular talks to its owner only.
- **Telegram bot chats are not end-to-end encrypted.** Only Telegram's Secret
  Chats are ([Telegram FAQ](https://telegram.org/faq)), and Telegram's server
  handles all of a bot's encryption and communication
  ([Telegram bots](https://core.telegram.org/bots)). Your conversations with
  Ploutos and Asclépios go through Telegram's servers. Keep detailed medical or
  financial records out of the chat, or use the agent's Bot Chat in the Agents
  view on your own host for them.
- **Keep bot tokens out of shared secrets.** If you pull provider keys from
  Bitwarden ([Manage secrets](manage-secrets.md)), leave the Telegram lines in
  each agent's `.env`: one shared `TELEGRAM_BOT_TOKEN` would give every agent
  the same bot.

## Iris on Telegram

Iris builds the morning briefing by asking the other agents with
`message_agent`. In Hermes Agent 1.0.7 that tool exists only in an agent's Bot
Chat in the Agents view, not in a Telegram chat or a scheduled job. Over
Telegram, Iris says so and points you to her Bot Chat for the full briefing.

Not covered here, because it is not verified: a scheduled briefing that Iris
pushes to Telegram on her own.
