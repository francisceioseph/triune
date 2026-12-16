/* runtime.c: a test of libtobjc, written by hand in the form tobjc emits
   (ADR-0031). Classes Animal and Dog, and one line of output per check. */
#include <stdio.h>
#include <tobjc.h>

extern const char TO_sel_alloc[], TO_sel_init[], TO_sel_retain[], TO_sel_release[];
extern const char TO_sel_dealloc[], TO_sel_respondsTo_[], TO_sel_description[];
extern const char TO_sel_print[], TO_sel_cString[], TO_sel_length[];
extern const char TO_sel_initWithName_[], TO_sel_name[], TO_sel_speak[], TO_sel_legs[];
extern const char TO_sel_count[], TO_sel_far[], TO_sel_sumOf_b_c_d_e_f_g_[];
extern const char TO_sel_fly[];

extern struct TOClass TO_cls_Test_Animal, TO_meta_Test_Animal;
extern struct TOClass TO_cls_Test_Dog, TO_meta_Test_Dog;

/* ---- class Animal : TOObject ---- */

struct Test_Animal {
    struct TOObject super;
    const char *_name;
};

static long animals;

static struct TOString TO_str_Test_0 = {{&TO_cls_Foundation_TOString, -0t1}, 3, "..."};
static struct TOString TO_str_Test_1 = {{&TO_cls_Foundation_TOString, -0t1}, 4, "Woof"};

static struct Test_Animal *TO_imp_Test_Animal_initWithName_(struct Test_Animal *self, SEL _cmd,
                                                            const char *name) {
    struct TOSuper super;
    super.receiver = (id)self;
    super.cls = TO_cls_Test_Animal.superclass;
    ((id (*)(struct TOSuper *, SEL))to_msgSendSuper)(&super, TO_sel_init);
    self->_name = name;
    animals = animals + 1;
    return self;
}

static const char *TO_imp_Test_Animal_name(struct Test_Animal *self, SEL _cmd) {
    return self->_name;
}

static struct TOString *TO_imp_Test_Animal_speak(struct Test_Animal *self, SEL _cmd) {
    return &TO_str_Test_0;
}

static long TO_imp_Test_Animal_legs(struct Test_Animal *self, SEL _cmd) {
    return 4;
}

/* A 64-bit result, beyond 32 bits. */
static long TO_imp_Test_Animal_far(struct Test_Animal *self, SEL _cmd) {
    return 5000000000L;
}

/* Seven arguments: four in a2-a5, three on the stack. */
static long TO_imp_Test_Animal_sumOf_b_c_d_e_f_g_(struct Test_Animal *self, SEL _cmd, long a,
                                                  long b, long c, long d, long e, long f,
                                                  long g) {
    return a + 10 * b + 100 * c + 1000 * d + 10000 * e + 100000 * f + 1000000 * g;
}

static void TO_imp_Test_Animal_dealloc(struct Test_Animal *self, SEL _cmd) {
    printf("%s leaves\n", self->_name);
    animals = animals - 1;
    struct TOSuper super;
    super.receiver = (id)self;
    super.cls = TO_cls_Test_Animal.superclass;
    ((void (*)(struct TOSuper *, SEL))to_msgSendSuper)(&super, TO_sel_dealloc);
}

static long TO_cimp_Test_Animal_count(Class self, SEL _cmd) {
    return animals;
}

static const struct TOMethod TO_methods_Test_Animal[] = {
    {TO_sel_initWithName_, (IMP)TO_imp_Test_Animal_initWithName_},
    {TO_sel_name, (IMP)TO_imp_Test_Animal_name},
    {TO_sel_speak, (IMP)TO_imp_Test_Animal_speak},
    {TO_sel_legs, (IMP)TO_imp_Test_Animal_legs},
    {TO_sel_far, (IMP)TO_imp_Test_Animal_far},
    {TO_sel_sumOf_b_c_d_e_f_g_, (IMP)TO_imp_Test_Animal_sumOf_b_c_d_e_f_g_},
    {TO_sel_dealloc, (IMP)TO_imp_Test_Animal_dealloc},
};

static const struct TOMethod TO_cmethods_Test_Animal[] = {
    {TO_sel_count, (IMP)TO_cimp_Test_Animal_count},
};

struct TOClass TO_meta_Test_Animal = {
    &TO_meta_Foundation_TOObject, -0t1, &TO_meta_Foundation_TOObject, "Animal",
    sizeof(struct TOClass), 1, TO_cmethods_Test_Animal, NULL,
};

struct TOClass TO_cls_Test_Animal = {
    &TO_meta_Test_Animal, -0t1, &TO_cls_Foundation_TOObject, "Animal",
    sizeof(struct Test_Animal), 7, TO_methods_Test_Animal, NULL,
};

/* ---- class Dog : Animal ---- */

struct Test_Dog {
    struct Test_Animal super;
    long _tricks;
};

