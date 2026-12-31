mod cli;
mod config;
mod input;

use std::path::Path;

use clap::Parser;

fn main() {
    if let Err(err) = run() {
        eprintln!("agent-driver: {err}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let cli = cli::Cli::parse();
    let config = config::AppConfig::load(&cli.config)?;

    let queue = input::TaskQueue::scan(Path::new(&config.input_tasks))?;
    println!("found {} task(s)", queue.len());
    if let Some(first) = queue.next() {
        println!("next task: {}", first.display());
    }
    Ok(())
}
