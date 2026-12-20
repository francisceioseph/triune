#!/bin/sh
# zForth computes, and the shell tells about it.
limit=5

# Runs a line of Forth, and writes what it writes.
forth() {
    echo "$1" | zforth -q /lib/zforth/core.zf | tail -n 1
}

kind() {
    case $1 in
    *[02468]) echo even ;;
    *) echo odd ;;
    esac
}

n=1
while [ $n -le $limit ]; do
    square=$(forth ": square dup * ; $n square .")
    echo $n squared is $square and $(kind $square)
    n=$((n + 1))
done
