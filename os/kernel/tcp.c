/* tcp.c: TCP (ADR-0117), after RFC 9293, with the timer of RFC 6298 and the care
   for a crowded network of RFC 5681.

   Every octet has a number, and so have the SYN that opens each way, before the
   first octet, and the FIN that closes it, after the last. The numbers of a
   segment have 32 bits and go round; a word has room for the whole count, so here
   they never do: `whole` finds the count that a number of 32 bits stands for.

       una <= nxt <= max: acknowledged | on its way | sent once, to be sent again

   The receiver keeps only what comes in order. So the sender, when something is
   lost, goes back to una and sends on from there. */
#include "net.h"

#define HEAD 20                   /* octets of the header, without options */
#define SEGMENT 1460              /* MTU − IPHEAD − HEAD */
#define FIN 1
#define SYN 2
#define RST 4
#define PSH 8
#define ACK 16

#define SECOND 1000000            /* ticks */
#define LEAST (SECOND / 5)        /* the shortest wait for an answer, and the longest */
#define MOST (60 * SECOND)
#define LINGER (60 * SECOND)      /* how long an end remembers what it was */
#define SYNTRIES 5                /* about a minute */
#define TRIES 10                  /* some five */

/* The count nearest to `about` that is s, of 32 bits. */
static word whole(word s, word about) {
    word d = s - about % SEQUENCES;
    if (d > SEQUENCES / 2)
        d = d - SEQUENCES;
    else if (d < -SEQUENCES / 2)
        d = d + SEQUENCES;
    return about + d;
}

static word least(word a, word b) {
    return a < b ? a : b;
}

static word has(word flags, word one) {
    return flags / one % 2;
}

/* ----- segments out ----- */

/* Completes and sends the segment at ip_payload() whose data and options are there,
   head octets of header and n in all. */
static void segment_send(word from, word port, word to, word peerport, word seq, word ack,
                         word flags, word window, word head, word n) {
    tryte *p = ip_payload();
    put16(p, port);
    put16(p + 2, peerport);
    put32(p + 4, seq % SEQUENCES);
    put32(p + 8, ack % SEQUENCES);
    p[12] = (tryte)(head * 4);    /* the words of 4 octets, 16 times */
    p[13] = (tryte)flags;
    put16(p + 14, window);
    put32(p + 16, 0);             /* the sum, and nothing urgent */
    put16(p + 16, checksum(sum_of(p, n, pseudo_sum(from, to, P_TCP, n))));
    ip_send(from, to, P_TCP, n);
}

/* Sends n octets of the ring from number seq on. Tells what came and how much more
   may. */
static void send_from(struct inet *c, word seq, word n, word flags) {
    tryte *p = ip_payload();
    word head = HEAD;
    if (has(flags, SYN)) {
        p[HEAD] = 2;              /* the largest segment it takes */
        p[HEAD + 1] = 4;
        put16(p + HEAD + 2, SEGMENT);
        head = HEAD + 4;
    }
    if (n > 0)
        ring_peek(&c->out, seq, p + head, n);
    word edge = c->in.start + c->in.size;
    if (edge - c->told >= SEGMENT)
        c->told = edge;           /* less room than for a segment is not worth telling */
    word window = c->told > c->rcv && !c->finished ? c->told - c->rcv : 0;
    segment_send(c->host, c->port, c->peer, c->peerport, seq, has(flags, ACK) ? c->rcv : 0, flags,
                 window, head, head + n);
}

/* Refuses the segment p, of n octets with head of header. */
static void refuse(word from, word to, const tryte *p, word head, word n) {
    word flags = p[13];
    word seq = 0, ack = 0, answer = RST;
    if (has(flags, RST))
        return;
    if (has(flags, ACK)) {
        seq = get32(p + 8);
    } else {
        ack = get32(p + 4) + n - head + has(flags, SYN) + has(flags, FIN);
        answer = RST + ACK;
    }
    segment_send(to, get16(p + 2), from, get16(p), seq, ack, answer, 0, HEAD, HEAD);
}

/* Something went that has a number: up to `end`. Times it, if it is new and nothing
   is timed, and sets the timer. */
static void sent_until(struct inet *c, word end) {
    word now = sbi_time();
    if (end > c->max) {
        c->max = end;
        if (!c->timing) {
            c->timing = 1;
            c->timed = end;
            c->began = now;
        }
    }
    if (c->deadline == 0)
        c->deadline = now + c->wait;
}

