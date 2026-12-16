/* runtime.c: lookup, allocation and reference counts of libtobjc
   (ADR-0031). */
#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
#include <tobjc.h>

static int attached;

/* Objects allocated and not yet freed. */
static long live;

/* Attaches the program's extensions to their classes, once. */
static void attach_extensions(void) {
    attached = 1;
    for (long i = 0; TO_extensions[i] != NULL; i++) {
        struct TOExtension *e = TO_extensions[i];
        e->next = e->cls->extensions;
        e->cls->extensions = e;
    }
}

static IMP search(const struct TOMethod *m, long n, SEL sel) {
    for (long i = 0; i < n; i++)
        if (m[i].sel == sel)
            return m[i].imp;
    return NULL;
}

/* The implementation of sel in cls or its superclasses, without the cache;
   NULL if there is none. */
static IMP search_class(Class cls, SEL sel) {
    for (Class c = cls; c != NULL; c = c->superclass) {
        for (struct TOExtension *e = c->extensions; e != NULL; e = e->next) {
            IMP imp = search(e->methods, e->method_count, sel);
            if (imp != NULL)
                return imp;
        }
        IMP imp = search(c->methods, c->method_count, sel);
        if (imp != NULL)
            return imp;
    }
    return NULL;
}

/* The cache slot of sel: open addressing from the selector's address. The
   arithmetic is on words, which TRIUNE computes in one instruction, and
   not on long, which it emulates in 32-bit halves (spec §11.1): every
   message goes through here. */
static __tword slot(__tword size, SEL sel) {
    __tword h = (__tword)sel % size;
    return h < 0 ? h + size : h;
}

static void cache_put(Class cls, SEL sel, IMP imp);

static void cache_grow(Class cls) {
    long old_size = cls->cache_size;
    struct TOCacheEntry *old = cls->cache;
    long size = old_size == 0 ? 8 : old_size * 2;
    struct TOCacheEntry *table = malloc((size_t)size * sizeof(struct TOCacheEntry));
    if (table == NULL)
        return;
    memset(table, 0, (size_t)size * sizeof(struct TOCacheEntry));
    cls->cache = table;
    cls->cache_size = size;
    for (long i = 0; i < old_size; i++)
        if (old[i].sel != NULL)
            cache_put(cls, old[i].sel, old[i].imp);
    free(old);
}

static void cache_put(Class cls, SEL sel, IMP imp) {
    long used = 0;
    for (long i = 0; i < cls->cache_size; i++)
        if (cls->cache[i].sel != NULL)
            used++;
    if (2 * (used + 1) > cls->cache_size)
        cache_grow(cls);
    if (cls->cache_size == 0)
        return;
    __tword size = (__tword)cls->cache_size;
    __tword i = slot(size, sel);
    while (cls->cache[i].sel != NULL && cls->cache[i].sel != sel)
        i = i + 1 == size ? 0 : i + 1;
    cls->cache[i].sel = sel;
    cls->cache[i].imp = imp;
}

static IMP cache_get(Class cls, SEL sel) {
    __tword size = (__tword)cls->cache_size;
    if (size == 0)
        return NULL;
    struct TOCacheEntry *cache = cls->cache;
    __tword i = slot(size, sel);
    while (cache[i].sel != NULL) {
        if (cache[i].sel == sel)
            return cache[i].imp;
        i = i + 1 == size ? 0 : i + 1;
    }
    return NULL;
}

static void say(const char *s) {
    write(2, s, strlen(s));
}

IMP to_find(Class cls, SEL sel) {
    IMP imp = cache_get(cls, sel);
    if (imp != NULL)
        return imp;
    if (!attached)
        attach_extensions();
    imp = search_class(cls, sel);
    if (imp != NULL)
        cache_put(cls, sel, imp);
    return imp;
}

/* Reports a selector that no class implements, and aborts. */
static IMP missing(Class cls, SEL sel) {
    fflush(stdout);
    say(cls->name);
    say(" does not respond to ");
    say(sel);
    say("\n");
    abort();
}

IMP to_lookup(id receiver, SEL sel) {
    IMP imp = to_find(receiver->isa, sel);
    return imp != NULL ? imp : missing(receiver->isa, sel);
}

