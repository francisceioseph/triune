# case: patterns, quotes, several patterns, what it runs and its status.
kind() {
    case $1 in
        [0-9]) echo digit ;;
        [0-9]*) echo "begins with a digit" ;;
        a|b|c) echo "a, b or c" ;;
        *.txt) echo "a text: $1" ;;
        "*") echo star ;;
        ?) echo "one octet" ;;
        '') echo empty ;;
        (x\*y) echo "x, star, y" ;;
        [!a-m]*) echo "not in a to m" ;;
        *)
            echo other
            echo "$1"
            ;;
    esac
}
kind 7
kind 7up
kind b
kind note.txt
kind '*'
kind z
kind ''
kind 'x*y'
kind zebra
kind horse
P='h*e'
case horse in $P) echo "a variable is a pattern";; esac
case horse in "$P") echo no;; *) echo "not when quoted";; esac
case horse in x) echo no;; esac
echo "status $?"
case horse in h*) false;; esac
echo "status $?"
case horse in
h*) ;;
esac
echo "status $?"
case "two words" in two\ words) echo one word;; esac
case in in in) echo in;; esac
case esac in (esac) echo esac;; esac
case $# in 0) echo none;; esac
for f in a.c b.h README; do
    case $f in
        *.[ch]) continue ;;
    esac
    echo "left: $f"
done
