//! Shared wire constants. Each packed record reserves a different index width.
use bitflags::bitflags;

pub(crate) const TWIPS: f64 = 20.0;
pub(crate) const ANGLE: f64 = 1000.0;
pub(crate) const FIXED: f64 = 65536.0;
pub(crate) const IMAGE_MATRIX: f64 = FIXED * TWIPS;
pub(crate) const EXTENDED: u8 = 0xff;
pub(crate) const OBJECT_INDEX_MASK: u16 = 0x07ff;
pub(crate) const MOVE_INDEX_MASK: u16 = 0x03ff;

bitflags! {
    pub(crate) struct FrameFlags: u8 {
        const REMOVALS = 1;
        const ADDITIONS = 2;
        const MOVES = 4;
        const LABEL = 8;
        const STOP = 16;
        const COMMANDS = 32;
    }
}
bitflags! {
    pub(crate) struct AddFlags: u16 {
        const SPRITE = 0x8000;
        const ADDITIVE = 0x4000;
        const PRELOAD_FRAMES = 0x2000;
        const INSTANCE_NAME = 0x1000;
        const TIME_SCALE = 0x0800;
    }
}
bitflags! {
    pub(crate) struct MoveFlags: u16 {
        const SOURCE_RECTANGLE = 0x8000;
        const ROTATION = 0x4000;
        const COLOR = 0x2000;
        const MATRIX = 0x1000;
        const LONG_COORDS = 0x0800;
        const ANIMATION_FRAME_OVERRIDE = 0x0400;
    }
}
