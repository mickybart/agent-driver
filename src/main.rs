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
    let mut config = config::AppConfig::load(&cli.config)?;

    // The session stored by a previous run (if any) is merged into the config so the program
    // starts with the session to restore when the context is kept (ADR-011).
    let store = core::session::SessionStore::from_env();
    if let Some(stored) = store.as_ref().and_then(core::session::SessionStore::load) {
        config.merge_session(stored);
    }

    // Select the adapters from the config: the core only ever sees the contracts (ADR-008).
    // The input/output adapters are fixed at runtime; only the agent can be overridden per
    // task through its header (ADR-010).
    let input = adapters::build_input(&config.input)?;
    let output = adapters::build_output(&config.output)?;
    let default_agent = adapters::build_agent(&config.agent)?;
    let named_agents = adapters::build_agents(&config.agents)?;
    let ending = core::prompt::ending_steps(config.include_verify, config.include_commit);

    let mut runner = core::runner::Runner::new(
        default_agent,
        named_agents,
        input,
        output,
        config.quit,
        ending,
        config.keep_context,
        config.previous_session,
        store,
    );
    runner.run_loop()?;
    Ok(())
}
