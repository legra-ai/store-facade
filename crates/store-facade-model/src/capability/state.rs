use serde::{
    Deserialize,
    Serialize,
};

use crate::Capability;
use crate::vocabulary::{
    SF_DISABLED,
    SF_ENABLED,
    SF_UNKNOWN,
    SF_UNSUPPORTED,
};

/// The configured state of a logical store capability.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CapabilityState {
    /// The configured store provides the capability.
    Enabled,
    /// The capability is available but disabled in this configuration.
    Disabled,
    /// The configured binding cannot supply the capability.
    Unsupported,
    /// The capability has not been established.
    Unknown,
}

impl CapabilityState {
    /// The ontology individual denoting this state.
    #[must_use]
    pub const fn iri(self) -> &'static str {
        match self {
            Self::Enabled => SF_ENABLED,
            Self::Disabled => SF_DISABLED,
            Self::Unsupported => SF_UNSUPPORTED,
            Self::Unknown => SF_UNKNOWN,
        }
    }

    pub(crate) fn from_iri(iri: &str) -> Option<Self> {
        match iri {
            SF_ENABLED => Some(Self::Enabled),
            SF_DISABLED => Some(Self::Disabled),
            SF_UNSUPPORTED => Some(Self::Unsupported),
            SF_UNKNOWN => Some(Self::Unknown),
            _ => None,
        }
    }
}

/// A capability and its explicit state in a store description.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CapabilityAssertion {
    /// Capability identity, including its role.
    pub capability: Capability,
    /// Configured state.
    pub state: CapabilityState,
}