/* Sends what may go now. If nothing goes and `answer`, an acknowledgement does. */
void tcp_output(struct inet *c, word answer) {
    if (c->state == CLOSED || c->state == LISTEN)
        return;
    if (c->state == SYN_SENT || c->state == SYN_RECEIVED) {
        if (c->nxt == c->first) {
            c->nxt = c->first + 1;
            sent_until(c, c->nxt);
            send_from(c, c->first, 0, c->state == SYN_SENT ? (word)SYN : (word)(SYN + ACK));
        }
        return;
    }
    for (;;) {
        word window = least(c->window, c->congestion);
        word left = c->out.end - c->nxt;
        word n = least(least(left, c->segment), c->una + window - c->nxt);
        if (n < 0)
            n = 0;
        word fin = (word)(c->finish && n == left);
        /* A small one waits while others are on their way (Nagle): more to send may
           come meanwhile, or more room. */
        if (n < c->segment && !fin && c->nxt != c->una && c->nxt >= c->max
            && !(c->prompt && n == left))
            n = 0;
        if (n == 0 && !fin)
            break;
        word seq = c->nxt;
        c->nxt = seq + n + fin;
        sent_until(c, c->nxt);
        send_from(c, seq, n, ACK + (n == left ? (word)PSH : (word)0) + fin);
        answer = 0;
    }
    /* No room there at all: the timer asks now and then. */
    if (c->out.end > c->una && c->nxt == c->una && c->deadline == 0)
        c->deadline = sbi_time() + c->wait;
    if (answer)
        send_from(c, c->nxt, 0, ACK);
}

/* ----- opening and closing ----- */

static word rings_new(struct inet *c) {
    if (c->in.size == 0 && ring_new(&c->in, RINGPAGES, 0) < 0)
        return -ENOBUFS;
    if (c->out.size == 0 && ring_new(&c->out, RINGPAGES, 0) < 0)
        return -ENOBUFS;
    return 0;
}

/* The first number of an end: one that grows with the clock, so that a late segment
   of an old connection fits none, and that depends on both sides. */
static void number(struct inet *c) {
    word mixed = c->peer * 31 + c->peerport * 65599 + c->host * 17 + c->port * 257;
    c->first = SEQUENCES + (sbi_time() / 4 + mixed) % SEQUENCES;
    c->una = c->first;
    c->nxt = c->first;
    c->max = c->first;
    c->recover = c->first;
    c->out.start = c->first + 1;
    c->out.end = c->first + 1;
    c->segment = 536;
    c->congestion = 4 * SEGMENT;
    c->threshold = 65535;
    c->wait = SECOND;
    c->tries = 0;
    c->same = 0;
    c->trip = 0;
    c->timing = 0;
    c->deadline = 0;
}

/* The first segment of the other side has come, whose number is seq. */
static void meet(struct inet *c, word seq, const tryte *p, word head) {
    c->rcv = SEQUENCES + seq + 1;
    c->told = c->rcv;
    c->in.start = c->rcv;
    c->in.end = c->rcv;
    c->window = get16(p + 14);
    c->seen = c->rcv;
    c->seenack = c->una;
    for (word i = HEAD; i + 4 <= head && p[i] != 0;) {
        if (p[i] == 2 && p[i + 1] == 4)
            c->segment = least(SEGMENT, get16(p + i + 2));
        if (p[i] != 1 && p[i + 1] < 2)
            break;
        i = p[i] == 1 ? i + 1 : i + p[i + 1];
    }
    if (c->segment < 64)
        c->segment = 64;
}

word tcp_connect(struct inet *c) {
    for (word i = 0; i < NINET; i++) {
        struct inet *d = &inets[i];
        if (d != c && d->protocol == P_TCP && d->port == c->port && d->host == c->host
            && d->peer == c->peer && d->peerport == c->peerport && d->state != CLOSED) {
            c->peerport = 0;
            return -EADDRINUSE;
        }
    }
    if (rings_new(c) < 0) {
        c->peerport = 0;
        return -ENOBUFS;
    }
    number(c);
    c->state = SYN_SENT;
    tcp_output(c, 0);
    return 0;
}

word tcp_listen(struct inet *c, word most) {
    if (c->state != CLOSED && c->state != LISTEN)
        return -EINVAL;
    if (c->port == 0 || c->peerport != 0)
        return -EINVAL;
    c->most = most;
    c->state = LISTEN;
    return 0;
}

