#!/usr/bin/env bash
# Keep a nested desktop and its daemon away from the host's device files.
set -euo pipefail
access=read-file,write-file,read-dir
rules=()
for path in /*; do
    [[ $path == /dev || ! -e $path ]] && continue
    if [[ -d $path ]]; then
        rules+=(--landlock-rule "path-beneath:$access:$path")
    else
        rules+=(--landlock-rule "path-beneath:read-file,write-file:$path")
    fi
done
for path in /dev/dri /dev/shm; do
    [[ ! -d $path ]] || rules+=(--landlock-rule "path-beneath:$access:$path")
done
for path in /dev/null /dev/zero /dev/random /dev/urandom; do
    rules+=(--landlock-rule "path-beneath:read-file,write-file:$path")
done
exec setpriv --nnp --landlock-access "fs:$access" "${rules[@]}" "$@"
