#!/usr/bin/env bash
# SPDX-FileCopyrightText: Copyright (C) Nicolas Lamirault <nicolas.lamirault@gmail.com>
# SPDX-License-Identifier: Apache-2.0

set -euo pipefail

# long-task.sh SECONDS MARKER — the harmless long task of spike #102.
#
# Sleeps SECONDS, then writes MARKER with its own start and end times, so the
# wall time of the delegated task is proven by the shell, not by the model.

seconds="${1:?usage: long-task.sh <seconds> <marker-file>}"
marker="${2:?usage: long-task.sh <seconds> <marker-file>}"
case "${seconds}" in
  '' | *[!0-9]*) echo "seconds must be an integer" >&2; exit 2 ;;
esac
started="$(date -u +%Y-%m-%dT%H:%M:%SZ)"
sleep "${seconds}"
printf 'started=%s finished=%s seconds=%s\n' "${started}" "$(date -u +%Y-%m-%dT%H:%M:%SZ)" "${seconds}" > "${marker}"
echo "LONG-TASK-DONE ${seconds}s"
