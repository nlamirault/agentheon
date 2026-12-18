# SPDX-FileCopyrightText: Copyright (C) Nicolas Lamirault <nicolas.lamirault@gmail.com>
# SPDX-License-Identifier: Apache-2.0

BANNER = A G E N T H E O N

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
agents-validate: ## Check every agents/<slug>/ (frontmatter, distribution.yaml, SOUL.md)
	@echo -e "$(INFO)$(INFO_COLOR)[Agents] Validating $(NO_COLOR)"
	@./hack/validate-agents.sh

.PHONY: install
install: ## Install the agents into this host's Hermes Agent (>= 1.0.0); AGENT=<slug> for one
	@echo -e "$(INFO)$(INFO_COLOR)[Agents] Installing into Hermes $(NO_COLOR)"
	@./hack/install.sh $(AGENT)

.PHONY: install-dry-run
install-dry-run: ## Print what make install would run, without changing anything
	@./hack/install.sh --dry-run $(AGENT)

.PHONY: update
update: check-hermes ## Refresh the installed agents from this checkout (hermes profile update)
	@echo -e "$(INFO)$(INFO_COLOR)[Agents] Updating from distributions $(NO_COLOR)"
	@for dir in agents/*/; do hermes profile update "$$(basename "$$dir")" --yes || exit 1; done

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
