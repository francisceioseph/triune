# printf, as a program here and a built-in of dash. Messages are worded in
# another way, so they go to /dev/null.
printf '%s|%s|%5s|%-5s|%05d|%+d|% d|%#x|%#o|%.3d|%5.1s|%c|%%\n' a 'b c' x y -42 7 7 255 8 5 hello world
printf 'no new line'; printf '\n'
printf '%s\n' a b c
printf '%s %s\n' 1 2 3
printf '%d|%s|\n'
printf '\101\t\\x\n\018\q\n'
printf '%b|' 'a\tb' 'x\0101y' 'x\101y' 'stop\chere' never; echo
printf '%5b|%-5b|\n' 'a\n' 'b\\'
printf '%d %d %d %i\n' 0x1F 010 "'A" '"b'
for n in abc 12x '' 9223372036854775808; do
    printf '%d\n' "$n" 2>/dev/null; echo "status $?"
done
printf '%*d|%-*d|%.*s|%*d|\n' 5 42 5 42 2 abc -4 7
printf '%d %u %x\n' -9223372036854775808 18446744073709551615 -1
printf '%x %X %o %#X %#x %#o %#.3x\n' 255 255 8 255 0 0 5
printf '%+.3d|% 05d|%8.3d|%-8.3d|%+8.3d|%+05d|%-+5d|\n' 5 5 5 5 5 3 3
printf '%05s|%-05d|%.0d|%.s|%5.s|\n' a 3 0 abc abc
printf -- '-%s\n' a
printf 'plain\n' extra; echo "status $?"
printf '%y\n' 1 2>/dev/null; echo "status $?"
printf 'a%' 2>/dev/null; echo " status $?"
printf 2>/dev/null; echo "status $?"
test $(printf 'a\0b%c' '' | wc -c) -eq 4; echo "octets of 0 $?"
printf '%f|%.2f|%e|%g|%G|%a|%10.3f|%-10.1e|%+g|% g|%010.2f\n' 1.5 2.675 12345.678 1e-10 1e-10 1.5 3.14159 9.99 2 2 -1.5
printf '%g %g %f\n' "'A" '' inf
printf '%g\n' 1.5x 2>/dev/null; echo "status $?"
printf '%.*f|%*.1f\n' 3 2.5 8 2.25
