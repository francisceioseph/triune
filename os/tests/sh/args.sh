# $0, $1 and the others, shift and set. Run with: one "two words" "" four
echo "$# arguments"
echo "[$1] [$2] [$3] [$4] [$5]"
for a in "$@"; do echo "<$a>"; done
for a in $@; do echo "($a)"; done
for a; do echo "{$a}"; done
echo "all: $*"
echo "x$@y"
shift
echo "$# left, first $1"
shift 2
echo "$# left, first $1"
set -- a b c d e f g h i j k
echo "$# ${#} $10 ${10} ${11}"
set --
echo "$# [$1] [$@]"
for a in "$@"; do echo never; done
for a in "" "$@"; do echo "only [$a]"; done
test "$@" || echo "no arguments, not an empty one"
set -- "$@" 'a*' '$x'
echo "$2 $1"
