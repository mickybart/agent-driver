mod adapters;
mod cli;
mod config;
mod contracts;
mod core;
mod logging;

use clap::Parser;

fn main() {
    logging::init();
    if let Err(err) = run() {
        eprintln!("agent-driver: {err}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let cli = cli::Cli::parse();
    let config = config::AppConfig::load(&cli.config)?;

    // Select the adapters from the config: the core only ever sees the contracts (ADR-008).
    let agent = adapters::build_agent(&config.agent)?;
    let input = adapters::build_input(&config.input)?;
    let output = adapters::build_output(&config.output)?;
    let ending = core::prompt::ending_steps(config.include_verify, config.include_commit);

    let mut runner = core::runner::Runner::new(agent, input, output, config.quit, ending);
    runner.run_loop()?;
    Ok(())
}
