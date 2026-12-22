# awk: what other awks do in the same way.
printf 'a b c\n1 2 3\n  lead  trail  \n\nx:y z\n' > f
printf '10 9\n1e2 100\nabc 1\n0x10 16\n+5 5\n .5 0.5\n' > n
echo 'function f(x) { return x "!" }' > p1; echo '{ print f($0) }' > p2; echo l1 > x
awk 'BEGIN { x[1,2]=3; for (k in x) { split(k, p, SUBSEP); print p[1], p[2] } if ((1,2) in x) print "yes"; if (!((2,1) in x)) print "no" }'
awk '{ print NF, $1, $NF }' f
awk '/a/,/2/' f
awk 'NR==2,NR==3 { print NR": "$0 }' f
awk '{ $2 = "X"; print; print NF }' f
awk '{ NF = 2; print; $5 = "e"; print; print NF }' f
awk 'BEGIN { OFS="-" } { $1=$1; print }' f
awk -F: '{ print $2 }' f
awk -F'[: ]' '{ print $2; print NF }' f
awk -F'\t' '{ print $1 }' f
awk 'BEGIN { RS="" } { print NR ": " $1 "|" $NF "|" NF; gsub(/\n/, "/"); print }' f
awk 'BEGIN { RS=" " } { print NR ":" $0 }' f
awk 'BEGIN { RS="[0-9]" } { print NR ":" $0 }' f
awk 'BEGIN { s="hello world"; n=gsub(/o/,"[&]",s); print n, s; sub(/l+/,"\\&",s); print s; gsub(//,"-",s); print s; t="aaa"; print gsub(/x*/,"-",t), t; u="abc"; gsub(/$/,"!",u); print u; gsub(/^/,">",u); print u }'
awk 'BEGIN { print match("foobar", /o+/), RSTART, RLENGTH; print match("x", "y"), RSTART, RLENGTH }'
awk 'BEGIN { n=split("a:b:c",x,":"); print n,x[1],x[3]; n=split("  a  b ",x); print n,x[1],x[2]; n=split("a1b22c",x,/[0-9]+/); print n,x[2],x[3]; print split("",x), length(x) }'
awk 'BEGIN { printf "%d|%5d|%-5d|%05d|%x|%o|%c|%c|%s|%10s|%-10s|%.2s|%e|%g|%f|%%|%i\n", 3.9, 42, 42, 42, 255, 8, 65, "hey", "s", "right", "left", "cut", 1234.5, 0.0001, 3.14159, -7; printf "%*d|%-*s|%.*f\n", 5, 42, 6, "ab", 2, 3.14159; printf("%s %s\n", "a", "b") }'
awk 'BEGIN { print (10 < 9), ("10" < "9"), ("a" < "b"), (1 == 1.0), ("a" == "a"), (x == 0), (x == "") }'
awk 'BEGIN { for (i=0;i<5;i++) { if (i==1) continue; if (i==3) break; print i } while (i>0) i--; print i; do { i++ } while (i<4); print i }'
awk 'function f(n) { return n<2 ? n : f(n-1)+f(n-2) } function g(a,  i) { a[1]="set"; i=5; return i } BEGIN { print f(15); g(z); print z[1]; print g(z) }'
awk 'function g(a) { h(a); } function h(b) { b["x"]=1 } BEGIN { g(q); print length(q), q["x"] }'
awk 'function fill(a, n) { if (n==0) return; a[n]=n*n; fill(a, n-1) } BEGIN { fill(sq, 5); for (i=1;i<=5;i++) printf "%s ", sq[i]; print "" }'
awk 'NR==1 { getline; print "got", $0, NR } NR==3 { getline v; print "v=" v, NR, $0 }' f
awk 'BEGIN { print "b\na" | "sort"; close("sort"); print "done"; system("echo sys"); print "x" > "out"; print "y" >> "out"; close("out"); while ((getline l < "out")>0) print "o:" l }'
awk 'BEGIN { exit 3 } END { print "end" }'; echo $?
awk '{ exit } END { print "end", NR; exit 5 }' f; echo $?
awk '{ print v, FILENAME, FNR, NR }' v=1 n v=2 n
awk 'BEGIN { print ARGC; for (i=0;i<ARGC;i++) print ARGV[i] }' a b=c 'd e'
awk -v 'x=a\tb' 'BEGIN { print x }'
awk 'BEGIN { x = 1; print x " " x+1 " " -1; print 1 " " 2, 3 -1, 2 * 3 "a"; print -2^2, 2^3^2, !0 + 1, 1 - 1 - 1 }'
awk 'BEGIN { x=5; print x++ + ++x, x--, --x, x; $0="3 4"; $1++; print; print $1^2; i=1; print $i++, i }'
awk '/^[a-z] / && !/x/ { print "m", $0 } $0 ~ "1.*3"' f
awk 'BEGIN { x = 3; print x > 2 ? "big" : "small" }' 
awk 'BEGIN { x = 3; print (x > 2 ? "big" : "small"); y = x == 3 ? 1 : 0; print y }'
awk 'BEGIN { print x+0, "[" x "]", length(x); if (!x) print "f" }'
awk 'BEGIN { if (1) print "a"; else print "b"; if (0) { print "c" } else if (1) print "d"
 for (;;) break ; ; print "e" } ; END { }' /dev/null
