use std::{
    env, fs,
    io::Write,
    os::unix::net::UnixStream,
    path::{Path, PathBuf},
    process::{self, Child, Command, Stdio},
    sync::Arc,
    thread,
};

use parking_lot::Mutex;
use vde_shares::Unreached;

use crate::{
    link::{Dials, Link},
    sftp::Sftp,
    tree::Tree,
    wire,
};

pub struct Folder(pub PathBuf);

pub struct Server {
    child: Arc<Mutex<Child>>,
}

pub struct Never;

pub struct Asked {
    pub kind: u8,
}

pub enum Says {
    Status(u32),
    Handle,
    Data(Vec<u8>),
    Names(Vec<(Vec<u8>, u32, u64)>),
    Attrs(u32, u64),
    Raw(u8, Vec<u8>),
}

impl Folder {
    pub fn new(name: &str) -> Self {
        let folder = env::temp_dir().join(format!("vde-afar-{name}-{}", process::id()));
        let _ = fs::remove_dir_all(&folder);

        fs::create_dir_all(&folder).unwrap();
        Self(fs::canonicalize(folder).unwrap())
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

impl Server {
    pub fn started() -> (Self, Sftp) {
        let program = [
            "/usr/lib/ssh/sftp-server",
            "/usr/lib/openssh/sftp-server",
            "/usr/libexec/openssh/sftp-server",
        ]
        .into_iter()
        .find(|program| Path::new(program).is_file())
        .expect("the sftp-server of OpenSSH");

        let mut child = Command::new(program)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();

        let (into, from) = (child.stdin.take().unwrap(), child.stdout.take().unwrap());
        let child = Arc::new(Mutex::new(child));
        let hung_up = Arc::clone(&child);

        let sftp = Sftp::over(from, into, move || {
            let mut child = hung_up.lock();

            let _ = child.kill();
            let _ = child.wait();
        })
        .unwrap();

        (Self { child }, sftp)
    }

    pub fn dies(&self) {
        let mut child = self.child.lock();

        child.kill().unwrap();
        child.wait().unwrap();
    }
}

impl Dials for Never {
    fn dials(&self) -> Result<Sftp, Unreached> {
        Err(Unreached::NotReached {
            host: "box".to_owned(),
        })
    }
}

impl Says {
    fn packet(self, number: &[u8]) -> Vec<u8> {
        const PERMISSIONS: u32 = 0x4;
        const SIZE: u32 = 0x1;

        let mut body = number.to_vec();
        let string = |body: &mut Vec<u8>, string: &[u8]| {
            body.extend((string.len() as u32).to_be_bytes());
            body.extend(string);
        };
        let attrs = |body: &mut Vec<u8>, permissions: u32, size: u64| {
            body.extend((SIZE | PERMISSIONS).to_be_bytes());
            body.extend(size.to_be_bytes());
            body.extend(permissions.to_be_bytes());
        };

        let kind = match self {
            Self::Status(code) => {
                body.extend(code.to_be_bytes());
                101
            }

            Self::Handle => {
                string(&mut body, b"h");
                102
            }

            Self::Data(data) => {
                string(&mut body, &data);
                103
            }

            Self::Names(names) => {
                body.extend((names.len() as u32).to_be_bytes());

                for (name, permissions, size) in names {
                    string(&mut body, &name);
                    string(&mut body, &name);
                    attrs(&mut body, permissions, size);
                }

                104
            }

            Self::Attrs(permissions, size) => {
                attrs(&mut body, permissions, size);
                105
            }

            Self::Raw(kind, rest) => {
                body.extend(rest);
                kind
            }
        };
        let mut packet = (body.len() as u32 + 1).to_be_bytes().to_vec();

        packet.push(kind);
        packet.extend(body);
        packet
    }
}

pub fn made_up(mut answers: impl FnMut(&Asked) -> Says + Send + 'static) -> Sftp {
    let (ours, mut theirs) = UnixStream::pair().unwrap();

    thread::spawn(move || {
        let _ = wire::packet(&mut theirs).unwrap();

        theirs.write_all(&[0, 0, 0, 5, 2, 0, 0, 0, 3]).unwrap();

        while let Ok((kind, body)) = wire::packet(&mut theirs) {
            let number = body[..4].to_vec();
            let said = answers(&Asked { kind });

            if theirs.write_all(&said.packet(&number)).is_err() {
                return;
            }
        }
    });

    let closes = ours.try_clone().unwrap();

    Sftp::over(ours.try_clone().unwrap(), ours, move || {
        let _ = closes.shutdown(std::net::Shutdown::Both);
    })
    .unwrap()
}

pub fn tree_of(sftp: Sftp, root: &Path) -> Tree {
    Tree::new(
        Link::new(sftp, Never),
        root.to_path_buf(),
        PathBuf::from("/run/mounted"),
    )
}
