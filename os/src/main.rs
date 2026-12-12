//! The `tos` command: builds Triune OS into a directory, ready for TVM.

use std::process::ExitCode;
use std::{env, fs};

const USAGE: &str = "\
Usage: tos [DIR]

Builds Triune OS (ADR-0028) into DIR, by default os/build: the firmware
(firmware.tim), the kernel (kernel.tim) and the system disk (disk.img).
Then run it with

  tvm --firmware DIR/firmware.tim --disk DIR/disk.img DIR/kernel.tim

The disk keeps what the system writes; build it again to start afresh.";

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.iter().any(|a| a == "-h" || a == "--help") {
        println!("{USAGE}");
        return ExitCode::SUCCESS;
    }
    if args.len() > 1 {
        eprintln!("tos: too many arguments\n\n{USAGE}");
        return ExitCode::from(64);
    }
    let out = args
        .first()
        .map_or_else(|| tos::os_dir().join("build"), Into::into);
    let result = (|| {
        let firmware = tos::firmware()?;
        let kernel = tos::kernel()?;
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(0));
        let disk = tos::system_disk_at(now)?;
        let io = |e: std::io::Error| vec![format!("{}: {e}", out.display())];
        fs::create_dir_all(&out).map_err(io)?;
        fs::write(out.join("firmware.tim"), firmware.to_string()).map_err(io)?;
        fs::write(out.join("kernel.tim"), kernel.to_string()).map_err(io)?;
        fs::write(out.join("disk.img"), disk).map_err(io)?;
        Ok::<(), Vec<String>>(())
    })();
    match result {
        Ok(()) => {
            let d = out.display();
            println!("built {d}/firmware.tim, {d}/kernel.tim and {d}/disk.img");
            println!("run:  tvm --firmware {d}/firmware.tim --disk {d}/disk.img {d}/kernel.tim");
            ExitCode::SUCCESS
        }
        Err(errors) => {
            for e in errors {
                eprintln!("{e}");
            }
            ExitCode::FAILURE
        }
    }
}
