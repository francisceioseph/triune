# sed: addresses, commands and scripts.
printf 'one\ntwo\nthree\nfour\nfive\nsix\n' > f
printf 'seven\neight\n' > g
sed 's/o/0/' f
sed 's/[aeiou]/<&>/g' f
sed -n '2p' f
sed -n '2,4p' f
sed -n '$p' f g
sed -n '/two/,/four/p' f
sed -n '/two/,3p' f
sed -n '/four/,2p' f
sed -n '2,/o/p' f
sed '2,4d' f
sed '2!d' f
sed '/t/!s/$/ -/' f
sed -n '$=' f
sed = f | sed 'N;s/\n/ /'
sed -e 1d -e 's/w/W/' f
sed '3q' f
sed '2{s/t/T/;p;}' f
sed 's/\(.\)\(.\)/\2\1/' f
sed -E 's/(.)(.)/\2\1/' f
sed 's/e/E/2' f
sed 's/e/E/2g' f
echo 'a/b/c' | sed 's,/,:,g'
echo 'a|b' | sed 's|a\|b|x|'
echo 'a,b' | sed 's,a\,b,x,'
echo hello | sed 's/x*/-/g'
echo baaac | sed 's/a*/x/g'
echo baaac | sed 's/a*/x/2'
echo abc | sed 's/b/\n/'
echo abc | sed 's/b/\
/'
echo 'a.b' | sed 's/[.]/\&/'
echo 'a]b' | sed 's/[]]/-/'
echo 'a/b' | sed 's/[/]/-/'
echo hello | sed 'y/el/ip/'
echo 'a/b' | sed 'y/\/b/|c/'
sed '2a\
after two\
and more' f
sed '2i\
before two' f
sed '2,4c\
instead' f
sed '2a after' f
sed '$!N;$!D' f
sed '1!G;h;$!d' f
sed -n 'H;${x;s/\n/,/g;p;}' f
sed ':a;N;$!ba;s/\n/+/g' f
sed -n '/^t/{/w/b end
p
:end
}' f
echo aaa | sed ':x;s/a/b/;t x'
sed '2r g' f
sed 'r missing' g
sed -n 'w out
2w other' f
cat out other
sed -n 's/t/T/w changed' f
cat changed
sed -n 's/t/T/p' f
printf 'a\tb\\c\001\n' | sed -n l
printf '%s' 'a very long line that goes on and on, past the place where sed -n l folds it in two' | sed -n l
printf 'no end' | sed 's/no/an/'
printf 'one\ntwo' | sed '$a\
more'
sed '#n
p' g
sed '#comment
s/e/E/ # another
' g
sed '//d' g; echo "$?"
sed '/two/s//2/' f
sed -n '/T/Ip' f
sed 's/T/x/I' f
sed n\;d f
sed '$!{h;d;};x;G' f
sed '2,3!d;=' f
sed 's/a' f; echo "$?"
sed '{p' f; echo "$?"
sed 'b nowhere' f || echo no label
sed 's/a/\1/' f; echo "$?"
sed p missing g; echo "$?"
echo 'x = 1; y = 2' | sed 's/\([a-z]\) = \([0-9]\)/\2:\1/g'
cat > script <<'.'
# joins lines that end with a backslash
:again
/\\$/{
    N
    s/\\\n//
    b again
}
.
printf 'a\\\nb\\\nc\nd\n' | sed -f script
echo abcd | sed 's/b*/X/2'
sed '2,+1d' f
sed 5,2p f
