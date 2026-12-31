//! Adapter implementations of the [`contracts`](crate::contracts) (ADR-008): each contract
//! is implemented here by one or more concrete adapters, selected at startup from the main
//! config through the adapter's `kind` field.
//!
//! Each adapter also owns its specialized configuration struct: the main config only stores
//! the adapter section as an opaque TOML value ([`AdapterSpec`]) which the adapter maps to
//! its own struct at runtime, so adapter configs can be totally different (a folder scan
//! needs a folder, a GitHub issues adapter would need a repo and a token, ...).

pub mod cline_agent;
pub mod folder_input;
pub mod folder_output;

use std::collections::BTreeMap;

use serde::de::DeserializeOwned;

use crate::config::AdapterSpec;
use crate::contracts::agent::Agent;
use crate::contracts::input::Input;
use crate::contracts::output::Output;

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

/// Build the [`Agent`] adapter selected in the main config.
pub fn build_agent(spec: &AdapterSpec) -> Result<Box<dyn Agent>, AdapterError> {
    match spec.kind.as_str() {
        "cline" => {
            let config = specialized::<cline_agent::ClineAgentConfig>(spec, "agent adapter")?;
            Ok(Box::new(cline_agent::ClineAgent::new(config)))
        }
        _ => Err(AdapterError::UnknownKind {
            role: "agent adapter",
            kind: spec.kind.clone(),
            supported: "cline",
        }),
    }
}

/// Build the named agent adapters a task can select at runtime (ADR-010), keyed by the name
/// used in the `agent-driver.agent` task header.
pub fn build_agents(
    specs: &BTreeMap<String, AdapterSpec>,
) -> Result<BTreeMap<String, Box<dyn Agent>>, AdapterError> {
    specs
        .iter()
        .map(|(name, spec)| build_agent(spec).map(|agent| (name.clone(), agent)))
        .collect()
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
        assert!(build_agent(&spec).is_ok());
    }

    #[test]
    fn builds_the_named_agents_keyed_by_their_name() {
        let mut specs = BTreeMap::new();
        specs.insert("fast".to_string(), spec("cline", ""));
        specs.insert("thorough".to_string(), spec("cline", ""));
        let agents = build_agents(&specs).unwrap();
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
            build_agent(&spec("nope", "")),
            Err(AdapterError::UnknownKind { .. })
        ));
    }

    #[test]
    fn invalid_adapter_config_is_an_error() {
        let spec = spec("cline", "[config]\nnope = 1\n");
        assert!(matches!(
            build_agent(&spec),
            Err(AdapterError::Config { .. })
        ));
    }
}
