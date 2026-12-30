/* <setjmp.h>: leaving several functions at once (ADR-0073). */
#ifndef _SETJMP_H
#define _SETJMP_H
/* ra, sp and s0 to s9, and g1 to g13, of two words each. */
typedef __tword jmp_buf[38];
int setjmp(jmp_buf env);
_Noreturn void longjmp(jmp_buf env, int value);
/* They save no signals here, as setjmp. */
#define _setjmp setjmp
#define _longjmp longjmp
#endif
