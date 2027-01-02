# Setup: copy the workspace and start the container

## 1. Copy the example workspace

The example workspace lives in the agent-driver source folder, under
`docs/helloworld-guide/res/helloworld-workspace/` (the `res/` folder holds the resources of
the guide). **Copy it somewhere else first** (next to the source folder): the run *moves* files
around inside the workspace (tasks leave `helloworld-plan` as they complete), so the original
example should stay untouched.

In a terminal, from the folder that **contains** the `agent-driver` source folder:

```sh
cp -r agent-driver/docs/helloworld-guide/res/helloworld-workspace helloworld-workspace
```

You now have, next to `agent-driver/`:

```
helloworld-workspace/
├── helloworld.toml          # the configuration of the run
├── helloworld-plan/         # the 3 tasks to execute (input)
└── helloworld-completed/    # where finished tasks are archived (output)
```

## 2. Start the container

Still from that same folder (the one containing **both** `agent-driver/` and
`helloworld-workspace/`), copy and paste:

```sh
podman run -it --rm \
  -v "$(pwd)/helloworld-workspace:/workspace:rw" \
  -v "$(pwd)/agent-driver:/agent-driver:rw" \
  --userns=keep-id \
  -v "/run/user/$(id -u)/podman/podman.sock:/run/user/1000/podman/podman.sock" \
  --network host \
  localhost/agent-rust
```

You just need to paste it, but in case you are curious, here is what each part does:

| Part | Why |
| --- | --- |
| `-v "$(pwd)/helloworld-workspace:/workspace:rw"` | your workspace appears in the container at `/workspace`; everything it produces stays on your machine |
| `-v "$(pwd)/agent-driver:/agent-driver:rw"` | the agent-driver source, so the program can be built inside the container |
| `--userns=keep-id` | files created in the container remain owned by you |
| `-v ".../podman.sock:..."` | shares the container tooling socket with the container |
| `--network host` | lets the container reach the AI model server running on your machine (`127.0.0.1:10100`) |

You are now **inside the container**: the command prompt changed, and everything you type from
now on happens in the container, not on your machine. Continue with [run.md](run.md).