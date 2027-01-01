//! Wire representation, live object references and acyclic sprite dependencies.
use std::collections::HashSet;

use crate::{
    AddObject, Error, FrameDelta, ImageDef, MoveObject, PamInfo, Result, SpriteDef, Transform,
    wire::*,
};

mod client;
pub use client::ClientTarget;

// Ordinary object numbers fit in eleven bits. Avoid hashing each move, and
// avoid growing a dense allocation to match a sparse extended index.
const WORDS: usize = (OBJECT_INDEX_MASK as usize + 1) / u64::BITS as usize;

#[derive(Default)]
struct LiveObjects {
    packed: [u64; WORDS],
    extended: HashSet<i32>,
}

impl LiveObjects {
    fn set(&mut self, index: i32, active: bool) {
        let i = index as usize;
        if let Some(word) = self.packed.get_mut(i / 64) {
            let mask = 1 << (i % 64);
            if active {
                *word |= mask;
            } else {
                *word &= !mask;
            }
        } else if active {
            self.extended.insert(index);
        } else {
            self.extended.remove(&index);
        }
    }

    fn contains(&self, index: i32) -> bool {
        let i = index as usize;
        match self.packed.get(i / 64) {
            Some(word) => word & (1 << (i % 64)) != 0,
            None => self.extended.contains(&index),
        }
    }
}

fn require(ok: bool, field: &'static str, reason: &'static str) -> Result<()> {
    if ok {
        Ok(())
    } else {
        Err(Error::invalid(field, reason))
    }
}

fn length(field: &'static str, n: usize) -> Result<()> {
    if n > i16::MAX as usize {
        return Err(Error::invalid(field, format!("length {n} exceeds 32767")));
    }
    Ok(())
}

fn short(field: &'static str, n: i32) -> Result<()> {
    require(
        i16::try_from(n).is_ok(),
        field,
        "must fit a signed 16-bit integer",
    )
}

fn number(field: &'static str, x: f64, scale: f64, lo: i32, hi: i32) -> Result<()> {
    let value = (x * scale).round();
    if !(f64::from(lo)..=f64::from(hi)).contains(&value) {
        return Err(Error::invalid(
            field,
            format!("{x} cannot be represented at scale {scale}"),
        ));
    }
    Ok(())
}

fn fixed(field: &'static str, x: f64, scale: f64) -> Result<()> {
    number(field, x, scale, i32::MIN, i32::MAX)
}

fn short_twips(field: &'static str, x: f64) -> Result<()> {
    number(field, x, TWIPS, i16::MIN.into(), i16::MAX.into())
}

fn transform(t: Transform, image: bool) -> Result<()> {
    let [x, y] = match t {
        Transform::Translation(v) => v,
        Transform::Rotation([r, x, y]) => {
            number("rotation", r, ANGLE, i16::MIN.into(), i16::MAX.into())?;
            [x, y]
        }
        Transform::Matrix([a, b, c, d, x, y]) => {
            for value in [a, b, c, d] {
                fixed("matrix", value, if image { IMAGE_MATRIX } else { FIXED })?;
            }
            [x, y]
        }
    };
    for value in [x, y] {
        if image {
            short_twips("translation", value)?;
        } else {
            fixed("translation", value, TWIPS)?;
        }
    }
    Ok(())
}

fn present(field: &'static str, got: bool, expected: bool) -> Result<()> {
    if got != expected {
        return Err(Error::invalid(
            field,
            if expected {
                "required for this version"
            } else {
                "not stored in this version"
            },
        ));
    }
    Ok(())
}

fn index(i: i32) -> Result<()> {
    require(
        (0..i32::MAX).contains(&i),
        "object_index",
        "must be nonnegative and less than i32::MAX",
    )
}

impl PamInfo {
    /// Check representability and references without writing an output buffer.
    pub fn validate(&self) -> Result<()> {
        if !(1..=6).contains(&self.version) {
            return Err(Error::VersionOutOfRange(self.version));
        }
        require(
            (1..=255).contains(&self.frame_rate),
            "frame_rate",
            "expected 1 through 255",
        )?;
        for v in self.position {
            short_twips("position", v)?;
        }
        for v in self.size {
            number("size", v, TWIPS, 0, u16::MAX.into())?;
        }
        length("images", self.images.len())?;
        length("sprites", self.sprites.len())?;
        require(
            self.version >= 4 || self.main_sprite.is_some(),
            "main_sprite",
            "required before v4",
        )?;
        for (i, image) in self.images.iter().enumerate() {
            image
                .validate(self.version)
                .map_err(|e| e.at(format!("images[{i}]")))?;
        }
        let mut edges = vec![Vec::new(); self.sprites.len()];
        for (i, sprite) in self.sprites.iter().enumerate() {
            sprite
                .validate(self, Some(&mut edges[i]))
                .map_err(|e| e.at(format!("sprites[{i}]")))?;
        }
        if let Some(main) = &self.main_sprite {
            main.validate(self, None).map_err(|e| e.at("main_sprite"))?;
        }
        check_cycles(&edges)
    }
}

impl ImageDef {
    fn validate(&self, version: i32) -> Result<()> {
        length("name", self.name.len())?;
        present("size", self.size.is_some(), version >= 4)?;
        if let Some(size) = self.size {
            for side in size {
                short("size", side)?;
            }
        }
        require(
            matches!(
                (version, self.transform),
                (1, Transform::Rotation(_)) | (2..=6, Transform::Matrix(_))
            ),
            "transform",
            "images require a rotation in v1 or a matrix in v2–6",
        )?;
        transform(self.transform, true)
    }
}

