#!/bin/sh
# A stand-in for `systemctl`, `systemd-run` and `journalctl`, selected through
# DEVSLOT_SYSTEMCTL, DEVSLOT_SYSTEMD_RUN and DEVSLOT_JOURNALCTL in integration
# tests. The three variables point at this one file: the program is told apart
# by its arguments (`--unit=` for systemd-run, `-o cat` for journalctl).
#
# $SYSTEMD_FAKE_STATE is the folder that holds the fake manager: one file per
# unit, named after it, holding its active state (`active` or `failed`), and
# `calls.log` with one line per call (the arguments joined by single spaces).
# $SYSTEMD_FAKE_UNREACHABLE (when set) makes every systemctl call fail, as
# when no user manager answers.
# $SYSTEMD_FAKE_START_STATE (default `active`) is the state of a unit systemd-run starts.
# $SYSTEMD_FAKE_STOP_FAILS (when set) makes `systemctl stop` fail.
# $SYSTEMD_FAKE_JOURNAL (a file) is what journalctl prints.
# `systemctl show --timestamp=unix ... <unit>...` prints one block per unit, as the listing does.

state="${SYSTEMD_FAKE_STATE:?}"
mkdir -p "$state"
echo "$*" >> "$state/calls.log"

unit_state() {
    if [ -f "$state/$1" ]; then
        cat "$state/$1"
    fi
}

for argument in "$@"; do
    case "$argument" in
        --unit=*)
            unit="${argument#--unit=}"
            if [ -f "$state/$unit" ]; then
                echo "Failed to start transient service unit: Unit $unit was already loaded or has a fragment file." >&2
                exit 1
            fi
            echo "${SYSTEMD_FAKE_START_STATE:-active}" > "$state/$unit"
            exit 0
            ;;
        cat)
            if [ -n "${SYSTEMD_FAKE_JOURNAL:-}" ]; then
                cat "$SYSTEMD_FAKE_JOURNAL"
            fi
            exit 0
            ;;
    esac
done

if [ -n "${SYSTEMD_FAKE_UNREACHABLE:-}" ]; then
    echo "Failed to connect to bus: No medium found" >&2
    exit 1
fi

# systemctl --user <verb> ...
shift
verb="$1"
case "$verb" in
    show)
        if [ "$2" = "--property=Version" ]; then
            echo "Version=257"
            exit 0
        fi
        if [ "$2" = "--timestamp=unix" ]; then
            shift 2
            for argument in "$@"; do
                case "$argument" in
                    --*) continue ;;
                esac
                current="$(unit_state "$argument")"
                echo "Id=$argument"
                if [ -z "$current" ]; then
                    printf 'LoadState=not-found\nActiveState=inactive\nSubState=dead\nResult=success\n\n'
                elif [ "$current" = "failed" ]; then
                    printf 'LoadState=loaded\nActiveState=failed\nSubState=failed\nResult=exit-code\nExecMainStatus=1\n\n'
                else
                    printf 'LoadState=loaded\nActiveState=active\nSubState=running\nResult=success\nStateChangeTimestamp=@1765856000.000000\n\n'
                fi
            done
            exit 0
        fi
        current="$(unit_state "$2")"
        if [ -z "$current" ]; then
            printf 'LoadState=not-found\nActiveState=inactive\nSubState=dead\nResult=success\n'
            exit 0
        fi
        if [ "$current" = "failed" ]; then
            printf 'LoadState=loaded\nActiveState=failed\nSubState=failed\nResult=exit-code\n'
            exit 0
        fi
        printf 'LoadState=loaded\nActiveState=active\nSubState=running\nResult=success\n'
        ;;
    show-environment)
        echo "PATH=/usr/local/bin:/usr/bin"
        ;;
    stop)
        if [ -n "${SYSTEMD_FAKE_STOP_FAILS:-}" ]; then
            echo "Failed to stop $2: Access denied" >&2
            exit 1
        fi
        rm -f "$state/$2"
        ;;
    reset-failed)
        if [ "$(unit_state "$2")" = "failed" ]; then
            rm -f "$state/$2"
        fi
        ;;
    list-units)
        for file in "$state"/devslot-app-*.service; do
            [ -f "$file" ] || continue
            echo "$(basename "$file") loaded $(cat "$file") running fake"
        done
        ;;
    set-property)
        ;;
    *)
        echo "fake-systemd: unknown verb $verb" >&2
        exit 1
        ;;
esac
