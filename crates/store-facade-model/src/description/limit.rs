use core::fmt;

/// The bounds that keep a store description small.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DescriptionLimit {
    /// At most 256 capabilities in one set.
    Capabilities,
    /// At most 64 labels, one per language tag.
    Labels,
    /// At most 1,024 bytes of label text.
    LabelBytes,
    /// At most 256 graph IRIs in one query dataset.
    DatasetGraphs,
}

impl DescriptionLimit {
    /// The limit's value.
    #[must_use]
    pub const fn max(self) -> usize {
        match self {
            Self::Labels => 64,
            Self::LabelBytes => 1024,
            Self::Capabilities | Self::DatasetGraphs => 256,
        }
    }
}

impl fmt::Display for DescriptionLimit {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let what = match self {
            Self::Capabilities => "capabilities per set",
            Self::Labels => "labels per store",
            Self::LabelBytes => "bytes per label",
            Self::DatasetGraphs => "graphs per query dataset",
        };
        write!(formatter, "the limit of {} {what}", self.max())
    }
}