/* Takes c out of the queue of the one that listened. */
static void leave_queue(struct inet *c) {
    struct inet *l = c->parent;
    if (l == NULL)
        return;
    for (struct inet **at = &l->queue; *at != NULL; at = &(*at)->next) {
        if (*at == c) {
            *at = c->next;
            break;
        }
    }
    c->next = NULL;
    c->parent = NULL;
    l->count--;
}

/* The first connection that nobody has taken; there is one. */
struct inet *tcp_accept(struct inet *l) {
    struct inet *c = l->queue;
    leave_queue(c);
    return c;
}

/* The connection is no more. */
void tcp_fail(struct inet *c, word error) {
    if (c->state == SYN_SENT)
        c->peerport = 0;          /* it may try another */
    c->state = CLOSED;
    c->deadline = 0;
    c->out.start = c->out.end;
    c->error = error;
    if (c->socket != NULL) {
        inet_wake(c);
        return;
    }
    leave_queue(c);
    inet_free(c);
}

static void abort_it(struct inet *c) {
    send_from(c, c->nxt, 0, RST + ACK);
    tcp_fail(c, -ECONNRESET);
}

void tcp_finish(struct inet *c) {
    if (c->finish || (c->state != ESTABLISHED && c->state != CLOSE_WAIT))
        return;
    c->finish = 1;
    c->state = c->state == ESTABLISHED ? FIN_WAIT_1 : LAST_ACK;
    tcp_output(c, 0);
}

/* The program has let go of c, which has no socket now. */
void tcp_close(struct inet *c) {
    if (c->state == LISTEN) {
        for (word i = 0; i < NINET; i++) {
            if (inets[i].protocol != 0 && inets[i].parent == c)
                abort_it(&inets[i]);
        }
        inet_free(c);
    } else if (c->state == CLOSED || c->state == SYN_SENT) {
        inet_free(c);
    } else if (c->state == SYN_RECEIVED || (c->in.end != c->in.start && !c->deaf)) {
        abort_it(c);              /* the other side should know that nobody read it */
    } else {
        tcp_finish(c);
        if (c->state == FIN_WAIT_2)
            c->deadline = sbi_time() + LINGER;
    }
}

/* ----- the timer ----- */

/* How long to wait for an answer: the mean of a round trip and four times how far
   it is off that. */
static void set_wait(struct inet *c) {
    if (c->trip == 0)
        return;
    c->wait = c->trip / 8 + c->spread;
    if (c->wait < LEAST)
        c->wait = LEAST;
}

static void round_trip(struct inet *c) {
    word took = sbi_time() - c->began + 1;
    c->timing = 0;
    if (c->trip == 0) {
        c->trip = 8 * took;
        c->spread = 2 * took;
        return;
    }
    word off = took - c->trip / 8;
    c->trip = c->trip + off;
    c->spread = c->spread + (off < 0 ? -off : off) - c->spread / 4;
}

/* Something was lost: from una on it all goes again, with less at once. */
static void go_back(struct inet *c, word congestion) {
    word half = (c->max - c->una) / 2;
    c->threshold = half > 2 * c->segment ? half : 2 * c->segment;
    c->congestion = congestion > 0 ? congestion : c->threshold;
    c->recover = c->max;
    c->nxt = c->una;
    c->timing = 0;                /* an answer could be to either */
}

void tcp_timer(struct inet *c) {
    c->deadline = 0;
    if (c->state == TIME_WAIT || c->state == FIN_WAIT_2) {
        if (c->socket == NULL) {
            inet_free(c);
        } else {
            c->state = CLOSED;
            inet_wake(c);
        }
        return;
    }
    c->wait = least(2 * c->wait, MOST);
    if (c->window == 0 && c->out.end > c->una && c->state != SYN_SENT && c->state != SYN_RECEIVED) {
        /* Not for ever, if no program waits for it. */
        if (c->socket == NULL && ++c->tries > TRIES) {
            tcp_fail(c, -ETIMEDOUT);
            return;
        }
        /* One octet, to hear whether there is room by now. */
        send_from(c, c->una, 1, ACK);
        if (c->max == c->una)
            c->max = c->una + 1;
        c->deadline = sbi_time() + c->wait;
        return;
    }
    c->tries++;
    if (c->tries > (c->state == SYN_SENT || c->state == SYN_RECEIVED ? SYNTRIES : TRIES)) {
        tcp_fail(c, -ETIMEDOUT);
        return;
    }
    go_back(c, c->segment);
    tcp_output(c, 0);
}

/* ----- segments in ----- */

