#!/bin/sh
# A stand-in for `systemd-run --user --scope`, selected through
# DEVSLOT_SYSTEMD_RUN in the tests of the web interface server. Like systemd,
# it uses the unit name as a lock: while a command runs under a name, another
# call with the same name fails with "already exists" and runs nothing. The
# command runs as a child of this script, so it goes on when the process that
# asked for it is killed, as a transient scope does.
#
# $SCOPE_FAKE_STATE is the folder that holds one folder per held unit name.

state="${SCOPE_FAKE_STATE:?}"
mkdir -p "$state"

unit=""
for argument in "$@"; do
    case "$argument" in
        --unit=*) unit="${argument#--unit=}" ;;
        --) break ;;
    esac
done

while [ "$1" != "--" ]; do
    shift
done
shift

if ! mkdir "$state/$unit" 2>/dev/null; then
    echo "Failed to start transient scope unit: Unit $unit.scope already exists." >&2
    exit 1
fi

trap 'rmdir "$state/$unit"' EXIT
"$@" < /dev/null
