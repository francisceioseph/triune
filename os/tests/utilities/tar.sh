# tar: a tree goes into an archive and comes out the same.
mkdir -p t/a/b t/empty
echo one > t/one
i=0; while [ $i -lt 200 ]; do echo "line $i of a file longer than a block"; i=$((i + 1)); done > t/a/long
: > t/a/nothing
echo deep > t/a/b/deep
ln -s one t/link
ln -s a/b t/dir
ln t/one t/hard
chmod 755 t/a/b/deep; chmod 700 t/empty; chmod 444 t/one
touch -d 2020-01-02 t/a/long; touch -d 2019-01-02 t/empty
name=t/a/a_directory_whose_name_is_quite_long/and_another_one_inside_it_that_is_long_too/and_then_the_name_of_a_file
mkdir -p ${name%/*}; echo long > $name
longer=t/a/$name$name$name
longer=t/${longer##*/}${longer##*/}${longer##*/}${longer##*/}${longer##*/}
echo longer > $longer
tar -cf t.tar t; echo "$?"
tar tf t.tar | sort
tar -tvf t.tar t/a t/link t/empty | sed 's/^\([^ ]*\) [^ ]*  */\1 /;s/ 2026-[0-9-]* [0-9:]* / /' | sort
mkdir out; tar -xf t.tar -C out; echo "$?"
diff -r t out/t; echo "$?"
ls -lR out | grep -v total | cut -c 1-10 | sort | uniq -c | sed 's/^ *//'
[ out/t/one -ef out/t/hard ]; echo "$?"
[ -L out/t/link ] && [ -L out/t/dir ]; echo "$?"
[ out/t/a/long -nt t/a/nothing ]; echo "$?"
find out/t/a/long -newer out/t/empty
mkdir some; tar xvf t.tar -C some t/a/b t/link 2>&1 | sort; find some | sort
tar -xf t.tar -C some nothing || echo no
tar -c t/one | tar -x -C out -f - ; cat out/t/one
echo no archive, but long enough > no; tar -tf no; [ $? -ne 0 ]; echo "$?"
tar -c -f x.tar missing; [ $? -ne 0 ]; echo "$?"
echo mine > out/t/a/b/deep; tar -xkf t.tar -C out t/a/b/deep; cat out/t/a/b/deep
tar -xmf t.tar -C out t/a/long; [ out/t/a/long -nt out/t/empty ]; echo "$?"
mkdir up; cd up; tar -cf ../up.tar ../t/one; cd ..; tar -tf up.tar
tar; [ $? -ne 0 ]; echo "$?"
