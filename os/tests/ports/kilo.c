/* A file for kilo to open: it has what the
 * colors of C depend on, and more lines than the screen. */
#include <stdio.h>

// A line comment, with "quotes" in it.
static const char *names[] = {
	"zero", "one\tand \"two\"", 'c',
};

struct pair {
	int a, b;	/* tabs	inside */
	unsigned long sum;
};

double half = 0.5, big = 123456;

int add(int a, int b) {
	return a + b;
}

/* This comment
   goes on for
   three lines */ int after = 1;

int main(void) {
	int i, total = 0;

	for (i = 0; i < 10; i++) {
		if (i == 5) continue;
		total = add(total, i);
	}
	while (total > 100) total -= 7;
	printf("%d %s\n", total, names[0]);
	return 0;
}

int wide = 1 + 2 + 3 + 4 + 5 + 6 + 7 + 8 + 9 + 10 + 11 + 12 + 13 + 14 + 15 + 16 + 17 + 18 + 19 + 20; // past the edge
char bell = ''; char escape = '';

/* The end */
