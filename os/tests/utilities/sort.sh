# sort, uniq, head, tail and wc.
printf 'pear 3\napple 10\nfig 2\nApple 7\nfig 2\n' > f
printf 'b:2:x\na:10:y\nc:1:z\na:2:w\n' > g
sort f; sort -r f; sort -u f; sort -f f
sort -k 2 f; sort -k 2n f; sort -k2,2nr f; sort -k 2 -n -r f
sort -t : -k 2 g; sort -t : -k 2n g; sort -t: -k 1,1 -k 2,2nr g
sort -t : -k 3.1 g; sort -k 1.2,1.3 f
sort -n f; printf '10\n9\n-1\n1.5\n1.25\n\nx\n' | sort -n
printf ' b\na\n  c\n' | sort -b; printf ' b\na\n  c\n' | sort
sort -c f; echo "$?"; sort f | sort -c; echo "$?"; sort f | sort -cu; echo "$?"
sort -k 2,2n -u f
sort -o f f; cat f
sort g > h; sort -m f h
sort -k x f; echo "$?"
sort f g - < /dev/null | wc -l | tr -d ' '
printf 'no end' | sort
uniq f; uniq -c f | sed 's/^ *//'; uniq -d f; uniq -u f
printf 'a x\nb x\nc y\n' | uniq -f 1
printf 'ax\nbx\ncy\n' | uniq -s 1
uniq f out; cat out
i=1; while [ $i -le 15 ]; do echo $i; i=$((i + 1)); done > n
head n; head -n 2 n; head -n2 n g; head -c 5 n; tail n; tail -n 2 n; tail -n 0 n
tail -n +14 n; tail -c 5 n; tail -c +33 n; printf 'a\nb' | tail -n 1; echo
head -n 1 missing n; echo "$?"
tail missing; echo "$?"
wc -l < n | tr -d ' '; wc -c n | sed 's/^ *//'; wc n g | tr -s ' ' | sed 's/^ //'
wc -lw n | tr -s ' ' | sed 's/^ //'
