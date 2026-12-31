use std::{os::unix::net::UnixStream, path::Path, sync::Arc, thread, time::Duration};

use parking_lot::Mutex;
use rustix::{net::sockopt::socket_peercred, process::getuid};
use vde_vault::{Key, Line, Recipe, handed_over_at};

use crate::safe::Safe;

pub fn opens_with_the_login(safe: &Arc<Mutex<Safe>>) {
    let path = handed_over_at(getuid().as_raw());

    if !path.exists() {
        return;
    }

    let recipe = safe.lock().stands().recipe;

    safe.lock().shuts_for_now(true);

    let safe = Arc::clone(safe);

    thread::spawn(move || {
        let handed = received(&path, &recipe);
        let mut safe = safe.lock();

        let opened = match handed {
            Ok(Some(key)) => safe.opens(recipe, &key, true).err(),
            Ok(None) => None,

            Err(error) => {
                eprintln!("vde-secrets: no key came with the login: {error}");
                None
            }
        };

        if let Some(refusal) = opened {
            eprintln!("vde-secrets: {refusal}");
        }

        safe.shuts_for_now(false);
    });
}

fn received(path: &Path, recipe: &Recipe) -> vde_vault::Result<Option<Key>> {
    const PATIENCE: Duration = Duration::from_secs(10);

    let door = Line::at(path)?;
    let is_of_root = socket_peercred(door.stream()).is_ok_and(|peer| peer.uid.is_root());

    if !is_of_root {
        return Ok(None);
    }

    let mut line = in_time(door, PATIENCE)?;

    line.says(recipe)?;
    line.hears().map(Some)
}

fn in_time(line: Line, patience: Duration) -> vde_vault::Result<Line> {
    let stream: &UnixStream = line.stream();

    stream
        .set_read_timeout(Some(patience))
        .and_then(|()| stream.set_write_timeout(Some(patience)))
        .map_err(|source| vde_vault::Error::LineBroke { source })?;
    Ok(line)
}
