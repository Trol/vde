use std::{
    io,
    path::Path,
    process::{Command, Stdio},
};

use xtask::{Error, Result, Tool};

use crate::task::Step;

pub fn all(steps: &[Step]) -> Result<()> {
    for tool in steps.iter().filter_map(|step| step.needs) {
        installed(tool)?;
    }

    for step in steps {
        println!("== {}", step.name);

        let status = Command::new(step.program)
            .args(step.args)
            .status()
            .map_err(|source| Error::Spawn {
                program: step.program,
                source,
            })?;

        if !status.success() {
            return Err(Error::StepFailed {
                step: step.name,
                code: status.code(),
            });
        }
    }

    Ok(())
}

pub fn lay_the_pointers(programs: &Path, icons: &Path) -> Result<()> {
    const PROGRAM: &str = "vde-pointers";

    let status = Command::new(programs.join(PROGRAM))
        .arg(icons.join("VDE"))
        .status()
        .map_err(|source| Error::Spawn {
            program: PROGRAM,
            source,
        })?;

    if status.success() {
        Ok(())
    } else {
        Err(Error::StepFailed {
            step: PROGRAM,
            code: status.code(),
        })
    }
}

fn installed(tool: Tool) -> Result<()> {
    let (program, args): (_, &[&str]) = match tool {
        Tool::Formatter => ("rust-formatter", &["--version"]),
        Tool::Audit => ("cargo", &["audit", "--version"]),
        Tool::Nextest => ("cargo", &["nextest", "--version"]),
        Tool::Qemu => ("qemu-system-x86_64", &["--version"]),
        Tool::Virtiofsd => ("virtiofsd", &["--version"]),
    };

    let answered = Command::new(program)
        .args(args)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();

    match answered {
        Ok(status) if status.success() => Ok(()),
        Ok(_) => Err(Error::ToolMissing { tool }),
        Err(source) if source.kind() == io::ErrorKind::NotFound => Err(Error::ToolMissing { tool }),
        Err(source) => Err(Error::Spawn { program, source }),
    }
}
