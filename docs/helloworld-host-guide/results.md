# See the results

Everything is on **your machine** — no container needed to inspect it, and the Rust toolchain
you used to build `agent-driver` also runs the produced project.

## What you have

- `helloworld-workspace/helloworld`: the Rust project built by the 3 tasks — a hello world
  program, its documentation (`README.md`, `AGENTS.md`), and an optional name command line
  option.
- `helloworld-workspace/helloworld-completed/`: the archive of the tasks (see below).
- `helloworld-workspace/helloworld-plan/`: **empty** — that is expected (see below).

## Run the hello world code

On your machine (the Rust toolchain is already there):

```sh
cd helloworld-workspace/helloworld
cargo run                  # prints: Hello, world!
cargo run -- --help        # shows how to greet by name
```

Each AI model implements the name option slightly differently, so check `--help` for the exact
usage (in the example run above the name is a positional argument:
`cargo run -- Ada` prints `Hello, Ada!`).

## See the commits per task

The config asks the agent to commit at the end of every task, so the project holds **one commit
per task**:

```sh
cd helloworld-workspace/helloworld
git log --oneline          # one line per task
git show <id>              # what a given task changed
```

## What is under `helloworld-completed`, and why `helloworld-plan` is empty

Completed tasks are **moved** (never deleted) out of the input folder into
`helloworld-completed` — that is why `helloworld-plan` ends up empty. It holds, for each task:

- the **original task** (`001-create-helloworld.md`, ...) — the instruction as written;
- its **prompted copy** (`001-create-helloworld-prompted.md`, ...) — the exact text handed to
  the agent: the task extended with the *ending steps* (verify the work, commit it) that the
  config appends (`include_verify` / `include_commit`).

## Clean up

The sandbox container is not needed once the run is over. Remove it (only the one this guide
created) and the temp folder when you are done:

```sh
podman rm -f helloworld-agent
rm -rf helloworld-tmp
```