# set, and the options of the shell.
echo "a $-" | grep -c '[efux]'
set -- -x b; echo "$1 $#"
set -f; echo *; set +f; echo scr*
set a 'b c'; echo "$# $2"
set -u; (echo $none; echo never) 2> /dev/null; echo $?; echo "${none-ok}" "$@" $*; set +u
set -C; echo one > f; (echo two > f) 2> /dev/null; echo $?; cat f; echo three >| f; cat f; echo x > /dev/null; set +C
set -a; V=1; set +a; W=2; sh -c 'echo $V $W'
(set -x; A='1 2'; echo "$A" b; for i in 1; do :; done) 2>&1
(PS4='> '; set -x; echo c) 2>&1
sh -c 'echo $-' | grep -c e; sh -ec 'false; echo never'; echo $?
sh -e -c 'echo "$0 $1"; false; echo never' name one; echo $?
sh -n -c 'echo never'; echo $?
sh -nc 'if' 2> /dev/null; echo $?
set -o noglob; echo *; set +o noglob
echo 'echo "$@"; echo $#' | sh -s x 'y z'
echo open <> g >&0; cat g
# What ends under set -e, and what does not.
try() { sh -ec "$1; echo after"; echo "= $?"; }
try 'false'
try 'false || true'
try 'false && true'
try 'true && false'
try '! true'
try '! false'
try 'if false; then :; fi'
try 'while false; do :; done'
try 'until true; do :; done'
try 'f() { false; echo in; }; f'
try 'f() { false; echo in; }; if f; then echo yes; fi'
try 'f() { false; echo in; }; f || echo no'
try '(false; echo in)'
try '(false; echo in) || echo no'
try 'x=$(false)'
try 'echo $(false)'
try 'false | true'
try 'true | false'
try '{ false && true; }'
try 'for i in 1 2; do test $i = 1; done'
try 'eval false'
try 'case x in x) false;; esac'
try ': < /none' 2> /dev/null
try 'f() { return 3; }; f'
try 'false & wait'
readonly R=1; (R=2; echo never) 2> /dev/null; echo $? $R; (unset R) 2> /dev/null; echo $R
readonly > f; while read x; do case $x in *R=*) echo "$x";; esac; done < f
X="it's"; set > f; export X; export -p >> f
while read -r x; do case $x in X=* | "export X="*) echo "$x";; esac; done < f
