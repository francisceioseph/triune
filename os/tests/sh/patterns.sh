# Patterns: classes, and quotes inside them.
is() { case $1 in $2) printf 'yes %s %s\n' "$1" "$2";; *) printf 'no %s %s\n' "$1" "$2";; esac; }
is a '[[:alpha:]]'; is 1 '[[:alpha:]]'; is 1 '[![:alpha:]x]'; is x '[![:alpha:]]'; is _ '[[:alnum:]_]'
is ' ' '[[:space:]]'; is A '[[:upper:]]*'; is ab. '*[[:punct:]]'; is f '[[:xdigit:]]'
is ']' '[]]'; is ']' '[]a]'; is a '[]a]'; is b '[!]a]'; is - '[a-]'; is b '[a-c]'; is b '[!a-c]'
is '[' '['; is '[a' '[a'; is 'a]' '[a'; is 'a]' 'a]'
is abcabc '*c'; is abcab '*c'; is aXbXc 'a*b*c'; is '' '*'; is '' '?'; is a/b 'a*b'; is a/b 'a?b'
is '*' '\*'; is a '\*'; is '\' '\\'; is 'a\z' 'a\\z'
case b in [a"-"c]) echo in;; *) echo out;; esac
case - in [a"-"c]) echo in;; *) echo out;; esac
case x in "[x]") echo in;; [x]) echo out;; esac
case ']' in ["]"]) echo in;; esac
> a1; > b1; > .h1; > c-1; > '[z'
echo [[:lower:]]1 [!a]1 [ab]? .[!.]* *-* '['* [[]*