/* Overrides speak, and also sends it to super. */
static struct TOString *TO_imp_Test_Dog_speak(struct Test_Dog *self, SEL _cmd) {
    struct TOSuper super;
    super.receiver = (id)self;
    super.cls = TO_cls_Test_Dog.superclass;
    struct TOString *s =
        ((struct TOString * (*)(struct TOSuper *, SEL)) to_msgSendSuper)(&super, TO_sel_speak);
    printf("(Animal says %s)\n", s->chars);
    return &TO_str_Test_1;
}

static const struct TOMethod TO_methods_Test_Dog[] = {
    {TO_sel_speak, (IMP)TO_imp_Test_Dog_speak},
};

struct TOClass TO_meta_Test_Dog = {
    &TO_meta_Foundation_TOObject, -0t1, &TO_meta_Test_Animal, "Dog",
    sizeof(struct TOClass), 0, NULL, NULL,
};

struct TOClass TO_cls_Test_Dog = {
    &TO_meta_Test_Dog, -0t1, &TO_cls_Test_Animal, "Dog",
    sizeof(struct Test_Dog), 1, TO_methods_Test_Dog, NULL,
};

/* ---- the checks ---- */

static id make(Class cls, const char *name) {
    id obj = ((id (*)(Class, SEL))to_msgSend)(cls, TO_sel_alloc);
    return ((id (*)(id, SEL, const char *))to_msgSend)(obj, TO_sel_initWithName_, name);
}

int main(void) {
    /* The offsets that msgsend.s uses. */
    printf("offsets: %zu %zu %zu\n", offsetof(struct TOObject, refcount),
           offsetof(struct TOClass, cache), offsetof(struct TOClass, cache_size));

    id nothing = NULL;
    printf("nil: %ld %ld %d\n", ((long (*)(id, SEL))to_msgSend)(nothing, TO_sel_legs),
           ((long (*)(id, SEL))to_msgSend)(nothing, TO_sel_far),
           ((id (*)(id, SEL))to_msgSend)(nothing, TO_sel_speak) == NULL);

    id rex = make((Class)&TO_cls_Test_Dog, "Rex");
    id tom = make((Class)&TO_cls_Test_Animal, "Tom");
    printf("count: %ld\n", ((long (*)(Class, SEL))to_msgSend)((Class)&TO_cls_Test_Dog, TO_sel_count));

    struct TOString *says = ((struct TOString * (*)(id, SEL)) to_msgSend)(rex, TO_sel_speak);
    ((void (*)(struct TOString *, SEL))to_msgSend)(says, TO_sel_print);
    says = ((struct TOString * (*)(id, SEL)) to_msgSend)(tom, TO_sel_speak);
    ((void (*)(struct TOString *, SEL))to_msgSend)(says, TO_sel_print);

    printf("inherited: %s has %ld legs\n", ((const char *(*)(id, SEL))to_msgSend)(rex, TO_sel_name),
           ((long (*)(id, SEL))to_msgSend)(rex, TO_sel_legs));
    printf("64-bit: %ld\n", ((long (*)(id, SEL))to_msgSend)(rex, TO_sel_far));
    printf("stack: %ld\n",
           ((long (*)(id, SEL, long, long, long, long, long, long, long))to_msgSend)(
               rex, TO_sel_sumOf_b_c_d_e_f_g_, 1, 2, 3, 4, 5, 6, 7));

    _Bool (*responds)(id, SEL, SEL) = (_Bool (*)(id, SEL, SEL))to_msgSend;
    printf("responds: %d %d %d\n", responds(rex, TO_sel_respondsTo_, TO_sel_legs),
           responds(rex, TO_sel_respondsTo_, TO_sel_fly),
           responds((id)&TO_cls_Test_Dog, TO_sel_respondsTo_, TO_sel_count));

    struct TOString *d = ((struct TOString * (*)(id, SEL)) to_msgSend)(rex, TO_sel_description);
    printf("description: %s, %d octets\n",
           ((const char *(*)(struct TOString *, SEL))to_msgSend)(d, TO_sel_cString),
           ((int (*)(struct TOString *, SEL))to_msgSend)(d, TO_sel_length));
    ((void (*)(struct TOString *, SEL))to_msgSend)(d, TO_sel_release);

    ((id (*)(id, SEL))to_msgSend)(rex, TO_sel_retain);
    ((void (*)(id, SEL))to_msgSend)(rex, TO_sel_release);
    printf("after retain and release: %ld\n",
           ((long (*)(Class, SEL))to_msgSend)((Class)&TO_cls_Test_Animal, TO_sel_count));
    ((void (*)(id, SEL))to_msgSend)(rex, TO_sel_release);
    ((void (*)(id, SEL))to_msgSend)(tom, TO_sel_release);
    printf("count: %ld\n", ((long (*)(Class, SEL))to_msgSend)((Class)&TO_cls_Test_Animal, TO_sel_count));

    /* Literals are immortal. */
    ((void (*)(struct TOString *, SEL))to_msgSend)(&TO_str_Test_1, TO_sel_release);
    ((void (*)(struct TOString *, SEL))to_msgSend)(&TO_str_Test_1, TO_sel_print);
    return 0;
}
