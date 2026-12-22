# grep over files, standard input and directories.
cat > f <<'.'
the quick brown fox
Jumps over the lazy dog
the end
a.b*c
foo_bar foo

last
.
cat > g <<'.'
nothing here
the other
.
grep the f; echo "$?"
grep -i THE f g
grep -n '^the' f
grep -v o f
grep -c the f g
grep -l other f g
grep -h the f g
grep -H end f
grep -E 'quick|lazy' f
grep -E '^(a|l)' f
grep 'o\{2\}' f
grep -F 'a.b*c' f
grep -F 'b.c' f; echo "$?"
grep 'a\.b\*c' f
grep -x 'the end' f
grep -x 'the' f; echo "$?"
grep -xE 'the|the end|x' f
grep -w foo f
grep -w bar f; echo "$?"
grep -w o f; echo "$?"
grep -e fox -e dog f
printf 'fox\ndog\n' > list
grep -f list f
grep -F -f list -c f
grep -q the f; echo "$?"
grep -q the f missing; echo "$?"
grep -s the missing; echo "$?"
grep the f missing; echo "$?"
grep '[' f; echo "$?"
cat f | grep -n lazy
cat f | grep last - g
grep '' g
grep -c '^$' f
printf 'no new line' | grep line
grep -E '(foo).*\1' f
grep '\(o\).*\1.*\1' f
mkdir -p d/e
echo the one > d/one
echo the two > d/e/two
echo three > d/e/three
grep -r two d | sort
grep -rl t d | sort
grep '[[:upper:]]' f
grep '[^[:alnum:][:space:]]' f
grep -vc the f
grep -iw JUMPS f
grep -in -e fox f g
