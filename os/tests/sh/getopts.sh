# getopts, eval, local, command and other built-ins.
show() {
    OPTIND=1
    while getopts "$opts" o "$@"; do echo "$o [${OPTARG:-none}]"; done
    echo "end $o $OPTIND"
    shift $((OPTIND - 1)); echo "rest $*"
}
opts=ab:c
show -a -b x -c y
show -acb x -- -a
show -bx -b '' -a
show
show - -a
show -a+b c 2> /dev/null
opts=:ab:
show -z -b
show -a -bz -y
set -- -b one two
opts=b:; OPTIND=1; while getopts $opts name; do echo "$name $OPTARG"; done; echo $OPTIND
(OPTIND=1; getopts a x -q; echo "$? $x") 2> /dev/null
X='echo a; Y=2'; eval "$X"; echo $Y; eval; echo $?
eval 'echo "' "'" '"'; Z=Y; eval "echo \$$Z"; eval "f() { echo f\$1; }"; f 1
eval 'false'; echo $?; eval 'for i in 1 2; do' echo '$i; done'
i=out; k=out; unset none
g() { local i=in k none; k=changed; none=1; echo "$i $k"; h; }
h() { echo "h $i"; i=h; }
g; echo "$i $k ${none-unset}"
r() { local n=$1; if [ $n -gt 0 ]; then r $((n - 1)); fi; echo -n $n; }; r 3; echo
for c in cd if g none; do command -v $c; echo $?; done
command -v cat | grep -c cat
cat() { echo mine; }; echo x | cat; echo x | command cat; unset -f cat
command -v none || echo none
V=1; V=2 command eval 'echo $V'; W=1 : ; echo $W
V=3 g > /dev/null; echo $V
mkdir -p d; cd d; echo ${PWD##*/}; cd - > /dev/null; echo ${OLDPWD##*/}
i=5; echo $((i = 3)) $i $((i += 4)) $((i <<= 2)) $((i %= 5)) $((x = y = 2)) $x$y
echo $((i == 3)) $((j = i == 3 ? 7 : 8)) $j $((1 || (j = 1))) $j
i=0; while [ $((i += 1)) -lt 4 ]; do :; done; echo $i
