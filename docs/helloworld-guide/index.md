# Hello World guide

> **Warning: this guide is only supported on Linux.** It relies on podman (the Linux container
> tool) and the `agent-rust` container image. Other operating systems are not supported for
> this guide.

This guide walks you through a complete *hello world* run of `agent-driver`: the program picks
up three small text tasks, an AI agent ([Cline](https://cline.bot)) reads and executes them one
by one, and together they build a small Rust "hello world" project — all inside a container, so
the work stays isolated from the rest of your machine.

No coding knowledge is needed: every step below is a command to copy and paste.

## What you need

- A **Linux** machine with [podman](https://podman.io) installed.
- The **`agent-rust` container image** (`localhost/agent-rust`): the environment with everything
  the run needs (Rust/cargo, git, the cline agent).
- The **agent-driver source folder**: the repository this guide lives in.
- A **local AI model server** reachable at `http://127.0.0.1:10100` on your machine: the run
  authenticates cline against it (this is the model server part of the agent-driver environment).

## How it works in one paragraph

You copy the ready-made `helloworld-workspace` folder (three tasks + one config file) and start
a container with that copy mounted at `/workspace`. Inside the container you build and run
`agent-driver` with the workspace config: it reads the tasks from `helloworld-plan`, hands them
to cline one at a time, and archives each finished task into `helloworld-completed`.

## Steps

1. [setup.md](setup.md) — copy the example workspace and start the container.
2. [run.md](run.md) — build `agent-driver` inside the container and run the hello world.
3. [results.md](results.md) — see what has been produced and how to explore it.