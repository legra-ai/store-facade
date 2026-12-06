use std::collections::BTreeMap;
use std::collections::btree_map::Entry;

use iri_rfc3987::Iri;
use rdf_structural_model::{
    Subject,
    Term,
    Triple,
};

use crate::vocabulary::{
    RDF_TYPE,
    SF_CAPABILITY,
    SF_CAPABILITY_ASSERTION,
    SF_CAPABILITY_ASSERTION_CLASS,
    SF_ROLE,
    SF_STATE,
};
use crate::{
    Capability,
    CapabilityRole,
    CapabilitySet,
    CapabilityState,
    DescriptionLimit,
    FacadeError,
    StoreIri,
};

pub(super) fn prefix(store: &StoreIri) -> String {
    format!(
        "urn:store-facade:assertion:{}:",
        blake3::hash(store.as_str().as_bytes()).to_hex()
    )
}

fn identifier(prefix: &str, capability: &Capability) -> String {
    let mut hash = blake3::Hasher::new();
    hash.update(capability.role().predicate().as_bytes());
    hash.update(b"\n");
    hash.update(capability.as_str().as_bytes());
    format!("{prefix}{}", hash.finalize().to_hex())
}

pub(super) fn statements(
    store: &StoreIri,
    prefix: &str,
    capability: &Capability,
    state: CapabilityState,
) -> [Triple; 5] {
    let assertion = Iri::parse_owned(identifier(prefix, capability))
        .expect("a URN with two hexadecimal hashes is an absolute IRI");
    let field = |predicate, object| {
        Triple::new(
            Subject::Iri(assertion.clone()),
            Iri::known(predicate),
            Term::iri(object),
        )
    };
    [
        Triple::new(
            Subject::Iri(store.as_iri().clone()),
            Iri::known(SF_CAPABILITY_ASSERTION),
            Term::iri(assertion.clone()),
        ),
        field(RDF_TYPE, Iri::known(SF_CAPABILITY_ASSERTION_CLASS)),
        field(SF_ROLE, Iri::known(capability.role().predicate())),
        field(SF_CAPABILITY, capability.iri().clone()),
        field(SF_STATE, Iri::known(state.iri())),
    ]
}

#[derive(Debug, Clone, Default)]
pub(super) struct Assertions {
    // bounded: at most DescriptionLimit::Capabilities scoped assertion nodes.
    entries: BTreeMap<Iri<String>, Fields>,
}

#[derive(Debug, Clone, Default)]
struct Fields {
    linked: bool,
    typed: bool,
    role: Option<CapabilityRole>,
    capability: Option<Iri<String>>,
    state: Option<CapabilityState>,
}

impl Assertions {
    pub(super) fn link(&mut self, prefix: &str, object: &Term) -> Result<(), FacadeError> {
        let iri = iri_object(object)?;
        if !iri.as_str().starts_with(prefix) {
            return Err(invalid("a capability assertion belongs to its store"));
        }
        self.fields(iri)?.linked = true;
        Ok(())
    }

    pub(super) fn accept(
        &mut self,
        subject: &Iri<String>,
        triple: &Triple,
    ) -> Result<(), FacadeError> {
        let object = iri_object(triple.object())?;
        let fields = self.fields(subject)?;
        match triple.predicate().as_str() {
            RDF_TYPE if object.as_str() == SF_CAPABILITY_ASSERTION_CLASS => fields.typed = true,
            SF_ROLE => {
                let role = CapabilityRole::from_predicate(object.as_str())
                    .ok_or_else(|| invalid("unknown capability assertion role"))?;
                set_once(&mut fields.role, role)?;
            }
            SF_CAPABILITY => set_once(&mut fields.capability, object.clone())?,
            SF_STATE => {
                let state = CapabilityState::from_iri(object.as_str())
                    .ok_or_else(|| invalid("unknown capability assertion state"))?;
                set_once(&mut fields.state, state)?;
            }
            _ => return Err(invalid("unexpected capability assertion field")),
        }
        Ok(())
    }

    pub(super) fn finish(
        self,
        prefix: &str,
        capabilities: &mut CapabilitySet,
    ) -> Result<(), FacadeError> {
        for (iri, fields) in self.entries {
            let Fields {
                linked: true,
                typed: true,
                role: Some(role),
                capability: Some(iri_value),
                state: Some(state),
            } = fields
            else {
                return Err(invalid("incomplete capability assertion"));
            };
            let capability = Capability::new(role, iri_value);
            if iri.as_str() != identifier(prefix, &capability) {
                return Err(invalid(
                    "capability assertion identifier must match its capability",
                ));
            }
            capabilities.assert_state(capability, state)?;
        }
        Ok(())
    }

    fn fields(&mut self, iri: &Iri<String>) -> Result<&mut Fields, FacadeError> {
        let at_limit = self.entries.len() == DescriptionLimit::Capabilities.max();
        match self.entries.entry(iri.clone()) {
            Entry::Occupied(entry) => Ok(entry.into_mut()),
            Entry::Vacant(_) if at_limit => Err(FacadeError::LimitExceeded {
                limit: DescriptionLimit::Capabilities,
            }),
            Entry::Vacant(entry) => Ok(entry.insert(Fields::default())),
        }
    }
}

fn set_once<T: PartialEq>(field: &mut Option<T>, value: T) -> Result<(), FacadeError> {
    if field.as_ref().is_some_and(|existing| *existing != value) {
        return Err(invalid("conflicting capability assertion fields"));
    }
    *field = Some(value);
    Ok(())
}

fn iri_object(object: &Term) -> Result<&Iri<String>, FacadeError> {
    match object {
        Term::Iri(iri) => Ok(iri),
        _ => Err(invalid("capability assertion values must be IRIs")),
    }
}

const fn invalid(reason: &'static str) -> FacadeError {
    FacadeError::InvalidDescriptionRdf { reason }
}
