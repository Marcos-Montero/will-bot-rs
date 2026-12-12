// SPDX-License-Identifier: GPL-3.0-only
use std::io::{self, BufRead, Write};

fn main() -> io::Result<()> {
    match std::env::args().nth(1).as_deref() {
        Some("--version") => {
            println!("will-bot-rs {}", will_bot_rs::VERSION);
            return Ok(());
        }
        None => (),
        _ => {
            eprintln!("Usage: will-bot [--version]\nPass one observation per line on stdin.");
            std::process::exit(2);
        }
    }
    let mut stdout = io::stdout().lock();
    for line in io::stdin().lock().lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let response = will_bot_rs::decide_json(&line)
            .unwrap_or_else(|error| serde_json::json!({ "error": error }).to_string());
        writeln!(stdout, "{response}")?;
        stdout.flush()?;
    }
    Ok(())
}
