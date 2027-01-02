# Setup: copy the workspace and start the sandbox container

Everything in this guide happens **on your machine** (the host) — there is no container shell
to enter this time: the only container is the sandbox the agent runs in.

## 1. Copy the example workspace

The example workspace lives in the agent-driver source folder, under
`docs/helloworld-host-guide/res/helloworld-workspace/` (the `res/` folder holds the resources
of the guide). **Copy it somewhere else first** (next to the source folder): the run *moves*
files around inside the workspace (tasks leave `helloworld-plan` as they complete), so the
original example should stay untouched.

In a terminal, from the folder that **contains** the `agent-driver` source folder:

```sh
cp -r agent-driver/docs/helloworld-host-guide/res/helloworld-workspace helloworld-workspace
```

You now have, next to `agent-driver/`:

```
helloworld-workspace/
├── helloworld.toml          # the configuration of the run
├── helloworld-plan/         # the 3 tasks to execute (input)
└── helloworld-completed/    # where finished tasks are archived (output)
```

## 2. Create the shared temp folder

Still from that same folder:

```sh
mkdir helloworld-tmp
```

`agent-driver` hands each task to the agent through a small file: the daemon (your machine)
writes it and cline (inside the sandbox container) reads it. This folder is shared between
both sides at the *same path*, and the daemon is pointed at it when the run starts.

## 3. Check the podman socket

The daemon talks to podman through its API socket: make sure the socket service runs on your
machine.

```sh
systemctl --user enable --now podman.socket
ls -l /run/user/$(id -u)/podman/podman.sock
```

The last command must list the socket file. If your user id (`id -u`) is **not** `1000`, edit
the `socket` line of `helloworld-workspace/helloworld.toml` to your own path.

## 4. Start the sandbox container

Still from that same folder (the one containing **both** `agent-driver/` and
`helloworld-workspace/`), copy and paste:

```sh
podman run -d --name helloworld-agent \
  --userns=keep-id \
  -v "$(pwd)/helloworld-workspace:/workspace:rw" \
  -v "$(pwd)/helloworld-tmp:$(pwd)/helloworld-tmp:rw" \
  -e CLINE_TRUST_WORKSPACE=1 \
  --network host \
  localhost/agent-rust sleep infinity
```

You just need to paste it, but in case you are curious, here is what each part does:

| Part | Why |
| --- | --- |
| `-d ... sleep infinity` | the container runs in the background and stays alive: the sandbox only executes commands in it, it never starts or stops it |
| `-v ".../helloworld-workspace:/workspace:rw"` | your workspace appears at `/workspace` **inside the container** — that is the view the agent and the tasks use; everything it produces stays on your machine |
| `-v ".../helloworld-tmp:...same path"` | the temp folder is shared at the *same absolute path* on both sides, so the agent can read the task files the daemon writes there |
| `--userns=keep-id` | files created in the container remain owned by you |
| `-e CLINE_TRUST_WORKSPACE=1` | cline accepts the workspace without an interactive confirmation (the agent runs are not interactive) |
| `--network host` | lets the container reach the AI model server running on your machine (`127.0.0.1:10100`) |

Notice there is **no podman socket** shared with this container: nothing container related
happens inside it — the daemon on your machine is the one driving podman.

You stay **on your machine** the whole time: continue with [run.md](run.md).