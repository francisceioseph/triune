#!/bin/sh
# Writes the output that os/tests/sh.rs expects of each script, from dash:
#
#     sh os/tests/sh/expect.sh
#
# The last line is the script's status. Look at the changes before keeping
# them.
here=$(cd "$(dirname "$0")" && pwd)
for f in "$here"/*.sh; do
    name=$(basename "$f" .sh)
    [ "$name" = expect ] && continue
    work=$(mktemp -d)
    cp "$f" "$work/script"
    # The same $0 on both systems.
    (cd "$work" && PATH="$work/bin:$PATH" && mkdir bin && ln -s "$(command -v dash)" bin/sh &&
        dash ./script one "two words" "" four; echo "status $?") > "$here/$name.out"
    rm -r "$work"
done
