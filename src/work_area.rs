use serde::{Deserialize, Serialize};

/// Inclusive work area. A single frame has a span of zero.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct WorkArea {
    pub start: usize,
    pub span: usize,
}

impl<'de> Deserialize<'de> for WorkArea {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Fields {
            start: usize,
            span: usize,
        }
        let Fields { start, span } = crate::named::record(d)?;
        Ok(Self { start, span })
    }
}

impl WorkArea {
    pub fn full(frame_count: usize) -> Self {
        Self {
            start: 0,
            span: frame_count.saturating_sub(1),
        }
    }

    pub fn end_inclusive(self) -> usize {
        self.start.saturating_add(self.span)
    }
    pub fn frame_count(self) -> usize {
        self.span.saturating_add(1)
    }

    pub fn clamped(self, frame_count: usize) -> Self {
        let last = frame_count.saturating_sub(1);
        let start = self.start.min(last);
        Self {
            start,
            span: self.span.min(last - start),
        }
    }

    /// Insert at a zero-based position in the pre-edit timeline.
    pub fn insert(&mut self, at: usize, old_len: usize) {
        *self = self.clamped(old_len);
        if *self == Self::full(old_len) {
            *self = Self::full(old_len + 1);
        } else if at <= self.start {
            self.start += 1;
        } else if at <= self.end_inclusive() {
            self.span += 1;
        }
    }

    pub fn remove(&mut self, at: usize, old_len: usize) {
        *self = self.clamped(old_len);
        if at < self.start {
            self.start -= 1;
        } else if at <= self.end_inclusive() {
            self.span = self.span.saturating_sub(1);
        }
        *self = self.clamped(old_len.saturating_sub(1));
    }
}
