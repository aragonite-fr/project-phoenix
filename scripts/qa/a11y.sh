#!/bin/sh
set -eu

case "$#:${1:-}" in
    0:|1:--partial|1:--menu|1:--login|1:--chat|1:--social|1:--pickers|1:--modals|1:--usage) ;;
    *) echo "usage: $0 [--partial|--menu|--login|--chat|--social|--pickers|--modals|--usage]" >&2; exit 2 ;;
esac

qa=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
target=$(realpath -m "${CARGO_TARGET_DIR:-$qa/../../target}")
cd "$qa/../.."
CARGO_TARGET_DIR="$target" CARGO_NET_OFFLINE=true cargo build --locked -p phoenix-app --bin discord-phoenix

run=$(mktemp -d)
trap 'rm -r -- "$run"' EXIT
trap 'exit 1' HUP INT TERM
mkdir -m 700 "$run/home" "$run/config" "$run/cache" "$run/data" "$run/state" "$run/runtime"

autologin=PHOENIX_MOCK_AUTOLOGIN=1
[ "${1:-}" != --login ] || autologin=
fixtures=
[ "${1:-}" != --chat ] || fixtures=PHX_MOCK_A11Y=1
[ "${1:-}" != --pickers ] || fixtures=PHX_MOCK_ANNOUNCE=1
[ "${1:-}" != --social ] || fixtures="PHX_MOCK_A11Y=1 PHX_MOCK_REQUESTS=1"

env -i PATH="$PATH" LANG=C.UTF-8 HOME="$run/home" XDG_CONFIG_HOME="$run/config" \
    XDG_CACHE_HOME="$run/cache" XDG_DATA_HOME="$run/data" XDG_STATE_HOME="$run/state" \
    XDG_RUNTIME_DIR="$run/runtime" PHOENIX_LOCALE=en PHOENIX_MOCK=1 $autologin $fixtures \
    PHOENIX_MULTI_INSTANCE=1 PHX_AUTOMATION=1 PHX_NO_UPDATE_CHECK=1 \
    xvfb-run -a -s '-screen 0 1600x1000x24 -nolisten tcp' dbus-run-session -- sh -eu -c '
        gdbus call --session --dest org.a11y.Bus --object-path /org/a11y/bus \
            --method org.freedesktop.DBus.Properties.Set org.a11y.Status IsEnabled "<true>" >/dev/null
        export PHX_QA_PRIVATE_BUS="$DBUS_SESSION_BUS_ADDRESS"
        exec /usr/bin/python3 "$@"
    ' sh "$qa/a11y_check.py" "$target/debug/discord-phoenix" "$@"
