/* <fenv.h>: the environment of real numbers (C11 §7.6). Arithmetic rounds to the
   nearest and raises no exception, which math_errhandling says too: the flags here
   are those that feraiseexcept sets, one set for each thread. */
#ifndef _FENV_H
#define _FENV_H
#define FE_INVALID 1
#define FE_DIVBYZERO 4
#define FE_OVERFLOW 8
#define FE_UNDERFLOW 16
#define FE_INEXACT 32
#define FE_ALL_EXCEPT 61
#define FE_TONEAREST 0
typedef unsigned int fexcept_t;
typedef struct { unsigned int __flags; } fenv_t;
extern const fenv_t __default_environment;
#define FE_DFL_ENV (&__default_environment)
int feclearexcept(int which);
int feraiseexcept(int which);
int fetestexcept(int which);
int fegetexceptflag(fexcept_t *flags, int which);
int fesetexceptflag(const fexcept_t *flags, int which);
int fegetround(void);
int fesetround(int how);
int fegetenv(fenv_t *e);
int fesetenv(const fenv_t *e);
int feholdexcept(fenv_t *e);
int feupdateenv(const fenv_t *e);
#endif
