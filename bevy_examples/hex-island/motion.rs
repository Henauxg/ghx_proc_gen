//! What moves in the scene: the sea, the boats, the sails of the mills and the clouds. The sea and
//! the boats start once their tile is at its place.

use std::f32::consts::TAU;

use bevy::prelude::*;

use bevy_examples::anim::SpawnAnimation;

/// The height of the waves, above and below the rest height.
const WAVE_HEIGHT: f32 = 0.05;
const WAVE_PERIOD_SEC: f32 = 4.;
/// The direction of the waves. A longer vector makes shorter waves.
const WAVE_VECTOR: Vec2 = Vec2::new(0.55, 0.3);
/// How long it takes a new tile to follow the waves.
const WAVE_START_SEC: f32 = 2.;

const BOAT_ANGLE: f32 = 0.13;
const MOORED_BOAT_ANGLE: f32 = 0.09;
/// The middle of the boat in `jetty_boat.glb`, at the height of the water.
const MOORED_BOAT_PLACE: Vec3 = Vec3::new(-0.1, 0.1, 0.26);
const ROCKING_PERIOD_SEC: f32 = 2.7;

const SPINNING_SPEED: f32 = 1.1;

/// How much of its way a cloud needs to reach its full size, and to shrink at the end.
const CLOUD_GROWTH_PART: f32 = 0.12;

/// Follows the waves: goes up and down with them, and leans from side to side.
#[derive(Component)]
pub struct Floating {
    height: f32,
    angle: f32,
    /// The point that does not move when it leans, from the centre of the tile.
    pivot: Vec3,
    /// The place and the rotation in a flat sea. They are known once the tile is at its place.
    rest: Option<Transform>,
    age_sec: f32,
}

impl Floating {
    const fn new(height: f32, angle: f32, pivot: Vec3) -> Self {
        Self {
            height,
            angle,
            pivot,
            rest: None,
            age_sec: 0.,
        }
    }

    pub const fn sea() -> Self {
        Self::new(WAVE_HEIGHT, 0., Vec3::ZERO)
    }

    /// A boat in a tile of deep sea.
    pub const fn boat() -> Self {
        Self::new(WAVE_HEIGHT, BOAT_ANGLE, Vec3::ZERO)
    }

    /// A boat beside a jetty. The water around it stays at the same height.
    pub const fn moored_boat() -> Self {
        Self::new(0., MOORED_BOAT_ANGLE, MOORED_BOAT_PLACE)
    }

    fn apply(&mut self, transform: &mut Transform, time: &Time) {
        self.age_sec += time.delta_secs();
        let strength = (self.age_sec / WAVE_START_SEC).min(1.);
        let rest = *self.rest.get_or_insert(*transform);

        let phase = wave_phase(time, rest.translation, ROCKING_PERIOD_SEC);
        let angle = self.angle * strength;
        // The bow goes up and down less than the sides.
        let lean = Quat::from_rotation_x(angle * phase.sin());
        let pitch = Quat::from_rotation_z(angle / 2. * phase.cos());
        transform.rotation = rest.rotation * lean * pitch;

        let phase = wave_phase(time, rest.translation, WAVE_PERIOD_SEC);
        let pivot_offset = rest.rotation * self.pivot - transform.rotation * self.pivot;
        let height = self.height * strength * phase.sin();
        transform.translation = rest.translation + pivot_offset + Vec3::Y * height;
    }
}

/// Turns around its X axis.
#[derive(Component)]
pub struct Spinning;

/// Goes along the X axis, from `-reach` to `reach`, then starts again.
#[derive(Component)]
pub struct Drifting {
    pub speed: f32,
    pub reach: f32,
    pub full_scale: f32,
}

pub struct MotionPlugin;

impl Plugin for MotionPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, (float, spin, drift));
    }
}

/// The angle of the wave at a place, in radians. All that is at one place moves together.
fn wave_phase(time: &Time, translation: Vec3, period_sec: f32) -> f32 {
    let time_part = TAU * (time.elapsed_secs() / period_sec).fract();
    time_part - WAVE_VECTOR.dot(translation.xz())
}

fn float(
    time: Res<Time>,
    mut floating: Query<(&mut Transform, &mut Floating), Without<SpawnAnimation>>,
) {
    for (mut transform, mut floating) in &mut floating {
        floating.apply(&mut transform, &time);
    }
}

fn spin(time: Res<Time>, mut spinning: Query<&mut Transform, With<Spinning>>) {
    for mut transform in &mut spinning {
        transform.rotate_local_x(SPINNING_SPEED * time.delta_secs());
    }
}

fn drift(time: Res<Time>, mut drifting: Query<(&mut Transform, &Drifting)>) {
    for (mut transform, drifting) in &mut drifting {
        let way = 2. * drifting.reach;
        let travelled =
            transform.translation.x + drifting.reach + drifting.speed * time.delta_secs();
        let travelled = travelled.rem_euclid(way);
        transform.translation.x = travelled - drifting.reach;
        let distance_to_end = travelled.min(way - travelled);
        let size = (distance_to_end / (CLOUD_GROWTH_PART * way)).min(1.);
        transform.scale = Vec3::splat(drifting.full_scale * size);
    }
}
