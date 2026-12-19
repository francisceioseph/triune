# $(...) and `...`: splitting, nesting, what may be inside, and status.
echo "$(echo 'a  b'; echo)" $(echo 'a  b') x$(echo 1; echo 2)y
echo `echo one \`echo two\`` "`echo \"q\"`" "$(echo "in $(echo "deep")")"
echo "$(echo ")")" $(case x in x) echo c ;; esac) $( (echo sub) ) $(echo \)) # a comment )
echo "[$(true)]" [$(true)] "$(echo "a   b")"
X=$(exit 3); echo "status $?, [$X]"
X=$(false) Y=1; echo "status $? $Y"
echo $(exit 5) $?
X=$(echo a b) && echo "$X"
for i in $(echo 1 2 3) "$(echo 4 5)"; do echo "<$i>"; done
case $(echo abc) in a*) echo matches ;; esac
f() { echo "f of $1"; Z=changed; return 2; }
Z=kept
X=$(f "$(echo x y)"); echo "$X $? $Z"
X=$(
    echo one   # a ) in a comment
    echo two
)
echo "$X"
echo "$(cat <<END
here $(echo inside)
END
)"
echo $(echo 'f*') '$(echo no)' \$\(x\)
echo "$(echo "$1" | cat) $#"
echo `echo '$1'` `echo '\$1'` "\`"
echo a$(echo b)c"$(echo d)"e
echo "$(echo a; echo; echo b; echo; echo)"
count() { [ $# = 0 ] || { shift; echo "$(count "$@")x"; }; }
count 1 2 3 4 5
