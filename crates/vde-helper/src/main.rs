use std::{env, io, process::ExitCode};

fn main() -> ExitCode {
    let is_for_shares = env::args_os().nth(1).is_some_and(|asked| asked == "shares");
    let served = if is_for_shares {
        vde_work::serve_shares(io::stdin(), io::stdout())
    } else {
        vde_work::serve(io::stdin(), io::stdout())
    };

    vde_core::outcome("vde-helper", served)
}
