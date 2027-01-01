# Regular commands for the agent-driver project. Run `make help` to list them.

.PHONY: help build run test e2e fmt lint deny clean

help:
	@echo "make build - build the project"
	@echo "make run   - run the daemon with the example config (config/agent-driver.toml)"
	@echo "make test  - run unit and integration tests (e2e tests are ignored)"
	@echo "make e2e   - run the end-to-end tests with the real cline (must be configured)"
	@echo "make fmt   - format the code"
	@echo "make lint  - run clippy on all targets"
	@echo "make deny  - check licenses, advisories, bans and sources (cargo deny)"
	@echo "make clean - remove build artifacts"

build:
	cargo build

run:
	cargo run -- --config config/agent-driver.toml

test:
	cargo test

e2e:
	cargo test --test e2e -- --ignored --nocapture --test-threads=1

fmt:
	cargo fmt

lint:
	cargo clippy --all-targets

deny:
	cargo deny check

clean:
	cargo clean