# Functions: arguments, status, return, what they change, and recursion.
greet() {
    echo "hello $1, $# arguments, in $0"
    who=$1
}
greet Ada Lovelace
echo "$who $# $1"
seven() { return 7; }
seven
echo "status $?"
last() { false; }
last
echo "status $?"
early() {
    for i in 1 2 3; do
        if [ $i = 2 ]; then return 4; fi
        echo "step $i"
    done
    echo never
}
early || echo "early gave $?"
back() { true; return; }
back && echo "return keeps the status"
X=outside
show() { echo "X is $X"; }
X=inside show
show
change() { X=changed; }
change
show
# A function with a subshell as its body changes nothing here.
alone() ( X=alone; echo "X is $X"; exit 3 )
alone
echo "status $?, X is $X"
# It calls itself.
each() {
    if [ $# = 0 ]; then return; fi
    echo "$# $1"
    shift
    each "$@"
    echo "back with $#"
}
each a b c d e f g h
# A function takes the place of a program, and can be defined again.
cat() { echo "my cat: $1"; }
cat file
cat() { echo "my second cat"; }
cat file
unset -f cat
echo real | cat
# One defined in a function; one line; redirections of a call.
outer() { inner() { echo "inner of $1"; }; }
outer
inner x
greet Bob > out
cat out
out() { echo one; echo two; } > out2
out
cat out2
show | cat
greet pipe | cat
echo "who is $who"
if seven; then echo yes; else echo "no, $?"; fi
