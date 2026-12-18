<!--
SPDX-FileCopyrightText: Copyright (C) Nicolas Lamirault <nicolas.lamirault@gmail.com>
SPDX-License-Identifier: Apache-2.0
-->

# Pantheon architecture

Agentheon is five software-engineering agents that run on one Hermes Agent
host. Zeus routes; Athena, Hephaestus, Artemis and Argus each own one step of a
change. This page explains how those pieces fit, and why there is so little code
around them.

## An agent is a Hermes agent

Hermes Agent 1.0 calls a **profile** an agent: an isolated home under
`~/.hermes/profiles/<name>/` with its own `config.yaml`, `.env`, `SOUL.md`,
memory, skills and sessions. Agentheon adds nothing to that model. Each
directory under `agents/` becomes one Hermes agent, and `SOUL.md` is its system
prompt.

The persona comes from the repository; the model and the keys come from the
host. `hermes profile create` gives a new agent the host's model and provider
keys, and `hermes profile install` lays the persona over it. The distribution
owns only `SOUL.md`, so `hermes profile update` can refresh a persona as often
as you like without resetting an agent's model.

## Why the agents appear in the Agents view

The Desktop app and the Webapp list every agent of the host in their Agents
view. Each agent gets a canonical, persistent chat titled "Bot Chat", created
the first time you click it. The view reads its presentation from
`ui_meta.hermes-bots` in the agent's `profile.yaml`: the installer writes a
title, a description and a color there once, and the Agents view owns them from
then on.

That block also marks the host as Agents-managed, which is one of the two
conditions for the next part.

## How Zeus delegates

In a Bot Chat, Hermes gives an agent the `message_agent` tool and injects the
roster of teammates — names and roles — into its system prompt. Zeus messages a
teammate with a handoff; the teammate works in its own Bot Chat, and its final
reply comes back to Zeus as the outcome of the delivery.

Zeus uses that to run the gates in order:

```mermaid
flowchart LR
  U[User] --> Z[Zeus]
  Z -->|plan| A[Athena]
  Z -->|build| H[Hephaestus]
  Z -->|test| T[Artemis]
  Z -->|review| R[Argus]
  T -.FAIL.-> H
  R -.FAIL.-> H
```

The specialists answer Zeus rather than calling each other, so the whole
exchange stays readable in one place, and a FAIL goes back to Hephaestus with
its findings. When you talk to a specialist directly, it does its job and names
the next hop instead of messaging a teammate on its own.

`message_agent` exists only in Bot Chats. A terminal session opened with
`hermes -p zeus chat` has no teammates to call.

## One gateway for every agent

The host runs one multiplexing gateway, the Hermes 1.0 default. It serves every
agent that is not parked, including the ones the installer just created, so
there is no gateway to start per agent.

## The boundaries every agent shares

Every `SOUL.md` ends with the same **Non-Negotiable Boundaries** section: scope,
confirmation before irreversible actions, least privilege, evidence over claims.
The section is copied into each persona because a distribution owns whole files;
`hack/validate-agents.sh` fails when one copy drifts from the others.

## What is deliberately not here

- **Other harnesses.** Claude Code, Codex and the rest no longer get persona
  adapters: Agentheon runs on Hermes alone.
- **Least-privilege toolsets.** Zeus is told not to write code; nothing prevents
  it yet.
- **Crons and vendored skills.** Each agent starts with Hermes' bundled skills.
  Scheduled work and extra skills come back in Hermes' own formats
  (`cron/jobs.json`, `skills/`) when a concrete need calls for them.

The decision record is [ADR-0008](../decisions/0008-hermes-native-agents.md).
