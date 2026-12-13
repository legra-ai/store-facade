use axum::extract::Path;
use axum::extract::rejection::PathRejection;
use axum::http::HeaderMap;
use store_facade_model::{
    QueryStore,
    StoreIri,
    StoreSlug,
};

use super::problem::Problem;
use crate::{
    StoreFacade,
    StoreSelector,
};

/// Resolves the store a request selects: by path slug, then the `Store-Iri`
/// and `Store-Ref` headers, then the `store` parameter. Every selector given
/// must name the same store; with none, the facade's default store applies.
pub(super) fn select_store<'a, S: QueryStore>(
    facade: &'a StoreFacade<S>,
    path: Result<Option<Path<String>>, PathRejection>,
    headers: &HeaderMap,
    parameter: Option<&StoreIri>,
) -> Result<&'a StoreIri, Problem> {
    let path_slug = path
        .map_err(|_| Problem::invalid_selector())?
        .map(|Path(slug)| StoreSlug::try_new(slug))
        .transpose()
        .map_err(Problem::from)?;
    let iri = selector_header(headers, "store-iri")?
        .map(StoreIri::try_new)
        .transpose()
        .map_err(Problem::from)?;
    let header_slug = selector_header(headers, "store-ref")?
        .map(StoreSlug::try_new)
        .transpose()
        .map_err(Problem::from)?;

    // bounded: the route supports exactly these four selector positions.
    let selectors: Vec<_> = [
        path_slug.as_ref().map(StoreSelector::Slug),
        iri.as_ref().map(StoreSelector::Iri),
        header_slug.as_ref().map(StoreSelector::Slug),
        parameter.map(StoreSelector::Iri),
    ]
    .into_iter()
    .flatten()
    .collect();
    Ok(facade.resolve_store(&selectors)?)
}

fn selector_header<'a>(
    headers: &'a HeaderMap,
    name: &'static str,
) -> Result<Option<&'a str>, Problem> {
    let all = headers.get_all(name);
    let mut values = all.iter();
    let first = values.next();
    if values.next().is_some() {
        return Err(Problem::invalid_selector());
    }
    first
        .map(|value| std::str::from_utf8(value.as_bytes()).map_err(|_| Problem::invalid_selector()))
        .transpose()
}
