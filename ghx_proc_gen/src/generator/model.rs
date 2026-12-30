//! Models, which are the building blocks of a generation.

use std::borrow::Cow;
use std::collections::HashSet;
use std::fmt;
use std::slice::{Iter, IterMut};

#[cfg(feature = "bevy")]
use bevy::ecs::component::Component;
#[cfg(feature = "reflect")]
use bevy::ecs::reflect::ReflectComponent;
#[cfg(feature = "reflect")]
use bevy::reflect::Reflect;
use ghx_grid::cartesian::coordinates::Cartesian3D;
use ghx_grid::cartesian::direction::CartesianDirection;
use ghx_grid::cartesian::rotation::CartesianRotation;
use ghx_grid::coordinate_system::CoordinateSystem;
use ghx_grid::direction::GridDirection;
use ghx_grid::rotation::{GridRotation, Rotation};
#[cfg(feature = "debug-traces")]
use tracing::warn;

use super::rotation;
use super::socket::Socket;

/// The index of a model in its [`ModelCollection`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "reflect", derive(Reflect))]
pub struct ModelIndex(usize);

impl ModelIndex {
    /// Creates an index. The first model has the index 0.
    #[inline]
    #[must_use]
    pub const fn new(index: usize) -> Self {
        Self(index)
    }

    /// Returns the index as a number.
    #[inline]
    #[must_use]
    pub const fn get(self) -> usize {
        self.0
    }
}

impl fmt::Display for ModelIndex {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// The index of a model with one of its rotations, in the [`Rules`](super::rules::Rules).
///
/// [`Rules::variant_index`](super::rules::Rules::variant_index) returns the one of a model.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "reflect", derive(Reflect))]
pub struct ModelVariantIndex(usize);

impl ModelVariantIndex {
    /// Creates an index. The first variant has the index 0.
    #[inline]
    #[must_use]
    pub const fn new(index: usize) -> Self {
        Self(index)
    }

    /// Returns the index as a number.
    #[inline]
    #[must_use]
    pub const fn get(self) -> usize {
        self.0
    }
}

impl fmt::Display for ModelVariantIndex {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// The weight of a model, by default.
pub const DEFAULT_MODEL_WEIGHT: f32 = 1.0;

/// The largest weight of a model. The sum of the weights of many models must stay finite.
pub const MAX_MODEL_WEIGHT: f32 = 1e30;

/// The sockets, the weight and the allowed rotations of a [`Model`].
///
/// Use a template to create several models that are almost the same.
#[derive(Clone, Debug)]
pub struct ModelTemplate<C: CoordinateSystem> {
    /// The sockets on the side of each direction.
    sockets: Vec<Vec<Socket>>,
    weight: f32,
    allowed_rotations: HashSet<C::Rotation>,
}

impl ModelTemplate<Cartesian3D> {
    /// Returns this template with its sockets turned by `rotation` around `axis`.
    #[must_use]
    pub fn rotated_around(&self, axis: CartesianDirection, rotation: CartesianRotation) -> Self {
        Self {
            sockets: self.rotated_sockets(rotation, axis),
            ..self.clone()
        }
    }
}

impl<C: CoordinateSystem> ModelTemplate<C> {
    pub(super) fn new(sockets: Vec<Vec<Socket>>) -> Self {
        Self {
            sockets,
            weight: DEFAULT_MODEL_WEIGHT,
            allowed_rotations: HashSet::from([C::Rotation::default()]),
        }
    }

    /// Returns this template with its sockets turned by `rotation` around the
    /// [default rotation axis](CoordinateSystem::up).
    #[must_use]
    pub fn rotated(&self, rotation: C::Rotation) -> Self {
        Self {
            sockets: self.rotated_sockets(rotation, C::default().up()),
            ..self.clone()
        }
    }

    /// Only allows this rotation. By default, a model does not turn.
    ///
    /// Rotations are counter-clockwise around the rotation axis of the rules. If a model turns, the
    /// sockets on the rotation axis turn too, and need
    /// [connections of their own](super::socket::SocketCollection::add_rotated_connection).
    #[must_use]
    pub fn with_rotation(self, rotation: C::Rotation) -> Self {
        self.with_rotations([rotation])
    }

    /// Also allows this rotation. See [`with_rotation`](Self::with_rotation).
    #[must_use]
    pub fn with_additional_rotation(self, rotation: C::Rotation) -> Self {
        self.with_additional_rotations([rotation])
    }

    /// Only allows these rotations. See [`with_rotation`](Self::with_rotation).
    #[must_use]
    pub fn with_rotations(mut self, rotations: impl IntoIterator<Item = C::Rotation>) -> Self {
        self.allowed_rotations = rotations.into_iter().collect();
        self
    }

