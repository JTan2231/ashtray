#!/bin/sh
set -eu

codex=$1
thread=$2
primary=$3
job=$(jq -er '.owner_job_id | strings | select(length > 0)' "$TELETE_WAKE_CONTEXT")

exec "$codex" queue --resume --thread "$thread" --message "Check whether Ashtray's Telete job $job needs action.
Run ./ci.sh status $job from the primary Ashtray checkout at $primary.
Fix any issue that needs action. If nothing needs action, end the turn silently."
