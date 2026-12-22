# IFS: what separates fields, in expansions and in read.
count() { echo "$#:$1|$2|$3|$4|$5"; }
P=/bin:/usr/bin::x:
IFS=:
count $P
count "$P"
count a:b
count :$P
echo "$*" $*
X='  a b  :  c '
count $X
IFS=' :'
count $X
count $P
X=' : a'
count $X
count x$X
count $X$P
IFS=
count $P "$*"
A="$*"; echo "$A"
IFS=,-
count $(echo a,b-c,,d)
echo "$*"
count ${none:-1,2-3} 1,2
count $((1-3))
unset IFS
count " a  b " c
count $X
echo "$*"
echo "a:b c:d:e" > f
IFS=: read x y z < f; echo "$x|$y|$z"
IFS=: read x y < f; echo "$x|$y"
count a:b "$IFS"
while IFS= read -r line; do echo "[$line]"; done <<'END'
  two  blanks at each side  
a\zb \
	tab
END
echo ' a:b: ' | { IFS=: read x y; echo "[$x][$y]"; }
echo ' a:b:' | { IFS=' :' read x y; echo "[$x][$y]"; }
echo 'a:b:c:' | { IFS=: read x y; echo "[$x][$y]"; }
echo ':a::' | { IFS=: read x y z; echo "[$x][$y][$z]"; }
echo 'a b  ' | { read x; echo "[$x]"; }
echo 'a\ b c' | { read x y; echo "[$x][$y]"; }
IFS=': '; for i in $P; do echo "<$i>"; done
IFS=x; for i in 1x2 $(echo 3x4); do echo $i; done
set -- 1 2 3; echo "$*" "$@"
