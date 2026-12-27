/* foundation.c: the Foundation classes of libtobjc, TOObject, TOString
   and TOClosure (tobjc/language.md §8).

   Written by hand in the form tobjc emits for a class (ADR-0031): one C
   function per method, whose first parameters are the receiver and the
   selector; a table of methods per class and per metaclass; and the class
   and metaclass as static structures, complete at link time. */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <tobjc.h>

extern const char TO_sel_alloc[], TO_sel_init[], TO_sel_retain[], TO_sel_release[];
extern const char TO_sel_class[], TO_sel_respondsTo_[], TO_sel_description[];
extern const char TO_sel_initWithCString_[], TO_sel_initWithOctets_count_[], TO_sel_initWithJoining_with_[];
extern const char TO_sel_length[], TO_sel_cString[];
extern const char TO_sel_print[];

/* ---- TOObject ---- */

static id TO_cimp_Foundation_TOObject_alloc(Class self, SEL _cmd) {
    return to_alloc(self);
}

static id TO_imp_Foundation_TOObject_init(id self, SEL _cmd) {
    return self;
}

static id TO_imp_Foundation_TOObject_retain(id self, SEL _cmd) {
    return to_retain(self);
}

static void TO_imp_Foundation_TOObject_release(id self, SEL _cmd) {
    to_release(self);
}

static void TO_imp_Foundation_TOObject_dealloc(id self, SEL _cmd) {
    to_free(self);
}

static Class TO_imp_Foundation_TOObject_class(id self, SEL _cmd) {
    return self->isa;
}

static _Bool TO_imp_Foundation_TOObject_respondsTo_(id self, SEL _cmd, SEL sel) {
    return to_responds(self, sel);
}

/* A new string with the name of the receiver's class, which the caller
   releases. */
static struct TOString *TO_imp_Foundation_TOObject_description(id self, SEL _cmd) {
    struct TOString *s = (struct TOString *)to_alloc(&TO_cls_Foundation_TOString);
    const char *name = self->isa->name;
    s->length = (__tword)strlen(name);
    char *chars = malloc((size_t)s->length + 1);
    memcpy(chars, name, (size_t)s->length + 1);
    s->chars = chars;
    return s;
}

static const struct TOMethod TO_methods_Foundation_TOObject[] = {
    {TO_sel_init, (IMP)TO_imp_Foundation_TOObject_init},
    {TO_sel_retain, (IMP)TO_imp_Foundation_TOObject_retain},
    {TO_sel_release, (IMP)TO_imp_Foundation_TOObject_release},
    {TO_sel_dealloc, (IMP)TO_imp_Foundation_TOObject_dealloc},
    {TO_sel_class, (IMP)TO_imp_Foundation_TOObject_class},
    {TO_sel_respondsTo_, (IMP)TO_imp_Foundation_TOObject_respondsTo_},
    {TO_sel_description, (IMP)TO_imp_Foundation_TOObject_description},
};

static const struct TOMethod TO_cmethods_Foundation_TOObject[] = {
    {TO_sel_alloc, (IMP)TO_cimp_Foundation_TOObject_alloc},
};

/* The root metaclass is its own class, and its superclass is the root
   class, so that classes answer the root's instance methods. */
struct TOClass TO_meta_Foundation_TOObject = {
    &TO_meta_Foundation_TOObject,
    -0t1,
    &TO_cls_Foundation_TOObject,
    "TOObject",
    sizeof(struct TOClass),
    1,
    TO_cmethods_Foundation_TOObject,
    NULL,
};

struct TOClass TO_cls_Foundation_TOObject = {
    &TO_meta_Foundation_TOObject,
    -0t1,
    NULL,
    "TOObject",
    sizeof(struct TOObject),
    7,
    TO_methods_Foundation_TOObject,
    NULL,
};

/* ---- TOString ---- */

/* Keeps a copy of the C string s. */
static struct TOString *TO_imp_Foundation_TOString_initWithCString_(struct TOString *self, SEL _cmd,
                                                                    const char *s) {
    self->length = (__tword)strlen(s);
    char *chars = malloc((size_t)self->length + 1);
    memcpy(chars, s, (size_t)self->length + 1);
    self->chars = chars;
    return self;
}

/* Keeps a copy of the n octets at p, any of them zero. */
static struct TOString *TO_imp_Foundation_TOString_initWithOctets_count_(struct TOString *self, SEL _cmd,
                                                                         const char *p, int n) {
    self->length = (__tword)n;
    char *chars = malloc((size_t)n + 1);
    if (chars == NULL)
        abort();
    if (n > 0)
        memcpy(chars, p, (size_t)n);
    chars[n] = 0;
    self->chars = chars;
    return self;
}