/* The end that a segment is for: a connection, or one that listens. */
static struct inet *end_of(word host, word port, word peer, word peerport) {
    struct inet *listener = NULL;
    for (word i = 0; i < NINET; i++) {
        struct inet *c = &inets[i];
        if (c->protocol != P_TCP || c->port != port || c->state == CLOSED)
            continue;
        if (c->state == LISTEN) {
            if (c->host == 0 || c->host == host)
                listener = c;
        } else if (c->peer == peer && c->peerport == peerport && c->host == host) {
            return c;
        }
    }
    return listener;
}

/* Someone wants to connect to l. With no room for it nothing is said: the other side
   asks again. */
static void welcome(struct inet *l, word from, word to, const tryte *p, word head) {
    if (l->count >= l->most)
        return;
    struct inet *c = inet_new(P_TCP);
    if (c == NULL)
        return;
    c->uid = l->uid;
    c->host = to;
    c->port = l->port;
    c->peer = from;
    c->peerport = get16(p);
    if (rings_new(c) < 0) {
        inet_free(c);
        return;
    }
    number(c);
    meet(c, get32(p + 4), p, head);
    c->parent = l;
    l->count++;
    c->state = SYN_RECEIVED;
    tcp_output(c, 0);
}

/* The state in which each way was opened, and both know. */
static void established(struct inet *c) {
    c->state = ESTABLISHED;
    c->una = c->first + 1;
    c->tries = 0;
    c->deadline = 0;
    if (c->timing)
        round_trip(c);
    set_wait(c);
    struct inet *l = c->parent;
    if (l != NULL) {
        struct inet **last = &l->queue;
        while (*last != NULL)
            last = &(*last)->next;
        *last = c;
        inet_wake(l);
    }
    inet_wake(c);
}

/* A segment for an end that asked to connect. */
static void answer_to_syn(struct inet *c, word from, word to, const tryte *p, word head, word n) {
    word flags = p[13];
    word good = (word)(has(flags, ACK) && get32(p + 8) == (c->first + 1) % SEQUENCES);
    if (has(flags, ACK) && !good) {
        refuse(from, to, p, head, n);
    } else if (has(flags, RST)) {
        if (good)
            tcp_fail(c, -ECONNREFUSED);
    } else if (has(flags, SYN)) {
        meet(c, get32(p + 4), p, head);
        if (good) {
            established(c);
            tcp_output(c, 1);
        } else {                  /* both asked at once */
            c->state = SYN_RECEIVED;
            c->nxt = c->first;
            tcp_output(c, 0);
        }
    }
}

/* The other side has everything before number a, which is new. */
static void acknowledged(struct inet *c, word a) {
    word more = a - c->una;
    if (c->timing && a >= c->timed)
        round_trip(c);
    set_wait(c);
    if (c->congestion < c->threshold)
        c->congestion = c->congestion + least(more, c->segment);
    else
        c->congestion = c->congestion + c->segment * c->segment / c->congestion + 1;
    c->congestion = least(c->congestion, 65535);
    c->una = a;
    if (c->nxt < a)
        c->nxt = a;
    c->out.start = least(a, c->out.end);
    c->tries = 0;
    c->same = 0;
    c->deadline = a < c->max ? sbi_time() + c->wait : 0;
    inet_wake(c);
}

/* Takes the acknowledgement and the window of a segment with number s. Returns 0 if
   c is no more. */
static word take_ack(struct inet *c, word s, const tryte *p, word empty) {
    word a = whole(get32(p + 8), c->una);
    word window = get16(p + 14);
    if (a > c->una) {
        acknowledged(c, a);
        if (c->finish && a > c->out.end) {
            c->deadline = 0;
            if (c->state == LAST_ACK) {
                tcp_fail(c, 0);
                return 0;
            }
            if (c->state == CLOSING) {
                c->state = TIME_WAIT;
                c->deadline = sbi_time() + LINGER;
            } else if (c->state == FIN_WAIT_1) {
                c->state = FIN_WAIT_2;
                if (c->socket == NULL)
                    c->deadline = sbi_time() + LINGER;
            }
        }
    } else if (a == c->una && empty && window == c->window && window > 0 && c->max > a) {
        /* It got something, but not the next: three times, and that was lost. */
        c->same++;
        if (c->same == 3 && a >= c->recover)
            go_back(c, 0);
    }
    if (s > c->seen || (s == c->seen && a >= c->seenack)) {
        if (c->window == 0 && window > 0) {
            c->nxt = c->una;
            c->deadline = 0;
            set_wait(c);
        }
        c->window = window;
        c->seen = s;
        c->seenack = a;
    }
    return 1;
}