    /// Also allows these rotations. See [`with_rotation`](Self::with_rotation).
    #[must_use]
    pub fn with_additional_rotations(
        mut self,
        rotations: impl IntoIterator<Item = C::Rotation>,
    ) -> Self {
        self.allowed_rotations.extend(rotations);
        self
    }

    /// Allows every rotation. See [`with_rotation`](Self::with_rotation).
    #[must_use]
    pub fn with_all_rotations(self) -> Self {
        self.with_rotations(C::Rotation::ALL.iter().copied())
    }

    /// Sets the weight. By default, it is [`DEFAULT_MODEL_WEIGHT`].
    ///
    /// A model with a larger weight is chosen more often. Each rotation of the model has this
    /// weight.
    ///
    /// The weight is at least [`f32::MIN_POSITIVE`] and at most [`MAX_MODEL_WEIGHT`]. A value
    /// outside these limits is replaced by the nearest one, and `NaN` by `f32::MIN_POSITIVE`.
    #[must_use]
    pub fn with_weight(mut self, weight: f32) -> Self {
        self.weight = valid_weight(weight);
        self
    }

    /// Returns the sockets of each side, after a rotation around `axis`.
    fn rotated_sockets(&self, rotation: C::Rotation, axis: C::Direction) -> Vec<Vec<Socket>> {
        let mut rotated_sockets = self.sockets.clone();

        // The sockets on the axis stay on their side, but they are turned. In 2D, there are none.
        for direction in [axis, axis.opposite()] {
            if let Some(sockets) = rotated_sockets.get_mut(direction.index().get()) {
                for socket in sockets {
                    *socket = socket.rotated(rotation);
                }
            }
        }

        // The other sockets move to another side.
        let basis = axis.rotation_basis();
        let sources = basis
            .iter()
            .cycle()
            .skip(basis.len().saturating_sub(rotation.index().get()));
        for (&source, &target) in sources.zip(basis) {
            let source = self.sockets.get(source.index().get());
            let target = rotated_sockets.get_mut(target.index().get());
            if let (Some(source), Some(target)) = (source, target) {
                target.clone_from(source);
            }
        }
        rotated_sockets
    }
}

fn valid_weight(weight: f32) -> f32 {
    let valid_weight = if weight.is_nan() {
        f32::MIN_POSITIVE
    } else {
        weight.clamp(f32::MIN_POSITIVE, MAX_MODEL_WEIGHT)
    };
    #[cfg(feature = "debug-traces")]
    if valid_weight != weight {
        warn!("A model has an invalid weight {weight}, which is replaced by {valid_weight}");
    }
    valid_weight
}

/// The models of a generation. Give them to a [`RulesBuilder`](super::rules::RulesBuilder).
#[derive(Clone, Debug)]
pub struct ModelCollection<C: CoordinateSystem> {
    models: Vec<Model<C>>,
}

impl<C: CoordinateSystem> ModelCollection<C> {
    /// Creates an empty collection.
    #[must_use]
    pub fn new() -> Self {
        Self { models: Vec::new() }
    }

    /// Adds a model, and returns it.
    ///
    /// `template` can be the sockets of the model, a [`ModelTemplate`] or another [`Model`].
    pub fn create(&mut self, template: impl Into<ModelTemplate<C>>) -> &mut Model<C> {
        let model = Model {
            index: ModelIndex(self.models.len()),
            template: template.into(),
            #[cfg(feature = "models-names")]
            name: None,
        };
        self.models.push_mut(model)
    }

    /// Returns the number of models.
    #[must_use]
    pub fn models_count(&self) -> usize {
        self.models.len()
    }

    /// Returns the models.
    pub fn models(&self) -> Iter<'_, Model<C>> {
        self.models.iter()
    }

    /// Returns the models, so that they can change.
    pub fn models_mut(&mut self) -> IterMut<'_, Model<C>> {
        self.models.iter_mut()
    }

    /// Returns the last model, if there is one.
    #[must_use]
    pub fn last(&self) -> Option<&Model<C>> {
        self.models.last()
    }

    /// Returns the last model, if there is one, so that it can change.
    #[must_use]
    pub fn last_mut(&mut self) -> Option<&mut Model<C>> {
        self.models.last_mut()
    }

    /// Returns each model with each of its allowed rotations. The rotations of a model are next to
    /// each other.
    pub(super) fn create_variations(&self, rotation_axis: C::Direction) -> Vec<ModelVariation<C>> {
        let mut variations = Vec::new();
        for model in &self.models {
            for rotation in model.allowed_rotations() {
                variations.push(ModelVariation {
                    sockets: model.template.rotated_sockets(rotation, rotation_axis),
                    weight: model.template.weight,
                    model_index: model.index,
                    rotation,
                    #[cfg(feature = "models-names")]
                    name: model.name.clone(),
                });
            }
        }
        variations
    }
}

