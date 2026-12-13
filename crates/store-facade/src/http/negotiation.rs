use axum::http::{
    HeaderMap,
    header,
};

use super::problem::Problem;
use super::problem_code::ProblemCode;

/// The most bytes of `Accept` values read from one request.
const MAX_ACCEPT_BYTES: usize = 8192;
/// The most media ranges considered from one request.
const MAX_RANGES: usize = 64;

/// A client's `Accept` preferences (RFC 9110 §12.5.1).
pub(super) struct Accept {
    // bounded: at most MAX_RANGES ranges.
    ranges: Vec<MediaRange>,
}

struct MediaRange {
    kind: String,
    subtype: String,
    /// The quality in thousandths, 0..=1000.
    quality: u16,
}

impl Accept {
    /// Reads every `Accept` header; an absent header accepts anything.
    ///
    /// Unparsable ranges are ignored, as RFC 9110 allows.
    pub(super) fn from_headers(headers: &HeaderMap) -> Result<Self, Problem> {
        let invalid = || {
            Problem::new(
                axum::http::StatusCode::BAD_REQUEST,
                ProblemCode::INVALID_ACCEPT,
            )
        };
        let mut ranges = Vec::new();
        let mut bytes = 0;
        let mut present = false;
        for value in &headers.get_all(header::ACCEPT) {
            present = true;
            bytes += value.len();
            if bytes > MAX_ACCEPT_BYTES {
                return Err(invalid());
            }
            let value = value.to_str().map_err(|_| invalid())?;
            for item in value.split(',') {
                if ranges.len() == MAX_RANGES {
                    return Err(invalid());
                }
                ranges.extend(MediaRange::parse(item));
            }
        }
        if !present {
            ranges.extend(MediaRange::parse("*/*"));
        }
        Ok(Self { ranges })
    }

    /// The offer with the highest quality, ties going to the earlier offer;
    /// `None` when the client accepts none.
    pub(super) fn choose<T: Copy>(&self, offers: &[(&str, T)]) -> Option<T> {
        let mut best: Option<(u16, T)> = None;
        for (media_type, offer) in offers {
            let quality = self.quality(media_type);
            if quality > 0 && best.is_none_or(|(chosen, _)| quality > chosen) {
                best = Some((quality, *offer));
            }
        }
        best.map(|(_, offer)| offer)
    }

    /// The quality of the most specific range that matches `media_type`.
    fn quality(&self, media_type: &str) -> u16 {
        let (kind, subtype) = media_type.split_once('/').unwrap_or((media_type, ""));
        self.ranges
            .iter()
            .filter_map(|range| {
                range
                    .specificity(kind, subtype)
                    .map(|rank| (rank, range.quality))
            })
            .max_by_key(|(rank, _)| *rank)
            .map_or(0, |(_, quality)| quality)
    }
}

impl MediaRange {
    fn parse(item: &str) -> Option<Self> {
        let mut parts = item.split(';');
        let (kind, subtype) = parts.next()?.trim().split_once('/')?;
        if kind.is_empty() || subtype.is_empty() || (kind == "*" && subtype != "*") {
            return None;
        }
        let mut quality = 1000;
        for parameter in parts {
            let Some((name, value)) = parameter.split_once('=') else {
                continue;
            };
            if name.trim().eq_ignore_ascii_case("q") {
                quality = Self::quality(value.trim())?;
            }
        }
        Some(Self {
            kind: kind.to_ascii_lowercase(),
            subtype: subtype.to_ascii_lowercase(),
            quality,
        })
    }

    /// Parses a `qvalue`: `0`, `1` or a decimal with up to three digits.
    fn quality(text: &str) -> Option<u16> {
        let (whole, fraction) = text.split_once('.').unwrap_or((text, ""));
        if fraction.len() > 3 || !fraction.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        let thousandths = format!("{fraction:0<3}").parse::<u16>().ok()?;
        match whole {
            "0" => Some(thousandths),
            "1" if thousandths == 0 => Some(1000),
            _ => None,
        }
    }

    /// 2 for an exact match, 1 for `type/*`, 0 for `*/*`, `None` otherwise.
    fn specificity(&self, kind: &str, subtype: &str) -> Option<u8> {
        if self.kind == "*" {
            return Some(0);
        }
        if !self.kind.eq_ignore_ascii_case(kind) {
            return None;
        }
        if self.subtype == "*" {
            return Some(1);
        }
        self.subtype.eq_ignore_ascii_case(subtype).then_some(2)
    }
}
