# Fifos: pipes with a name.
umask 022
mkfifo p
mkfifo -m 600 q
ls -F
ls -l p q | cut -c1-10
[ -p p ] && echo a fifo
[ -f p ] || echo not a file
[ -p fifo.missing ] || echo none
find . -type p | sort
echo through it > p &
cat p
wait
(echo one; echo two) > q &
while read line; do echo "got $line"; done < q
wait
mkfifo p || echo there is one
mkfifo -m 9 r 2>/dev/null || echo no mode
tar cf t.tar p 2>/dev/null
rm p q t.tar
ls
