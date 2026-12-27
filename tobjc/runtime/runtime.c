/* runtime.c: lookup, allocation and weak references of libtobjc
   (ADR-0031). */
#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <tmath.h>
#include <unistd.h>
#include <tobjc.h>

/* From the C library (os/user/lib/thread.h). */
void __lock(__tword *lock);
void __unlock(__tword *lock);
__tword __add(__tword *at, __tword n);
__tword __replace(__tword *at, __tword old, __tword value);

/* A lock is needed only once there may be another thread (ADR-0115). */
#define HOLD(lock) do { if (TO_THREAD->many) __lock(&lock); } while (0)
#define RELEASE(lock) do { if (TO_THREAD->many) __unlock(&lock); } while (0)

/* Objects allocated and not yet freed. */
static __tword live;

static void count_live(__tword n) {
    if (TO_THREAD->many)
        __add(&live, n);
    else
        live += n;
}

/* Attaches the extensions of a list that ends with NULL to their classes. */
void to_attach(struct TOExtension **extensions) {
    for (long i = 0; extensions[i] != NULL; i++) {
        struct TOExtension *e = extensions[i];
        e->next = e->cls->extensions;
        e->cls->extensions = e;
    }
}

static IMP search(const struct TOMethod *m, __tword n, SEL sel) {
    for (__tword i = 0; i < n; i++)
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

/* The cache of a class (ADR-0053): a hash table that a search reads from
   slot sel mod size onwards, up to the entry of sel or an empty one. It
   has ROOM entries after the last slot, of which the last stays empty, so
   no search goes around. At most half of it is used. msgsend.s searches
   it too.

   A search takes no lock, so what it may see of another thread's work must
   always do (ADR-0115): an entry gets its implementation before its selector,
   a larger table is full before the class names it, and the class names it
   before its size. One that reads the old size and the new table starts at a
   slot that is there, and at worst finds nothing. An old table stays. */
#define ROOM 9

/* Where in the table the entry of sel is, or the empty one where it would go. */
static struct TOCacheEntry *cache_slot(__tword table, __tword size, __tword sel) {
    __tword i = sel % size;
    if (i < 0)
        i += size;
    struct TOCacheEntry *e = (struct TOCacheEntry *)table + i;
    while (e->sel != 0 && e->sel != sel)
        e++;
    return e;
}

/* Puts an entry. Returns 0 if the room ran out. */
static int cache_add(__tword table, __tword size, __tword sel, __tword imp) {
    struct TOCacheEntry *e = cache_slot(table, size, sel);
    if (e == (struct TOCacheEntry *)table + size + ROOM - 1)
        return 0;
    e->imp = imp;
    e->sel = sel;
    return 1;
}

/* A larger table with the same entries; without memory, the old one
   stays. Returns whether there is room for one more. */
static int cache_grow(Class cls) {
    struct TOCacheEntry *old = (struct TOCacheEntry *)cls->cache;
    __tword old_size = cls->cache_size;
    for (__tword size = old_size == 0 ? 9 : 3 * old_size;; size = 3 * size) {
        size_t bytes = (size_t)(size + ROOM) * sizeof(struct TOCacheEntry);
        struct TOCacheEntry *table = malloc(bytes);
        if (table == NULL)
            return 0;
        memset(table, 0, bytes);
        int fits = 1;
        for (__tword i = 0; old != NULL && i < old_size + ROOM; i++)
            if (old[i].sel != 0 && !cache_add((__tword)table, size, old[i].sel, old[i].imp))
                fits = 0;
        if (fits) {
            cls->cache = (__tword)table;
            cls->cache_size = size;
            if (!TO_THREAD->many)
                free(old);
            return 1;
        }
        free(table);
    }
}

static __tword cache_lock;

static void cache_put(Class cls, SEL sel, IMP imp) {
    HOLD(cache_lock);
    int room = 2 * (cls->cache_used + 1) <= cls->cache_size || cache_grow(cls);
    while (room && !cache_add(cls->cache, cls->cache_size, (__tword)sel, (__tword)imp))
        room = cache_grow(cls);
    if (room)
        cls->cache_used++;
    RELEASE(cache_lock);
}

static IMP cache_get(Class cls, SEL sel) {
    __tword size = cls->cache_size;
    return size == 0 ? NULL : (IMP)cache_slot(cls->cache, size, (__tword)sel)->imp;
}

static void say(const char *s) {
    write(2, s, strlen(s));
}

IMP to_find(Class cls, SEL sel) {
    IMP imp = cache_get(cls, sel);
    if (imp != NULL)
        return imp;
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

IMP to_lookup(Class cls, SEL sel) {
    IMP imp = to_find(cls, sel);
    return imp != NULL ? imp : missing(cls, sel);
}

struct TOSuper *to_super(struct TOSuper *s, id receiver, Class cls) {
    s->receiver = receiver;
    s->cls = cls;
    return s;
}

/* Lays out cls, after its superclass, unless it is laid out already: its
   instance variables start at the superclass's size, rounded up to 24, the
   largest alignment (spec §11.6). Two threads that do it at once write the same,
   and the size, which says that it is done, last. */
static void layout(Class cls) {
    if (cls->instance_size != 0)
        return;
    layout(cls->superclass);
    __tword base = (cls->superclass->instance_size + 23) / 24 * 24;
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
    obj->refcount = 3;
    count_live(1);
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
    c->base.refcount = 3;
    c->fn = fn;
    c->drop = drop;
    count_live(1);
    return (id)c;
}

void to_free(id obj) {
    count_live(-1);
    free(obj);
}

long to_live_objects(void) {
    return (long)live;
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
/* Held to change the table, and to read or change any weak reference: so the
   object that one names is not freed while it is being retained. */
static __tword weak_lock;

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
    HOLD(weak_lock);
    weak_unregister(slot);
    /* An object that is being freed is gone already. */
    *slot = obj != NULL && obj->refcount == 0 ? NULL : obj;
    /* An object that is never freed needs no entry. */
    if (*slot == NULL || obj->refcount == -0t1) {
        RELEASE(weak_lock);
        return obj;
    }
    if (obj->refcount % 3 == 0) {
        if (TO_THREAD->many)
            __add(&obj->refcount, -1);
        else
            obj->refcount -= 1;
    }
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
    RELEASE(weak_lock);
    return obj;
}

/* Retains obj unless its last reference is gone, though another thread may be
   taking it away. Returns whether it did. */
static int retain_alive(id obj) {
    for (;;) {
        __tword count = obj->refcount;
        if (count <= 0)
            return count != 0;
        if (__replace(&obj->refcount, count, count + 3) == count)
            return 1;
    }
}

id to_weak_load(id *slot) {
    if (!TO_THREAD->many)
        return to_retain(*slot);
    __lock(&weak_lock);
    id obj = *slot;
    if (obj != NULL && !retain_alive(obj))
        obj = NULL;
    __unlock(&weak_lock);
    return obj;
}

/* As to_dead, for an object with a count of 0 already that may have weak references. */
void to_dead_weak(id obj) {
    HOLD(weak_lock);
    weak_zero(obj);
    RELEASE(weak_lock);
    to_dead(obj);
}

/* Frees obj, whose last reference to_release has just taken away. The
   count stays 0 meanwhile, so that what dealloc does with self does not
   free it again. An error being thrown waits outside the slot, since
   dealloc may catch errors of its own. */
void to_dead(id obj) {
    if (obj->refcount != 0) {
        obj->refcount = 0;
        weak_zero(obj);
    }
    id thrown = to_error;
    to_error = NULL;
    ((void (*)(id, SEL))to_msgSend)(obj, TO_sel_dealloc);
    to_error = thrown;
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

id to_array_literal(int n, ...) {
    id array = create(&TO_cls_Foundation_TOArray);
    va_list ap;
    va_start(ap, n);
    for (int i = 0; i < n; i++)
        ((void (*)(id, SEL, id))to_msgSend)(array, TO_sel_add_, va_arg(ap, id));
    va_end(ap);
    return array;
}

id to_dictionary_literal(int n, ...) {
    id dict = create(&TO_cls_Foundation_TODictionary);
    va_list ap;
    va_start(ap, n);
    for (int i = 0; i < n; i++) {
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

/* The digits that tell x from every other double, or nearly as few. */
id to_string_of_double(double x) {
    char buf[32];
    int digits = 15;
    do {
        snprintf(buf, sizeof buf, "%.*g", digits, x);
    } while (digits++ < 17 && strtod(buf, NULL) != x);
    return new_string(buf);
}

id to_string_of_float(float x) {
    char buf[32];
    int digits = 6;
    do {
        snprintf(buf, sizeof buf, "%.*g", digits, (double)x);
    } while (digits++ < 9 && strtof(buf, NULL) != x);
    return new_string(buf);
}

id to_string_of_tdouble(__tdouble x) {
    char buf[40];
    strfromtd(buf, sizeof buf, 0, x);
    return new_string(buf);
}

id to_string_of_tfloat(__tfloat x) {
    char buf[40];
    strfromtf(buf, sizeof buf, 0, x);
    return new_string(buf);
}

id to_string_of_tribool(long t) {
    return new_string(t > 0 ? "true" : t < 0 ? "false" : "unknown");
}

id to_interpolate(int n, ...) {
    struct TOString **parts = malloc((size_t)(n + 1) * sizeof(struct TOString *));
    if (parts == NULL)
        abort();
    va_list ap;
    va_start(ap, n);
    __tword total = 0;
    for (int i = 0; i < n; i++) {
        parts[i] = va_arg(ap, struct TOString *);
        total += parts[i] != NULL ? parts[i]->length : 3;
    }
    va_end(ap);
    char *buf = malloc((size_t)total + 1);
    if (buf == NULL)
        abort();
    __tword at = 0;
    for (int i = 0; i < n; i++) {
        const char *p = parts[i] != NULL ? parts[i]->chars : "nil";
        __tword k = parts[i] != NULL ? parts[i]->length : 3;
        memcpy(buf + at, p, (size_t)k);
        at += k;
    }
    buf[at] = 0;
    id s = new_string(buf);
    free(buf);
    free(parts);
    return s;
}