IMP to_lookup_super(struct TOSuper *super, SEL sel) {
    IMP imp = to_find(super->cls, sel);
    return imp != NULL ? imp : missing(super->cls, sel);
}

struct TOSuper *to_super(struct TOSuper *s, id receiver, Class cls) {
    s->receiver = receiver;
    s->cls = cls;
    return s;
}

/* Lays out cls, after its superclass, unless it is laid out already: its
   instance variables start at the superclass's size, rounded up to 24, the
   largest alignment (spec §11.6). */
static void layout(Class cls) {
    if (cls->instance_size != 0)
        return;
    layout(cls->superclass);
    long base = (cls->superclass->instance_size + 23) / 24 * 24;
    cls->ivar_base = base;
    cls->instance_size = base + cls->ivar_size;
}

id to_alloc(Class cls) {
    layout(cls);
    id obj = malloc((size_t)cls->instance_size);
    if (obj == NULL)
        return NULL;
    memset(obj, 0, (size_t)cls->instance_size);
    obj->isa = cls;
    obj->refcount = 0t1;
    live++;
    return obj;
}

id to_closure(void *fn, void (*drop)(id closure), size_t size) {
    struct TOClosure *c = malloc(size);
    if (c == NULL) {
        fflush(stdout);
        fprintf(stderr, "cannot create a closure: out of memory\n");
        abort();
    }
    memset(c, 0, size);
    c->base.isa = &TO_cls_Foundation_TOClosure;
    c->base.refcount = 0t1;
    c->fn = fn;
    c->drop = drop;
    live++;
    return (id)c;
}

void to_free(id obj) {
    live--;
    free(obj);
}

long to_live_objects(void) {
    return live;
}

id to_store(id *slot, id owned) {
    id old = *slot;
    *slot = owned;
    to_release(old);
    return owned;
}

void to_clear(id *slot) {
    id old = *slot;
    *slot = NULL;
    to_release(old);
}

/* The side table of weak references: for each object, the addresses of
   the weak references to it, in lists hashed by the object's address. */
#define WEAK_BUCKETS 61

struct TOWeak {
    id obj;
    id *slot;
    struct TOWeak *next;
};

static struct TOWeak *weak_table[WEAK_BUCKETS];

static __tword weak_bucket(id obj) {
    __tword h = (__tword)obj % WEAK_BUCKETS;
    return h < 0 ? h + WEAK_BUCKETS : h;
}

/* Takes slot out of the table, if it refers to an object. */
static void weak_unregister(id *slot) {
    if (*slot == NULL)
        return;
    for (struct TOWeak **p = &weak_table[weak_bucket(*slot)]; *p != NULL; p = &(*p)->next) {
        if ((*p)->slot == slot) {
            struct TOWeak *w = *p;
            *p = w->next;
            free(w);
            return;
        }
    }
}

/* Sets every weak reference to obj to nil, before obj is freed. */
static void weak_zero(id obj) {
    struct TOWeak **p = &weak_table[weak_bucket(obj)];
    while (*p != NULL) {
        struct TOWeak *w = *p;
        if (w->obj == obj) {
            *w->slot = NULL;
            *p = w->next;
            free(w);
        } else {
            p = &w->next;
        }
    }
}

id to_weak_store(id *slot, id obj) {
    weak_unregister(slot);
    *slot = obj;
    /* An object that is never freed needs no entry. */
    if (obj == NULL || obj->refcount == -0t1)
        return obj;
    struct TOWeak *w = malloc(sizeof(struct TOWeak));
    if (w == NULL) {
        fflush(stdout);
        say("no memory for a weak reference\n");
        abort();
    }
    w->obj = obj;
    w->slot = slot;
    __tword b = weak_bucket(obj);
    w->next = weak_table[b];
    weak_table[b] = w;
    return obj;
}

id to_weak_load(id *slot) {
    return to_retain(*slot);
}

id to_retain(id obj) {
    if (obj != NULL && obj->refcount != -0t1)
        obj->refcount = obj->refcount + 0t1;
    return obj;
}