impl SpriteDef {
    fn validate(&self, pam: &PamInfo, mut edges: Option<&mut Vec<usize>>) -> Result<()> {
        let version = pam.version;
        present("blend_key", self.blend_key.is_some(), version >= 6)?;
        present("lookup_name", self.lookup_name.is_some(), version >= 4)?;
        present("frame_rate", self.frame_rate.is_some(), version >= 4)?;
        present("work_area", self.work_area.is_some(), version >= 5)?;
        if let Some(name) = &self.blend_key {
            length("blend_key", name.len())?;
        }
        if let Some(name) = &self.lookup_name {
            length("lookup_name", name.len())?;
        }
        if let Some(rate) = self.frame_rate {
            fixed("frame_rate", rate, FIXED)?;
        }
        length("frames", self.frames.len())?;
        if let Some(area) = self.work_area {
            length("work_area.start", area.start)?;
            length("work_area.span", area.span)?;
            require(
                area.start < self.frames.len().max(1),
                "work_area.start",
                "outside the timeline",
            )?;
        }
        let mut live = LiveObjects::default();
        for (i, frame) in self.frames.iter().enumerate() {
            frame
                .validate(pam, &mut live)
                .map_err(|e| e.at(format!("frames[{i}]")))?;
            if let Some(deps) = edges.as_mut() {
                deps.extend(
                    frame
                        .additions
                        .iter()
                        .filter(|a| a.is_sprite)
                        .map(|a| a.resource_index as usize),
                );
            }
        }
        Ok(())
    }
}

impl FrameDelta {
    /// Validate a metadata edit without scanning unchanged display lists.
    pub fn validate_metadata(&self) -> Result<()> {
        if let Some(label) = &self.label {
            length("label", label.len())?;
        }
        require(
            self.commands.len() <= u8::MAX as usize,
            "commands",
            "more than 255 commands",
        )?;
        for (i, cmd) in self.commands.iter().enumerate() {
            length("name", cmd.name.len())
                .and_then(|()| length("argument", cmd.argument.len()))
                .map_err(|e| e.at(format!("commands[{i}]")))?;
        }
        Ok(())
    }

    fn validate(&self, pam: &PamInfo, live: &mut LiveObjects) -> Result<()> {
        self.validate_metadata()?;
        length("removals", self.removals.len())?;
        length("additions", self.additions.len())?;
        length("moves", self.moves.len())?;
        for (i, r) in self.removals.iter().enumerate() {
            index(r.object_index)
                .and_then(|()| {
                    require(
                        live.contains(r.object_index),
                        "object_index",
                        "removal references a missing object",
                    )
                })
                .map_err(|e| e.at(format!("removals[{i}] (object {})", r.object_index)))?;
            live.set(r.object_index, false);
        }
        for (i, a) in self.additions.iter().enumerate() {
            a.validate(pam)
                .map_err(|e| e.at(format!("additions[{i}] (object {})", a.object_index)))?;
            live.set(a.object_index, true);
        }
        for (i, m) in self.moves.iter().enumerate() {
            m.validate(live)
                .map_err(|e| e.at(format!("moves[{i}] (object {})", m.object_index)))?;
        }
        Ok(())
    }
}

impl AddObject {
    fn validate(&self, pam: &PamInfo) -> Result<()> {
        index(self.object_index)?;
        let bound = if self.is_sprite {
            pam.sprites.len()
        } else {
            pam.images.len()
        };
        if self.resource_index as usize >= bound {
            return Err(Error::invalid(
                "resource_index",
                format!(
                    "{} outside the {} table of length {bound}",
                    self.resource_index,
                    if self.is_sprite { "sprite" } else { "image" }
                ),
            ));
        }
        if pam.version < 6 {
            require(
                self.resource_index <= u8::MAX.into(),
                "resource_index",
                "requires the v6 extended index",
            )?;
        }
        if let Some(name) = &self.instance_name {
            length("instance_name", name.len())?;
        }
        short("preload_frames", self.preload_frames)?;
        fixed("time_scale", self.time_scale, FIXED)?;
        Ok(())
    }
}

impl MoveObject {
    fn validate(&self, live: &LiveObjects) -> Result<()> {
        index(self.object_index)?;
        require(
            live.contains(self.object_index),
            "object_index",
            "move references a missing object",
        )?;
        transform(self.transform, false)?;
        if let Some(rgba) = self.color {
            require(
                rgba.into_iter().all(|v| (0.0..=1.0).contains(&v)),
                "color",
                "RGBA channels must be between 0 and 1",
            )?;
        }
        if let Some(rect) = self.source_rectangle {
            for v in rect.position.into_iter().chain(rect.size) {
                short_twips("source_rectangle", v)?;
            }
        }
        if let Some(frame) = self.animation_frame_override {
            short("animation_frame_override", frame)?;
        }
        Ok(())
    }
}

// Kahn's algorithm keeps deeply nested documents off the call stack.
fn check_cycles(edges: &[Vec<usize>]) -> Result<()> {
    let mut incoming = vec![0usize; edges.len()];
    for &child in edges.iter().flatten() {
        incoming[child] += 1;
    }
    let mut ready: Vec<_> = incoming
        .iter()
        .enumerate()
        .filter_map(|(i, &n)| (n == 0).then_some(i))
        .collect();
    while let Some(i) = ready.pop() {
        for &child in &edges[i] {
            incoming[child] -= 1;
            if incoming[child] == 0 {
                ready.push(child);
            }
        }
    }
    if let Some(i) = incoming.iter().position(|&n| n != 0) {
        return Err(Error::invalid(
            "sprite references",
            format!("cycle in dependency graph near sprites[{i}]"),
        ));
    }
    Ok(())
}
