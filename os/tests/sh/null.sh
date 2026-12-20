# /dev/null, and a command with more than 16 arguments.
echo gone > /dev/null; echo "status $?"
echo gone >> /dev/null
cat < /dev/null; echo "status $?"
cat /dev/null /dev/null; echo "status $?"
echo a | cat > /dev/null
ls /nothing > /dev/null 2>&1 || echo "no such file"
while read line; do echo "$line"; done < /dev/null
test -e /dev/null && echo there
test -f /dev/null || echo "not a file"
test -s /dev/null || echo empty
{ echo one; echo two >&2; } 2> /dev/null
echo 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20 | cat
set -- 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20
cat > count <<'END'
echo "$# $1 ${40}"
END
sh ./count "$@" "$@"
i=0
while test $i -lt 50; do : > "file$i"; i=$((i + 1)); done
sh ./count file*
ls file* | sort | cat > all
printf '%s ' $(cat all); echo
long=0123456789
long=$long$long$long$long$long$long$long$long$long$long
long=$long$long$long$long$long
printf '%s\n' "$long"
sh -c "echo $long | cat"
