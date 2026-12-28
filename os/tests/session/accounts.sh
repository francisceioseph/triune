umask 077
all() { cat /etc/passwd /etc/shadow /etc/group; }
useradd ana
useradd -c 'Bia, of the lab' -d /tmp/bia -g ana -G both,lab -s /bin/bash -u 2000 bia
groupadd lab
useradd -c 'Bia, of the lab' -d /tmp/bia -g ana -G both,lab -s /bin/bash -u 2000 bia
useradd caio
all
ls -ld /home/ana /tmp/bia /etc/passwd /etc/shadow /etc/group
id bia
echo - what is refused
useradd ana
useradd Ana
useradd 9ana
useradd a:b
useradd -u 1000 dora
useradd -u x dora
useradd -c a:b dora
useradd -d home dora
useradd -g nobody dora
useradd -G lab,nobody dora
useradd
groupadd lab
groupadd -g 50 dora
groupdel ana
groupdel root
groupdel none
userdel root
userdel none
usermod -l bia ana
usermod -l toor root
usermod -a ana
usermod ana
usermod -c x none
echo >/etc/shadow.new
useradd dora
rm /etc/shadow.new
su caio -c 'useradd dora; cat /home/ana/x; ls /home/ana'
su caio -c 'sleep 100' &
sleep 1
userdel caio
for p in $(ps -A -o pid=,comm= | grep sleep | cut -c1-5); do kill $p; done
wait
ls /etc
echo - changes
usermod -a -G lab ana
id ana
usermod -G '' -s /bin/sh -c Bia -l bea bia
id bea
usermod -d /home/bea -g bea bea
groupadd -g 70 bea
usermod -d /home/bea -g bea bea
echo mine >/home/ana/x
userdel -r ana
ls /home
userdel -r bea
usermod -G both,lab caio
grep caio /etc/group
userdel caio
ls /home
all
