# trap: what is done at a signal and at the end.
trap 'echo end $?' EXIT
trap 'echo usr1 $?' USR1
trap 'echo two' USR2 HUP
kill -USR1 $$; echo after
false; kill -USR1 $$
kill -HUP $$
trap
trap '' HUP; kill -HUP $$; echo ignored
sh -c 'kill -HUP $$; echo so is it here'
(sh -c 'kill -USR1 $$; echo never'; echo $?) 2> /dev/null
trap - HUP USR2; trap
(trap 'echo inner end' EXIT; echo inside; exit 3); echo $?
(echo no trap of the parent)
X=$(trap 'echo out' EXIT; echo in); echo $X
f() { trap 'echo from f' USR2; }; f; kill -USR2 $$
for i in 1 2 3; do echo $i; trap 'break' USR2; kill -USR2 $$; echo never; done
g() { trap 'return 7' USR2; kill -USR2 $$; echo never; }; g; echo $?
trap 'echo got it; done=1' USR2
sleep 100 & child=$!
(sleep 1; kill -USR2 $$) &
wait $child; echo $((($? > 128))) $done
kill $child
wait $child; echo $?
trap 'X=1; exit' USR2
sh -c 'trap "echo bye; exit 4" TERM; kill -TERM $$; echo never'; echo $?
sh -c 'trap "exit 5" EXIT; exit 1'; echo $?
sh -c 'trap "echo last" EXIT; false'; echo $?
sh -ec 'trap "echo last $?" EXIT; false; echo never'; echo $?
sh -c 'trap "echo last" 0; nosuch=${none?x}; echo never' 2> /dev/null; echo $?
trap 'echo x' NOSUCH 2> /dev/null || echo wrong
exit 6
