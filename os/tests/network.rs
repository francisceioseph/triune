//! Two machines and a cable (ADR-0116, ADR-0117): each runs Triune OS, and they take
//! turns, so that a run repeats exactly, also with a cable that loses frames.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::fmt::Write as _;
use std::io::Cursor;
use std::path::Path;
use std::rc::Rc;
use std::sync::OnceLock;

use tos::mkfs::Fs;
use tvm::device::{Arrival, Disk, Input};
use tvm::machine::{Config, Stop};
use tvm::network::{Cable, Fate, Hub, Network};
use tvm::platform::System;

/// RAM of each: 3¹⁴ trytes, 2187 pages.
const RAM: usize = 4_782_969;

/// How many instructions a machine executes in its turn.
const TURN: u64 = 1000;

/// What is typed at a console. When nothing is left, nothing more arrives.
struct Typed(VecDeque<u8>);

impl Input for Typed {
    fn next(&mut self, _wait: bool) -> std::io::Result<Arrival> {
        Ok(self.0.pop_front().map_or(Arrival::NotYet, Arrival::Octet))
    }
}

/// What a machine wrote, to read while it runs.
#[derive(Clone, Default)]
struct Written(Rc<RefCell<Vec<u8>>>);

impl std::io::Write for Written {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.borrow_mut().extend(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

struct Machine {
    system: System<Typed, Written>,
    output: Written,
    ran: u64,
    stop: Option<Stop>,
}

impl Machine {
    fn new(station: u32, hub: &Hub, disk: Vec<u8>, typed: &str) -> Self {
        let output = Written::default();
        let firmware = tos::firmware().unwrap();
        let kernel = tos::kernel().unwrap_or_else(|e| panic!("{}", e.join("\n")));
        let mut system = System::boot(
            Config { ram_size: RAM },
            &firmware,
            Some(&kernel),
            Typed(typed.bytes().collect()),
            output.clone(),
        )
        .expect("boots");
        system.attach_disk(Disk::new(Box::new(Cursor::new(disk))).expect("a disk"));
        system.attach_network(Network::new(station, hub.cable()));
        let harts = std::env::var("TOS_HARTS").map_or(1, |n| n.parse().expect("a number"));
        system.set_harts(harts);
        Self {
            system,
            output,
            ran: 0,
            stop: None,
        }
    }

    /// What the console shows, without the kernel's first two lines.
    fn text(&self) -> String {
        let all = String::from_utf8_lossy(&self.output.0.borrow()).into_owned();
        all.splitn(3, '\n').nth(2).unwrap_or("").to_owned()
    }
}

/// Runs the machines in turns until all have stopped, or for `more` instructions of
/// each. One that has stopped is off: it hears nothing more.
fn run(machines: &mut [Machine], more: u64) {
    let mut left = more;
    while left > 0 && machines.iter().any(|m| m.stop.is_none()) {
        left = left.saturating_sub(TURN);
        for m in machines.iter_mut().filter(|m| m.stop.is_none()) {
            m.ran += TURN;
            match m.system.run(Some(m.ran)).expect("no error of the host") {
                Stop::StepLimit => {}
                stop => m.stop = Some(stop),
            }
        }
    }
}

/// A disk whose shell is the program `os/tests/network/ends.c`.
fn disk() -> Vec<u8> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/network/ends.c");
    let program = tos::objc_c_program(&path).unwrap_or_else(|e| panic!("{}", e.join("\n")));
    let mut fs = Fs::new(2000, 100);
    fs.add_device("/dev/console", 1).unwrap();
    fs.add_device("/dev/network", 9).unwrap();
    let init = tos::program("init").unwrap();
    fs.add_file("/bin/init", &init.to_octets()).unwrap();
    fs.add_file("/bin/sh", &program.to_octets()).unwrap();
    if !program.uses.is_empty() {
        tos::add_libraries(&mut fs).unwrap();
    }
    fs.image().unwrap()
}

/// Runs `what` between station 1, the server, and station 2, over `hub`. Returns what
/// each wrote.
fn between(hub: &Hub, what: &str, limit: u64) -> (String, String) {
    let disk = disk();
    let mut two = [
        Machine::new(1, hub, disk.clone(), &format!("server {what}\n")),
        Machine::new(2, hub, disk, &format!("client {what}\n")),
    ];
    run(&mut two, limit);
    let texts = (two[0].text(), two[1].text());
    let stops = (two[0].stop, two[1].stop);
    let done = Some(Stop::Exit(0));
    assert_eq!(stops, (done, done), "{}\n{}", texts.0, texts.1);
    texts
}

/// A frame in a few words, as a listener on the cable would tell it.
fn tell(frame: &[u8]) -> String {
    let n16 = |i: usize| u32::from(frame[i]) << 8 | u32::from(frame[i + 1]);
    let n32 = |i: usize| n16(i) << 16 | n16(i + 2);
    match (n16(12), frame.get(23)) {
        (0x0806, _) => format!("arp {} for {}", n16(20), frame[41]),
        (0x0800, Some(6)) => {
            let head = usize::from(frame[46] >> 4) * 4;
            let flags: String = ["F", "S", "R", "P", "A"]
                .iter()
                .enumerate()
                .filter(|(i, _)| frame[47] >> i & 1 == 1)
                .map(|(_, f)| *f)
                .collect();
            let size = n16(16) as usize - 20 - head;
            format!(
                "tcp from {} {flags} seq {} ack {} window {} octets {size}",
                frame[29],
                n32(38),
                n32(42),
                n16(48),
            )
        }
        (0x0800, Some(protocol)) => format!("ip {protocol} from {}", frame[29]),
        _ => "?".into(),
    }
}

/// A cable that does with each frame what `decide` says. With `TOS_FRAMES` set, it
/// tells them.
fn cable(mut decide: impl FnMut(u64, &[u8]) -> Fate + Send + 'static) -> Hub {
    let telling = std::env::var_os("TOS_FRAMES").is_some();
    Hub::with_trouble(move |n, frame| {
        let fate = decide(n, frame);
        if telling {
            println!("{n} {} {fate:?}", tell(frame));
        }
        fate
    })
}

/// The lines of `text` without the counters and the ports, which depend on what each
/// step costs.
fn lines(text: &str) -> String {
    text.lines()
        .filter(|l| !l.starts_with("station "))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Whether a frame has a segment of TCP with data.
fn has_data(frame: &[u8]) -> bool {
    tell(frame)
        .split("tcp ")
        .nth(1)
        .is_some_and(|t| !t.ends_with("octets 0"))
}

const GOOD: &str = "50000 came, 0 wrong";

#[test]
fn a_stream_each_way() {
    let hub = cable(|_, _| Fate::Arrive);
    let (server, client) = between(&hub, "stream 50000", 60_000_000);
    println!("{} frames\n{server}\n{client}", hub.frames());
    assert_eq!(
        lines(&server),
        format!("server stream 50000\nfrom 10.0.0.2\n{GOOD}")
    );
    // The one that closed first remembers it.
    assert!(lines(&client).ends_with(" 10.0.0.1 80 time-wait 0 0 0"));
}

/// Every seventh frame is lost, some come twice, and some late.
#[test]
fn a_cable_that_loses_frames() {
    let hub = cable(|n, _| match n % 21 {
        5 | 12 | 19 => Fate::Lose,
        8 => Fate::Twice,
        15 => Fate::Late,
        _ => Fate::Arrive,
    });
    let (server, client) = between(&hub, "stream 50000", 200_000_000);
    println!("{} frames\n{server}\n{client}", hub.frames());
    assert!(server.contains(GOOD) && client.contains(GOOD));
}

/// One lost segment in the middle comes again after three answers, not after the timer.
#[test]
fn one_lost_segment() {
    let mut data = 0;
    let hub = cable(move |_, frame| {
        data += u32::from(has_data(frame));
        if data == 20 && has_data(frame) {
            data += 1;
            return Fate::Lose;
        }
        Fate::Arrive
    });
    let (server, client) = between(&hub, "stream 50000", 60_000_000);
    println!("{} frames\n{server}\n{client}", hub.frames());
    assert!(server.contains(GOOD) && client.contains(GOOD));
}

/// A reader that is slow fills its ring; the other side waits, asks, and loses nothing.
#[test]
fn a_window_that_closes() {
    let hub = cable(|_, _| Fate::Arrive);
    let (server, client) = between(&hub, "slow 30000", 60_000_000);
    println!("{} frames\n{server}\n{client}", hub.frames());
    assert!(server.contains("30000 came, 0 wrong"));
}

/// Both ask at once, and get one connection.
#[test]
fn both_call() {
    let hub = cable(|_, _| Fate::Arrive);
    let (server, client) = between(&hub, "both 5000", 60_000_000);
    println!("{} frames\n{server}\n{client}", hub.frames());
    for text in [server, client] {
        assert!(text.contains("connect: ok\n5000 came, 0 wrong"));
    }
}

#[test]
fn questions_in_datagrams() {
    let hub = cable(|_, _| Fate::Arrive);
    let (server, client) = between(&hub, "datagrams", 60_000_000);
    println!("{} frames\n{server}\n{client}", hub.frames());
    assert!(client.contains("question 0\nquestion 1\nquestion 2\nConnection refused\n"));
}

/// No program at the port, no machine at the address, and no way there.
#[test]
fn nobody_there() {
    let hub = cable(|_, _| Fate::Arrive);
    let (server, client) = between(&hub, "nobody", 60_000_000);
    println!("{} frames\n{server}\n{client}", hub.frames());
    assert!(client.contains(
        "connect: Connection refused\nafter 0 s\n\
         connect: No route to host\nafter 3 s\n\
         connect: Network is unreachable\nafter 0 s\n"
    ));
}

/// A cable that breaks says nothing. Who waits for an answer gives up in the end.
#[test]
fn a_broken_cable() {
    let hub = cable(|n, _| if n < 12 { Fate::Arrive } else { Fate::Lose });
    let (_, client) = between(&hub, "gone", 700_000_000);
    println!("{} frames\n{client}", hub.frames());
    assert!(client.contains("write: Connection timed out\nafter "));
}

/// The disk of `tos`, made once.
fn system_disk() -> Vec<u8> {
    static DISK: OnceLock<Vec<u8>> = OnceLock::new();
    DISK.get_or_init(|| {
        let disk = tos::system_disk_at(0).unwrap_or_else(|e| panic!("{}", e.join("\n")));
        tos::without_password(disk)
    })
    .clone()
}

/// Two machines as `tos run` makes them, with what is typed at each.
fn two_systems(hub: &Hub, one: &str, two: &str) -> [Machine; 2] {
    [
        Machine::new(1, hub, system_disk(), one),
        Machine::new(2, hub, system_disk(), two),
    ]
}

/// `net`, `ping` and `nc` between two shells.
#[test]
fn two_shells() {
    let hub = cable(|_, _| Fate::Arrive);
    let mut machines = two_systems(
        &hub,
        "nc -l 9000 > got < /dev/null; cmp got /usr/share/doc/triune/spec/01-data-types.md && echo same\nexit\n",
        "sleep 1; ping -c 2 one\nnc one 9000 < /usr/share/doc/triune/spec/01-data-types.md\n\
         nc one 9001\nping -c 1 three\nnet\nexit\n",
    );
    run(&mut machines, 120_000_000);
    let [one, two] = [machines[0].text(), machines[1].text()];
    println!("{one}\n{two}");
    assert_eq!(machines[0].stop, Some(Stop::Exit(0)));
    assert_eq!(machines[1].stop, Some(Stop::Exit(0)));
    assert!(one.contains("\nsame\n"));
    assert!(two.contains("one is 10.0.0.1: 56 octets\n56 octets from 10.0.0.1: number 1, "));
    assert!(two.contains("\n2 sent, 2 answered\n"));
    assert!(two.contains("\nnc: 10.0.0.1:9001: Connection refused\n"));
    assert!(two.contains("\n1 sent, 0 answered\n"));
    assert!(two.contains("\nstation 2, address 10.0.0.2/24\n"));
}

/// `named`, `httpd` and `fetch`: one machine has a name for itself that the other
/// asks for.
#[test]
fn names_and_pages() {
    let hub = cable(|_, _| Fate::Arrive);
    let mut machines = two_systems(
        &hub,
        "su\necho 10.0.0.1 Library.triune library >> /etc/hosts\nnamed &\nhttpd > /tmp/log &\n\
         nc -l 9000 < /dev/null\nps -A -o user | grep nobody | wc -l\nkill %1 %2\ncat /tmp/log\nexit\nexit\n",
        "fetch library\nsu\necho nameserver 10.0.0.1 > /etc/resolv.conf\nexit\nsleep 2\n\
         fetch library/spec | head -n 3\nfetch -o got LIBRARY.triune/spec/01-data-types.md\n\
         cmp got /usr/share/doc/triune/spec/01-data-types.md && echo same\nfetch attic\n\
         echo done | nc one 9000\nexit\n",
    );
    run(&mut machines, 150_000_000);
    let [one, two] = [machines[0].text(), machines[1].text()];
    println!("{one}\n{two}");
    assert_eq!(machines[0].stop, Some(Stop::Exit(0)));
    assert_eq!(machines[1].stop, Some(Stop::Exit(0)));
    assert!(
        one.contains("\n      3\n"),
        "both go on as nobody, and so did a child"
    );
    assert!(one.contains(
        "\n10.0.0.2 \"GET /spec HTTP/1.1\" 301 0\n10.0.0.2 \"GET /spec/ HTTP/1.1\" 200 "
    ));
    assert!(two.contains("fetch: library: Name or service not known\n"));
    assert!(two.contains("\n<title>/spec/</title>\n"));
    assert!(two.contains("\nsame\n"));
    assert!(two.contains("fetch: attic: Name or service not known\n"));
}

/// Answers of servers that are not `httpd`.
#[test]
fn odd_servers() {
    let hub = cable(|_, _| Fate::Arrive);
    let answers = [
        (
            "Transfer-Encoding: chunked",
            "5\\r\\nhello\\r\\n6;a=b\\r\\n world\\r\\n0\\r\\nLast: 1\\r\\n\\r\\n",
        ),
        ("Transfer-Encoding: chunked", "5\\r\\nhel"),
        ("Transfer-Encoding: chunked", "x\\r\\n"),
        ("Content-Length: 9", "short"),
        ("Content-Length: 4", "long, really"),
        ("Content-Length: -4", "x"),
        ("Any: 1", "to the end"),
        (": 1", "x"),
        ("Zero: 1", ""),
    ];
    let mut typed = String::from("cat > a << E\n");
    for (header, body) in answers {
        let _ = writeln!(typed, "HTTP/1.1 200 OK\\r\\n{header}\\r\\n\\r\\n{body}");
    }
    typed.push_str("HTTP/1.1 302 Off\\r\\nLocation: ftp://x/\\r\\n\\r\\n\nWhat?\\r\\n\nE\n");
    typed.push_str(
        "n=8000; while read -r l; do n=$((n+1)); printf \"$l\" | nc -l $n > /dev/null & sleep 1; \
         fetch localhost:$n; echo \" $?\"; done < a\nexit\n",
    );
    let mut machines = [Machine::new(1, &hub, system_disk(), &typed)];
    run(&mut machines, 150_000_000);
    let text = machines[0].text();
    println!("{text}");
    let end = text.rfind("done < a\n").expect("the loop") + 9;
    let shown: Vec<&str> = text[end..]
        .lines()
        .filter(|l| !l.starts_with('['))
        .collect();
    assert_eq!(
        shown,
        [
            "hello world 0",
            "helfetch: the connection ended early",
            " 2",
            "fetch: a chunk without a size",
            " 2",
            "shortfetch: the connection ended early",
            " 2",
            "long 0",
            "fetch: a length that is no number",
            " 2",
            "to the end 0",
            "fetch: a header without a name",
            " 2",
            " 0",
            "fetch: it moved to ftp://x/, which is no page of http",
            " 2",
            "fetch: this is no answer of HTTP",
            " 2",
            "/home/me $ exit",
        ]
    );
}

/// Something on the cable that is no Triune: a test that speaks in frames.
struct Stranger(Box<dyn Cable>);

const STRANGER: [u8; 6] = [2, 0, 0, 0, 0, 9];

impl Stranger {
    /// The checksum of the Internet.
    fn sum(octets: &[u8]) -> u16 {
        let mut sum: u32 = octets
            .chunks(2)
            .map(|c| u32::from(c[0]) << 8 | u32::from(*c.get(1).unwrap_or(&0)))
            .sum();
        while sum > 0xFFFF {
            sum = (sum >> 16) + (sum & 0xFFFF);
        }
        !(sum as u16)
    }

    /// A packet from 10.0.0.9 to 10.0.0.1, whose sums are right.
    fn packet(protocol: u8, payload: &[u8]) -> Vec<u8> {
        let mut p = payload.to_vec();
        let at = match protocol {
            1 => 2,
            6 => 16,
            _ => 6,
        };
        if p.len() >= at + 2 {
            p[at..at + 2].fill(0);
            let mut all = p.clone();
            if protocol != 1 {
                if all.len() % 2 == 1 {
                    all.push(0);
                }
                all.extend([10, 0, 0, 9, 10, 0, 0, 1, 0, protocol]);
                all.extend((p.len() as u16).to_be_bytes());
            }
            let sum = Self::sum(&all);
            p[at..at + 2].copy_from_slice(&sum.to_be_bytes());
        }
        let mut h = vec![0x45, 0, 0, 0, 0, 1, 0, 0, 64, protocol, 0, 0];
        h.extend([10, 0, 0, 9, 10, 0, 0, 1]);
        h[2..4].copy_from_slice(&((20 + p.len()) as u16).to_be_bytes());
        let sum = Self::sum(&h);
        h[10..12].copy_from_slice(&sum.to_be_bytes());
        h.extend(p);
        h
    }

    fn frame(kind: u16, rest: &[u8]) -> Vec<u8> {
        let mut f = vec![0x02, 0x54, 0x52, 0, 0, 1];
        f.extend(STRANGER);
        f.extend(kind.to_be_bytes());
        f.extend(rest);
        f
    }

    /// Sends a frame, lets `m` run, and gives what it answered.
    fn say(&mut self, m: &mut Machine, frame: &[u8]) -> Vec<Vec<u8>> {
        self.0.send(frame);
        run(std::slice::from_mut(m), 60_000);
        std::iter::from_fn(|| self.0.receive()).collect()
    }

    fn asks_who(&mut self, m: &mut Machine) -> Vec<Vec<u8>> {
        let mut arp = vec![0, 1, 8, 0, 6, 4, 0, 1];
        arp.extend(STRANGER);
        arp.extend([10, 0, 0, 9, 0, 0, 0, 0, 0, 0, 10, 0, 0, 1]);
        self.say(m, &Self::frame(0x0806, &arp))
    }

    fn echo(&mut self, m: &mut Machine) -> Vec<Vec<u8>> {
        let packet = Self::packet(1, &[8, 0, 0, 0, 1, 2, 3, 4, 5, 6, 7]);
        self.say(m, &Self::frame(0x0800, &packet))
    }
}

/// A machine that waits for a connection to port 80, and a stranger on its cable.
fn met_by_a_stranger() -> (Machine, Stranger) {
    let hub = cable(|_, _| Fate::Arrive);
    let mut m = Machine::new(1, &hub, disk(), "server stream 10\n");
    let stranger = Stranger(hub.cable());
    run(std::slice::from_mut(&mut m), 12_000_000);
    assert_eq!(m.text(), "server stream 10\n");
    (m, stranger)
}

#[test]
fn a_stranger_hears_what_the_standards_say() {
    let (mut m, mut s) = met_by_a_stranger();
    let answers = s.asks_who(&mut m);
    assert_eq!(answers.len(), 1);
    assert_eq!(answers[0][..6], STRANGER);
    // An answer: 02-54-52-00-00-01 has 10.0.0.1.
    assert_eq!(
        answers[0][20..32],
        [0, 2, 2, 0x54, 0x52, 0, 0, 1, 10, 0, 0, 1]
    );
    let answers = s.echo(&mut m);
    assert_eq!(answers.len(), 1);
    let p = &answers[0][14..];
    assert_eq!((Stranger::sum(&p[..20]), Stranger::sum(&p[20..])), (0, 0));
    assert_eq!(p[20..22], [0, 0]);
    assert_eq!(p[24..], [1, 2, 3, 4, 5, 6, 7]);
    // A datagram to a port without a program: which one it was comes back.
    let udp = Stranger::packet(17, &[4, 0, 0, 99, 0, 9, 0, 0, 1]);
    let answers = s.say(&mut m, &Stranger::frame(0x0800, &udp));
    assert_eq!(answers.len(), 1);
    assert_eq!(answers[0][34..36], [3, 3]);
    assert_eq!(answers[0][42..], udp[..28]);
    // A segment that nobody expects, and a question to a port without a program.
    let ack = [
        4, 0, 0, 80, 0, 0, 0, 5, 0, 0, 0, 7, 0x50, 16, 1, 0, 0, 0, 0, 0,
    ];
    let mut syn = ack;
    syn[3] = 81;
    syn[13] = 2;
    let answer = |s: &mut Stranger, m: &mut Machine, segment: &[u8]| {
        let frame = Stranger::frame(0x0800, &Stranger::packet(6, segment));
        let answers = s.say(m, &frame);
        answers.iter().map(|a| tell(a)).collect::<Vec<_>>()
    };
    assert_eq!(
        answer(&mut s, &mut m, &ack),
        ["tcp from 1 R seq 7 ack 0 window 0 octets 0"]
    );
    assert_eq!(
        answer(&mut s, &mut m, &syn),
        ["tcp from 1 RA seq 0 ack 6 window 0 octets 0"]
    );
    // The program answers four at a time; the fifth has to ask again.
    let mut heard = 0;
    for port in 1..6 {
        syn[1] = port;
        syn[3] = 80;
        heard += answer(&mut s, &mut m, &syn).len();
    }
    assert_eq!(heard, 4);
}

/// A stranger that never has room keeps a connection only as long as a program does:
/// one that nobody has any more ends after some tries.
#[test]
fn a_stranger_without_room() {
    let hub = cable(|_, _| Fate::Arrive);
    let mut m = Machine::new(1, &hub, disk(), "server leaves 10\n");
    let mut s = Stranger(hub.cable());
    run(std::slice::from_mut(&mut m), 12_000_000);
    s.asks_who(&mut m);
    let segment = |flags: u8, seq: u32, ack: u32| {
        let mut p = vec![4, 0, 0, 80];
        p.extend(seq.to_be_bytes());
        p.extend(ack.to_be_bytes());
        p.extend([0x50, flags, 0, 0, 0, 0, 0, 0]);
        Stranger::frame(0x0800, &Stranger::packet(6, &p))
    };
    let answers = s.say(&mut m, &segment(2, 5, 0));
    let first = u32::from_be_bytes(answers[0][38..42].try_into().unwrap());
    let full = segment(16, 6, first.wrapping_add(1));
    s.say(&mut m, &full);
    let mut asked = 0;
    let mut quiet = 0;
    // A probe comes every minute at most.
    while quiet < 70 && asked < 20 {
        run(std::slice::from_mut(&mut m), 1_000_000);
        quiet += 1;
        let mut frames: Vec<_> = std::iter::from_fn(|| s.0.receive()).collect();
        while let Some(frame) = frames.pop() {
            if frame[12..14] == [8, 6] {
                // To ask says who the stranger is, too.
                let mut more = s.asks_who(&mut m);
                more.retain(|f| f[12..14] != [8, 6]);
                frames.extend(more);
                continue;
            }
            assert!(tell(&frame).contains("octets 1"), "{}", tell(&frame));
            s.0.send(&full);
            quiet = 0;
            asked += 1;
        }
    }
    assert!((5..=15).contains(&asked), "{asked} times");
    s.asks_who(&mut m);
    let answers = s.say(&mut m, &full);
    let refused = |f: &Vec<u8>| tell(f).starts_with("tcp from 1 R ");
    assert!(answers.iter().any(refused));
}

/// Frames that nobody should send. None may stop the kernel, and what it does well it
/// still does afterwards.
#[test]
fn a_stranger_talks_nonsense() {
    let (mut m, mut s) = met_by_a_stranger();
    let mut state = 20_261_227_u64;
    let mut random = move |below: usize| {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((state >> 33) % below as u64) as usize
    };
    s.asks_who(&mut m);
    for _ in 0..3000 {
        let protocol = [1, 6, 6, 6, 17, 200][random(6)];
        let mut payload: Vec<u8> = (0..random(60)).map(|_| random(256) as u8).collect();
        if protocol == 6 && payload.len() >= 20 {
            // Nearly right: a port that listens, few others, and numbers that are close.
            payload[..4].copy_from_slice(&[9, random(3) as u8, 0, 80]);
            payload[4..11].fill(0);
            payload[12] = (random(8) as u8) << 4;
            payload[13] = random(32) as u8;
        }
        let mut packet = Stranger::packet(protocol, &payload);
        if random(3) == 0 {
            let at = random(20);
            packet[at] = random(256) as u8;
            packet[10..12].fill(0);
            let sum = Stranger::sum(&packet[..20]);
            packet[10..12].copy_from_slice(&sum.to_be_bytes());
        }
        let kind = [0x0800, 0x0800, 0x0800, 0x0800, 0x0806, 0x1234][random(6)];
        let mut frame = Stranger::frame(kind, &packet);
        frame.truncate(14 + random(frame.len()));
        s.0.send(&frame);
        if random(4) == 0 {
            run(std::slice::from_mut(&mut m), 40_000);
        }
    }
    run(std::slice::from_mut(&mut m), 1_000_000);
    while s.0.receive().is_some() {}
    assert_eq!(s.asks_who(&mut m).len(), 1, "{}", m.text());
    assert_eq!(s.echo(&mut m).len(), 1);
    assert_eq!(m.stop, None, "{}", m.text());
}
