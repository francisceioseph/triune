# while, until, for, break and continue, with numbers.
for i in 1 2 3 4 5; do
    if [ $i = 2 ]; then continue; fi
    if [ $i = 4 ]; then break; fi
    echo $i
done
echo "after, i is $i"
set -- a b c
while [ $# -gt 0 ]; do echo $1; shift; done
set -- a b c
until [ $# = 0 ]; do shift; done
echo "$# left"
for i in 1 2 3; do
    for j in a b c; do
        if [ $j = b ]; then continue 2; fi
        if [ $i = 3 ]; then break 2; fi
        echo $i$j
    done
    echo never
done
echo "$i$j"
while true; do while true; do break 9; done; echo never; done
echo out
while false; do :; done
echo "status $?"
for i in; do echo never; done
echo "status $?"
for i in 1; do false; done
echo "status $?"
while true; do false; break; done
echo "status $?"
until true; do echo never; done
for i in 1 2; do true && continue; echo never; done
for i in 1 2; do { echo $i; break; }; done
while break; do echo never; done
echo "status $?"
f() { for k in x y; do echo $k; return 5; done; }
for i in 1 2; do f; echo "$i $?"; done
for i in 1 2 3; do echo $i; done > out
cat out | while true; do cat; break; done
