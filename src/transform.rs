use std::fmt;

use serde::{Deserialize, Deserializer, Serialize, Serializer, de};

/// A wire transform in drawing order. Rotation(0, x, y) and Translation(x, y)
/// intentionally remain different records in the binary and in text formats.
#[derive(Debug, Copy, Clone, PartialEq)]
pub enum Transform {
    Translation([f64; 2]),
    Rotation([f64; 3]),
    Matrix([f64; 6]),
}

impl Transform {
    pub const IDENTITY: Self = Self::Matrix([1., 0., 0., 1., 0., 0.]);
    pub fn as_slice(&self) -> &[f64] {
        match self {
            Self::Translation(v) => v,
            Self::Rotation(v) => v,
            Self::Matrix(v) => v,
        }
    }

    /// The v2 sign convention applies only to angle-based frame moves.
    pub fn move_matrix(self, version: i32) -> [f64; 6] {
        match (version, self) {
            (2, Self::Rotation([angle, x, y])) => Self::Rotation([-angle, x, y]).matrix(),
            _ => self.matrix(),
        }
    }

    /// Convert to the affine matrix used for image transforms.
    pub fn matrix(self) -> [f64; 6] {
        match self {
            Self::Translation([x, y]) => [1., 0., 0., 1., x, y],
            Self::Rotation([angle, x, y]) => {
                let (sin, cos) = angle.sin_cos();
                [cos, sin, -sin, cos, x, y]
            }
            Self::Matrix(m) => m,
        }
    }
}

impl From<[f64; 2]> for Transform {
    fn from(v: [f64; 2]) -> Self {
        Self::Translation(v)
    }
}

impl From<[f64; 3]> for Transform {
    fn from(v: [f64; 3]) -> Self {
        Self::Rotation(v)
    }
}

impl From<[f64; 6]> for Transform {
    fn from(v: [f64; 6]) -> Self {
        Self::Matrix(v)
    }
}

impl Serialize for Transform {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.as_slice().serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for Transform {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Values;
        impl<'de> de::Visitor<'de> for Values {
            type Value = Transform;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a transform with 2, 3 or 6 finite numbers")
            }
            fn visit_seq<A: de::SeqAccess<'de>>(self, mut seq: A) -> Result<Transform, A::Error> {
                let mut values = [0.0; 6];
                let mut len = 0;
                while let Some(value) = seq.next_element::<f64>()? {
                    if !value.is_finite() {
                        return Err(de::Error::custom("transform contains a non-finite number"));
                    }
                    if len == values.len() {
                        return Err(de::Error::invalid_length(len + 1, &self));
                    }
                    values[len] = value;
                    len += 1;
                }
                match len {
                    2 => Ok(Transform::Translation([values[0], values[1]])),
                    3 => Ok(Transform::Rotation([values[0], values[1], values[2]])),
                    6 => Ok(Transform::Matrix(values)),
                    _ => Err(de::Error::invalid_length(len, &self)),
                }
            }
        }
        deserializer.deserialize_seq(Values)
    }
}
