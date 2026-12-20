/* <setjmp.h>: leaving several functions at once (ADR-0073). */
#ifndef _SETJMP_H
#define _SETJMP_H
/* ra, sp and s0 to s9. */
typedef __tword jmp_buf[12];
int setjmp(jmp_buf env);
_Noreturn void longjmp(jmp_buf env, int value);
#endif
