# A little of everything, one thing inside another.
x=abc; unset u
echo "${x#"a"}" "${u:-"}"}" ${u:-"}"} "${u:-$(echo ")")}" $((${#x}+1)) ${u:-'}'} "${x%c}d"
cat <<E1
${u:-"q"} ${u:-'s'} ${x#a} "${x}" \${x} $((1+${#x})) `echo b`
E1
echo "a${u:+b}c" 'a'"${x}"'b' ${x}${x} ${u:-a}${u:-b c}${x}
echo $(case a in a) echo in;; esac) $(echo "$(echo "${u:-"in ner"}")")
f() { local x=1 u; echo $x ${u-unset}; unset x; echo ${x-gone}; x=2; }; f; echo $x
f() { return; }; false; f; echo $?
f() { false; return; }; f; echo $?
for i; do echo "<$i>"; done
set -- "$@" "a  b"; echo $#; echo "$*"; IFS=+; echo "$*" $*; unset IFS
set -- ; echo "$#" "$@" "x$@y" ; for i in "$@"; do echo never; done
n=0; while :; do n=$((n+1)); [ $n = 3 ] && continue; [ $n = 5 ] && break; echo $n; done
until [ $n = 0 ]; do n=$((n-1)); done; echo $n
i=10; echo $((i>5?i:0)) $((-7/2)) $((-7%3)) $((07+0x1f)) $((~0)) $((!i)) $((i-=3)) $((i*2-1)) $(( (i=1) + i ))
echo a | (read y; echo "got $y") ; echo b | { read y; echo $y; }
{ echo x; echo y; } > o; cat o; cat < o > p; cat p
echo "$(echo a; echo; echo)" "`echo \`echo n\``" "$(printf 'a\nb\n\n')"
x='*'; echo "$x" ; set -f; echo $x; set +f
x="a'b\"c"; echo "$x" "${x#*\'}" "${x%\"*}"
export Z=1; sh -c 'echo $Z; Z=2'; echo $Z; Z=3 sh -c 'echo $Z'; echo $Z
eval "a=1; b=2"; echo $a$b; c=a; eval d=\$$c; echo $d
true && false || echo both; ! true; echo $?
if ! false; then echo yes; fi; if (exit 3); then :; else echo $?; fi
echo 1 2>&1 >/dev/null; { echo e >&2; } 2>&1 | cat
exec 3>q; echo to3 >&3; exec 3>&-; cat q; exec 4<q; read l <&4; echo $l; exec 4<&-
v=$(false); echo $?; v=$(exit 4) w=$(exit 5); echo $?; echo $(exit 6) $?
a=1 b=$a; echo $b; a=2 b=$a eval 'echo $b'
: ${dflt:=val}; echo $dflt; : "${dflt2:="v  w"}"; echo "$dflt2"
[ -n "$x" -a -n "$dflt" ] && echo t; test ! -d /none && echo nd
y=${x:-"a"b'c'}; echo "$y"; y=${u:-"a"b'c'}; echo "$y"; y="${u:-"a"b'c'}"; echo "$y"
echo ${u:=a b} "$u"; echo ${#u}; unset u; echo "${u:-\"}" "${u:-\z}" ${u:-\a}
trap 'echo T' EXIT; (exit 2); trap; trap - EXIT; f() { trap 'echo ff' EXIT; }; f; echo mid
while read a b; do echo "$b,$a"; done <<X
1 2
3 4 5
X
g() { case $1 in -*) echo opt ;; [0-9]*) echo num;; "") echo empty;; *) echo other; esac; }; g -a; g 1; g ""; g z
echo ${x+"a b"} ${x+a b} ${x+\'}; echo $'' "$" $ a$ "a$" "$%"
