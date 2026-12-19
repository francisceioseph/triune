# Here-documents, and read.
X=value i=4
cat <<A
x $X $i $((i+1)) $(echo sub) \$i \\ "q" 'q' `echo bt` \a
joined \
line
A
cat <<'A'
x $X \$i $(echo no)
A
cat <<-A
	tabs go
		here too $X
	A
cat <<A; echo after; cat <<B
first
A
second
B
cat <<A | sort
b
a
A
f() { cat <<END; }
in f: $1
END
f one
f two
while read a b c; do echo "[$a][$b][$c]"; done <<A
one two three four
  x   y  

a\ b c\\d e\
f
A
read -r line <<A
  a\ b \d  
A
echo "[$line]"
echo l1 > f
read -r l < f; echo "$l"
echo -n x | { read z; echo "$? $z"; }
{ read a; read b; cat; } <<A
1
2
rest
of it
A
echo "$a $b"
if true; then
    cat <<A
    in an if
A
fi
cat <<"A B"
$X
A B
> empty
read none < empty; echo "$? [$none]"
X=$(cat <<A
quoted "$X"
A
)
echo "$X"
{ echo one line; echo another; } | while read -r a; do echo "got $a"; done
cat <<A
A
echo end