impl<C: CoordinateSystem> Default for ModelCollection<C> {
    fn default() -> Self {
        Self::new()
    }
}

/// A building block that the generator can place on a cell.
///
/// Create it with [`ModelCollection::create`].
#[derive(Clone, Debug)]
pub struct Model<C: CoordinateSystem> {
    index: ModelIndex,
    template: ModelTemplate<C>,
    #[cfg(feature = "models-names")]
    name: Option<Cow<'static, str>>,
}

impl<C: CoordinateSystem> Model<C> {
    /// Returns the index of the model in its collection.
    #[must_use]
    pub fn index(&self) -> ModelIndex {
        self.index
    }

    /// Only allows this rotation. See [`ModelTemplate::with_rotation`].
    pub fn with_rotation(&mut self, rotation: C::Rotation) -> &mut Self {
        self.with_rotations([rotation])
    }

    /// Also allows this rotation. See [`ModelTemplate::with_rotation`].
    pub fn with_additional_rotation(&mut self, rotation: C::Rotation) -> &mut Self {
        self.with_additional_rotations([rotation])
    }

    /// Only allows these rotations. See [`ModelTemplate::with_rotation`].
    pub fn with_rotations(
        &mut self,
        rotations: impl IntoIterator<Item = C::Rotation>,
    ) -> &mut Self {
        self.template.allowed_rotations = rotations.into_iter().collect();
        self
    }

    /// Also allows these rotations. See [`ModelTemplate::with_rotation`].
    pub fn with_additional_rotations(
        &mut self,
        rotations: impl IntoIterator<Item = C::Rotation>,
    ) -> &mut Self {
        self.template.allowed_rotations.extend(rotations);
        self
    }

    /// Allows every rotation. See [`ModelTemplate::with_rotation`].
    pub fn with_all_rotations(&mut self) -> &mut Self {
        self.with_rotations(C::Rotation::ALL.iter().copied())
    }

    /// Sets the weight. See [`ModelTemplate::with_weight`].
    pub fn with_weight(&mut self, weight: f32) -> &mut Self {
        self.template.weight = valid_weight(weight);
        self
    }

    /// Sets the name. Does nothing if the feature `models-names` is off.
    #[cfg_attr(
        not(feature = "models-names"),
        expect(unused_variables, reason = "a model only has a name with this feature")
    )]
    pub fn with_name(&mut self, name: impl Into<Cow<'static, str>>) -> &mut Self {
        #[cfg(feature = "models-names")]
        {
            self.name = Some(name.into());
        }
        self
    }

    /// Returns this model with its first allowed rotation.
    #[must_use]
    pub fn instance(&self) -> ModelInstance {
        ModelInstance {
            model_index: self.index,
            rotation: self.first_rotation().into(),
        }
    }

    pub(super) fn first_rotation(&self) -> C::Rotation {
        self.allowed_rotations().next().unwrap_or_default()
    }

    /// Returns the allowed rotations, always in the same order.
    fn allowed_rotations(&self) -> impl Iterator<Item = C::Rotation> + '_ {
        let allowed_rotations = &self.template.allowed_rotations;
        C::Rotation::ALL
            .iter()
            .copied()
            .filter(|rotation| allowed_rotations.contains(rotation))
    }
}

impl<C: CoordinateSystem> From<Model<C>> for ModelTemplate<C> {
    fn from(model: Model<C>) -> Self {
        model.template
    }
}

/// A model with one of its allowed rotations.
pub(super) struct ModelVariation<C: CoordinateSystem> {
    /// The sockets on the side of each direction, after the rotation.
    sockets: Vec<Vec<Socket>>,
    pub(super) weight: f32,
    pub(super) model_index: ModelIndex,
    pub(super) rotation: C::Rotation,
    #[cfg(feature = "models-names")]
    pub(super) name: Option<Cow<'static, str>>,
}

impl<C: CoordinateSystem> ModelVariation<C> {
    pub(super) fn instance(&self) -> ModelInstance {
        ModelInstance {
            model_index: self.model_index,
            rotation: self.rotation.into(),
        }
    }

    /// Returns the sockets on the side of this direction.
    pub(super) fn sockets(&self, direction: impl GridDirection) -> &[Socket] {
        self.sockets
            .get(direction.index().get())
            .map_or(&[], Vec::as_slice)
    }
}

/// A model with a rotation, which is what the generator places on a cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "bevy", derive(Component))]
#[cfg_attr(feature = "reflect", derive(Reflect), reflect(Component))]
pub struct ModelInstance {
    /// The index of the model.
    pub model_index: ModelIndex,
    /// The rotation of the model.
    pub rotation: GridRotation,
}

impl fmt::Display for ModelInstance {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let degrees = rotation::degrees(self.rotation);
        write!(f, "id: {}, rot: {degrees}", self.model_index)
    }
}
