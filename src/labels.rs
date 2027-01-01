use crate::SpriteDef;
use std::collections::HashSet;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FrameLabel {
    pub name: String,
    pub begin: usize,
    /// Inclusive, zero-based last frame of the named range.
    pub end: usize,
}

impl SpriteDef {
    /// Client label lookup uses the first case-insensitive match. A stop
    /// instruction affects playback, not the label index.
    pub fn label_ranges(&self) -> Vec<FrameLabel> {
        let mut seen = HashSet::new();
        let mut labels = Vec::new();
        for (begin, frame) in self.frames.iter().enumerate() {
            if let Some(name) = &frame.label
                && seen.insert(name.to_ascii_uppercase())
            {
                labels.push(FrameLabel {
                    name: name.clone(),
                    begin,
                    end: self.frames.len() - 1,
                });
            }
        }
        // PopAnim scans the name-sorted map, replacing the inclusive end only
        // when candidate.start < end. The nearest start always wins unless the
        // next consecutive start already won and its key sorts earlier.
        // Walking backwards computes that winner for every suffix in one pass.
        let mut winner: Option<(usize, String)> = None;
        for label in labels.iter_mut().rev() {
            let key = label.name.to_ascii_uppercase();
            if let Some((start, other)) = &winner {
                label.end = *start - 1;
                if label.begin + 1 == *start && other < &key {
                    continue;
                }
            }
            winner = Some((label.begin, key));
        }
        labels
    }
}
