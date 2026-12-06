use core::fmt;
use std::collections::BTreeMap;
use std::collections::btree_map::Entry;

use serde::de::{
    Error,
    SeqAccess,
    Visitor,
};
use serde::{
    Deserialize,
    Deserializer,
    Serialize,
};

use crate::{
    Capability,
    CapabilityAssertion,
    CapabilityState,
    DescriptionLimit,
    FacadeError,
    MissingCapabilities,
    RequiredCapabilities,
};

/// The capabilities of one store, ordered and without duplicates.
///
/// bounded: at most [`DescriptionLimit::Capabilities`] entries.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize)]
#[serde(into = "Vec<CapabilityAssertion>")]
pub struct CapabilitySet(BTreeMap<Capability, CapabilityState>);

impl CapabilitySet {
    /// An empty set.
    #[must_use]
    pub const fn new() -> Self {
        Self(BTreeMap::new())
    }

    /// A set of one capability.
    #[must_use]
    pub fn single(capability: Capability) -> Self {
        Self(BTreeMap::from([(capability, CapabilityState::Enabled)]))
    }

    /// Collects capabilities, rejecting too many distinct ones.
    ///
    /// # Errors
    ///
    /// [`FacadeError::LimitExceeded`] past [`DescriptionLimit::Capabilities`].
    pub fn try_from_iter(
        capabilities: impl IntoIterator<Item = Capability>,
    ) -> Result<Self, FacadeError> {
        let mut set = Self::new();
        for capability in capabilities {
            set.insert(capability)?;
        }
        Ok(set)
    }

    /// Collects capabilities a caller has already bounded below
    /// [`DescriptionLimit::Capabilities`].
    pub(crate) fn within_limit(capabilities: impl IntoIterator<Item = Capability>) -> Self {
        Self(
            capabilities
                .into_iter()
                .map(|capability| (capability, CapabilityState::Enabled))
                .collect(),
        )
    }

    /// Adds a capability; returns whether it was new.
    ///
    /// # Errors
    ///
    /// [`FacadeError::LimitExceeded`] past [`DescriptionLimit::Capabilities`].
    pub fn insert(&mut self, capability: Capability) -> Result<bool, FacadeError> {
        self.assert_state(capability, CapabilityState::Enabled)
    }

    /// Adds an explicit state and reports whether it is new.
    ///
    /// # Errors
    ///
    /// Returns an error for conflicting declarations or too many capabilities.
    pub fn assert_state(
        &mut self,
        capability: Capability,
        state: CapabilityState,
    ) -> Result<bool, FacadeError> {
        let at_limit = self.0.len() >= DescriptionLimit::Capabilities.max();
        match self.0.entry(capability) {
            Entry::Occupied(entry) if *entry.get() == state => Ok(false),
            Entry::Occupied(_) => Err(FacadeError::InvalidDescriptionRdf {
                reason: "a capability has conflicting states",
            }),
            Entry::Vacant(_) if at_limit => Err(FacadeError::LimitExceeded {
                limit: DescriptionLimit::Capabilities,
            }),
            Entry::Vacant(entry) => {
                entry.insert(state);
                Ok(true)
            }
        }
    }

    /// Returns the effective state. An unreported capability is unknown.
    #[must_use]
    pub fn state(&self, capability: &Capability) -> CapabilityState {
        self.0
            .get(capability)
            .copied()
            .unwrap_or(CapabilityState::Unknown)
    }

    /// Whether the capability is enabled.
    #[must_use]
    pub fn contains(&self, capability: &Capability) -> bool {
        self.state(capability) == CapabilityState::Enabled
    }

    /// All explicit statements about capabilities, including non-enabled
    /// states.
    pub fn assertions(&self) -> impl Iterator<Item = (&Capability, CapabilityState)> {
        self.0
            .iter()
            .map(|(capability, state)| (capability, *state))
    }

    pub(super) fn into_keys(self) -> impl Iterator<Item = Capability> {
        self.0.into_keys()
    }

    /// The number of capabilities.
    #[must_use]
    pub fn len(&self) -> usize {
        self.0.len()
    }

    /// Whether the set is empty.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The enabled capabilities, in order.
    pub fn iter(&self) -> impl Iterator<Item = &Capability> {
        self.assertions().filter_map(|(capability, state)| {
            (state == CapabilityState::Enabled).then_some(capability)
        })
    }

    /// Confirms every required capability is present.
    ///
    /// # Errors
    ///
    /// [`FacadeError::MissingCapabilities`] naming every absent capability.
    pub fn require(&self, required: &RequiredCapabilities) -> Result<(), FacadeError> {
        let missing = Self::within_limit(
            required
                .iter()
                .filter(|capability| !self.contains(capability))
                .cloned(),
        );
        if missing.is_empty() {
            Ok(())
        } else {
            Err(FacadeError::MissingCapabilities(MissingCapabilities::new(
                missing,
            )))
        }
    }
}

impl<'de> Deserialize<'de> for CapabilitySet {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_seq(CapabilitySetVisitor)
    }
}

struct CapabilitySetVisitor;

impl<'de> Visitor<'de> for CapabilitySetVisitor {
    type Value = CapabilitySet;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a sequence of capability assertions")
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut assertions: A) -> Result<Self::Value, A::Error> {
        let mut set = CapabilitySet::new();
        while let Some(CapabilityAssertion { capability, state }) = assertions.next_element()? {
            set.assert_state(capability, state)
                .map_err(A::Error::custom)?;
        }
        Ok(set)
    }
}

impl From<CapabilitySet> for Vec<CapabilityAssertion> {
    fn from(set: CapabilitySet) -> Self {
        set.0
            .into_iter()
            .map(|(capability, state)| CapabilityAssertion { capability, state })
            .collect()
    }
}
