# SPDX-FileCopyrightText: Copyright (C) Nicolas Lamirault <nicolas.lamirault@gmail.com>
# SPDX-License-Identifier: Apache-2.0

BANNER = P R O J E C T  N A M E

SHELL = /bin/bash -o pipefail

DIR = $(shell pwd)

WEB_DIR = web
PNPM = pnpm --dir $(WEB_DIR)

# Colors for terminal output
NO_COLOR=\033[0m
OK_COLOR=\033[32;01m
ERROR_COLOR=\033[31;01m
WARN_COLOR=\033[33;01m
INFO_COLOR=\033[36m
WHITE_COLOR=\033[1m
MAKE_COLOR=\033[33;01m%-20s\033[0m

.DEFAULT_GOAL := help

# Define common messages
# OK=[✅]
# KO=[🔴]
# WARN=[⚠️]
# INFO=[🔵]
OK=[🟢]
KO=[🔴]
WARN=[🟠]
INFO=[🔵]


.PHONY: help
help:
	@echo -e "$(OK_COLOR)      $(BANNER)$(NO_COLOR)"
	@echo "------------------------------------------------------------------"
	@echo ""
	@awk 'BEGIN {FS = ":.*##"; printf "Usage: make ${INFO_COLOR}<target>${NO_COLOR}\n"} /^[a-zA-Z_-]+:.*?##/ { printf "  ${INFO_COLOR}%-25s${NO_COLOR} %s\n", $$1, $$2 } /^##@/ { printf "\n${WHITE_COLOR}%s${NO_COLOR}\n", substr($$0, 5) } ' $(MAKEFILE_LIST)
	@echo ""

guard-%:
	@if [ "${${*}}" = "" ]; then \
		echo -e "$(ERROR_COLOR)Environment variable $* not set$(NO_COLOR)"; \
		exit 1; \
	fi

check-%:
	@if $$(hash $* 2> /dev/null); then \
		echo -e "$(OK_COLOR)$(OK)$(NO_COLOR) $*"; \
	else \
		echo -e "$(ERROR_COLOR)$(KO)$(NO_COLOR) $*"; \
	fi

##@ Agents

.PHONY: agents-validate
agents-validate: ## Lint all agent profiles against the frontmatter schema
	@echo -e "$(INFO)$(INFO_COLOR)[Agents] Validating profiles $(NO_COLOR)"
	@./hack/validate-agents.sh

.PHONY: agents-routing
agents-routing: ## Regenerate team/routing.md from agent frontmatter
	@echo -e "$(INFO)$(INFO_COLOR)[Agents] Generating routing matrix $(NO_COLOR)"
	@./hack/gen-routing.sh

.PHONY: agents-routing-check
agents-routing-check: ## Fail if team/routing.md is out of sync with frontmatter
	@./hack/gen-routing.sh --check

.PHONY: agents-roster
agents-roster: ## Regenerate team/roster.md (human who's-who) from agent frontmatter
	@echo -e "$(INFO)$(INFO_COLOR)[Agents] Generating roster $(NO_COLOR)"
	@./hack/gen-roster.sh

.PHONY: agents-roster-check
agents-roster-check: ## Fail if team/roster.md is out of sync with frontmatter
	@./hack/gen-roster.sh --check

.PHONY: agents-eval
agents-eval: ## Run the Zeus routing eval golden set (static; --live for LLM)
	@echo -e "$(INFO)$(INFO_COLOR)[Agents] Routing evals $(NO_COLOR)"
	@./hack/eval-routing.sh

.PHONY: plugin
plugin: ## Regenerate the canonical Agent Plugin (plugins/agentheon/) and its per-runtime files from agents/
	@echo -e "$(INFO)$(INFO_COLOR)[Agents] Generating plugin $(NO_COLOR)"
	@./hack/gen-plugin.sh
	@./hack/gen-manifests.sh

.PHONY: plugin-check
plugin-check: ## Fail if plugins/agentheon/ is out of sync with agents/ (a hand edit included)
	@./hack/gen-plugin.sh --check

.PHONY: manifests
manifests: ## Regenerate the per-runtime manifests, marketplaces and persona adapters from agents/
	@echo -e "$(INFO)$(INFO_COLOR)[Agents] Generating per-runtime manifests $(NO_COLOR)"
	@./hack/gen-manifests.sh

.PHONY: manifests-check
manifests-check: ## Fail if the per-runtime manifests or persona adapters are out of sync with agents/
	@./hack/gen-manifests.sh --check

.PHONY: agents-check
agents-check: agents-validate agents-routing-check agents-roster-check agents-eval plugin-check manifests-check launch-check ## Run all agent checks (validate + routing/roster/plugin/manifests sync + evals + launcher)

##@ Herdr

# Launcher variables: HARNESS (an agentheon.toml harness), AGENT (a deity slug,
# task only), BRANCH (task only), DRY_RUN=1 to print the launch and start nothing.
LAUNCH_FLAGS = $(if $(HARNESS),--harness $(HARNESS)) $(if $(DRY_RUN),--dry-run)

.PHONY: up
up: ## Start Zeus in the Herdr space "agentheon" (HARNESS=claude|opencode|hermes, DRY_RUN=1)
	@./hack/launch.sh up $(LAUNCH_FLAGS)

.PHONY: task
task: guard-BRANCH ## Start Zeus or AGENT in a new worktree and Herdr space (BRANCH=..., HARNESS=..., AGENT=..., DRY_RUN=1)
	@./hack/launch.sh task "$(BRANCH)" $(LAUNCH_FLAGS) $(if $(AGENT),--agent $(AGENT))

.PHONY: launch-check
launch-check: ## Dry-run the launcher for every harness and check its refusals
	@./hack/test-launch.sh

##@ Crons

.PHONY: crons-validate
crons-validate: ## Lint all scheduled tasks against the cron frontmatter schema
	@echo -e "$(INFO)$(INFO_COLOR)[Crons] Validating scheduled tasks $(NO_COLOR)"
	@./hack/validate-crons.sh

.PHONY: crons-matrix
crons-matrix: ## Regenerate team/crons.md from cron frontmatter
	@echo -e "$(INFO)$(INFO_COLOR)[Crons] Generating cron schedule $(NO_COLOR)"
	@./hack/gen-crons.sh

.PHONY: crons-matrix-check
crons-matrix-check: ## Fail if team/crons.md is out of sync with cron frontmatter
	@./hack/gen-crons.sh --check

.PHONY: crons-check
crons-check: crons-validate crons-matrix-check ## Run all cron checks (validate + schedule sync)

##@ Hermes

.PHONY: hermes-profiles
hermes-profiles: check-hermes ## Generate a Hermes agent profile for each agent (agents/*/README.md)
	@echo -e "$(INFO)$(INFO_COLOR)[Hermes] Generating profiles $(NO_COLOR)"
	@./hack/gen-hermes-profiles.sh

.PHONY: install
install: ## Install all agents into $$HERMES_HOME (file-drop; no hermes CLI required)
	@echo -e "$(INFO)$(INFO_COLOR)[Agentheon] Installing profiles $(NO_COLOR)"
	@./agentheon.sh install

.PHONY: install-dry-run
install-dry-run: ## Preview what agentheon.sh install would write (no changes)
	@./agentheon.sh install --dry-run

##@ Website

.PHONY: web-install
web-install: check-pnpm ## Install website dependencies (pnpm)
	@echo -e "$(INFO)$(INFO_COLOR)[Website] Installing dependencies $(NO_COLOR)"
	@$(PNPM) install

.PHONY: web-dev
web-dev: check-pnpm ## Start the Astro dev server
	@echo -e "$(INFO)$(INFO_COLOR)[Website] Starting dev server $(NO_COLOR)"
	@$(PNPM) run dev

.PHONY: web-build
web-build: check-pnpm ## Build the website (static output in web/dist)
	@echo -e "$(INFO)$(INFO_COLOR)[Website] Building $(NO_COLOR)"
	@$(PNPM) run build

.PHONY: web-preview
web-preview: check-pnpm ## Preview the production build locally
	@echo -e "$(INFO)$(INFO_COLOR)[Website] Previewing build $(NO_COLOR)"
	@$(PNPM) run preview

# wrangler is run on-demand via `pnpm dlx` (not a project dependency) so the
# supply-chain release-age gate on Astro's transitive deps never blocks a plain
# `web-build`. Pin the major to keep deploys reproducible.
WRANGLER = pnpm --dir $(WEB_DIR) dlx wrangler@4

.PHONY: web-serve
web-serve: web-build ## Serve the build through the Cloudflare Worker locally (wrangler dev)
	@echo -e "$(INFO)$(INFO_COLOR)[Website] Serving via wrangler dev $(NO_COLOR)"
	@$(WRANGLER) dev

.PHONY: web-deploy
web-deploy: web-build ## Deploy the website to Cloudflare Workers (wrangler deploy)
	@echo -e "$(INFO)$(INFO_COLOR)[Website] Deploying to Cloudflare $(NO_COLOR)"
	@$(WRANGLER) deploy

.PHONY: web-clean
web-clean: ## Remove website build artifacts (dist, .astro, .wrangler)
	@echo -e "$(INFO)$(INFO_COLOR)[Website] Cleaning artifacts $(NO_COLOR)"
	@rm -rf $(WEB_DIR)/dist $(WEB_DIR)/.astro $(WEB_DIR)/.wrangler

##@ Misc

.PHONY: clean
clean: web-clean ## Clean project
	@echo -e "$(INFO)$(INFO_COLOR)[Clean] Processing $(NO_COLOR)"

##@ Bridge

BRIDGE_DIR = bridge

.PHONY: bridge-build
bridge-build: check-cargo ## Build the delegate() MCP bridge (bridge/)
	@echo -e "$(INFO)$(INFO_COLOR)[Bridge] Building $(NO_COLOR)"
	@cd $(BRIDGE_DIR) && cargo build --release --locked

.PHONY: bridge-install
bridge-install: check-cargo ## Install agentheon-bridge on PATH (cargo install into CARGO_INSTALL_ROOT/bin, default ~/.cargo/bin)
	@echo -e "$(INFO)$(INFO_COLOR)[Bridge] Installing agentheon-bridge $(NO_COLOR)"
	@cargo install --path $(BRIDGE_DIR) --locked

.PHONY: bridge-check
bridge-check: check-cargo ## Run the bridge checks (cargo fmt, clippy, tests)
	@echo -e "$(INFO)$(INFO_COLOR)[Bridge] Checking $(NO_COLOR)"
	@cd $(BRIDGE_DIR) && cargo fmt --check && cargo clippy --locked --all-targets -- -D warnings && cargo test --locked
