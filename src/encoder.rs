use byteorder::{LE, WriteBytesExt};
use std::io::Write;

use crate::{
    AddObject, FrameDelta, MoveObject, PAM_MAGIC, PamInfo, Result, SpriteDef, Transform, wire::*,
};

/// Validate before emitting the first byte, including field ranges, references
/// and version-dependent fields. Consequently all narrowing conversions below
/// operate on values already checked against their wire representation.
pub fn encode_pam<W: Write>(pam: &PamInfo, writer: &mut W) -> Result<()> {
    pam.validate()?;
    writer.write_u32::<LE>(PAM_MAGIC)?;
    writer.write_i32::<LE>(pam.version)?;
    writer.write_u8(pam.frame_rate as u8)?;
    for p in pam.position {
        write_twips(writer, p)?;
    }
    for s in pam.size {
        writer.write_u16::<LE>((s * TWIPS).round() as u16)?;
    }
    length(writer, pam.images.len())?;
    for image in &pam.images {
        string(writer, &image.name)?;
        if let Some(size) = image.size {
            for side in size {
                writer.write_i16::<LE>(side as i16)?;
            }
        }
        transform(writer, image.transform, true)?;
    }
    length(writer, pam.sprites.len())?;
    for def in &pam.sprites {
        sprite(writer, def, pam.version)?;
    }
    if pam.version >= 4 {
        writer.write_u8(u8::from(pam.main_sprite.is_some()))?;
    }
    if let Some(main) = &pam.main_sprite {
        sprite(writer, main, pam.version)?;
    }
    Ok(())
}

fn length(writer: &mut impl Write, n: usize) -> Result<()> {
    writer.write_i16::<LE>(n as i16)?;
    Ok(())
}

fn count(writer: &mut impl Write, n: usize) -> Result<()> {
    if n >= usize::from(EXTENDED) {
        writer.write_u8(EXTENDED)?;
        length(writer, n)?;
    } else {
        writer.write_u8(n as u8)?;
    }
    Ok(())
}

fn string(writer: &mut impl Write, s: &str) -> Result<()> {
    length(writer, s.len())?;
    writer.write_all(s.as_bytes())?;
    Ok(())
}

fn write_twips(writer: &mut impl Write, v: f64) -> Result<()> {
    writer.write_i16::<LE>((v * TWIPS).round() as i16)?;
    Ok(())
}

fn transform(writer: &mut impl Write, t: Transform, image: bool) -> Result<()> {
    let [tx, ty] = match t {
        Transform::Translation(v) => v,
        Transform::Rotation([angle, tx, ty]) => {
            writer.write_i16::<LE>((angle * ANGLE).round() as i16)?;
            [tx, ty]
        }
        Transform::Matrix([a, b, c, d, tx, ty]) => {
            let scale = if image { IMAGE_MATRIX } else { FIXED };
            for v in [a, c, b, d] {
                writer.write_i32::<LE>((v * scale).round() as i32)?;
            }
            [tx, ty]
        }
    };
    for v in [tx, ty] {
        if image {
            write_twips(writer, v)?;
        } else {
            writer.write_i32::<LE>((v * TWIPS).round() as i32)?;
        }
    }
    Ok(())
}

fn sprite(writer: &mut impl Write, sprite: &SpriteDef, version: i32) -> Result<()> {
    if let Some(key) = &sprite.blend_key {
        string(writer, key)?;
    }
    if let Some(name) = &sprite.lookup_name {
        string(writer, name)?;
    }
    if let Some(rate) = sprite.frame_rate {
        writer.write_i32::<LE>((rate * FIXED).round() as i32)?;
    }
    length(writer, sprite.frames.len())?;
    if let Some(area) = sprite.work_area {
        length(writer, area.start)?;
        length(writer, area.span)?;
    }
    for delta in &sprite.frames {
        frame(writer, delta, version)?;
    }
    Ok(())
}

