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

//! Adapter implementations of the [`contracts`](crate::contracts) (ADR-008): each contract
//! is implemented here by one or more concrete adapters, selected at startup from the main
//! config through the adapter's `kind` field.
//!
//! Each adapter also owns its specialized configuration struct: the main config only stores
//! the adapter section as an opaque TOML value ([`AdapterSpec`]) which the adapter maps to
//! its own struct at runtime, so adapter configs can be totally different (a folder scan
//! needs a folder, a GitHub issues adapter would need a repo and a token, ...).

pub mod cline_agent;
pub mod docker_sandbox;
pub mod folder_input;
pub mod folder_output;

use std::collections::BTreeMap;
use std::sync::Arc;

use serde::de::DeserializeOwned;

use crate::config::{AdapterSpec, SandboxSpec};
use crate::contracts::agent::Agent;
use crate::contracts::input::Input;
use crate::contracts::output::Output;
use crate::contracts::sandbox::{Sandbox, SandboxError};

/// Build the [`Input`] adapter selected in the main config.
pub fn build_input(spec: &AdapterSpec) -> Result<Box<dyn Input>, AdapterError> {
    match spec.kind.as_str() {
        "folder" => {
            let config = specialized::<folder_input::FolderInputConfig>(spec, "input adapter")?;
            Ok(Box::new(folder_input::FolderInput::new(config)?))
        }
        _ => Err(AdapterError::UnknownKind {
            role: "input adapter",
            kind: spec.kind.clone(),
            supported: "folder",
        }),
    }
}

/// Build the [`Output`] adapter selected in the main config.
pub fn build_output(spec: &AdapterSpec) -> Result<Box<dyn Output>, AdapterError> {
    match spec.kind.as_str() {
        "folder" => {
            let config = specialized::<folder_output::FolderOutputConfig>(spec, "output adapter")?;
            Ok(Box::new(folder_output::FolderOutput::new(config)))
        }
        _ => Err(AdapterError::UnknownKind {
            role: "output adapter",
            kind: spec.kind.clone(),
            supported: "folder",
        }),
    }
}

/// Build the [`Agent`] adapter selected in the main config. `sandbox` (ADR-011) is the
/// isolation the agent commands run through, if the config enables one.
pub fn build_agent(
    spec: &AdapterSpec,
    sandbox: Option<Arc<dyn Sandbox>>,
) -> Result<Box<dyn Agent>, AdapterError> {
    match spec.kind.as_str() {
        "cline" => {
            let config = specialized::<cline_agent::ClineAgentConfig>(spec, "agent adapter")?;
            Ok(Box::new(cline_agent::ClineAgent::with_sandbox(
                config, sandbox,
            )))
        }
        _ => Err(AdapterError::UnknownKind {
            role: "agent adapter",
            kind: spec.kind.clone(),
            supported: "cline",
        }),
    }
}

/// Build the named agent adapters a task can select at runtime (ADR-010), keyed by the name
/// used in the `agent-driver.agent` task header. All of them run through `sandbox` too.
pub fn build_agents(
    specs: &BTreeMap<String, AdapterSpec>,
    sandbox: Option<Arc<dyn Sandbox>>,
) -> Result<BTreeMap<String, Box<dyn Agent>>, AdapterError> {
    specs
        .iter()
        .map(|(name, spec)| build_agent(spec, sandbox.clone()).map(|agent| (name.clone(), agent)))
        .collect()
}

/// Build the [`Sandbox`] selected in the main config, if any (ADR-011): `None` when no
/// `[sandbox]` section is configured, in which case the agent commands run directly on the
/// local machine. The connection to the sandbox daemon is established here, so an
/// unreachable daemon fails fast at startup.
pub fn build_sandbox(spec: &Option<SandboxSpec>) -> Result<Option<Arc<dyn Sandbox>>, AdapterError> {
    let Some(spec) = spec else {
        return Ok(None);
    };
    match spec.kind.as_str() {
        "docker" => {
            let config = spec
                .deserialize::<docker_sandbox::DockerSandboxConfig>()
                .map_err(|source| AdapterError::Config {
                    role: "sandbox adapter",
                    kind: spec.kind.clone(),
                    source: Box::new(source),
                })?;
            let sandbox = docker_sandbox::DockerSandbox::connect(config)?;
            Ok(Some(Arc::new(sandbox) as Arc<dyn Sandbox>))
        }
        _ => Err(AdapterError::UnknownKind {
            role: "sandbox adapter",
            kind: spec.kind.clone(),
            supported: "docker",
        }),
    }
}

