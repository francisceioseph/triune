# Redirections of descriptors, what lasts, and exec.
{ echo out; echo err >&2; } 2> e > o; cat o e
{ echo out; echo err >&2; } > b 2>&1; cat b
{ echo out; echo err >&2; } 2>&1 > b | cat; cat b
ls /nofile 2> e || echo "ls failed"
[ -s e ] && echo "and said why"
echo hi 3> t >&3; cat t
echo more 2>> e >> t; cat t
{ echo three >&3; echo one; } 3> t; cat t
f() { echo "f out"; echo "f err" >&2; }
f 2> e; cat e
f > all 2>&1
f 2>&1 | sort
cat 0< t
cat 3< t <&3
echo lost > o 2>&1 1> t; cat o; cat t
cd /nodir 2> e || echo "cd failed"
nosuch 2> e; echo "nosuch gave $?"
: > o; : 2> o; test -f o && echo made
{ { echo a; echo b >&2; } 2>&1; echo c >&2; } 2> e; cat e
X=$(echo caught 2>&1 >&2) 2> all; echo "[$X]"
for i in 1 2; do echo $i; echo e$i >&2; done > o 2> e; cat o e
echo 2 >o; cat o
echo x2>o; cat o
(exec echo "a program took the place of the child"; echo never)
exec 4> four
echo "to four" >&4
exec 4>&-
cat four
{ echo no >&4; } 2> all || echo "4 is closed"
(exec > o; echo one; echo two); cat o
exec 2> e
nosuch
[ -s e ] && echo "e has it"
exec < four
read x; echo "read $x"