/* The octets of a, and those of b after them. */
static struct TOString *TO_imp_Foundation_TOString_initWithJoining_with_(struct TOString *self, SEL _cmd,
                                                                         const struct TOString *a,
                                                                         const struct TOString *b) {
    self->length = a->length + b->length;
    char *chars = malloc((size_t)self->length + 1);
    if (chars == NULL)
        abort();
    memcpy(chars, a->chars, (size_t)a->length);
    memcpy(chars + a->length, b->chars, (size_t)b->length + 1);
    self->chars = chars;
    return self;
}

static int TO_imp_Foundation_TOString_length(struct TOString *self, SEL _cmd) {
    return (int)self->length;
}

static const char *TO_imp_Foundation_TOString_cString(struct TOString *self, SEL _cmd) {
    return self->chars;
}

static void TO_imp_Foundation_TOString_print(struct TOString *self, SEL _cmd) {
    fwrite(self->chars, 1, (size_t)self->length, stdout);
    putchar('\n');
}

static void TO_imp_Foundation_TOString_dealloc(struct TOString *self, SEL _cmd) {
    free((void *)self->chars);
    struct TOSuper super;
    super.receiver = (id)self;
    super.cls = TO_cls_Foundation_TOString.superclass;
    ((void (*)(struct TOSuper *, SEL))to_msgSendSuper)(&super, TO_sel_dealloc);
}

static const struct TOMethod TO_methods_Foundation_TOString[] = {
    {TO_sel_initWithCString_, (IMP)TO_imp_Foundation_TOString_initWithCString_},
    {TO_sel_initWithOctets_count_, (IMP)TO_imp_Foundation_TOString_initWithOctets_count_},
    {TO_sel_initWithJoining_with_, (IMP)TO_imp_Foundation_TOString_initWithJoining_with_},
    {TO_sel_length, (IMP)TO_imp_Foundation_TOString_length},
    {TO_sel_cString, (IMP)TO_imp_Foundation_TOString_cString},
    {TO_sel_print, (IMP)TO_imp_Foundation_TOString_print},
    {TO_sel_dealloc, (IMP)TO_imp_Foundation_TOString_dealloc},
};

struct TOClass TO_meta_Foundation_TOString = {
    &TO_meta_Foundation_TOObject,
    -0t1,
    &TO_meta_Foundation_TOObject,
    "TOString",
    sizeof(struct TOClass),
    0,
    NULL,
    NULL,
};

struct TOClass TO_cls_Foundation_TOString = {
    &TO_meta_Foundation_TOString,
    -0t1,
    &TO_cls_Foundation_TOObject,
    "TOString",
    sizeof(struct TOString),
    7,
    TO_methods_Foundation_TOString,
    NULL,
};

/* ---- TOActor (ADR-0115), the superclass of every actor ---- */

struct TOClass TO_meta_Foundation_TOActor = {
    &TO_meta_Foundation_TOObject,
    -0t1,
    &TO_meta_Foundation_TOObject,
    "TOActor",
    sizeof(struct TOClass),
    0,
    NULL,
    NULL,
};

struct TOClass TO_cls_Foundation_TOActor = {
    &TO_meta_Foundation_TOActor,
    -0t1,
    &TO_cls_Foundation_TOObject,
    "TOActor",
    sizeof(struct TOActor),
    0,
    NULL,
    NULL,
};

/* ---- TOClosure (ADR-0052) ---- */

/* Releases what the closure captured, then frees it as TOObject does. */
static void TO_imp_Foundation_TOClosure_dealloc(struct TOClosure *self, SEL _cmd) {
    if (self->drop != NULL)
        self->drop((id)self);
    to_free((id)self);
}

static const struct TOMethod TO_methods_Foundation_TOClosure[] = {
    {TO_sel_dealloc, (IMP)TO_imp_Foundation_TOClosure_dealloc},
};

struct TOClass TO_meta_Foundation_TOClosure = {
    &TO_meta_Foundation_TOObject,
    -0t1,
    &TO_meta_Foundation_TOObject,
    "TOClosure",
    sizeof(struct TOClass),
    0,
    NULL,
    NULL,
};

struct TOClass TO_cls_Foundation_TOClosure = {
    &TO_meta_Foundation_TOClosure,
    -0t1,
    &TO_cls_Foundation_TOObject,
    "TOClosure",
    sizeof(struct TOClosure),
    1,
    TO_methods_Foundation_TOClosure,
    NULL,
};
