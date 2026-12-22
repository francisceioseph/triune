# ${...}: values that take the place of others, lengths, and parts of patterns.
unset A; E=; X='a b'; N=5
echo "1 [${A-x y}] [${A:-x}] [${E-x}] [${E:-x}] [${X:-x}]"
echo "2 [${A+x}] [${E+x}] [${E:+x}] [${X:+x}]"
echo "3 [${A=new}] [$A] [${E:=full}] [$E]"
count() { echo "$#:$1|$2|$3"; }
unset A; E=
count ${A:-x y}
count "${A:-x y}"
count ${A:-"x y" z}
count ${A:-'x y'}
count ${A:-$X}
count ${A:-"$X"}
count "${A:-"$X"}"
count "${A-it's}"
count ${E}
count "${E}"
count ${E:+x}
count "${E:+x}"
count ${A-} b
count "${1+"$@"}"
count ${1+"$@"}
count ${10-ten} ${5-five} ${1}0
echo "lengths ${#X} ${#A} ${#} ${#1} ${#N}"
P=/usr/local/lib/libx.so.1
echo "${P##*/} ${P%/*} ${P#*/} ${P%%.*} ${P%.*} ${P#none} ${P%"*"} ${P##*}"
S='a*b*c'
echo "${S#*'*'} ${S#*\*} ${S%"*"*} ${S%%"*"*} ${S#"a*"}"
Q=b; echo "${S#*$Q}" "${S%"$Q"*}"
echo ${A:-$(echo inner; echo two)} ${A:-$((1 + 2))} "${A:-`echo old`}"
echo ${A:-${B:-${C:-deep}}} "${A:-${B-}}." ${A:-a}b${E:-c}
echo "${A:-a\}b}" ${A:-a\ \ b} "${A:-\$X \"q\"}" "${A:-#}"
echo ${A:-{x}} "$N${N}$N"
cat <<END
${A:-in a "document"} ${N%5}6 ${#X}
END
V=${A:-one   two}; echo "$V"
(echo "${A?}") 2>/dev/null; echo $?
(echo "${A:?it is missing}"; echo never) 2>/dev/null; echo $?
echo "${N:?}" ${A:-
}lines
case ${P##*.} in 1) echo one;; esac
echo $(( ${N} * ${A:-3} + ${#X} ))
echo $- | grep -c z
HOME=/home/me; echo ~ ~/x "~" ~nobody-like/x a~ \~ ~"/x"
D=~/a:~:b~; echo $D
echo ${A:-~/z} x=~