awk 'BEGIN { x = 1 &&
  1; print x,
  2; if (x)
    print "in"
  else
    print "out" }'
awk 'BEGIN { print ( }'; echo $?
awk 'BEGIN { foo( }'
awk 'BEGIN { foo(1) }'; echo $?
awk '{ print }' /nonexistent; echo $?
awk '{ print length, length() }' f
awk '1' f n
awk 'BEGIN { a["x"]; for (k in a) delete a[k]; print length(a); if (("x" in a) || 1) print "ok" }'
awk 'BEGIN { print (1)(2); print (1,2)(3) }'
awk 'BEGIN { print(1,2) > "/dev/stdout"; print "e" > "/dev/stderr" }'
awk '{ sub(/a/, "Z", $1); print; n = gsub(/[0-9]/, "#"); print n, $0, $2 }' f
awk '{ print $NF-1, $(NF-1), $ NF }' n
awk '!/a/ { print NR }  ! ($1 ~ /b/)' f
awk 'BEGIN { print 2^53, 2^53+1, 2^63, 1e18, 123456789012, -1e15, 0.1*3, 1e300*1e10 }'
awk 'BEGIN { print int(3.9), int(-3.9), int("12abc"), sqrt(16), exp(0), log(1), sin(0), cos(0), atan2(0,-1) }'
awk 'BEGIN { $0 = "a b c"; print NF; $3 = ""; print; print NF; $(1+1) = "Q"; print; NF++; print $0 "|" }'
awk '# c
{ n++ } # x
END { print n } # y' f
awk 'BEGIN { printf "a" ; printf "b\n" }'
awk 'BEGIN { print length("x" 1 2) ; print 1==1 "a"; print "a" > "/dev/null"; print index("foo", "") }'
awk 'BEGIN { a = b = 3; a += b -= 1; print a, b; a ^= 2; print a; a %= 7; print a; a /= 2; print a; print x = 4 }'
awk 'BEGIN { a[1]; a[2]; delete a; print length(a) }'
awk 'BEGIN { r = "^[0-9]+$"; print ("123" ~ r), ("12a" ~ r); print "a.b" ~ /a[.]b/, "\\" ~ /\\/ }'
awk 'BEGIN { while (i < 3) { i++; if (i == 2) continue; print i } ; print "x" i }'
awk 'BEGIN { print (1,2) > "/dev/stdout"; print(1)(2); print (1) (2), 3; print (1,2) in a; if ((1,2) in a) print "no" }'
awk 'BEGIN { print 1 (1,2) }'
printf 'a\\b\\c\n' | awk -F'\\' '{ print $2 }'
printf 'a|b|c\n' | awk -F'|' '{ print $2 }'
printf 'a.b.c\n' | awk -F. '{ print $2 }'
awk 'BEGIN { if (0) ;
else print "e"; do ; while (0); for (i = 0; i < 3; i++) ; print i }'
printf 'a b a c b a\n' | awk '{ for (i=1;i<=NF;i++) c[$i]++ } END { for (w in c) print w, c[w] | "sort"; close("sort"); print "after" }'
awk 'function f(a, b) { a = 5; b[1] = 2; return a b[1] } BEGIN { x = 1; print f(x), x; print f(x) }'
printf 'a;b;c\n' | awk 'BEGIN { RS=";" } { print "[" $0 "]" }'
awk 'BEGIN{printf "%s %s %s\n", "a",
 "b", "c"
}
function f(x)
{
  return x*2
}
BEGIN { print f(4) }'
awk 'BEGIN { "echo a; echo b" | getline x; "echo a; echo b" | getline y; print x y; while (("echo 1; echo 2" | getline z) > 0) s += z; print s; print close("exit 3"), close("nothing") }'
awk 'BEGIN { print "x" | "cat; exit 3"; r = close("cat; exit 3"); print r; r = system("exit 4"); print r }'; echo $?
printf 'hello world\n' | awk '{ gsub(/[aeiou]/, "<&>"); gsub("<", "\\\\&"); print }'
printf 'x\ny\nx\n' | awk '$1 in a { print "dup", $1 } { a[$1] }'
printf 'x\ny z\nx w v\n' | awk 'END { print NR, $0, NF }'
printf 'a1\naa b\nbc\n' | awk '/[[:digit:]]+/ { print "d" } /^[^[:space:]]+$/ { print "w" } /a{2}/ { print "aa" } /(a|b)c/ { print "abc" }'
printf ']\n' | awk '{ print /[\/]/, /[]a]/, /[^]a]/, /[a\]]/, /[\-x]/, "-" ~ /[a\-c]/, "b" ~ /[a\-c]/ }'
awk 'BEGIN { print 1 - -1, 2--1 }'
awk 'BEGIN { x = 3; print x---1, x; print -x, +x, !x, !!x, 1!=2, 1 !=2 }'
awk 'BEGIN { if ("a" > "A") print 1; if ("abc" < "abd") print 2; if (2 < 10) print 3; if ("2" < 10) print 4 }'
awk 'BEGIN { for (i = 0; i in a; i++) ; print i; for ((1 in a); i < 2; i++) print "l" i }'
printf 'q r\n' | awk '{ x = $1 } ; { print x };'
awk 'BEGIN { for (i = 0; i < 2000; i++) s = s "ab"; print length(s); gsub(/a/, "", s); print length(s) }'
awk 'BEGIN { for (i = 0; i < 5000; i++) a[i] = i; n = 0; for (k in a) n += a[k]; print n, length(a); for (i = 0; i < 5000; i += 2) delete a[i]; print length(a) }'
awk 'function d(n) { return n == 0 ? 0 : 1 + d(n - 1) } BEGIN { print d(300) }'
awk 'BEGIN { printf "%5.2f|%-8d|%+d|% d|%#o|%#x|%.3d|%s|%s\n", 3.14159, 5, 5, 5, 8, 255, 7, 1e6, 0.1; printf "%s\n"; }'
printf 'q r\n' | awk '{ $5 = "x"; print; print NF; $0 = "a b"; print NF, $2; NF = 1; print $0 "." }'
FOO=bar awk 'BEGIN { print ENVIRON["FOO"] }'
printf 'a\nb\na\n' | awk '!s[$0]++'
awk 'BEGIN { r = /x/ ; print r "." }'
printf 'a b\n' | awk 'function f(x) { $0 = "n m"; return x } { print f($1), $1 }'
awk 'BEGIN { a["k"] = "foo"; sub(/o/, "0", a["k"]); print a["k"]; $3 = "abc"; sub("b", "[&]", $3); print $0; print NF }'
awk 'BEGIN { print "a" "b" == "ab", 1 " " 2 == 1 }'
awk 'BEGIN { print "a\qb", "\\n", "tab\there", "nul\061" }'
printf 'a\nb\nc\nd\n' | awk '/b/,/b/ { print NR } /c/,0'
awk -f p1 -f p2 x
printf 'a\nb\n' | awk 'END { while ((getline l) > 0) n++; print n + 0, NR }'
printf 'a\nb\n' | awk 'BEGIN { while ((getline l) > 0) n++; print n + 0, NR }'
awk 'BEGIN { while (i++ < 5) { if (i % 2) continue; if (i > 4) break; print i }; do { if (j == 2) break; j++ } while (1); print j }'
awk 'function f() { for (;;) for (k in a) return k; } BEGIN { a["z"]; print f() }'
awk 'function f(a) { a["x"]; return length(a) } BEGIN { print f(q) + 0, length(q) }'
awk "BEGIN { printf \"it's %s\\n\", \"ok\" }"
awk 'BEGIN { a[i++] += 2; a[i++]++; sub(/^/, "z", a[i++]); print i, a[0], a[1], a[2] }'
awk 'BEGIN { x = 1; print (x == (x = 3)), (x + (x = 5)), (x < x++), x }'
awk 'function stop(n) { if (n > 2) exit 7; return n } { print 1 + stop(NR) "." } END { print "end", NR }' f; echo $?
awk 'function g(n) { n = n + 1; return n } NR == 3 { print g(NR), NR, g($1), $1, g(NF), NF }' n
awk 'BEGIN { for (i = 0; i < 300; i++) a[i % 7, i] = i; for (i = 0; i < 300; i += 3) delete a[i % 7, i]; for (i = 0; i < 300; i++) if ((i % 7, i) in a) { n++; s += a[i % 7, i] } print n, s, length(a) }'
awk '{ $3 = $1; $1 = "n"; print $2 "," $3; print } END { $2 = "e"; print; print NF }' f
awk '{ $0 = $2 " " $1; print $1; $2 = ""; print $0 "|" NF }' f
awk 'BEGIN { print 17 % 5, -17 % 5, 17 % -5, 5.5 % 2, 1e12 % 7, 4 % 2 }'
awk 'BEGIN { print 999999999, 1000000000, 123456789 + 0, "1234567890" + 1, "12345678901234567890" + 0, -7 "", 0.0 "" }'
