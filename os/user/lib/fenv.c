/* fenv.c: <fenv.h>. The flags of a thread, which only feraiseexcept sets. */
#include <fenv.h>
#include "thread.h"

const fenv_t __default_environment;

int feclearexcept(int which) {
    __self()->flags &= ~which;
    return 0;
}

int feraiseexcept(int which) {
    __self()->flags |= which & FE_ALL_EXCEPT;
    return 0;
}

int fetestexcept(int which) {
    return __self()->flags & which;
}

int fegetexceptflag(fexcept_t *flags, int which) {
    *flags = (fexcept_t)fetestexcept(which);
    return 0;
}

int fesetexceptflag(const fexcept_t *flags, int which) {
    which &= FE_ALL_EXCEPT;
    __self()->flags = (__self()->flags & ~which) | ((int)*flags & which);
    return 0;
}

int fegetround(void) {
    return FE_TONEAREST;
}

int fesetround(int how) {
    return how != FE_TONEAREST;
}

int fegetenv(fenv_t *e) {
    e->__flags = (unsigned int)__self()->flags;
    return 0;
}

int fesetenv(const fenv_t *e) {
    __self()->flags = (int)e->__flags;
    return 0;
}

int feholdexcept(fenv_t *e) {
    fegetenv(e);
    return feclearexcept(FE_ALL_EXCEPT);
}

int feupdateenv(const fenv_t *e) {
    int now = fetestexcept(FE_ALL_EXCEPT);
    fesetenv(e);
    return feraiseexcept(now);
}
