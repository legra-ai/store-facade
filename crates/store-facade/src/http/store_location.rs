use percent_encoding::percent_decode_str;
use store_facade_model::StoreIri;

/// Where a hierarchical Store IRI points: its authority and path.
pub(super) struct StoreLocation<'a> {
    authority: &'a str,
    path: &'a str,
}

impl<'a> StoreLocation<'a> {
    /// The authority and path of `iri`, if it has an authority.
    fn of(iri: &'a StoreIri) -> Option<Self> {
        let (_, rest) = iri.as_str().split_once("://")?;
        let rest = rest.split(['?', '#']).next().unwrap_or_default();
        let (authority, path) = rest
            .find('/')
            .map_or((rest, "/"), |slash| rest.split_at(slash));
        Some(Self { authority, path })
    }

    /// The one Store IRI among `iris` whose path is `path`, using `host` to
    /// tell apart IRIs that share it. Paths compare percent-decoded.
    pub(super) fn select(
        iris: impl Iterator<Item = &'a StoreIri> + Clone,
        path: &str,
        host: Option<&str>,
    ) -> Option<&'a StoreIri> {
        let wanted = percent_decode_str(path).decode_utf8().ok()?;
        let at_path = iris.filter(move |iri| {
            Self::of(iri).is_some_and(|location| {
                percent_decode_str(location.path)
                    .decode_utf8()
                    .is_ok_and(|candidate| candidate == wanted)
            })
        });
        let mut matches = at_path.clone();
        let first = matches.next()?;
        if matches.next().is_none() {
            return Some(first);
        }
        let host = host?;
        let mut on_host = at_path.filter(|iri| {
            Self::of(iri).is_some_and(|location| location.authority.eq_ignore_ascii_case(host))
        });
        let chosen = on_host.next()?;
        on_host.next().is_none().then_some(chosen)
    }
}