fn frame(writer: &mut impl Write, frame: &FrameDelta, version: i32) -> Result<()> {
    let mut flags = FrameFlags::empty();
    flags.set(FrameFlags::REMOVALS, !frame.removals.is_empty());
    flags.set(FrameFlags::ADDITIONS, !frame.additions.is_empty());
    flags.set(FrameFlags::MOVES, !frame.moves.is_empty());
    flags.set(FrameFlags::LABEL, frame.label.is_some());
    flags.set(FrameFlags::STOP, frame.stop);
    flags.set(FrameFlags::COMMANDS, !frame.commands.is_empty());
    writer.write_u8(flags.bits())?;
    if !frame.removals.is_empty() {
        count(writer, frame.removals.len())?;
        for removal in &frame.removals {
            object_index(writer, removal.object_index, OBJECT_INDEX_MASK, 0)?;
        }
    }
    if !frame.additions.is_empty() {
        count(writer, frame.additions.len())?;
        for object in &frame.additions {
            addition(writer, object, version)?;
        }
    }
    if !frame.moves.is_empty() {
        count(writer, frame.moves.len())?;
        for movement in &frame.moves {
            move_object(writer, movement)?;
        }
    }
    if let Some(label) = &frame.label {
        string(writer, label)?;
    }
    if !frame.commands.is_empty() {
        writer.write_u8(frame.commands.len() as u8)?;
        for cmd in &frame.commands {
            string(writer, &cmd.name)?;
            string(writer, &cmd.argument)?;
        }
    }
    Ok(())
}

fn object_index(writer: &mut impl Write, index: i32, mask: u16, flags: u16) -> Result<()> {
    if index >= i32::from(mask) {
        writer.write_u16::<LE>(flags | mask)?;
        writer.write_i32::<LE>(index)?;
    } else {
        writer.write_u16::<LE>(flags | index as u16)?;
    }
    Ok(())
}

fn addition(writer: &mut impl Write, addition: &AddObject, version: i32) -> Result<()> {
    let mut flags = AddFlags::empty();
    let scale = (addition.time_scale * FIXED).round() as i32;
    flags.set(AddFlags::SPRITE, addition.is_sprite);
    flags.set(AddFlags::ADDITIVE, addition.additive);
    flags.set(AddFlags::PRELOAD_FRAMES, addition.preload_frames != 0);
    flags.set(AddFlags::INSTANCE_NAME, addition.instance_name.is_some());
    flags.set(AddFlags::TIME_SCALE, scale != FIXED as i32);
    object_index(
        writer,
        addition.object_index,
        OBJECT_INDEX_MASK,
        flags.bits(),
    )?;
    if version >= 6 && addition.resource_index >= u32::from(EXTENDED) {
        writer.write_u8(EXTENDED)?;
        writer.write_u16::<LE>(addition.resource_index as u16)?;
    } else {
        writer.write_u8(addition.resource_index as u8)?;
    }
    if addition.preload_frames != 0 {
        writer.write_i16::<LE>(addition.preload_frames as i16)?;
    }
    if let Some(name) = &addition.instance_name {
        string(writer, name)?;
    }
    if flags.contains(AddFlags::TIME_SCALE) {
        writer.write_i32::<LE>(scale)?;
    }
    Ok(())
}

fn move_object(writer: &mut impl Write, movement: &MoveObject) -> Result<()> {
    // Current game assets use long translations even when both would fit i16.
    let mut flags = MoveFlags::LONG_COORDS;
    flags.set(
        MoveFlags::MATRIX,
        matches!(movement.transform, Transform::Matrix(_)),
    );
    flags.set(
        MoveFlags::ROTATION,
        matches!(movement.transform, Transform::Rotation(_)),
    );
    flags.set(
        MoveFlags::SOURCE_RECTANGLE,
        movement.source_rectangle.is_some(),
    );
    flags.set(MoveFlags::COLOR, movement.color.is_some());
    flags.set(
        MoveFlags::ANIMATION_FRAME_OVERRIDE,
        movement.animation_frame_override.is_some(),
    );
    object_index(writer, movement.object_index, MOVE_INDEX_MASK, flags.bits())?;
    transform(writer, movement.transform, false)?;
    if let Some(rect) = movement.source_rectangle {
        for v in rect.position.into_iter().chain(rect.size) {
            write_twips(writer, v)?;
        }
    }
    if let Some(c) = movement.color {
        writer.write_all(&c.map(|v| (v * 255.).round() as u8))?;
    }
    if let Some(n) = movement.animation_frame_override {
        writer.write_i16::<LE>(n as i16)?;
    }
    Ok(())
}
