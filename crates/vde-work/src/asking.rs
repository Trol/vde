use std::{
    env,
    io::{self, Read, Write},
    process::{Child, Command, Stdio},
    sync::Arc,
};

use parking_lot::Mutex;

#[derive(Clone, Debug, Default)]
pub struct Asked {
    child: Arc<Mutex<Option<Child>>>,
}

impl Asked {
    pub fn stop(&self) {
        if let Some(child) = &mut *self.child.lock() {
            let _ = child.kill();
        }
    }
}

pub fn answered_by(
    program: &str,
    arguments: impl IntoIterator<Item = String>,
    told: &[u8],
    asked: &Asked,
) -> io::Result<Option<Vec<u8>>> {
    let program = env::current_exe()?.with_file_name(program);
    let mut child = Command::new(program)
        .args(arguments)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    let (stdin, stdout) = (child.stdin.take(), child.stdout.take());
    let mut answer = Vec::new();

    *asked.child.lock() = Some(child);

    if let Some(mut stdin) = stdin {
        stdin.write_all(told)?;
    }

    if let Some(mut stdout) = stdout {
        stdout.read_to_end(&mut answer)?;
    }

    let child = asked.child.lock().take();
    let is_done = match child {
        Some(mut child) => child.wait()?.success(),
        None => false,
    };

    Ok(is_done.then_some(answer))
}
