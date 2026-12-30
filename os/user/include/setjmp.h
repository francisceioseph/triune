/* <setjmp.h>: leaving several functions at once (ADR-0073). */
#ifndef _SETJMP_H
#define _SETJMP_H
/* ra, sp and s0 to s9, and g1 to g13, of two words each; and for sigsetjmp the signals
   that were blocked. */
typedef struct {
    __tword registers[38];        /* must be the first */
    int saved;
    unsigned long signals;
} jmp_buf[1];
typedef jmp_buf sigjmp_buf;
int setjmp(jmp_buf env);
_Noreturn void longjmp(jmp_buf env, int value);
/* They save no signals here, as setjmp. */
#define _setjmp setjmp
#define _longjmp longjmp
/* These bring back the signals that were blocked too, if save is not 0. */
void __keep_signals(sigjmp_buf env, int save);
_Noreturn void siglongjmp(sigjmp_buf env, int value);
#define sigsetjmp(buffer, save) (__keep_signals(buffer, save), setjmp(buffer))
#endif
