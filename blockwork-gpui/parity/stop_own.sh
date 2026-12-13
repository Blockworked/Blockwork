#!/usr/bin/env bash
# Stops the copies of <exe> running under this run's <runtime dir>, by PID.
# Never by name: a real daemon has another XDG_RUNTIME_DIR and stays.
#   stop_own.sh <runtime dir> <exe>
set -u
dir="$1" exe="$(realpath "$2")"
for proc in /proc/[0-9]*; do
    [[ $(readlink "$proc/exe" 2>/dev/null) == "$exe" ]] || continue
    tr '\0' '\n' < "$proc/environ" 2>/dev/null | grep -qxF "XDG_RUNTIME_DIR=$dir" || continue
    kill "${proc#/proc/}" 2>/dev/null || true
done
