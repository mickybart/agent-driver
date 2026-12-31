mod cli;
mod config;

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
    println!("loaded config: {config:?}");
    Ok(())
}
