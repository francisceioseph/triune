# The built-in '.', and scripts that run scripts.
echo 'echo "in lib: $1"; V=set; return 3; echo never' > lib
. ./lib
echo "status $?, V is $V"
echo 'f() { echo "f of lib2, $1"; }' > lib2
. ./lib2
f here
echo 'echo "$# $1 $2"; W=inner; exit 9' > prog
W=outer
sh ./prog a 'b c'
echo "status $?, W is $W"
sh -c 'echo "$0 $1 $#"' name x y
sh -c 'echo one
echo two; false'
echo "status $?"
echo 'echo from a pipe' | sh
echo 'for i in 1 2; do
echo $i
done' | sh
