/* <semaphore.h>: counting semaphores without names (ADR-0114). One in memory that
   processes share works between them. sem_post may be called in a signal handler. */
#ifndef _SEMAPHORE_H
#define _SEMAPHORE_H
#include <limits.h>
#include <time.h>
typedef struct { __tword value, waiting; } sem_t;
int sem_init(sem_t *s, int shared, unsigned int value);
int sem_destroy(sem_t *s);
int sem_wait(sem_t *s);
int sem_trywait(sem_t *s);
int sem_timedwait(sem_t *s, const struct timespec *deadline);
int sem_post(sem_t *s);
int sem_getvalue(sem_t *s, int *value);
int sem_clockwait(sem_t *s, clockid_t clock, const struct timespec *deadline);
/* Those with names are files of /tmp, which processes map (shm.c). */
#define SEM_FAILED ((sem_t *)0)
sem_t *sem_open(const char *name, int flags, ...);
int sem_close(sem_t *s);
int sem_unlink(const char *name);
#endif
