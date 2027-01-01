use std::io::Read;

use byteorder::{LE, ReadBytesExt};

use crate::{
    AddObject, Error, FrameCommand, FrameDelta, ImageDef, MoveObject, PAM_MAGIC, PamInfo,
    Rectangle, RemoveObject, Result, SpriteDef, Transform, WorkArea, wire::*,
};

/// Decode exactly one complete file. Use [decode_pam] for a stream of records.
pub fn decode_pam_bytes(mut bytes: &[u8]) -> Result<PamInfo> {
    let pam = decode_pam(&mut bytes)?;
    if !bytes.is_empty() {
        return Err(Error::TrailingBytes(bytes.len()));
    }
    Ok(pam)
}

/// Decode one PAM, leaving the reader immediately after the last frame.
pub fn decode_pam<R: Read>(reader: &mut R) -> Result<PamInfo> {
    let magic = reader.read_u32::<LE>()?;
    if magic != PAM_MAGIC {
        return Err(Error::InvalidMagic(magic));
    }
    let version = reader.read_i32::<LE>()?;
    if !(1..=6).contains(&version) {
        return Err(Error::VersionOutOfRange(version));
    }
    let frame_rate = reader.read_u8()?.into();
    let position = [twips(reader)?, twips(reader)?];
    let size = [
        reader.read_u16::<LE>()? as f64 / TWIPS,
        reader.read_u16::<LE>()? as f64 / TWIPS,
    ];
    let images = (0..length(reader, "images")?)
        .map(|i| image(reader, version).map_err(|e| e.at(format!("images[{i}]"))))
        .collect::<Result<_>>()?;
    let sprites = (0..length(reader, "sprites")?)
        .map(|i| sprite(reader, version).map_err(|e| e.at(format!("sprites[{i}]"))))
        .collect::<Result<_>>()?;
    let has_main = version <= 3
        || match reader.read_u8()? {
            0 => false,
            1 => true,
            value => {
                return Err(Error::invalid(
                    "main_sprite",
                    format!("unexpected presence marker {value}"),
                ));
            }
        };
    let main_sprite = has_main
        .then(|| sprite(reader, version).map_err(|e| e.at("main_sprite")))
        .transpose()?;
    let pam = PamInfo {
        version,
        frame_rate,
        position,
        size,
        images,
        sprites,
        main_sprite,
    };
    pam.validate()?;
    Ok(pam)
}

fn length(reader: &mut impl Read, field: &'static str) -> Result<usize> {
    let value = reader.read_i16::<LE>()?;
    usize::try_from(value).map_err(|_| Error::invalid(field, format!("negative length {value}")))
}

fn count(reader: &mut impl Read) -> Result<usize> {
    match reader.read_u8()? {
        EXTENDED => length(reader, "operation count"),
        n => Ok(n.into()),
    }
}

fn string(reader: &mut impl Read) -> Result<String> {
    let mut buf = vec![0; length(reader, "string")?];
    reader.read_exact(&mut buf)?;
    Ok(String::from_utf8(buf)?)
}

fn twips(reader: &mut impl Read) -> Result<f64> {
    Ok(f64::from(reader.read_i16::<LE>()?) / TWIPS)
}

fn fixed(reader: &mut impl Read) -> Result<f64> {
    Ok(f64::from(reader.read_i32::<LE>()?) / FIXED)
}

fn angle(reader: &mut impl Read) -> Result<f64> {
    Ok(f64::from(reader.read_i16::<LE>()?) / ANGLE)
}

fn transform(
    reader: &mut impl Read,
    matrix: bool,
    rotation: bool,
    long: bool,
    scale: f64,
) -> Result<Transform> {
    // The binary stores matrix rows a,c,b,d. The public array is a,b,c,d,tx,ty.
    let linear = if matrix {
        let mut next = || reader.read_i32::<LE>().map(|v| f64::from(v) / scale);
        Some([next()?, next()?, next()?, next()?])
    } else {
        None
    };
    let radians = rotation.then(|| angle(reader)).transpose()?;
    let mut coord = || {
        if long {
            Ok::<_, Error>(f64::from(reader.read_i32::<LE>()?) / TWIPS)
        } else {
            twips(reader)
        }
    };
    let (tx, ty) = (coord()?, coord()?);
    Ok(if let Some([a, c, b, d]) = linear {
        Transform::Matrix([a, b, c, d, tx, ty])
    } else if let Some(r) = radians {
        Transform::Rotation([r, tx, ty])
    } else {
        Transform::Translation([tx, ty])
    })
}

fn image(reader: &mut impl Read, version: i32) -> Result<ImageDef> {
    let name = string(reader)?;
    let size = if version >= 4 {
        Some([
            reader.read_i16::<LE>()?.into(),
            reader.read_i16::<LE>()?.into(),
        ])
    } else {
        None
    };
    Ok(ImageDef {
        name,
        size,
        transform: transform(reader, version >= 2, version == 1, false, IMAGE_MATRIX)?,
    })
}

fn sprite(reader: &mut impl Read, version: i32) -> Result<SpriteDef> {
    let blend_key = (version >= 6).then(|| string(reader)).transpose()?;
    let lookup_name = (version >= 4).then(|| string(reader)).transpose()?;
    let frame_rate = (version >= 4).then(|| fixed(reader)).transpose()?;
    let n = length(reader, "frames")?;
    let work_area = if version >= 5 {
        Some(WorkArea {
            start: length(reader, "work_area.start")?,
            span: length(reader, "work_area.span")?,
        })
    } else {
        None
    };
    let frames = (0..n)
        .map(|i| {
            frame(reader, version)
                .map(Into::into)
                .map_err(|e| e.at(format!("frames[{i}]")))
        })
        .collect::<Result<_>>()?;
    Ok(SpriteDef {
        blend_key,
        lookup_name,
        frame_rate,
        work_area,
        frames,
    })
}

