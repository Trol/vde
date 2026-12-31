use std::{
    fs::File,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

use xtask::{Error, Result, Tool};

use crate::vm::{Folder, files_served, kernel, lines_of, programs, spawned};

const MEBIBYTE: u64 = 1 << 20;

pub fn tested() -> Result<()> {
    const PATIENCE: Duration = Duration::from_secs(120);

    println!("== the tests of vde-drives");

    let tests = built()?;

    println!("== a virtual machine with drives that are made up");

    let folder = Folder::new()?;
    let _files = files_served(&folder.0)?;
    let boot_log = programs()?.join("vm-drives-boot.log");

    let mut machine = Command::new("qemu-system-x86_64");
    let guest = Path::new(env!("CARGO_MANIFEST_DIR")).join("vm/drives.sh");

    machine
        .current_dir(&folder.0)
        .args(["-enable-kvm", "-cpu", "host", "-smp", "4", "-m", "3G"])
        .args(["-object", "memory-backend-memfd,id=memory,size=3G,share=on"])
        .args(["-machine", "q35,memory-backend=memory"])
        .arg("-kernel")
        .arg(kernel()?)
        .arg("-append")
        .arg(format!(
            "console=ttyS0 quiet panic=-1 rootfstype=virtiofs root=root ro init={} \
             vde.throwaway-drives vde.tests={}",
            guest.display(),
            tests.display()
        ))
        .args(["-chardev", "socket,id=files,path=files.sock"])
        .args(["-device", "vhost-user-fs-pci,chardev=files,tag=root"])
        .args(["-vga", "none", "-nic", "none", "-monitor", "none"])
        .args(["-display", "none", "-device", "qemu-xhci"]);

    for (name, size, device) in [
        ("a", 700, "ide-hd,bus=ide.0"),
        ("b", 700, "ide-hd,bus=ide.1"),
        ("c", 700, "ide-hd,bus=ide.2"),
        ("d", 128, "ide-hd,bus=ide.3"),
        ("e", 128, "usb-storage,removable=on"),
        ("f", 700, "nvme,serial=made-up"),
    ] {
        let path = folder.0.join(name);

        File::create(&path)
            .and_then(|drive| drive.set_len(size * MEBIBYTE))
            .map_err(|source| Error::Write { path, source })?;
        machine
            .args([
                "-drive",
                &format!("file={name},if=none,id={name},format=raw,cache=unsafe"),
            ])
            .args(["-device", &format!("{device},drive={name}")]);
    }

    machine
        .arg("-serial")
        .arg(format!("file:{}", boot_log.display()))
        .args(["-serial", "stdio", "-no-reboot"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped());

    let mut machine = spawned(machine, "qemu-system-x86_64", Tool::Qemu)?;

    let lines = lines_of(machine.0.stdout.take());
    let until = Instant::now() + PATIENCE;

    while let Ok(line) = lines.recv_timeout(until.saturating_duration_since(Instant::now())) {
        match line.trim_end() {
            "vm: done" => return Ok(()),

            "vm: FAILED drives" => {
                return Err(Error::CheckFailed {
                    check: "drives".to_owned(),
                });
            }

            line => println!("{line}"),
        }
    }

    Err(Error::MachineStopped { boot_log })
}

fn built() -> Result<PathBuf> {
    const SAYS_WHERE: &str = "Executable unittests src/lib.rs (";

    let failed = |code| Error::StepFailed {
        step: "tests of vde-drives",
        code,
    };
    let built = Command::new("cargo")
        .args(["test", "-p", "vde-drives", "--lib", "--no-run"])
        .args(["--features", "throwaway-drives"])
        .output()
        .map_err(|source| Error::Spawn {
            program: "cargo",
            source,
        })?;
    let said = String::from_utf8_lossy(&built.stderr);

    if !built.status.success() {
        eprint!("{said}");
        return Err(failed(built.status.code()));
    }

    let path = said
        .lines()
        .find_map(|line| line.trim().strip_prefix(SAYS_WHERE)?.strip_suffix(')'))
        .ok_or_else(|| failed(None))?;

    std::path::absolute(path).map_err(|source| Error::Read {
        path: PathBuf::from(path),
        source,
    })
}
