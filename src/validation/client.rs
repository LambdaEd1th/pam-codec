use super::require;
use crate::{
    AddObject, MoveObject, PamInfo, Result, SpriteDef,
    wire::{EXTENDED, FIXED},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClientTarget {
    International,
    China,
    /// The incremental seed preview path has additional restrictions.
    ChinaSeedPreview,
}

impl PamInfo {
    /// Check both the binary format and the selected reader's limits.
    pub fn validate_for(&self, target: ClientTarget) -> Result<()> {
        self.validate()?;
        target.check_limits(self)
    }
}

impl ClientTarget {
    /// Check only additional client restrictions on a previously validated
    /// document. Use PamInfo::validate_for for unvalidated input.
    pub fn check_limits(self, pam: &PamInfo) -> Result<()> {
        for (i, sprite) in pam.sprites.iter().enumerate() {
            self.sprite(sprite, pam.version)
                .map_err(|e| e.at(format!("sprites[{i}]")))?;
        }
        if let Some(main) = &pam.main_sprite {
            self.sprite(main, pam.version)
                .map_err(|e| e.at("main_sprite"))?;
        }
        Ok(())
    }

    fn sprite(self, sprite: &SpriteDef, version: i32) -> Result<()> {
        if self != Self::International {
            require(
                (1..=10_000).contains(&sprite.frames.len()),
                "frames",
                "Chinese clients require 1 through 10000 frames",
            )?;
        }
        if self == Self::ChinaSeedPreview {
            require(
                sprite.work_area.is_none_or(|area| area.start == 0),
                "work_area.start",
                "seed preview requires zero",
            )?;
        }
        for (i, frame) in sprite.frames.iter().enumerate() {
            for (j, addition) in frame.additions.iter().enumerate() {
                self.addition(addition, version).map_err(|e| {
                    e.at(format!(
                        "frames[{i}].additions[{j}] (object {})",
                        addition.object_index
                    ))
                })?;
            }
            for (j, movement) in frame.moves.iter().enumerate() {
                self.movement(movement).map_err(|e| {
                    e.at(format!(
                        "frames[{i}].moves[{j}] (object {})",
                        movement.object_index
                    ))
                })?;
            }
        }
        Ok(())
    }

    fn addition(self, addition: &AddObject, version: i32) -> Result<()> {
        require(
            version >= 6 || addition.resource_index != EXTENDED.into(),
            "resource_index",
            "current clients interpret 255 as an extended index even before v6",
        )?;
        if self == Self::ChinaSeedPreview {
            require(
                addition.preload_frames == 0,
                "preload_frames",
                "seed preview requires zero",
            )?;
            require(
                (addition.time_scale * FIXED).round() == FIXED,
                "time_scale",
                "seed preview requires 1.0",
            )?;
        }
        Ok(())
    }

    fn movement(self, movement: &MoveObject) -> Result<()> {
        require(
            movement.source_rectangle.is_none(),
            "source_rectangle",
            "unsupported by current PvZ2 clients",
        )?;
        if self == Self::ChinaSeedPreview {
            require(
                movement.animation_frame_override.unwrap_or(0) == 0,
                "animation_frame_override",
                "seed preview requires zero",
            )?;
        }
        Ok(())
    }
}
