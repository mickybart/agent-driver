# Architecture

`agent-driver` is a daemon: it watches a folder of numbered markdown task files and executes
them one by one through an AI coding agent (cline by default). Each task runs in its own agent
process; when the agent exits successfully, the task is archived into a *completed* folder and
the next one starts.

## Code layout

The crate keeps a thin `main.rs` and one concern per file/module, so every file stays small
enough to review. Trait definitions live in `contracts/`, their implementations in
`adapters/`, and the daemon loop in `core/`:

```
src/
├── main.rs            entry point: init logging, load config, select adapters, run the loop
├── cli.rs             clap CLI definition (the config file path)
├── config.rs          TOML configuration: daemon settings + adapter selection (kind/config)
├── logging.rs         tracing setup, RUST_LOG default, "agent" log target
├── contracts/         trait definitions (the core only depends on these)
│   ├── mod.rs
│   ├── agent.rs       Agent trait (abstraction over cline / other agents)
│   ├── input.rs       Task + Input trait (where work items come from)
│   └── output.rs      Artifact + Output trait (what happens when a task succeeded)
├── adapters/          contract implementations, selected by `kind` in the config
│   ├── mod.rs         build_input / build_output / build_agent factory
│   ├── folder_input.rs  Input over a folder of *.md task files (ordered scan)
│   ├── folder_output.rs Output archiving task files into a completed folder
│   └── cline_agent.rs Agent running a configured command per task
└── core/              task execution
    ├── mod.rs
    ├── runner.rs      daemon loop: poll input, run agent, finalize output or quit/sleep
    ├── header.rs      per-task override header (agent-driver.agent) parsing
    ├── prompt.rs      prompted task file creation (verify/commit ending steps)
    └── session.rs     session store: persist the agent session to restore across restarts
```

## Components and data flow

```mermaid
flowchart LR
    subgraph disk
        TASKS["input folder/*.md"]
        DONE["completed folder/"]
        TMP["temp file<br/>&lt;stem&gt;-prompted.md"]
    end
    subgraph agent-driver
        CLI["cli (clap)"] --> CFG["config (toml)"]
        CFG --> SEL["adapters<br/>factory (kind → adapter)"]
        SEL --> LOOP["core::runner<br/>daemon loop"]
        LOOP --> IN["contracts::input<br/>Input trait (folder impl)"]
        LOOP --> PR["core::prompt"]
        LOOP --> AG["contracts::agent<br/>Agent trait (cline impl)"]
        LOOP --> OUT["contracts::output<br/>Output trait (folder impl)"]
    end
    TASKS -->|"scan + order"| IN
    IN -->|"next Task"| LOOP
    LOOP --> PR
    PR -->|"improved copy"| TMP
    TMP -->|"@path in prompt"| AG
    AG -->|"spawn"| EXT["cline CLI"]
    OUT -->|"on success: move task + artifacts"| DONE
```

## Daemon loop

```mermaid
sequenceDiagram
    participant D as agent-driver
    participant I as Input (folder)
    participant P as prompt builder
    participant A as Agent (cline)
    participant O as Output (folder)
    loop every poll interval
        D->>I: poll()
        I-->>D: Task (id + content) or nothing
        alt no task left
            D->>D: quit = true → exit, else sleep and poll again
        else a task is picked
            D->>P: copy task, append verify/commit steps per config
            P-->>D: prompted temp file path
            D->>A: run("read instruction in @<temp path>")
            A-->>D: exit status
            alt success
                D->>O: finalize(task, artifacts)
                O->>O: move task + prompted copy to the completed folder
            else error
                D->>D: error log (target "agent"), quit
            end
        end
    end
```

## Key ideas

- **Contracts vs adapters** — every trait the core uses (`Agent`, `Input`, `Output`) is
  defined in `contracts/` and implemented in `adapters/`; the runner is generic over the
  contracts and never talks to a concrete implementation. `Input::poll` and
  `Output::finalize` deliberately don't collide so a single adapter (like the folder one)
  can implement both sides.
- **Adapter selection and config** — the main config picks each adapter by `kind`; the
  adapter section's `config` table is opaque TOML that the adapter maps to its own
  specialized struct at startup, so adapters can have totally different settings.
- **Agent abstraction** — the core never talks to cline directly: it depends on the small
  `Agent` contract; `ClineAgent` is the reference implementation configured via TOML
  (command, args with a `{prompt}` placeholder, optional pre-setup command).
- **Per-task agent selection** — the input/output adapters are fixed at startup, but a task can
  request another agent through its `agent-driver.agent` header (named agents live in the
  `[agents.<name>]` config sections). The `Agent` trait exposes `start`/`stop`: the runner
  starts an agent when first selected, stops it on quit or when a task switches to another one,
  and drops the header before prompting. See ADR-010 in [`adr/`](adr/).
- **Context and session restore** — each task runs in a fresh agent context by default. The
  agent reports the session it ran in (`Agent::session`, an opaque `SessionHandle`), which the
  runner stores in `$HOME/.config/agent-driver/session.toml` after every task so it survives
  restarts. With `keep_context = true`, the stored session (merged into the config as the
  optional `previous_session` field) is restored when the agent that reported it starts
  (`Agent::restore_session`); otherwise the agent is asked for a cleared context
  (`Agent::clear_session`). See ADR-011 in [`adr/`](adr/).
- **Prompted task file** — the task is not passed inline: an improved copy (`<name>-prompted.md`)
  is written to a temp file and the agent is asked to `read instruction in @<path>`. Ending
  instructions (verify, git commit) are appended to the copy based on config flags.
- **Sequential execution** — tasks run one at a time, in numeric-prefix order. The next task
  only starts once the previous agent process exited with success.
- **Failure policy** — any agent error stops the daemon after an error log.
- **Observability** — all lifecycle events (task received/started/finished, durations) are
  logged with `tracing`; agent output is re-emitted under the `agent` log target. See
  ADR-005 in [`adr/`](adr/).