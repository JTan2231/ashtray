#!/bin/sh
set -eu

prepared=$(jq -er '.inputs.preparation' "${TELETE_CONTEXT:?Run ./ci.sh submit --follow}")
prefix=${ASHTRAY_PREFIX:-$HOME/.local}
mkdir -p "$prefix/bin" "$prefix/share/man/man1"
install -S -m 644 "$prepared/ashtray.1" "$prefix/share/man/man1/"
install -S -m 755 "$prepared/ashtray" "$prefix/bin/"
"$prefix/bin/ashtray" --version