fn frame(reader: &mut impl Read, version: i32) -> Result<FrameDelta> {
    let bits = reader.read_u8()?;
    let flags = FrameFlags::from_bits(bits)
        .ok_or_else(|| Error::invalid("frame flags", format!("unknown bits in {bits:#04x}")))?;
    let mut delta = FrameDelta {
        stop: flags.contains(FrameFlags::STOP),
        ..Default::default()
    };
    if flags.contains(FrameFlags::REMOVALS) {
        delta.removals = (0..count(reader)?)
            .map(|i| removal(reader).map_err(|e| e.at(format!("removals[{i}]"))))
            .collect::<Result<_>>()?;
    }
    if flags.contains(FrameFlags::ADDITIONS) {
        delta.additions = (0..count(reader)?)
            .map(|i| addition(reader, version).map_err(|e| e.at(format!("additions[{i}]"))))
            .collect::<Result<_>>()?;
    }
    if flags.contains(FrameFlags::MOVES) {
        delta.moves = (0..count(reader)?)
            .map(|i| move_object(reader).map_err(|e| e.at(format!("moves[{i}]"))))
            .collect::<Result<_>>()?;
    }
    if flags.contains(FrameFlags::LABEL) {
        delta.label = Some(string(reader)?);
    }
    if flags.contains(FrameFlags::COMMANDS) {
        delta.commands = (0..reader.read_u8()?)
            .map(|_| {
                Ok(FrameCommand {
                    name: string(reader)?,
                    argument: string(reader)?,
                })
            })
            .collect::<Result<_>>()?;
    }
    Ok(delta)
}

fn object_index(reader: &mut impl Read, packed: u16, mask: u16) -> Result<i32> {
    let index = packed & mask;
    if index == mask {
        Ok(reader.read_i32::<LE>()?)
    } else {
        Ok(index.into())
    }
}

fn removal(reader: &mut impl Read) -> Result<RemoveObject> {
    let packed = reader.read_u16::<LE>()?;
    if packed > OBJECT_INDEX_MASK {
        return Err(Error::invalid(
            "removal",
            format!("unknown high bits in {packed:#06x}"),
        ));
    }
    Ok(RemoveObject {
        object_index: object_index(reader, packed, OBJECT_INDEX_MASK)?,
    })
}

fn addition(reader: &mut impl Read, version: i32) -> Result<AddObject> {
    let packed_add = reader.read_u16::<LE>()?;
    let object_index = object_index(reader, packed_add, OBJECT_INDEX_MASK)?;
    let flags = AddFlags::from_bits_truncate(packed_add);
    let resource = reader.read_u8()?;
    let resource_index = if resource == EXTENDED && version >= 6 {
        reader.read_u16::<LE>()?.into()
    } else {
        resource.into()
    };
    let preload_frames = if flags.contains(AddFlags::PRELOAD_FRAMES) {
        reader.read_i16::<LE>()?.into()
    } else {
        0
    };
    let instance_name = flags
        .contains(AddFlags::INSTANCE_NAME)
        .then(|| string(reader))
        .transpose()?;
    let time_scale = if flags.contains(AddFlags::TIME_SCALE) {
        fixed(reader)?
    } else {
        1.
    };
    Ok(AddObject {
        object_index,
        instance_name,
        resource_index,
        is_sprite: flags.contains(AddFlags::SPRITE),
        additive: flags.contains(AddFlags::ADDITIVE),
        preload_frames,
        time_scale,
    })
}

fn move_object(reader: &mut impl Read) -> Result<MoveObject> {
    let packed_move = reader.read_u16::<LE>()?;
    let object_index = object_index(reader, packed_move, MOVE_INDEX_MASK)?;
    let flags = MoveFlags::from_bits_truncate(packed_move);
    let matrix = flags.contains(MoveFlags::MATRIX);
    let rotation = flags.contains(MoveFlags::ROTATION);
    if matrix && rotation {
        return Err(Error::invalid(
            "move flags",
            "rotation and matrix are mutually exclusive",
        ));
    }
    let transform = transform(
        reader,
        matrix,
        rotation,
        flags.contains(MoveFlags::LONG_COORDS),
        FIXED,
    )?;
    let source_rectangle = if flags.contains(MoveFlags::SOURCE_RECTANGLE) {
        Some(Rectangle {
            position: [twips(reader)?, twips(reader)?],
            size: [twips(reader)?, twips(reader)?],
        })
    } else {
        None
    };
    let color = if flags.contains(MoveFlags::COLOR) {
        let mut bytes = [0; 4];
        reader.read_exact(&mut bytes)?;
        Some(bytes.map(|b| f64::from(b) / 255.))
    } else {
        None
    };
    let animation_frame_override = if flags.contains(MoveFlags::ANIMATION_FRAME_OVERRIDE) {
        Some(reader.read_i16::<LE>()?.into())
    } else {
        None
    };
    Ok(MoveObject {
        object_index,
        transform,
        color,
        source_rectangle,
        animation_frame_override,
    })
}
