//! Conversions of [`GridRotation`].

use ghx_grid::rotation::{GridRotation, Rotation};

/// Converts a rotation back to the type of a coordinate system. Returns `None` if this system does
/// not have the rotation.
pub(super) fn from_grid_rotation<R: Rotation>(rotation: GridRotation) -> Option<R> {
    R::ALL
        .iter()
        .copied()
        .find(|&candidate| candidate.into() == rotation)
}

/// Returns the angle in degrees.
pub(super) fn degrees(rotation: GridRotation) -> f32 {
    rotation.rad().to_degrees().round()
}
