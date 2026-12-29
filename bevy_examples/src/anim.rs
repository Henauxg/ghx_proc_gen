use bevy::ecs::component::Component;
use bevy::ecs::entity::Entity;
use bevy::ecs::resource::Resource;
use bevy::ecs::system::{Commands, Query, Res};
use bevy::math::Vec3;
use bevy::time::Time;
use bevy::transform::components::Transform;

/// How the assets of a new cell appear.
#[derive(Clone, Copy, Debug)]
pub enum SpawnStyle {
    /// They grow at their place.
    Grow,
    /// They fall to their place from `height` above it.
    Fall { height: f32 },
}

/// Used for the examples
#[derive(Component, Clone, Debug)]
pub struct SpawnAnimation {
    pub style: SpawnStyle,
    pub duration_sec: f32,
    pub progress: f32,
    /// Goes from 0 at the start of the animation to 1 at its end.
    pub easing: fn(f32) -> f32,
    pub final_scale: Vec3,
    /// The place where the assets are at the end. It is known once the animation starts.
    pub final_translation: Option<Vec3>,
}

/// The duration of the animation of new cells, except while painting.
#[derive(Resource, Clone, Copy, Debug)]
pub struct SpawnAnimationDuration(pub f32);

impl SpawnAnimation {
    pub fn new(
        style: SpawnStyle,
        duration_sec: f32,
        final_scale: Vec3,
        easing: fn(f32) -> f32,
    ) -> Self {
        Self {
            style,
            duration_sec,
            final_scale,
            easing,
            progress: 0.,
            final_translation: None,
        }
    }

    pub fn advance(&mut self, delta_sec: f32) {
        self.progress += delta_sec;
    }

    pub fn ended(&self) -> bool {
        self.progress >= self.duration_sec
    }

    pub fn progress_factor(&self) -> f32 {
        self.progress / self.duration_sec
    }

    /// Moves or scales an asset. The rotation does not change.
    fn apply(&mut self, transform: &mut Transform) {
        /// How much of a fall it takes to reach the final scale.
        const GROWTH_PART: f32 = 0.2;

        let final_translation = *self.final_translation.get_or_insert(transform.translation);
        let progress = self.progress_factor().min(1.);
        let eased = (self.easing)(progress);
        match self.style {
            SpawnStyle::Grow => transform.scale = self.final_scale * eased,
            SpawnStyle::Fall { height } => {
                transform.scale = self.final_scale * (progress / GROWTH_PART).min(1.);
                transform.translation = final_translation + Vec3::Y * height * (1. - eased);
            }
        }
    }
}

pub fn animate_spawn(
    mut commands: Commands,
    time: Res<Time>,
    mut spawning_cells: Query<(Entity, &mut Transform, &mut SpawnAnimation)>,
) {
    for (entity, mut transform, mut animation) in spawning_cells.iter_mut() {
        animation.advance(time.delta_secs());
        animation.apply(&mut transform);
        if animation.ended() {
            commands.entity(entity).remove::<SpawnAnimation>();
        }
    }
}

pub fn ease_in_cubic(x: f32) -> f32 {
    x * x * x
}

pub fn ease_in_out_cubic(x: f32) -> f32 {
    if x < 0.5 {
        4. * x * x * x
    } else {
        1. - (-2. * x + 2.).powi(3) / 2.
    }
}

/// Falls faster and faster, sinks a bit too deep, then settles.
pub fn ease_fall_and_settle(x: f32) -> f32 {
    use std::f32::consts::TAU;

    const LANDING: f32 = 0.55;
    const DEPTH: f32 = 0.05;

    if x < LANDING {
        (x / LANDING).powi(2)
    } else {
        let settling = (x - LANDING) / (1. - LANDING);
        1. + DEPTH * (TAU * settling).sin() * (1. - settling).powi(2)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLACE: Vec3 = Vec3::new(1., 2., 3.);
    const SCALE: Vec3 = Vec3::new(0.5, 1., 2.);

    fn animate(style: SpawnStyle, step_sec: f32) -> Transform {
        let mut animation = SpawnAnimation::new(style, 1., SCALE, ease_fall_and_settle);
        let mut transform = Transform::from_translation(PLACE).with_scale(Vec3::ZERO);
        while !animation.ended() {
            animation.advance(step_sec);
            animation.apply(&mut transform);
        }
        transform
    }

    #[test]
    fn an_asset_ends_at_its_place_with_its_final_scale() {
        for style in [SpawnStyle::Grow, SpawnStyle::Fall { height: 7. }] {
            for step_sec in [0.07, 0.3, 5.] {
                let transform = animate(style, step_sec);
                assert_eq!(transform.translation, PLACE, "{style:?}, {step_sec}");
                assert_eq!(transform.scale, SCALE, "{style:?}, {step_sec}");
            }
        }
    }

    #[test]
    fn a_fall_starts_at_its_height() {
        let style = SpawnStyle::Fall { height: 7. };
        let mut animation = SpawnAnimation::new(style, 1., SCALE, ease_fall_and_settle);
        let mut transform = Transform::from_translation(PLACE);
        animation.apply(&mut transform);
        assert_eq!(transform.translation, PLACE + Vec3::Y * 7.);
    }

    #[test]
    fn the_easing_of_a_fall_sinks_a_bit_too_deep_then_settles() {
        let eased = [0., 0.55, 0.65, 1.].map(ease_fall_and_settle);
        let [start, landing, sinking, end] = eased;
        assert_eq!(start, 0.);
        assert!((landing - 1.).abs() < 1e-5);
        assert!(sinking > 1.01 && sinking < 1.05);
        assert!((end - 1.).abs() < 1e-5);
    }
}
