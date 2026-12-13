//! The suite's own surface: one contract per catalogue capability, and the
//! observations a binding renders its results into.

use store_facade_contract::{
    CapabilityContract,
    Observation,
    SolutionObservation,
    TermText,
    VariableName,
};
use store_facade_model::vocabulary::ALL_CAPABILITIES;

#[test]
fn one_contract_per_catalogue_capability_in_catalogue_order() {
    let contracts: Vec<_> = CapabilityContract::all()
        .map(CapabilityContract::capability)
        .collect();
    assert_eq!(contracts, ALL_CAPABILITIES);
}

#[test]
fn a_contract_holds_the_capability_it_was_made_for() {
    for capability in ALL_CAPABILITIES {
        assert_eq!(CapabilityContract::new(capability).capability(), capability);
    }
}

#[test]
fn a_solution_finds_its_bound_terms_by_variable_name() {
    let solution = SolutionObservation::new()
        .bind(VariableName::new("s"), TermText::new("<urn:a>"))
        .bind(VariableName::new("o"), TermText::new("\"x\"@en"));
    assert_eq!(solution.len(), 2);
    assert!(!solution.is_empty());
    assert_eq!(solution.get("o").map(TermText::as_str), Some("\"x\"@en"));
    assert_eq!(solution.get("p"), None);
    assert!(SolutionObservation::new().is_empty());
}

#[test]
fn observations_expose_only_their_own_kind() {
    let answer = Observation::Boolean(true);
    assert_eq!(answer.as_boolean(), Some(true));
    assert_eq!(answer.as_solution(), None);

    let solution = Observation::Solution(SolutionObservation::new());
    assert_eq!(solution.as_boolean(), None);
    assert_eq!(solution.as_solution(), Some(&SolutionObservation::new()));

    let triple = Observation::Triple(
        TermText::new("<urn:a>"),
        TermText::new("<urn:b>"),
        TermText::new("<urn:c>"),
    );
    assert_eq!(triple.as_boolean(), None);
    assert_eq!(TermText::new("<urn:a>").to_string(), "<urn:a>");
}
