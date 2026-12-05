#!/bin/sh
set -eu

repo=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd -P)
telete=${TELETE_BIN:-telete}
if [ "$#" -eq 0 ]; then
    set -- --help
fi
config="$repo/ci/workflow.json"

thread=
case "$1:${2:-}" in
    submit:* | --json:submit)
        thread=${CODEX_THREAD_ID:-}
        for arg; do
            case "$arg" in
                --follow)
                    thread=
                    break
                    ;;
                --) break ;;
            esac
        done
        ;;
esac
if [ -z "$thread" ]; then
    exec "$telete" --config "$config" "$@"
fi

codex=${CODEX_APP_RUNTIME_CLI_PATH:-}
if [ ! -x "$codex" ]; then
    codex=$(command -v codex || :)
fi
if [ -z "$codex" ] ||
    ! "$codex" queue --help 2>/dev/null | grep -q '^[[:space:]]*--resume'; then
    exec "$telete" --config "$config" "$@"
fi

primary=$(git -C "$repo" worktree list --porcelain | sed -n '1s/^worktree //p')
submission=$(mktemp "${TMPDIR:-/tmp}/ashtray-workflow.XXXXXXXX")
trap 'rm -f -- "$submission"' EXIT
trap 'exit 129' HUP
trap 'exit 130' INT
trap 'exit 143' TERM

# Freeze the route and script with the job. Telete can remove this worktree
# before the deployment finishes.
jq --arg directory "$repo/ci" --arg primary "$primary" \
    --arg codex "$codex" --arg thread "$thread" --rawfile wake "$repo/ci/wake.sh" '
    def absolute: if startswith("/") then . else $directory + "/" + . end;
    .repo |= absolute
    | .state |= absolute
    | .wake = {
        program: "/bin/sh",
        args: ["-c", $wake, "ashtray-wake", $codex, $thread, $primary]
    }
' "$config" >"$submission"
"$telete" --config "$submission" "$@"
