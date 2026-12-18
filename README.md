<h1 align="center">
  <img src="web/public/logo-wordmark.png" alt="Agentheon" width="440" />
</h1>

<p align="center">
  <a href="https://github.com/nlamirault/agentheon/blob/main/LICENSE"><img src="https://img.shields.io/badge/License-Apache%202.0-blue.svg" alt="License: Apache-2.0" /></a>
  <a href="https://scorecard.dev/viewer/?uri=github.com/nlamirault/agentheon"><img src="https://api.scorecard.dev/projects/github.com/nlamirault/agentheon/badge" alt="OpenSSF Scorecard" /></a>
</p>

Agentheon is five Greek-deity software-engineering agents for
[Hermes Agent](https://github.com/NousResearch/hermes-agent) 1.0 and later.
**Zeus** routes every request; **Athena** plans, **Hephaestus** builds,
**Artemis** tests and **Argus** reviews, advancing only through PASS/FAIL gates.

## Features

- **Native Hermes agents** — each agent is a Hermes agent (profile), installed
  from a [distribution](https://hermes-agent.nousresearch.com/docs/user-guide/profile-distributions)
  under `agents/<slug>/` and refreshed with `hermes profile update`.
- **In the Agents view** — the five agents appear in the Agents view of the
  Hermes Desktop app and Webapp, each with its title, color and Bot Chat.
- **Native delegation** — Zeus hands work to its teammates with Hermes'
  `message_agent` tool, and their verdicts come back to it.
- **Quality gates** — plan → build → test → review, each with a PASS/FAIL
  verdict. Nothing ships unverified.
- **Shared boundaries** — every persona ends with the same non-negotiable safety
  contract, checked in CI.

## Quick start

On a Hermes Agent host (1.0.0 or later):

```bash
git clone https://github.com/nlamirault/agentheon
cd agentheon
make install
```

Then open the Agents view in the Desktop app or the Webapp, and talk to Zeus.

| Agent         | Domain                  |
| ------------- | ----------------------- |
| ⚡ Zeus       | Routing & Coordination  |
| 🦉 Athena     | Architecture & Planning |
| 🔨 Hephaestus | Implementation          |
| 🏹 Artemis    | Testing & QA            |
| 👁 Argus      | Security & Review       |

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
