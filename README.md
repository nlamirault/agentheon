<h1 align="center">
  <img src="web/public/logo-wordmark.png" alt="Agentheon" width="440" />
</h1>

<p align="center">
  <a href="https://github.com/nlamirault/agentheon/blob/main/LICENSE"><img src="https://img.shields.io/badge/License-Apache%202.0-blue.svg" alt="License: Apache-2.0" /></a>
  <a href="https://scorecard.dev/viewer/?uri=github.com/nlamirault/agentheon"><img src="https://api.scorecard.dev/projects/github.com/nlamirault/agentheon/badge" alt="OpenSSF Scorecard" /></a>
</p>

Agentheon is seven Greek-deity AI agents for
[Hermes Agent](https://github.com/NousResearch/hermes-agent) 1.0 and later, one
per area of a life. Each agent keeps its own memory and has its own Telegram
bot. **Zeus** maintains open source projects, **Hestia** runs the home,
**Ploutos** keeps the finances and the paperwork, **Asclépios** looks after
sport and health, **Apollon** after hobbies and culture, **Athéna** after
knowledge and career, and **Iris** writes the morning briefing.

## Features

- **Native Hermes agents** — each agent is a Hermes agent (profile), installed
  from a [distribution](https://hermes-agent.nousresearch.com/docs/user-guide/profile-distributions)
  under `agents/<slug>/` and refreshed with `hermes profile update`.
- **One agent per life domain** — memory, credentials and scheduled jobs stay in
  the domain that owns them. The family calendar stays out of the memory of the
  agent that writes public release notes.
- **One Telegram bot per agent** — the bot you write to is the agent you talk
  to, restricted to your Telegram user ID.
- **A morning briefing** — Iris asks the other agents with Hermes'
  `message_agent` tool, and each one shares only what it chooses to.
- **Shared boundaries** — every persona ends with the same non-negotiable safety
  contract, checked in CI. The health, finance and family agents add their own:
  no medical, legal or tax verdict, and confirmation before anything leaves.

## Quick start

On a Hermes Agent host (1.0.0 or later):

```bash
git clone https://github.com/nlamirault/agentheon
cd agentheon
make install
```

Then open the Agents view in the Desktop app or the Webapp, and
[give each agent its Telegram bot](docs/how-to/set-up-telegram-bots.md).

| Agent        | Domain                  |
| ------------ | ----------------------- |
| ⚡ Zeus      | Open Source Maintenance |
| 🔥 Hestia    | Family & Home           |
| 💰 Ploutos   | Finances & Paperwork    |
| ⚕️ Asclépios | Sport & Health          |
| 🎭 Apollon   | Hobbies & Culture       |
| 🦉 Athéna    | Knowledge & Career      |
| 🌈 Iris      | Morning Briefing        |

Upgrading from the five role agents? Read
[Upgrade from the five role agents](docs/how-to/install-the-pantheon.md#upgrade-from-the-five-role-agents)
first: Zeus and Athena changed domain.

## Documentation

Full docs live in [`docs/`](docs/README.md), organized with the
[Diátaxis](https://diataxis.fr/) framework:

| I want to...                      | Go to                                           |
| --------------------------------- | ----------------------------------------------- |
| Learn Agentheon from scratch      | [Tutorials](docs/tutorials/)                    |
| Accomplish a specific task        | [How-to Guides](docs/how-to/)                   |
| Look up an agent or a file format | [Reference](docs/reference/agents.md)           |
| Understand how the pantheon works | [Explanation](docs/explanation/architecture.md) |

## Contributing

Contributions are welcome! Please feel free to submit a Pull Request.
See [CONTRIBUTING](CONTRIBUTING.md)

## License

See [LICENSE](LICENSE)
