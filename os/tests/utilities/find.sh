# find and xargs. The order in a directory is that of each system.
mkdir -p t/a/b t/c t/empty
echo one > t/one
echo two > t/a/two.c
echo three > t/a/b/three.c
echo four > t/c/four.h
: > t/c/nothing
ln -s one t/link
ln -s nowhere t/broken
ln -s a t/dir
chmod 755 t/one
chmod 600 t/c/four.h
find t | sort
find t -name '*.c' | sort
find t -iname '*.C' | sort
find t -type d | sort
find t -type l -print | sort
find t -type f -name '*.[ch]' ! -name 'two*' | sort
find t \( -name one -o -name '*.h' \) -print | sort
find t -name one -o -name '*.h' -print | sort
find t -name a -prune -o -type f -print | sort
find t -maxdepth 1 | sort
find t -mindepth 2 -type f | sort
find t -path '*b*' | sort
find t -perm 600
find t -perm -100 -type f
find t -size 0 -type f
find t -size +0c -type f | sort
find t -size 1 -type f | sort
find t -size -6c -type f -size +4c | sort
find t -empty | sort
find -L t -type f | sort
find -L t -type l
find -H t/dir | sort
find t/dir
find t/dir/ | sort
find t -depth -name '*' | sed -n '$p'
find t -links 1 -type f -name one
touch t/new
find t -newer t/one -name new | wc -l | tr -d " "
find t -mtime 0 -type f -name one
find t -mtime +1
find t -name '*.c' -exec echo found {} \; | sort
find t -name one -exec cat {} + -exec echo '[{}]' ';'
find t -name one -exec false \; -print
find t -name one -exec true \; -print
find t -type f -name '*.c' -print0 | tr '\000' '\n' | sort
find t -type f -exec echo {} + | wc -l | tr -d " "
find missing t/one; echo "$?"
find t -name; echo "$?"
find t -nothing; echo "$?"
find t \( -name a; echo "$?"
find t/c -delete; echo "$?"
find t -name '*.c' -delete
find t | sort
printf 'a b\nc "d e" f\\ g\n' | xargs
printf 'a b\nc "d e" f\\ g\n' | xargs -n 1
printf 'a b c d e' | xargs -n 2 echo x
printf 'a b\nc d\ne\n' | xargs -L 2 echo
printf 'a b\n  c "d"\n\ne\n' | xargs -I % echo '<%>' % x
printf 'a b\000c\nd\000' | xargs -0 -n 1 echo
printf '' | xargs echo none
printf '' | xargs -r echo none
printf 'a b' | xargs -n 1 sh -c 'test "$0" = a'; echo "$?"
printf 'a b' | xargs -n 1 sh -c 'exit 255'; echo "$?"
printf 'a b' | xargs missing; echo "$?"
printf 'a "b' | xargs >/dev/null || echo wrong
printf 'aaa bbb ccc ddd' | xargs -s 14 echo
printf 'a b' | xargs cat; echo "$?"
printf 'x\n' | xargs -t echo 2>&1
printf 'a b end c' | xargs -E end
i=0; while [ $i -lt 1500 ]; do echo $i; i=$((i + 1)); done | xargs | wc -w | tr -d " "
