use core::num::NonZeroUsize;

use rdf_jsonld_codec::ReadLimits as JsonLdLimits;
use rdf_line_codec::MemoryBudget;
use rdf_turtle_codec::ReadLimits as TurtleLimits;

/// What one document may make its reader hold. The length of the document
/// itself is not limited: it streams.
pub(super) struct DocumentLimits;

impl DocumentLimits {
    /// The read-ahead buffer of every reader.
    pub(super) const READ_AHEAD: MemoryBudget = MemoryBudget::new(64 * 1024);
    /// The longest token, line, XML event or literal.
    pub(super) const TOKEN_BYTES: NonZeroUsize =
        NonZeroUsize::new(16 * 1024 * 1024).expect("non-zero");
    /// The deepest triple term.
    pub(super) const TRIPLE_TERM_DEPTH: usize = 32;
    /// The deepest XML element.
    pub(super) const XML_DEPTH: NonZeroUsize = NonZeroUsize::new(256).expect("non-zero");
    /// All `rdf:ID` values of an RDF/XML document, held to refuse a repeated
    /// one.
    pub(super) const XML_ID_BYTES: NonZeroUsize =
        NonZeroUsize::new(256 * 1024 * 1024).expect("non-zero");
    /// The most prefixes a Turtle or `TriG` document declares.
    const PREFIXES: usize = 65_536;
    /// The largest JSON-LD item that has to be complete before it can be
    /// expanded: a member of a top-level array or `@graph`, or a single node.
    const JSON_LD_ITEM_BYTES: NonZeroUsize = NonZeroUsize::new(64 * 1024 * 1024).expect("non-zero");

    pub(super) const fn turtle() -> TurtleLimits {
        TurtleLimits {
            token_bytes: Self::TOKEN_BYTES,
            prefixes: Self::PREFIXES,
        }
    }

    pub(super) fn json_ld() -> JsonLdLimits {
        JsonLdLimits::default()
            .with_max_value_bytes(Self::TOKEN_BYTES)
            .with_max_item_bytes(Self::JSON_LD_ITEM_BYTES)
            .with_memory_budget(Self::READ_AHEAD)
            .expect("the read-ahead is above the smallest budget")
    }
}
