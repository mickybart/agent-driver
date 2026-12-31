mod cli;
mod config;
mod core;
mod input;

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

    let agent = core::agent::ClineAgent::new(config.agent.clone());
    let mut runner = core::runner::Runner::new(agent, config)?;
    runner.run_loop()?;
    Ok(())
}
