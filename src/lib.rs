//! Read, write and validate PopCap Animation (PAM) files in pure Rust.

mod decoder;
mod encoder;
mod error;
mod image_reference;
mod labels;
mod named;
mod transform;
mod types;
mod validation;
mod wire;
mod work_area;

pub use decoder::{decode_pam, decode_pam_bytes};
pub use encoder::encode_pam;
pub use error::{Error, Result};
pub use image_reference::{ImageReference, parse_image_reference};
pub use labels::FrameLabel;
pub use transform::Transform;
pub use types::*;
pub use validation::ClientTarget;
pub use work_area::WorkArea;
