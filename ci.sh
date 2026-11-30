#!/bin/sh
set -eu

repo=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd -P)
if [ "$#" -eq 0 ]; then
    set -- --help
fi
exec "${TELETE_BIN:-telete}" --config "$repo/ci/workflow.json" "$@"
