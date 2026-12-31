# Architecture

`agent-driver` is a daemon: it watches a folder of numbered markdown task files and executes
them one by one through an AI coding agent (cline by default). Each task runs in its own agent
process; when the agent exits successfully, the task is archived into a *completed* folder and
the next one starts.

## Code layout

The crate keeps a thin `main.rs` and one concern per file/module, so every file stays small
enough to review:

```
src/
├── main.rs        entry point: init logging, load config, run the daemon loop
├── cli.rs         clap CLI definition (the config file path)
├── config.rs      TOML configuration structs, defaults and validation
├── logging.rs     tracing setup, RUST_LOG default, "agent" log target
├── input/         task folder scanning and ordering
│   ├── mod.rs     TaskQueue: scan, ordered access, refresh
│   └── order.rs   numeric-prefix ordering of file names
└── core/          task execution
    ├── mod.rs     Agent trait (abstraction over cline / other agents)
    ├── runner.rs  daemon loop: pick task, run agent, finalize or quit/sleep
    ├── agent.rs   ClineAgent: process spawn, output capture, exit status
    └── prompt.rs  prompted task file creation (verify/commit ending steps)
```

## Components and data flow

```mermaid
flowchart LR
    subgraph disk
        TASKS["input_tasks/*.md"]
        DONE["completed_tasks/"]
        TMP["temp file<br/>&lt;stem&gt;-prompted.md"]
    end
    subgraph agent-driver
        CLI["cli (clap)"] --> CFG["config (toml)"]
        CFG --> LOOP["core::runner<br/>daemon loop"]
        LOOP --> Q["input::TaskQueue"]
        LOOP --> PR["core::prompt"]
        LOOP --> AG["core::agent<br/>Agent trait impl"]
    end
    TASKS -->|"scan + order"| Q
    Q -->|"first task"| LOOP
    LOOP --> PR
    PR -->|"improved copy"| TMP
    TMP -->|"@path in prompt"| AG
    AG -->|"spawn"| EXT["cline CLI"]
    LOOP -->|"on success: move originals"| DONE
```

## Daemon loop

```mermaid
sequenceDiagram
    participant D as agent-driver
    participant Q as TaskQueue
    participant P as prompt builder
    participant A as Agent (cline)
    loop every poll interval
        D->>Q: refresh()
        Q-->>D: ordered task list
        alt no task left
            D->>D: quit = true → exit, else sleep and poll again
        else a task is picked
            D->>P: copy task, append verify/commit steps per config
            P-->>D: prompted temp file path
            D->>A: run("read instruction in @<temp path>")
            A-->>D: exit status
            alt success
                D->>D: move task + prompted copy to completed_tasks/
            else error
                D->>D: error log (target "agent"), quit
            end
        end
    end
```

## Key ideas

- **Agent abstraction** — the core never talks to cline directly: it depends on a small
  `Agent` trait (`core::mod.rs`); `ClineAgent` is the reference implementation configured via
  TOML (command, args with a `{prompt}` placeholder, optional pre-setup command).
- **Prompted task file** — the task is not passed inline: an improved copy (`<name>-prompted.md`)
  is written to a temp file and the agent is asked to `read instruction in @<path>`. Ending
  instructions (verify, git commit) are appended to the copy based on config flags.
- **Sequential execution** — tasks run one at a time, in numeric-prefix order. The next task
  only starts once the previous agent process exited with success.
- **Failure policy** — any agent error stops the daemon after an error log.
- **Observability** — all lifecycle events (task received/started/finished, durations) are
  logged with `tracing`; agent output is re-emitted under the `agent` log target. See
  `AGENTS.md` ADR-005.