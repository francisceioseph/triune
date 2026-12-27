# Tutorial 3: Two machines

**Status:** Draft

This chapter joins two machines with a cable, moves a file from one to the other, and makes a server that both can use. It takes about half an hour. You need this repository, an editor on the host, and two terminals.

## 1. A cable

A cable is a folder. All machines that are started with the same one hear each other, and nothing of it reaches the network of your host. In the first terminal:

```bash
cargo run --release -p tos -- run --cable /tmp/cable one
```

and in the second:

```bash
cargo run --release -p tos -- run --cable /tmp/cable two
```

`one` and `two` at the end are folders too: each machine needs a disk of its own, and making it takes a minute. The first machine gets the number 1 on the cable, and the next one 2. Ask each who it is:

```
/home/me $ net
station 2, address 10.0.0.2/24
0 frames received, 0 sent, 0 lost
```

`/24` says that the first 24 bits of the address, `10.0.0`, are those of the cable, and the last 8 tell the machines apart. Now see whether the other one is there:

```
/home/me $ ping -c 1 one
one is 10.0.0.1: 56 octets
56 octets from 10.0.0.1: number 1, 4 ms
1 sent, 1 answered
```

The name `one` is in `/etc/hosts`. Type `net` again: it was not one frame that went out but two. The first asked all machines, "who has 10.0.0.1?", since a card has an address of its own that says nothing about 10.0.0.1. This is ARP, and the answer is kept for later.

## 2. A file

On machine one:

```
/home/me $ nc -l 9000 > notes
```

It waits at port 9000. A machine has one address and many programs, and the port says which of them is meant. On machine two:

```
/home/me $ nc one 9000 < /etc/motd
```

The file is on the other machine, and both programs ended. How did the first one know that there was no more? A connection is two streams, one for each way, and each side can end its own. `nc` does that at the end of its input.

The cable carries frames of at most 1500 octets, and could lose one. That a stream arrives whole and in order is the work of TCP, in [tcp.c](../../os/kernel/tcp.c): the receiver says up to where it has everything, and the sender sends again what is not confirmed in time. A test in [network.rs](../../os/tests/network.rs) loses every seventh frame, and the streams still arrive.

## 3. A server

Write this in `os/user/bin/oracle.to`:

```
module Main;

import System;

// "1T0" for 6.
func ternary(_ n: long) -> TOString {
    TOString out = "";
    while (n != 0) {
        // The rest is −1, 0 or 1, and what remains can be divided by 3.
        int r = (int)((n % 3 + 4) % 3) - 1;
        out = (r < 0 ? "T" : r > 0 ? "1" : "0").appending(out);
        n = (n - r) / 3;
    }
    return out.length() > 0 ? out : "0";
}

func serve(_ line: TOFile) throws {
    for (;;) {
        TOString? got = try line.readLine(max: 100);
        guard let text = got else {
            return;
        }
        TOString n = text.withoutNewLine();
        try line.write(n.isInteger() ? "\(n) = \(ternary(n.longValue()))\n" : "a number, please\n");
    }
}

func main() -> int {
    do {
        TOListener door = try TOListener.at(port: 9001);
        for (;;) {
            TOFile line = try door.accept();
            do {
                try serve(line);
            } catch let e {
                e.report(program: "oracle");
            }
        }
    } catch let e {
        e.report(program: "oracle");
    }
    return 1;
}
```

Stop both machines with `exit`, and start them again with `--fresh`, which makes new disks with the new program. Start `oracle &` on machine one, and on the other:

```
/home/me $ nc one 9001
6
6 = 1T0
-1
-1 = T
hello
a number, please
```

End it with Ctrl-D.

Three things in the program are there because the other side is a stranger:

- `readLine(max: 100)` takes no more than 100 octets. Without `max`, someone could send a line that never ends until the memory is full.
- The inner `do` keeps an error of one connection from ending the server. A client may leave at any time.
- What arrives is checked before it is used. `isInteger()` says whether it is a number.

## 4. Two clients

Connect from both machines at once: the second client waits until the first one ends, since the server is busy with one line at a time. The oldest answer of Unix is a process for each client:

```
            TOFile line = try door.accept();
            int child = try TOProcess.fork();
            if (child == 0) {
                try? serve(line);
                TOProcess.exit(0);
            }
            line.close();
            while (TOProcess.finished() != nil) {
            }
```

After the `fork` both have the connection, and it ends only when both have closed it. So the parent closes its own at once. The loop at the end fetches the children that have ended.

## 5. Pages

Machine one can show its files to all:

```
/home/me $ httpd -p 8000 &
```

On the other one `fetch one:8000/spec/` writes the page as it comes, in HTML. To see it as a page, start *Librarian* there and type `http://one:8000/` where it says *Find*. A click on a link goes on, and *Back* returns.

Look at what a request is. Connect with `nc one 8000`, type these two lines and an empty one:

```
GET /spec/ HTTP/1.1
Host: one
```

The answer is a line with a status, some headers, an empty line and the page. Programs of 1997 and of today understand each other with it. That it is plain text has a price: every machine on the cable can read it, too.

## What to try

- Write `10.0.0.1 library` to `/etc/hosts` of machine one as `root` (`su`), and start `named` there. On machine two write `nameserver 10.0.0.1` to `/etc/resolv.conf`. Now `ping library` works, with a name that only the other machine knows.
- Type `net` while `nc` is connected, and again after it ended. The side that ended first is in `time-wait` for a minute: the other may not have heard that its end was confirmed, and a late segment must not reach a new connection.
- Start a third machine.
- Read [ADR-0117](../adr/0117-the-network-in-the-kernel.md) for what the network does not do, and [ADR-0116](../adr/0116-network-card-and-cable.md) for the card itself.
