use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::{Transform, WorkArea};

pub const PAM_MAGIC: u32 = 0xBAF01954;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PamInfo {
    pub version: i32,
    pub frame_rate: i32,
    pub position: [f64; 2],
    pub size: [f64; 2],
    pub images: Vec<ImageDef>,
    pub sprites: Vec<SpriteDef>,
    pub main_sprite: Option<SpriteDef>,
}

impl PamInfo {
    /// Without a main timeline, PopAnim selects the last matching named sprite,
    /// falling back to the first definition.
    pub fn lookup_sprite(&self, name: &str) -> Option<usize> {
        let name = if name.is_empty() { "main" } else { name };
        self.sprites
            .iter()
            .rposition(|sprite| {
                sprite
                    .lookup_name
                    .as_ref()
                    .is_some_and(|key| key.eq_ignore_ascii_case(name))
            })
            .or_else(|| (!self.sprites.is_empty()).then_some(0))
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ImageDef {
    /// Full reference, including any blend directives and resource names.
    pub name: String,
    pub size: Option<[i32; 2]>,
    pub transform: Transform,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpriteDef {
    /// First string in v6. Used to match child sprites during transitions.
    pub blend_key: Option<String>,
    /// The name used to find a timeline. Present since v4, second string in v6.
    pub lookup_name: Option<String>,
    pub frame_rate: Option<f64>,
    pub work_area: Option<WorkArea>,
    /// Cloning a document shares immutable deltas. Use frame_mut to edit one.
    pub frames: Vec<Arc<FrameDelta>>,
}

impl PartialEq for SpriteDef {
    fn eq(&self, other: &Self) -> bool {
        self.blend_key == other.blend_key
            && self.lookup_name == other.lookup_name
            && self.frame_rate == other.frame_rate
            && self.work_area == other.work_area
            && self.frames.len() == other.frames.len()
            && self
                .frames
                .iter()
                .zip(&other.frames)
                .all(|(a, b)| Arc::ptr_eq(a, b) || a == b)
    }
}

impl SpriteDef {
    pub fn new(version: i32, name: impl Into<String>, frame_rate: f64) -> Self {
        let name = name.into();
        Self {
            blend_key: (version >= 6).then(|| name.clone()),
            lookup_name: (version >= 4).then(|| if version >= 6 { String::new() } else { name }),
            frame_rate: (version >= 4).then_some(frame_rate),
            work_area: (version >= 5).then(WorkArea::default),
            frames: vec![Arc::default()],
        }
    }

    fn displays_blend_key(&self) -> bool {
        self.blend_key.as_deref().is_some_and(|key| {
            !key.is_empty() || self.lookup_name.as_deref().is_none_or(str::is_empty)
        })
    }

    pub fn display_name(&self) -> Option<&str> {
        if self.displays_blend_key() {
            self.blend_key.as_deref()
        } else {
            self.lookup_name.as_deref()
        }
    }

    /// Edit the displayed field without changing the other string.
    pub fn display_name_mut(&mut self) -> Option<&mut String> {
        if self.displays_blend_key() {
            self.blend_key.as_mut()
        } else {
            self.lookup_name.as_mut()
        }
    }

    pub fn frame_mut(&mut self, index: usize) -> Option<&mut FrameDelta> {
        self.frames.get_mut(index).map(Arc::make_mut)
    }
}

#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct FrameDelta {
    pub label: Option<String>,
    pub stop: bool,
    pub commands: Vec<FrameCommand>,
    pub removals: Vec<RemoveObject>,
    pub additions: Vec<AddObject>,
    pub moves: Vec<MoveObject>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FrameCommand {
    pub name: String,
    pub argument: String,
}

impl<'de> Deserialize<'de> for FrameCommand {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Fields {
            name: String,
            argument: String,
        }
        let Fields { name, argument } = crate::named::record(d)?;
        Ok(Self { name, argument })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RemoveObject {
    pub object_index: i32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AddObject {
    pub object_index: i32,
    pub instance_name: Option<String>,
    pub resource_index: u32,
    #[serde(default)]
    pub is_sprite: bool,
    #[serde(default)]
    pub additive: bool,
    #[serde(default)]
    pub preload_frames: i32,
    #[serde(default = "default_time_scale")]
    pub time_scale: f64,
}

fn default_time_scale() -> f64 {
    1.0
}

impl AddObject {
    pub fn new(object_index: i32, resource_index: u32, is_sprite: bool) -> Self {
        Self {
            object_index,
            resource_index,
            is_sprite,
            additive: false,
            instance_name: None,
            preload_frames: 0,
            time_scale: default_time_scale(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rectangle {
    pub position: [f64; 2],
    pub size: [f64; 2],
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MoveObject {
    pub object_index: i32,
    pub transform: Transform,
    pub color: Option<[f64; 4]>,
    pub source_rectangle: Option<Rectangle>,
    pub animation_frame_override: Option<i32>,
}

impl MoveObject {
    pub fn new(object_index: i32, transform: impl Into<Transform>) -> Self {
        Self {
            object_index,
            transform: transform.into(),
            color: None,
            source_rectangle: None,
            animation_frame_override: None,
        }
    }
}
