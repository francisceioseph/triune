# make: macros, rules, what is out of date, options and errors.
cat > Makefile <<'M'
# A small program, in parts.
CAT = cat
OBJS = a.o b.o \
       c.o
all: prog
prog: $(OBJS)
	$(CAT) $^ > $@
	@echo "made $@ of $? first $<"
.SUFFIXES: .o .x
.x.o:
	sed 's/^/[/;s/$$/]/' $< > $@   # $*
a.o: common
clean:
	-rm -f prog $(OBJS)
.PHONY: all clean
M
for f in a b c; do echo $f > $f.x; done; echo common > common
touch -d 2020-01-01 *.x common
make; echo "$?"; cat prog
make; make prog; echo "$?"
touch -d 2020-01-02 *.o; touch -d 2020-01-03 b.x prog
make -n; make -q; echo "$?"; make; make -q; echo "$?"
touch -d 2020-01-04 *.o prog; touch -d 2020-01-05 common; make -s
make clean; ls
make CAT='cat -u' -s prog; make -n -B CAT=dog prog
# Macros.
cat > m <<'M'
A = one $(B)
B = two
C := $(A)
B = three
D ?= four
D ?= five
C += more
E = x.c y.c z.h
F := $(E:.c=.o) $(E:%.c=lib/%.o)
G != echo from; echo a shell
H = $(I)$(J_$(K))
K = k
J_k = nested
L = a\#b # not here
.SILENT:
show:
	echo '$(A)'; echo "$(C)" "$D"
	echo '$(F)' "$(G)" ${H} '$(L)' '$$' "[$(NONE)]"
	echo "$(FROM_ENV)" $(OVER)
OVER = makefile
M
FROM_ENV=env OVER=env make -f m
OVER=env make -e -f m | tail -n 1
make -f m OVER=line B=other
make -f m 'OVER=two words' | tail -n 1
# The names in a rule.
mkdir -p src obj
echo 1 > src/a.in
cat > n <<'M'
obj/a.out: src/a.in src/a.in m
	@echo '$@' '$<' '$^' '$(@D)' '$(@F)' '$(<F)' '$(^D)'
obj/%.y: src/%.in
	@echo pattern $* '$<' '$@'; cp $< $@
x y: src/a.in ; @echo both $@
	@echo and more
double: one
double: two
	@echo $^
one two:
	@echo need $@
M
make -f n; make -f n obj/a.y; make -f n obj/a.y; make -f n x y double
# Errors.
cat > e <<'M'
all: good bad after
good:
	@echo good
bad:
	@echo before; false; echo not alone
	false
	@echo never
after:
	@echo after
ignored:
	-false
	@echo still
lines:
	@echo one \
	  two; \
	echo three
M
make -f e; echo "$?"; make -k -f e; echo "$?"; make -i -f e bad; echo "$?"
make -f e ignored; echo "$?"; make -f e lines
make -f e none; echo "$?"; make -f missing; echo "$?"
printf 'a: b\n\t@echo a\nb: a\n\t@echo b\n' | make -f -
printf 'a: missing\n\t@echo a\n' | make -f -; echo "$?"
printf 'what is this\n' | make -f - 2> /dev/null; echo "$?"
printf 'x:\n\t@echo half > x; false\n' | make -f - ; ls x
# A make in a make, include, -C and -t.
mkdir sub; printf 'V = none\nall:\n\t@echo sub $(V)\n\techo loud\n' > sub/Makefile
printf 'V = up\nall:\n\t@cd sub; $(MAKE)\n\t@cd sub && $(MAKE) V=mine\n' > r
make -f r 2>&1 | grep -v directory; make -s -f r V='a b' | grep -v directory
make -n -f r | grep -v directory
make -C sub | grep -v directory
echo 'inner: ; @echo inside $(W)' > inc; printf 'W = w\nI = inc\ninclude $(I)\n-include gone\n' > o; make -f o
make -t prog; make -f n -t obj/a.out; ls obj
printf '.DEFAULT:\n\t@echo default $@ $<\n' | make -f - some thing
printf 'all: f1 f2\nf%%: g%%\n\t@echo $@ from $< by $*\ng%%:\n\t@echo $@\n' | make -f -
