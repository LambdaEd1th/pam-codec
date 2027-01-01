/// Resolved parts of a PAM image identifier. Keep the original string on
/// ImageDef when writing so that unknown directives survive round trips.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImageReference {
    pub file_name: String,
    pub resource_name: Option<String>,
    pub additive: bool,
}

impl ImageReference {
    pub fn candidates(&self) -> impl Iterator<Item = &str> {
        std::iter::once(self.file_name.as_str())
            .chain(self.resource_name.as_deref())
            .filter(|s| !s.is_empty())
    }
}

pub fn parse_image_reference(value: &str) -> ImageReference {
    let mut parts = value.split('|');
    let (file_name, additive) = part(parts.next().unwrap_or_default());
    let resource_name = parts.next().map(|s| part(s).0).filter(|s| !s.is_empty());
    ImageReference {
        file_name,
        resource_name,
        additive,
    }
}

fn part(value: &str) -> (String, bool) {
    let mut value = value.to_owned();
    let mut additive = false;
    if let Some((start, end)) = bounds(&value, '(', ')') {
        additive = has_add(&value[start + 1..end]);
        value.replace_range(start..=end, "");
    }
    if let Some(i) = value.find('$') {
        additive |= has_add(&value[..i]);
        value.drain(..=i);
    }
    if let Some((start, end)) = bounds(&value, '[', ']') {
        value.replace_range(start..=end, "");
    }
    (value, additive)
}

fn bounds(value: &str, open: char, close: char) -> Option<(usize, usize)> {
    let start = value.find(open)?;
    Some((start, start + value[start..].find(close)?))
}

fn has_add(modifiers: &str) -> bool {
    modifiers
        .as_bytes()
        .windows(3)
        .any(|s| s.eq_ignore_ascii_case(b"add"))
}
