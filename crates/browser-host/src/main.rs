//! Only relay native messaging frames. Never parse CLI commands or open network sockets.
use anyhow::{Context, Result, ensure};
use compute_browser_host::*;
use interprocess::local_socket::{Stream, prelude::*};
use std::{env, io};
fn main() -> Result<()> {
    let args: Vec<_> = env::args_os().skip(1).collect();
    let family = if args.first().is_some_and(|s| s == CHROME) {
        "chromium"
    } else {
        ensure!(args.get(1).is_some_and(|s| s == GECKO), "unknown extension");
        "firefox"
    };
    let exe = env::current_exe()?;
    let root = exe
        .parent()
        .and_then(|p| p.parent())
        .context("host directory")?;
    let mut stream = Stream::connect(endpoint(root)?)?;
    let hello: compute_core::browser::Hello = serde_json::from_slice(&read_frame(io::stdin())?)?;
    ensure!(hello.family == family, "wrong family");
    write_frame(
        &mut stream,
        &serde_json::to_vec(&serde_json::json!({"hello":hello}))?,
    )?;
    let input = std::sync::Arc::new(stream);
    let output = input.clone();
    std::thread::spawn(move || {
        while let Ok(bytes) = read_frame(io::stdin()) {
            if write_frame(&*output, &bytes).is_err() {
                break;
            }
        }
        std::process::exit(0)
    });
    while let Ok(bytes) = read_frame(&*input) {
        write_frame(io::stdout(), &bytes)?;
    }
    Ok(())
}
