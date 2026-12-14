//! Every vocabulary constant is defined in the vendored Turtle file, and
//! every term the file defines is a constant.

use std::collections::BTreeSet;

use store_facade_model::CapabilityRole;
use store_facade_model::vocabulary::{
    ALL_CAPABILITIES,
    ONTOLOGY_IRI,
    SF,
    SF_CAPABILITY,
    SF_CAPABILITY_ASSERTION,
    SF_CAPABILITY_ASSERTION_CLASS,
    SF_CAPABILITY_STATE,
    SF_DISABLED,
    SF_ENABLED,
    SF_LAST_PROBE_AT,
    SF_LAST_SUCCESSFUL_PROBE_AT,
    SF_OBSERVED_STORE,
    SF_OUTAGE_TRANSITION,
    SF_PROBE_ERROR_CODE,
    SF_QUERY_READY,
    SF_ROLE,
    SF_SLUG,
    SF_STATE,
    SF_STORE,
    SF_TRANSITION_AT,
    SF_TRANSITION_ERROR_CODE,
    SF_TRANSITION_READY,
    SF_UNKNOWN,
    SF_UNSUPPORTED,
    TURTLE,
};

/// Prefix declarations of the vendored file.
fn prefixes() -> Vec<(String, String)> {
    TURTLE
        .lines()
        .filter_map(|line| line.strip_prefix("@prefix "))
        .map(|rest| {
            let (prefix, namespace) = rest.split_once(':').expect("prefix:");
            let namespace = namespace.trim().trim_start_matches('<');
            let namespace = namespace.split_once('>').expect("<namespace>").0;
            (prefix.trim().to_owned(), namespace.to_owned())
        })
        .collect()
}

fn expand(name: &str, prefixes: &[(String, String)]) -> String {
    if let Some(iri) = name
        .strip_prefix('<')
        .and_then(|name| name.strip_suffix('>'))
    {
        return iri.to_owned();
    }
    let (prefix, local) = name.split_once(':').expect("prefixed name");
    let namespace = prefixes
        .iter()
        .find(|(p, _)| p == prefix)
        .expect("declared prefix");
    format!("{}{local}", namespace.1)
}

/// `(subject, class)` for every subject line `<subject> a <class> ;`.
fn definitions() -> BTreeSet<(String, String)> {
    let prefixes = prefixes();
    TURTLE
        .lines()
        .filter(|line| !line.is_empty() && !line.starts_with([' ', '#', '@']))
        .map(|line| {
            let mut words = line.split_whitespace();
            let subject = words.next().expect("subject");
            assert_eq!(
                words.next(),
                Some("a"),
                "subject lines start with a type: {line}"
            );
            let class = words.next().expect("class");
            (expand(subject, &prefixes), expand(class, &prefixes))
        })
        .collect()
}

#[test]
fn constants_and_turtle_define_the_same_capabilities() {
    let in_file: BTreeSet<_> = definitions()
        .into_iter()
        .filter(|(_, class)| CapabilityRole::ALL.iter().any(|role| role.class() == class))
        .collect();
    let in_code: BTreeSet<_> = ALL_CAPABILITIES
        .iter()
        .map(|term| (term.iri().to_owned(), term.role().class().to_owned()))
        .collect();
    assert_eq!(in_file, in_code);
    assert_eq!(
        in_code.len(),
        ALL_CAPABILITIES.len(),
        "no duplicate constants"
    );
}

#[test]
fn every_store_facade_term_is_a_constant() {
    let defined: BTreeSet<String> = definitions()
        .into_iter()
        .map(|(subject, _)| subject)
        .filter(|subject| subject.starts_with(SF))
        .collect();
    let constants: BTreeSet<String> = ALL_CAPABILITIES
        .iter()
        .map(|term| term.iri())
        .chain([
            SF_STORE,
            SF_SLUG,
            SF_CAPABILITY,
            SF_CAPABILITY_ASSERTION,
            SF_CAPABILITY_ASSERTION_CLASS,
            SF_CAPABILITY_STATE,
            SF_DISABLED,
            SF_ENABLED,
            SF_QUERY_READY,
            SF_LAST_PROBE_AT,
            SF_LAST_SUCCESSFUL_PROBE_AT,
            SF_PROBE_ERROR_CODE,
            SF_OUTAGE_TRANSITION,
            SF_OBSERVED_STORE,
            SF_TRANSITION_AT,
            SF_TRANSITION_READY,
            SF_TRANSITION_ERROR_CODE,
            SF_ROLE,
            SF_STATE,
            SF_UNKNOWN,
            SF_UNSUPPORTED,
        ])
        .filter(|iri| iri.starts_with(SF))
        .map(str::to_owned)
        .collect();
    assert_eq!(defined, constants);
}

#[test]
fn description_terms_are_defined() {
    let definitions = definitions();
    let owl_class = "http://www.w3.org/2002/07/owl#Class";
    let datatype_property = "http://www.w3.org/2002/07/owl#DatatypeProperty";
    assert!(definitions.contains(&(SF_STORE.to_owned(), owl_class.to_owned())));
    assert!(definitions.contains(&(SF_SLUG.to_owned(), datatype_property.to_owned())));
}

#[test]
fn ontology_is_declared_at_its_public_iri() {
    assert!(definitions().contains(&(
        ONTOLOGY_IRI.to_owned(),
        "http://www.w3.org/2002/07/owl#Ontology".to_owned(),
    )));
}