/* Takes the n octets at p, which begin with number s, and the end of the stream
   after them if fin. Returns 0 if c is no more. */
static word take_data(struct inet *c, word s, const tryte *p, word n, word fin) {
    word skip = c->rcv - s;
    if (skip < 0 || skip > n || c->finished)
        return 1;                 /* a hole before it, or nothing new */
    p = p + skip;
    n = n - skip;
    if (n > 0 && c->socket == NULL && c->parent == NULL) {
        abort_it(c);              /* nobody will read it */
        return 0;
    }
    word room = c->told - c->rcv;
    if (n > room) {
        n = room;
        fin = 0;
    }
    if (c->deaf) {
        c->in.end = c->in.end + n;
        c->in.start = c->in.end;
    } else {
        ring_put(&c->in, p, n);
    }
    c->rcv = c->rcv + n;
    if (fin) {
        c->rcv++;
        c->finished = 1;
        if (c->state == ESTABLISHED) {
            c->state = CLOSE_WAIT;
        } else if (c->state == FIN_WAIT_1) {
            c->state = CLOSING;
        } else if (c->state == FIN_WAIT_2) {
            c->state = TIME_WAIT;
            c->deadline = sbi_time() + LINGER;
        }
    }
    if (n > 0 || fin)
        inet_wake(c);
    return 1;
}

void tcp_input(word from, word to, const tryte *p, word n) {
    word head = n < HEAD ? 0 : (word)p[12] / 16 * 4;
    if (head < HEAD || head > n || checksum(sum_of(p, n, pseudo_sum(from, to, P_TCP, n))) != 0)
        return;
    word flags = p[13];
    struct inet *c = end_of(to, get16(p + 2), from, get16(p));
    if (c == NULL || (c->state == LISTEN && has(flags, ACK))) {
        refuse(from, to, p, head, n);
        return;
    }
    if (c->state == LISTEN) {
        if (has(flags, SYN) && !has(flags, RST))
            welcome(c, from, to, p, head);
        return;
    }
    if (c->state == SYN_SENT) {
        answer_to_syn(c, from, to, p, head, n);
        return;
    }
    word s = whole(get32(p + 4), c->rcv);
    word size = n - head;
    word fin = has(flags, FIN);
    if (has(flags, RST)) {
        /* Only one that knows what comes next is believed. */
        if (s == c->rcv)
            tcp_fail(c, c->state == SYN_RECEIVED ? -ECONNREFUSED : -ECONNRESET);
        else if (s > c->rcv && s < c->told)
            tcp_output(c, 1);
        return;
    }
    if (has(flags, SYN)) {
        if (c->state == SYN_RECEIVED && s == c->rcv - 1 && !has(flags, ACK)) {
            c->nxt = c->first;    /* our answer to it was lost */
            tcp_output(c, 0);
            return;
        }
        /* When both asked at once, theirs may bring what ours needs. */
        if (c->state != SYN_RECEIVED || s != c->rcv - 1) {
            send_from(c, c->nxt, 0, ACK);
            return;
        }
        s++;
    }
    if (!has(flags, ACK))
        return;
    word a = whole(get32(p + 8), c->una);
    if (c->state == SYN_RECEIVED) {
        if (a != c->first + 1) {
            refuse(from, to, p, head, n);
            return;
        }
        c->window = get16(p + 14);
        established(c);
    }
    /* What is old or outside the window, or for later, is not kept, and the other side
       hears what comes next. */
    word answer = (word)(size + fin > 0 || s != c->rcv);
    if (a > c->max || s > c->told || s + size + fin < c->rcv - 65535) {
        send_from(c, c->nxt, 0, ACK);
        return;
    }
    if (!take_ack(c, s, p, (word)(size + fin == 0)))
        return;
    if (c->state == TIME_WAIT && answer)
        c->deadline = sbi_time() + LINGER;
    if (size + fin > 0 && !take_data(c, s, p + head, size, fin))
        return;
    tcp_output(c, answer);
}

/* There is more room: the other side hears it when it is worth a segment. */
void tcp_read(struct inet *c) {
    if (c->finished || c->state == CLOSED)
        return;
    word more = c->in.start + c->in.size - c->told;
    if (more >= least(2 * SEGMENT, c->in.size / 2))
        send_from(c, c->nxt, 0, ACK);
}
