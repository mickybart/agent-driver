# Hello World guide — agent-driver from the host

> **Warning: this guide is only supported on Linux.** It relies on podman (the Linux container
> tool) and the `agent-rust` container image. Other operating systems are not supported for
> this guide.

This guide is a variant of the [hello world guide](../helloworld-guide/index.md): same three
tasks, same hello world result — but `agent-driver` runs **on your machine** (the host) while
the AI agent ([Cline](https://cline.bot)) executes inside a **sandbox container**, the
recommended setup: the agent only gets the resources granted to that container instead of the
full ones of your machine.

No coding knowledge is needed: every step below is a command to copy and paste.

## What you need

- A **Linux** machine with [podman](https://podman.io) installed.
- The **Rust toolchain** (cargo): `agent-driver` is built and run on your machine.
- The **`agent-rust` container image** (`localhost/agent-rust`): the sandbox container with
  everything the agent needs (git, the cline agent).
- The **agent-driver source folder**: the repository this guide lives in.
- A **local AI model server** reachable at `http://127.0.0.1:10100` on your machine: the run
  authenticates cline against it (this is the model server part of the agent-driver
  environment).

## How it works in one paragraph

You copy the ready-made `helloworld-workspace` folder (three tasks + one config file) and start
a sandbox container with that copy mounted at `/workspace`. Then you build and run
`agent-driver` **on your machine**: the daemon reads the tasks locally, hands them to cline
**inside the sandbox container** through podman, and archives each finished task back into
your copy of the workspace.

## Steps

1. [setup.md](setup.md) — copy the example workspace and start the sandbox container.
2. [run.md](run.md) — build `agent-driver` and run the hello world from your machine.
3. [results.md](results.md) — see what has been produced, how to explore and clean it up.