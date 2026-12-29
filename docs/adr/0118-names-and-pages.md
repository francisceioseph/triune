# ADR-0118: Ask for names with DNS, and for pages with HTTP/1.1

- **Status:** Accepted
- **Date:** 2026-12-27
- **Affects:** `<netdb.h>`, the module `HTTP`, `System`, the utilities `fetch`, `httpd` and `named`, the module `HTML`, Librarian, the user `nobody`

## Context

Programs of two machines can talk ([ADR-0117](0117-the-network-in-the-kernel.md)). A person wants to say "the documents on that machine", not a number and a port. Two protocols of the 1980s and 1990s did that, and every other machine still speaks them.

The project owner delegated this phase, and reviewed the decision on 2026-12-28.

## Decision

**A name is looked for in `/etc/hosts` first, then with DNS.** `getaddrinfo` asks the machines in the lines `nameserver A.B.C.D` of `/etc/resolv.conf`, each at most twice, for 2 seconds each time. It is one question and one answer over UDP, with a socket that hears only that server. The code is in the C library, where programs from elsewhere look for it. Without `/etc/resolv.conf`, as on a new disk, nobody is asked.

**`named` answers with the `/etc/hosts` of its machine.** So the names of a cable are kept in one place. It says what it knows and asks nobody else.

**HTTP is a module of TObjC, `HTTP`,** in `libkit`: addresses of pages with their relative links, the headers, and the reply, whose body is read in parts. It speaks HTTP/1.1 and opens a connection for each request. It takes the three ways to know where a body ends: its length, chunks, and the end of the connection. It says so when a body ends before it should.

**`httpd` shows a folder.** It answers `GET` and `HEAD`, and forks for each client, eight at most. A name that begins with a dot is not found, so no path leaves the folder. A client has 30 seconds between two parts of its request.

**Librarian shows pages.** Where it says *Find* it takes an address of `http`, too. A page is HTML, Markdown or plain text, by its `Content-Type`; at most 1 000 000 octets. A task gets it, so the window answers meanwhile. The module `HTML` makes of it the same blocks as `Markdown` does: headings, lists, tables, quotations, code and links. It takes any text without an error, and leaves out styles, scripts, forms and pictures.

**Servers do not stay `root`.** Only root may take a port under 1024. `named` and `httpd` take it and then become the user `nobody`, 65534, who owns nothing and cannot log in. `TOProcess.become` does it.

**A write to a broken connection throws.** `TOFile` sends to a connection without `SIGPIPE`, so a client that leaves ends no server.

## Alternatives considered

### HTTPS

What goes over the cable can be read and changed by any machine on it. TLS needs elliptic curves, authenticated encryption and certificates, and a source of true chance, which TRIUNE does not have. It would be a milestone of its own.

### HTTP/1.0 only

It is simpler, and there are no chunks. Many servers answer it with 1.1 anyway, so the client would need them too.

### Threads or tasks in `httpd`

A task ends with its scope and shares its memory ([ADR-0115](0115-tasks-and-actors.md)). A process for each client is what a mistake in one cannot leave, and the fork costs less than sending most pages. Files are not values that a task may take, either.

### HTML as its standard reads it

The rules of today say for every wrong text which tree it is, in some hundred pages. Librarian needs no tree. A list of blocks is enough for documents, and the reader has 500 lines.

### A browser of its own

It would show the same pages with the same view, history and search as Librarian.

### A cache of names

Each program asks again. On one cable an answer takes about a millisecond of the machine, and a cache would need a process of its own.

## Consequences

- Positive: a page of one machine is on the other with one command, and `fetch` and `httpd` can talk to programs of other systems, once a cable reaches them.
- Positive: errors of others are errors here: tests serve bodies cut short, chunks without a size and headers without a name.
- Negative: eight clients that say nothing keep others waiting for 30 seconds.
- Negative: the number of a question comes from the clock. A machine on the cable can guess it, and could also just read it.
- Neutral: `httpd` follows symbolic links, as it follows what `nobody` may read.
