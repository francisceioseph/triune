#!/bin/sh
# Writes the output that os/tests/utilities.rs expects of each script, from the
# utilities of the host, those of GNU, run by dash:
#
#     sh os/tests/utilities/expect.sh
#
# The last line is the script's status. Look at the changes before keeping
# them.
here=$(cd "$(dirname "$0")" && pwd)
export LC_ALL=C TZ=UTC0
for f in "$here"/*.sh; do
    name=$(basename "$f" .sh)
    [ "$name" = expect ] && continue
    work=$(mktemp -d)
    cp "$f" "$work/script"
    # Errors are worded in another way on each system.
    (cd "$work" && umask 022 && dash ./script 2>/dev/null; echo "status $?") > "$here/$name.out"
    chmod -R u+rwx "$work"
    rm -r "$work"
done
