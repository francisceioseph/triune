# ADR-0117: Put IP, UDP and TCP in the kernel, behind the sockets of POSIX

- **Status:** Accepted
- **Date:** 2026-12-27
- **Affects:** the kernel of Triune OS, [os/interface.md](../../os/interface.md), `<sys/socket.h>`, `<netinet/in.h>`, `<arpa/inet.h>`, `<netdb.h>`, `System`, the utilities `net`, `ping` and `nc`

## Context

Machines have a network card and a cable ([ADR-0116](0116-network-card-and-cable.md)). What goes over it, and how a program uses it, is open. Local sockets are there already ([ADR-0098](0098-local-sockets.md)): a server and its clients can be written, but only on one machine.

The project owner delegated this phase, and reviewed the decision on 2026-12-28.

## Decision

**The stack is in the kernel, in C.** `net.c` has the card, ARP, IPv4, the echo of ICMP and UDP; `tcp.c` has TCP. It runs below TObjC, so [ADR-0101](0101-tobjc-unless-critical.md) lets it be in C. A frame is taken to its end in the interrupt that brings it, under the one lock of the kernel ([ADR-0113](0113-one-lock-and-a-fair-scheduler.md)). There are no buffers in lists: one frame going, one coming, and rings of octets.

**Programs use the calls they know.** `socket` takes the domain 2 (`AF_INET`) too, with streams (TCP) and datagrams (UDP). `sendmsg` and `recvmsg` get a sixth word, for an address. A socket of datagrams with the protocol 1 (ICMP) sends questions of echo and nothing else, for any user, so `ping` needs no rights.

**A station has an address from the start:** 10.0.0.*N*/24 for station *N*. The names `one`, `two` and `three` in `/etc/hosts` stand for the first three. Nothing has to be configured to join two machines.

**The state of the network is a file, `/dev/network`.** Reading it gives a line for the card and one for each end; writing `address A.B.C.D/N gateway A.B.C.D` changes the address, for `root`. `net` shows and writes it.

**A sequence number of TCP is a whole count.** Numbers in segments have 32 bits and go round. The kernel turns each into the count nearest to the one it expects, in a word, which has room for 887 rounds. So `tcp.c` compares with `<`, and has no arithmetic modulo 2³².

**What TCP does:** the states of RFC 9293, opening from both sides at once included; the timer of RFC 6298, from 0.2 s to 60 s; slow start, congestion avoidance and fast retransmission of RFC 5681; probes of a window that is closed; no silly small segments or windows. A `RST` counts only with the exact number.

**What it does not do:** it keeps no segment that comes before its turn. The sender goes back to the first one lost and sends on from there. There is no window over 65 535, no selective acknowledgement, no timestamps, no keep-alive, no urgent data. Packets are not cut in pieces and those that come in pieces are dropped, as are options of IP.

**Limits:** 54 ends in the system. Each direction of a stream has a ring of 8748 octets, four pages, and so has a socket of datagrams.

## Alternatives considered

### A server in user space, as in a microkernel

It could be in TObjC, and a mistake in it would end a process and not the system. Each segment would cross two processes more. The kernel is monolithic in everything else ([ADR-0028](0028-triune-os-kernel.md)), and a reader who knows Unix looks for it there.

### `ioctl` with the numbers of Linux

Programs from elsewhere that read addresses use them, but few do. A text file shows more in less code, and `cat` reads it, as with `/dev/processes` ([ADR-0092](0092-utilities-regex-and-processes.md)).

### DHCP

An address could be asked for, not derived. It needs a server on every cable. It can come later without a change here.

### IPv6

It teaches the same ideas with longer numbers. The machines reach only each other, so its reason to be, more addresses, is not one here.

### Segments out of order are kept

It saves sending them again when one was lost. It needs a list of holes for each stream, and that is a third of a good TCP by size. The tests lose a frame of seven, and a stream still arrives whole.

## Consequences

- Positive: what is written for local sockets works between machines with another address. Reading, writing and `poll` do not change.
- Positive: two machines and a cable that loses frames by a rule run in one test, and each run repeats exactly. A test also sends 3000 frames of nonsense.
- Negative: the kernel grows by some 1700 lines, and faces what any machine on the cable sends.
- Negative: one lost segment costs up to six again. On a cable in a folder nothing is lost, unless a machine is much slower than the other.
- Negative: everything is in the clear, and nobody proves who they are. It is for machines that trust the cable.
- Neutral: a machine that stops loses what its streams had not sent yet, as elsewhere.
