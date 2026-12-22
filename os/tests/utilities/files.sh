# mkdir, rm, mv, cp, touch, ls and test.
mkdir -p a/b/c a/b; echo "$?"
mkdir a; echo "$?"
mkdir -m 700 -p p/q; ls -ld p/q | cut -c 1-10
mkdir -p a/b/c/; echo "$?"
echo one > one; echo two > two
cp one two a; ls a
cp -r a z; ls -R z
cp one two missing; echo "$?"
chmod 640 one; touch -d 2020-02-03T04:05:06Z one
cp -p one kept; ls -l kept | cut -c 1-10
find kept -newer two; [ kept -nt two ]; echo "$?"; [ kept -ot two ]; echo "$?"
touch -r one two; [ one -nt two ]; echo "$?"; [ one -ef one ]; echo "$?"
touch -c none; [ -e none ]; echo "$?"
rm missing; echo "$?"
rm -f missing; echo "$?"
rm -f; echo "$?"
rm a; echo "$?"
rm -rf a missing; echo "$?"; [ -d a ]; echo "$?"
echo y | rm -i kept; [ -e kept ]; echo "$?"
echo n | rm -i two; [ -e two ]; echo "$?"
mv -f one 1; echo y | mv -i 1 two; cat two; ls
echo n > n; mv -n n two; cat two; ls n
mkdir d; mv n two d/; ls d
rm -r z/. ; echo "$?"
rm -r z
touch .hidden b c; ln -s d link; ln -s none broken; chmod +x b
ls; ls -a; ls -A
ls -F
ls -d d link
ls link
ls -r
ls d .
ls b d c
ls missing b || echo wrong
printf 12345 > big; printf 1 > small; ls -S big small b
touch -d 2001-01-01 old; touch -d 2002-01-01 new; touch -d 2003-01-01 newer
ls -t old new newer; ls -tr old new newer
ls -1A d
[ -r b ] && [ -w b ] && [ -x b ]; echo "$?"
[ -x c ]; echo "$?"
[ -c /dev/null ]; echo "$?"
[ -p b ]; echo "$?"
[ -t 0 ] < /dev/null; echo "$?"
[ -u b ] || [ -g b ] || [ -k b ]; echo "$?"
[ a '<' b ]; echo "$?"; [ a '>' b ]; echo "$?"
[ -n "$x" ]; echo "$?"; [ "$x" ]; echo "$?"
[ -r missing ]; echo "$?"
