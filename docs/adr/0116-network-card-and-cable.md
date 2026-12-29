# ADR-0116: Give the platform a network card, and join machines by a folder

- **Status:** Accepted
- **Date:** 2026-12-27
- **Affects:** [spec §9.6 to §9.8](../../spec/09-platform.md#network-card), TVM, `tos run`

## Context

Milestone [M30](../architecture/roadmap.md#m30-a-network) joins machines. The platform has no device for that. The program on the host must also carry what the machines send, and two constraints apply:

- a run without real time repeats exactly, also with a network, or nothing about it can be tested;
- `tos run` works for a user without special rights, and does not open a port to the network of the host unasked.

The project owner delegated this phase, and reviewed the decision on 2026-12-28.

## Decision

**The frames are those of Ethernet**, with 14 to 1514 octets, one in each tryte of RAM. The checksum at their end is the cable's affair and is not seen.

**The card has six registers and no ring.** Software writes an address and a length to send, and an address to receive the oldest frame that waits. Both end before the next instruction. The card is interrupt source 5, in page −9.

**A card has a number, `STATION`, from its cable.** Its address is 02-54-52, which is in the range that anybody may use, and then the 24 bits of the number. So a kernel can also derive an address of IP from it, and two machines talk with nothing configured.

**A cable is a folder.** `--cable DIR` puts a datagram socket into the folder, named by the station number, the first one free. A frame goes to every other socket there. The machines need no server, and may come and go. A socket that a machine left behind when it was killed is used again.

**In tests a cable is a queue in memory.** Machines of one process take turns, so runs repeat. The queue can lose frames, repeat them and swap them, by a rule that the test gives.

**One machine per disk.** Two machines now run at once more often, and both would write the disk of one `DIR`. `tos run` refuses to start a second one there.

## Alternatives considered

### Frames of trytes

A ternary cable could carry 243 values in five trits. But a machine that talks to no other kind learns less, and shows less. The network is where the machine meets the binary world, as with files ([ADR-0029](0029-triune-os-file-system.md)).

### A card that sends IP packets, with no addresses of its own

It saves ARP, about a hundred lines. It hides the idea that a network is made of networks, and that a name on one layer is found by asking on the layer below.

### VirtIO

A kernel driver for it would be useful elsewhere. Its rings and features take more pages than the rest of chapter 9, and what they are good for, few exits from a virtual machine, means nothing here.

### The network of the host

A `tap` device needs rights. The way without them is to end each connection in the emulator and open another from there, which needs a second TCP in Rust. The project owner decided in the review that the machines stay apart from it. They reach each other and nothing else, so nothing on them can harm or be harmed.

## Consequences

- Positive: the driver is some 50 lines, and a lost frame can be shown on purpose.
- Positive: two people on one computer, or two terminals, are enough to teach a network.
- Negative: each frame takes an interrupt or a look at a register. It does not matter at 1514 octets and the speed of TVM.
- Negative: a folder works on hosts with Unix sockets only.
- Neutral: all see all frames, as on the first Ethernet. A program with the rights to read them can, which is one more reason for encryption, later.
