# { } and ( ), and redirections around commands.
{ echo one; echo two; } > out
cat out
X=1
{ X=2; }
echo $X
( X=3; echo $X )
echo $X
(exit 6)
echo "status $?"
( echo a; echo b ) | sort
{ echo c; echo d; } | cat
if true; then echo in; fi > out
echo out
cat out
{ cat; echo end; } < out
echo first > out
{ echo second; } >> out
cat out
while true; do cat; break; done < out
case x in x) echo case;; esac > out2
cat out2
{ { echo deep; } > out; echo shallow; } > out2
cat out out2
: > empty
test -f empty && echo made
> empty2
test -f empty2 && echo made too
echo moved > out 
(cd /; echo "a child's directory")
test -f out && echo "still here"
true && { echo yes; false; } || echo no
! { false; } && echo inverted
(echo x; (echo y; (echo z)))
