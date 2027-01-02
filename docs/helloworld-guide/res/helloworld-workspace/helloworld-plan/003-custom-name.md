# Custom greeting name in helloworld

In the `helloworld` project located at `/workspace/helloworld`:

- Support a custom name to replace `Hello, world!` with `Hello, <name>!`.
- The name is an optional parameter on the command line and defaults to `world`.
- Parse the command line with the `clap` crate (add it as a dependency).

Make sure the project builds and the default output still prints `Hello, world!`.