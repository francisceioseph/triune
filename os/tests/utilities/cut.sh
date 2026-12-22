# cut, tr, basename, dirname and cmp.
printf 'a:b:c:d\nno separator\n:x::\n' > f
cut -d : -f 2 f
cut -d: -f 1,3- f
cut -d : -s -f -2 f
cut -d: -f 3,1 f
cut -c 1-3 f
cut -c 2,4-5 f
cut -b 3- f
printf '1\t2\t3\n' | cut -f 2
cut -c 0 f || echo wrong
cut -c 3-1 f || echo wrong
cut -c x f || echo wrong
cut -f 1 -c 1 f || echo wrong
cut -d : -f 1 missing f; echo "$?"
printf 'no end' | cut -c 1-2
echo Hello, World | tr a-z A-Z
echo Hello, World | tr '[:upper:]' '[:lower:]'
echo Hello, World | tr -d lo
echo Hello, World | tr -d '[:punct:][:space:]'; echo
echo aabbccaa | tr -s a
echo aabbccaa | tr -s ab xy
echo aabbccaa | tr -s ab x
echo Hello, World | tr -cd '[:alpha:]\n'
echo Hello, World | tr -c '[:alpha:]\n' '[_*]'
echo Hello, World | tr -cs '[:alnum:]' '[\n*]'
echo abcdef | tr abc x
echo abcdef | tr a-f '[x*3]yz'
printf 'a\tb\\c\n' | tr '\t\\' '_/'
echo abc | tr '\141\142' '12'
echo a-b | tr - +
echo 'a-b' | tr 'a\-b' 123
echo 'b-c' | tr -d 'a-b'
echo aabb | tr -ds a b
echo '[x]' | tr '[]' '()'
tr || echo wrong
tr z-a b </dev/null; echo "$?"
printf 'a\000b' | tr '\000' '\n'; echo
basename /usr/lib/libc.a .a
basename /usr/lib/
basename / ; basename .a .a
basename a/b b
basename || echo wrong
dirname /usr/lib/
dirname /usr
dirname usr
dirname a//b
dirname /
printf 'one\ntwo\nthree\n' > a
printf 'one\ntwo\nthrow\n' > b
cmp a a; echo "$?"
cmp a b; echo "$?"
cmp -s a b; echo "$?"
cmp -l a b; echo "$?"
printf 'one\ntwo\n' | cmp - a; echo "$?"
cmp a missing; echo "$?"