void to_release(id obj) {
    if (obj == NULL || obj->refcount == -0t1)
        return;
    obj->refcount = obj->refcount - 0t1;
    if (obj->refcount == 0t0) {
        weak_zero(obj);
        ((void (*)(id, SEL))to_msgSend)(obj, TO_sel_dealloc);
    }
}

Class to_class_of(id obj) {
    return obj == NULL ? NULL : obj->isa;
}

_Bool to_responds(id obj, SEL sel) {
    return obj != NULL && to_find(obj->isa, sel) != NULL;
}

id to_created(id obj, Class cls) {
    if (obj == NULL) {
        fflush(stdout);
        fprintf(stderr, "cannot create a %s: out of memory\n", cls->name);
        abort();
    }
    return obj;
}

id to_error = NULL;

void to_throw(id err) {
    to_release(to_error);
    to_error = err;
}

id to_caught(void) {
    id err = to_error;
    to_error = NULL;
    return err;
}

_Bool to_is_kind(id obj, Class cls) {
    if (obj == NULL)
        return 0;
    for (Class c = obj->isa; c != NULL; c = c->superclass)
        if (c == cls)
            return 1;
    return 0;
}

void to_fatal_error(void) {
    id err = to_caught();
    struct TOString *d = ((struct TOString *(*)(id, SEL))to_msgSend)(err, TO_sel_description);
    fflush(stdout);
    say("fatal error: ");
    write(2, d->chars, (size_t)d->length);
    say("\n");
    abort();
}

/* A new, empty instance of cls, owned. */
static id create(Class cls) {
    id obj = ((id (*)(id, SEL))to_msgSend)((id)cls, TO_sel_alloc);
    obj = ((id (*)(id, SEL))to_msgSend)(to_created(obj, cls), TO_sel_init);
    return obj;
}

id to_array_literal(long n, ...) {
    id array = create(&TO_cls_Foundation_TOArray);
    va_list ap;
    va_start(ap, n);
    for (long i = 0; i < n; i++)
        ((void (*)(id, SEL, id))to_msgSend)(array, TO_sel_add_, va_arg(ap, id));
    va_end(ap);
    return array;
}

id to_dictionary_literal(long n, ...) {
    id dict = create(&TO_cls_Foundation_TODictionary);
    va_list ap;
    va_start(ap, n);
    for (long i = 0; i < n; i++) {
        id key = va_arg(ap, id);
        id value = va_arg(ap, id);
        ((void (*)(id, SEL, id, id))to_msgSend)(dict, TO_sel_set_forKey_, value, key);
    }
    va_end(ap);
    return dict;
}

/* A new string of the C string s, owned. */
static id new_string(const char *s) {
    id obj = ((id (*)(id, SEL))to_msgSend)((id)&TO_cls_Foundation_TOString, TO_sel_alloc);
    obj = to_created(obj, &TO_cls_Foundation_TOString);
    return ((id (*)(id, SEL, const char *))to_msgSend)(obj, TO_sel_initWithCString_, s);
}

id to_string_of_cstring(const char *s) {
    return new_string(s != NULL ? s : "(null)");
}

id to_string_of_long(long n) {
    char buf[64];
    snprintf(buf, sizeof buf, "%ld", n);
    return new_string(buf);
}

id to_string_of_tribool(long t) {
    return new_string(t > 0 ? "true" : t < 0 ? "false" : "unknown");
}

id to_interpolate(long n, ...) {
    struct TOString **parts = malloc((size_t)(n + 1) * sizeof(struct TOString *));
    if (parts == NULL)
        abort();
    va_list ap;
    va_start(ap, n);
    long total = 0;
    for (long i = 0; i < n; i++) {
        parts[i] = va_arg(ap, struct TOString *);
        total += parts[i] != NULL ? parts[i]->length : 3;
    }
    va_end(ap);
    char *buf = malloc((size_t)total + 1);
    if (buf == NULL)
        abort();
    long at = 0;
    for (long i = 0; i < n; i++) {
        const char *p = parts[i] != NULL ? parts[i]->chars : "nil";
        long k = parts[i] != NULL ? parts[i]->length : 3;
        memcpy(buf + at, p, (size_t)k);
        at += k;
    }
    buf[at] = 0;
    id s = new_string(buf);
    free(buf);
    free(parts);
    return s;
}