/// Map the opaque adapter config of `spec` to the adapter's specialized struct.
fn specialized<T: DeserializeOwned>(
    spec: &AdapterSpec,
    role: &'static str,
) -> Result<T, AdapterError> {
    spec.deserialize().map_err(|source| AdapterError::Config {
        role,
        kind: spec.kind.clone(),
        source: Box::new(source),
    })
}

/// Errors that can happen while selecting and configuring the adapters from the config.
#[derive(Debug, thiserror::Error)]
pub enum AdapterError {
    #[error("unknown {role} kind '{kind}', supported kinds: {supported}")]
    UnknownKind {
        role: &'static str,
        kind: String,
        supported: &'static str,
    },

    #[error("invalid config for {role} '{kind}': {source}")]
    Config {
        role: &'static str,
        kind: String,
        #[source]
        source: Box<toml::de::Error>,
    },

    #[error(transparent)]
    Sandbox(#[from] SandboxError),

    #[error(transparent)]
    Input(#[from] crate::contracts::input::InputError),
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(kind: &str, config: &str) -> AdapterSpec {
        toml::from_str(&format!("kind = \"{kind}\"\n{config}")).unwrap()
    }

    #[test]
    fn builds_the_folder_input_adapter() {
        let dir = tempfile::tempdir().unwrap();
        let config = format!("[config]\nfolder = \"{}\"\n", dir.path().display());
        let mut input = build_input(&spec("folder", &config)).unwrap();
        assert!(input.poll().is_ok());
    }

    #[test]
    fn folder_input_with_missing_folder_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let config = format!(
            "[config]\nfolder = \"{}\"\n",
            dir.path().join("nope").display()
        );
        assert!(matches!(
            build_input(&spec("folder", &config)),
            Err(AdapterError::Input(_))
        ));
    }

    #[test]
    fn builds_the_folder_output_adapter() {
        let spec = spec(
            "folder",
            "[config]\ntasks = \"tasks\"\ncompleted = \"done\"\n",
        );
        assert!(build_output(&spec).is_ok());
    }

    #[test]
    fn builds_the_cline_agent_adapter() {
        let spec = spec("cline", "[config]\ncommand = \"cline\"\n");
        assert!(build_agent(&spec, None).is_ok());
    }

    #[test]
    fn builds_the_named_agents_keyed_by_their_name() {
        let mut specs = BTreeMap::new();
        specs.insert("fast".to_string(), spec("cline", ""));
        specs.insert("thorough".to_string(), spec("cline", ""));
        let agents = build_agents(&specs, None).unwrap();
        assert_eq!(agents.len(), 2);
        assert!(agents.contains_key("fast"));
        assert!(agents.contains_key("thorough"));
    }

    #[test]
    fn unknown_adapter_kind_is_an_error() {
        assert!(matches!(
            build_input(&spec("github", "")),
            Err(AdapterError::UnknownKind { kind, .. }) if kind == "github"
        ));
        assert!(matches!(
            build_output(&spec("nope", "")),
            Err(AdapterError::UnknownKind { .. })
        ));
        assert!(matches!(
            build_agent(&spec("nope", ""), None),
            Err(AdapterError::UnknownKind { .. })
        ));
    }

    #[test]
    fn invalid_adapter_config_is_an_error() {
        let spec = spec("cline", "[config]\nnope = 1\n");
        assert!(matches!(
            build_agent(&spec, None),
            Err(AdapterError::Config { .. })
        ));
    }

    #[test]
    fn no_sandbox_spec_builds_no_sandbox() {
        assert!(build_sandbox(&None).unwrap().is_none());
    }

    #[test]
    fn unknown_sandbox_kind_is_an_error() {
        let sandbox: SandboxSpec = toml::from_str("kind = \"garden\"\n").unwrap();
        assert!(matches!(
            build_sandbox(&Some(sandbox)),
            Err(AdapterError::UnknownKind { kind, .. }) if kind == "garden"
        ));
    }

    #[test]
    fn docker_sandbox_with_invalid_config_is_an_error() {
        // The `container` field is required: a config without it fails the mapping.
        let sandbox: SandboxSpec = toml::from_str("kind = \"docker\"\n").unwrap();
        assert!(matches!(
            build_sandbox(&Some(sandbox)),
            Err(AdapterError::Config { .. })
        ));
    }

    #[test]
    fn docker_sandbox_with_unreachable_daemon_is_an_error() {
        let sandbox: SandboxSpec = toml::from_str(
            "kind = \"docker\"\n[config]\ncontainer = \"abc\"\nsocket = \"unix:///tmp/definitely-missing.sock\"\n",
        )
        .unwrap();
        assert!(matches!(
            build_sandbox(&Some(sandbox)),
            Err(AdapterError::Sandbox(_))
        ));
    }
}
