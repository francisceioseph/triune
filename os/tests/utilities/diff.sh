# diff: commands, hunks, options and directories.
printf '1\n2\n3\n4\n5\n6\n7\n8\n9\n10\n11\n12\n' > a
sed '3d' a > b; diff a b; echo "$?"
sed '3a\
new' a > b; diff a b; echo "$?"
sed 's/5/five/;s/6/six/' a > b; diff a b
sed '1d;$d' a > b; diff a b; diff -u a b | sed 's/	.*//'
sed 's/2/two/;s/11/eleven/' a > b; diff -u a b | sed 's/	.*//'; diff -U 1 a b | sed 's/	.*//'
diff -U 0 a b | sed 's/	.*//'
diff a a; echo "$?"
diff -u a /dev/null | sed 's/	.*//'
diff /dev/null a | head -n 3
printf 'one\ntwo' > c; printf 'one\ntwo\n' > d
diff c d; diff -u c d | sed 's/	.*//'
printf 'a  b\nC\n' > e; printf 'a b\nc\n' > f
diff -b e f; diff -bi e f; echo "$?"; diff -w e f
diff -q a b; echo "$?"
sed -n 1,3p a | diff - a
mkdir -p x/s y/s y/only
echo 1 > x/one; echo 2 > y/one; echo same > x/same; echo same > y/same
echo x > x/s/f; echo y > y/s/f; echo z > x/left; echo z > y/right
diff x y; echo "$?"
diff -r x y; diff -rq x y; diff -rN x y
diff -ru x y | sed 's/	.*//'
diff x/one y; diff a missing; echo "$?"
printf 'void f() {\n    a;\n}\n\nvoid g() {\n    b;\n}\n' > p
printf 'void f() {\n    a;\n}\n\nvoid h() {\n    c;\n}\n\nvoid g() {\n    b;\n}\n' > q
diff p q; diff -u q p | sed 's/	.*//'
# Whatever the changes, the hunks make one file into the other.
i=1
seed=7
while [ $i -le 6 ]; do
    : > m; : > n
    k=0
    while [ $k -lt 30 ]; do
        seed=$(((seed * 1103 + 12345) % 65536)); v=$((seed / 16 % 5))
        w=$((seed / 512 % 8))
        [ $w -ne 0 ] && echo "$v" >> m
        [ $w -ne 1 ] && echo "$v" >> n
        k=$((k + 1))
    done
    diff -U 100 m n > hunk
    sed '1,3d;/^-/d;s/^.//' hunk | cmp - n
    sed '1,3d;/^+/d;s/^.//' hunk | cmp - m
    # As few as there can be.
    grep -c '^[-+]' hunk
    i=$((i + 1))
done
