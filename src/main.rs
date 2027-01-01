// agent-driver
// Copyright (C) 2027 pygoscelis.org
//
// This program is free software: you can redistribute it and/or modify
// it under the terms of the GNU General Public License as published by
// the Free Software Foundation, either version 3 of the License, or
// (at your option) any later version.
//
// This program is distributed in the hope that it will be useful,
// but WITHOUT ANY WARRANTY; without even the implied warranty of
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
// GNU General Public License for more details.
//
// You should have received a copy of the GNU General Public License
// along with this program.  If not, see <http://www.gnu.org/licenses/>.

mod adapters;
mod cli;
mod config;
mod contracts;
mod core;
mod logging;

use clap::Parser;

#[tokio::main]
async fn main() {
    logging::init();
    if let Err(err) = run().await {
        eprintln!("agent-driver: {err}");
        std::process::exit(1);
    }
}

async fn run() -> Result<(), Box<dyn std::error::Error>> {
    let cli = cli::Cli::parse();
    let config = config::AppConfig::load(&cli.config)?;

    // Build the sandbox first (ADR-011): running the agent in a sandbox is optional but
    // highly encouraged, so warn at startup when the agent gets the full local access.
    let sandbox = adapters::build_sandbox(&config.sandbox)?;
    if sandbox.is_none() && config.warn_unsandboxed {
        tracing::warn!(
            "no sandbox configured: the agent will run with full access to the local \
             resources (set `warn_unsandboxed = false` to silence this warning)"
        );
    }

    // Select the adapters from the config: the core only ever sees the contracts (ADR-008).
    // The input/output adapters are fixed at runtime; only the agent can be overridden per
    // task through its header (ADR-010).
    let input = adapters::build_input(&config.input)?;
    let output = adapters::build_output(&config.output)?;
    let default_agent = adapters::build_agent(&config.agent, sandbox.clone())?;
    let named_agents = adapters::build_agents(&config.agents, sandbox)?;
    let ending = core::prompt::ending_steps(config.include_verify, config.include_commit);

    let mut runner = core::runner::Runner::new(
        default_agent,
        named_agents,
        input,
        output,
        config.quit,
        ending,
    );
    runner.run_loop().await?;
    Ok(())
}
