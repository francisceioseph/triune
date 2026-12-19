# Words: quotes, splitting, names of files, and comments.
X='a   b'
echo $X "$X" '$X' \$X
echo a\
b "c\
d"
Y=$X
echo "$Y"
E=
echo "[$E]" $E end
set -- $E; echo $#
set -- "$E"; echo $#
set -- x$X"y z"$X; echo "$#: $1|$2|$3|$4"
echo 'a "quoted" word' "it's"
echo a#b # a comment
# only a comment
echo > f1; echo > f2; echo > g1
echo f* [fg]1 'f*' "f"* h*
A=f* ; echo "$A" $A
true; echo $?
false || true; echo $?
echo a;echo b
echo "${X}s" $$x | grep -c x
Z=1 Z2=2
echo $Z$Z2
echo a & wait
echo if then fi do done case esac { } !
