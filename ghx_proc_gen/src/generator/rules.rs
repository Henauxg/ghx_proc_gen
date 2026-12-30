//! Rules, which say which models can touch each other.

#[cfg(feature = "models-names")]
use std::borrow::Cow;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::fmt;
use std::marker::PhantomData;

#[cfg(feature = "bevy")]
use bevy::ecs::component::Component;
#[cfg(feature = "reflect")]
use bevy::ecs::reflect::ReflectComponent;
#[cfg(feature = "reflect")]
use bevy::reflect::Reflect;
use ghx_grid::cartesian::coordinates::{Cartesian2D, Cartesian3D};
use ghx_grid::cartesian::direction::CartesianDirection;
use ghx_grid::coordinate_system::CoordinateSystem;
use ghx_grid::direction::DirectionIndex;
use ghx_grid::hex::coordinates::{Hex2D, Hex3D};
use ghx_grid::rotation::{GridRotation, Rotation};
use ndarray::{Array, Ix2};
#[cfg(feature = "debug-traces")]
use tracing::trace;

use super::model::{
    Model, ModelCollection, ModelIndex, ModelInstance, ModelVariantIndex, ModelVariation,
};
use super::rotation;
use super::socket::{Connections, Socket, SocketCollection};
use crate::{CellSetError, RulesBuilderError};

/// The name that a [`ModelInfo`] has if the model has none.
#[cfg(feature = "models-names")]
const NO_NAME: &str = "None";

/// Creates [`Rules`] from models and the connections between their sockets.
#[derive(Clone, Debug)]
pub struct RulesBuilder<C: CoordinateSystem> {
    models: ModelCollection<C>,
    sockets: SocketCollection,
    rotation_axis: C::Direction,
    coord_system: C,
}

impl RulesBuilder<Cartesian2D> {
    /// Creates a builder of rules for a 2D square grid.
    ///
    /// ```
    /// use ghx_proc_gen::generator::model::ModelCollection;
    /// use ghx_proc_gen::generator::rules::RulesBuilder;
    /// use ghx_proc_gen::generator::socket::{SocketCollection, SocketsCartesian2D};
    ///
    /// // A chessboard: white only touches black.
    /// let mut sockets = SocketCollection::new();
    /// let (white, black) = (sockets.create(), sockets.create());
    /// sockets.add_connection(white, [black]);
    ///
    /// let mut models = ModelCollection::new();
    /// models.create(SocketsCartesian2D::Mono(white));
    /// models.create(SocketsCartesian2D::Mono(black));
    ///
    /// let rules = RulesBuilder::new_cartesian_2d(models, sockets).build()?;
    /// assert_eq!(rules.models_count(), 2);
    /// # Ok::<(), ghx_proc_gen::RulesBuilderError>(())
    /// ```
    #[must_use]
    pub fn new_cartesian_2d(
        models: ModelCollection<Cartesian2D>,
        sockets: SocketCollection,
    ) -> Self {
        Self::new(models, sockets, Cartesian2D)
    }
}

impl RulesBuilder<Cartesian3D> {
    /// Creates a builder of rules for a 3D square grid. The models turn around the Y axis.
    ///
    /// ```
    /// use ghx_proc_gen::generator::model::ModelCollection;
    /// use ghx_proc_gen::generator::rules::RulesBuilder;
    /// use ghx_proc_gen::generator::socket::{SocketCollection, SocketsCartesian3D};
    ///
    /// // An empty room with pillars of any height.
    /// let mut sockets = SocketCollection::new();
    /// let void = sockets.create();
    /// let (base_top, core_bottom) = (sockets.create(), sockets.create());
    /// let (core_top, cap_bottom) = (sockets.create(), sockets.create());
    /// sockets.add_connections([
    ///     (void, vec![void]),
    ///     (base_top, vec![core_bottom]),
    ///     (core_top, vec![core_bottom, cap_bottom]),
    /// ]);
    ///
    /// let part_of_pillar = |y_pos, y_neg| SocketsCartesian3D::Simple {
    ///     x_pos: void,
    ///     x_neg: void,
    ///     z_pos: void,
    ///     z_neg: void,
    ///     y_pos,
    ///     y_neg,
    /// };
    /// let mut models = ModelCollection::new();
    /// models.create(SocketsCartesian3D::Mono(void));
    /// models.create(part_of_pillar(base_top, void));
    /// models.create(part_of_pillar(core_top, core_bottom));
    /// models.create(part_of_pillar(void, cap_bottom));
    ///
    /// let rules = RulesBuilder::new_cartesian_3d(models, sockets).build()?;
    /// assert_eq!(rules.models_count(), 4);
    /// # Ok::<(), ghx_proc_gen::RulesBuilderError>(())
    /// ```
    #[must_use]
    pub fn new_cartesian_3d(
        models: ModelCollection<Cartesian3D>,
        sockets: SocketCollection,
    ) -> Self {
        Self::new(models, sockets, Cartesian3D)
    }

    /// Sets the axis around which the models turn. By default, it is the Y axis.
    #[must_use]
    pub fn with_rotation_axis(mut self, rotation_axis: CartesianDirection) -> Self {
        self.rotation_axis = rotation_axis;
        self
    }
}

impl RulesBuilder<Hex2D> {
    /// Creates a builder of rules for a 2D hex grid.
    ///
    /// ```
    /// use ghx_proc_gen::generator::model::ModelCollection;
    /// use ghx_proc_gen::generator::rules::RulesBuilder;
    /// use ghx_proc_gen::generator::socket::{SocketCollection, SocketsHex2D};
    ///
    /// // A river that goes straight on, or fields.
    /// let mut sockets = SocketCollection::new();
    /// let (field, river) = (sockets.create(), sockets.create());
    /// sockets.add_connections([(field, [field]), (river, [river])]);
    ///
    /// let mut models = ModelCollection::new();
    /// models.create(SocketsHex2D::Mono(field));
    /// models
    ///     .create(SocketsHex2D::Simple {
    ///         side0: river,
    ///         side1: field,
    ///         side2: field,
    ///         side3: river,
    ///         side4: field,
    ///         side5: field,
    ///     })
    ///     .with_all_rotations();
    ///
    /// let rules = RulesBuilder::new_hex_2d(models, sockets).build()?;
    /// assert_eq!(rules.models_count(), 7);
    /// # Ok::<(), ghx_proc_gen::RulesBuilderError>(())
    /// ```
    #[must_use]
    pub fn new_hex_2d(models: ModelCollection<Hex2D>, sockets: SocketCollection) -> Self {
        Self::new(models, sockets, Hex2D)
    }
}

impl RulesBuilder<Hex3D> {
    /// Creates a builder of rules for a 3D hex grid. The models turn around the Y axis, which goes
    /// through the layers.
    #[must_use]
    pub fn new_hex_3d(models: ModelCollection<Hex3D>, sockets: SocketCollection) -> Self {
        Self::new(models, sockets, Hex3D)
    }
}

impl<C: CoordinateSystem> RulesBuilder<C> {
    fn new(models: ModelCollection<C>, sockets: SocketCollection, coord_system: C) -> Self {
        Self {
            models,
            sockets,
            rotation_axis: coord_system.up(),
            coord_system,
        }
    }

    /// Creates the rules.
    ///
    /// # Errors
    ///
    /// Returns an error if there are no sockets, if no model has an allowed rotation, or if a
    /// connection uses a rotation of another coordinate system.
    pub fn build(self) -> Result<Rules<C>, RulesBuilderError> {
        let variations = self.models.create_variations(self.rotation_axis);
        if variations.is_empty() || self.sockets.is_empty() {
            return Err(RulesBuilderError::NoModelsOrSockets);
        }
        let connections = self.sockets.connections::<C>()?;
        let allowed_neighbours = allowed_neighbours(&variations, &connections, &self.coord_system);
        #[cfg(feature = "debug-traces")]
        trace!("Built rules, allowed neighbours: {allowed_neighbours:?}");

        let models_count = self.models.models_count();
        let mut variants = Array::from_elem((models_count, C::Rotation::ALL.len()), None);
        for (index, variation) in variations.iter().enumerate() {
            let key = (
                variation.model_index.get(),
                variation.rotation.index().get(),
            );
            if let Some(variant) = variants.get_mut(key) {
                *variant = Some(ModelVariantIndex::new(index));
            }
        }
        Ok(Rules {
            original_models_count: models_count,
            variants,
            weights: variations
                .iter()
                .map(|variation| variation.weight)
                .collect(),
            models: variations
                .iter()
                .map(|variation| variation.instance())
                .collect(),
            #[cfg(feature = "models-names")]
            names: variations
                .into_iter()
                .map(|variation| variation.name)
                .collect(),
            allowed_neighbours,
            typestate: PhantomData,
        })
    }
}

/// Returns the models that can touch each model in each direction, at `(model, direction)`.
fn allowed_neighbours<C: CoordinateSystem>(
    variations: &[ModelVariation<C>],
    connections: &Connections,
    coord_system: &C,
) -> Array<Vec<ModelVariantIndex>, Ix2> {
    use ghx_grid::direction::GridDirection;

    // The models that have a socket on the side that faces a neighbour, at the socket and the
    // direction from this neighbour to the model. The set is sorted, because the results must not
    // depend on the order of a hash set.
    let mut models_with_socket: HashMap<(Socket, DirectionIndex), BTreeSet<ModelVariantIndex>> =
        HashMap::new();
    for (model, variation) in variations.iter().enumerate() {
        let model = ModelVariantIndex::new(model);
        for &direction in coord_system.directions() {
            for &socket in variation.sockets(direction) {
                let key = (socket, direction.opposite().index());
                models_with_socket.entry(key).or_default().insert(model);
            }
        }
    }

    let mut allowed_neighbours = Array::from_elem(
        (variations.len(), coord_system.directions_count()),
        Vec::new(),
    );
    for (model, variation) in variations.iter().enumerate() {
        for &direction in coord_system.directions() {
            let Some(allowed_models) = allowed_neighbours.get_mut((model, direction.index().get()))
            else {
                continue;
            };
            let mut unique_models = HashSet::new();
            let compatible_sockets = variation
                .sockets(direction)
                .iter()
                .flat_map(|&socket| connections.of(socket));
            for &socket in compatible_sockets {
                // A connected socket may not be on any model.
                let Some(models) = models_with_socket.get(&(socket, direction.index())) else {
                    continue;
                };
                for &model in models {
                    if unique_models.insert(model) {
                        allowed_models.push(model);
                    }
                }
            }
        }
    }
    allowed_neighbours
}

/// The weight and the name of a model.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "bevy", derive(Component, Default))]
#[cfg_attr(feature = "reflect", derive(Reflect), reflect(Component))]
#[non_exhaustive]
pub struct ModelInfo {
    /// The weight of the model.
    pub weight: f32,
    /// The name of the model, or "None".
    #[cfg(feature = "models-names")]
    pub name: Cow<'static, str>,
}

impl fmt::Display for ModelInfo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "w: {}", self.weight)?;
        #[cfg(feature = "models-names")]
        write!(f, ", {}", self.name)?;
        Ok(())
    }
}

/// The rules of a generation: the models with their rotations, and which ones can touch each other
/// in each direction.
///
/// Create them with a [`RulesBuilder`]. Several generators can
/// [share the same rules](super::builder::GeneratorBuilder::with_shared_rules).
///
/// Each allowed rotation of a model is a variant of this model, with an index of its own.
#[derive(Clone, Debug)]
#[cfg_attr(feature = "bevy", derive(Component))]
pub struct Rules<C: CoordinateSystem> {
    original_models_count: usize,
    /// The variant of each model with each rotation, at `(model, rotation)`.
    variants: Array<Option<ModelVariantIndex>, Ix2>,
    models: Vec<ModelInstance>,
    weights: Vec<f32>,
    #[cfg(feature = "models-names")]
    names: Vec<Option<Cow<'static, str>>>,
    /// The variants that can touch each variant in each direction, at `(variant, direction)`.
    allowed_neighbours: Array<Vec<ModelVariantIndex>, Ix2>,
    typestate: PhantomData<C>,
}

impl<C: CoordinateSystem> Rules<C> {
    /// Returns the number of model variants.
    #[must_use]
    pub fn models_count(&self) -> usize {
        self.models.len()
    }

    /// Returns the number of models, without their rotations.
    #[must_use]
    pub fn original_models_count(&self) -> usize {
        self.original_models_count
    }

    /// Returns the weight of a model variant, or `None` if it does not exist.
    #[must_use]
    pub fn weight(&self, variant: ModelVariantIndex) -> Option<f32> {
        self.weights.get(variant.get()).copied()
    }

    /// Returns the index of the variant of a model with this rotation, or `None` if it does not
    /// exist.
    #[must_use]
    pub fn variant_index(
        &self,
        model_index: ModelIndex,
        rotation: impl Into<GridRotation>,
    ) -> Option<ModelVariantIndex> {
        let rotation: C::Rotation = rotation::from_grid_rotation(rotation.into())?;
        self.variants
            .get((model_index.get(), rotation.index().get()))
            .copied()
            .flatten()
    }

    /// Returns the name of a model variant, or `None` if the variant does not exist or has no name.
    #[cfg(feature = "models-names")]
    #[must_use]
    pub fn name(&self, variant: ModelVariantIndex) -> Option<&str> {
        self.names.get(variant.get())?.as_deref()
    }

    fn try_variant_index(
        &self,
        model_index: ModelIndex,
        rotation: impl Into<GridRotation>,
    ) -> Result<ModelVariantIndex, CellSetError> {
        let rotation = rotation.into();
        self.variant_index(model_index, rotation)
            .ok_or(CellSetError::InvalidModelRef {
                model_index,
                rotation,
            })
    }

    pub(super) fn weights(&self) -> &[f32] {
        &self.weights
    }

    /// Returns the model and the rotation of a variant that exists.
    #[expect(
        clippy::indexing_slicing,
        reason = "the solver only uses the indexes of the variants of its rules"
    )]
    pub(super) fn instance(&self, variant: ModelVariantIndex) -> ModelInstance {
        self.models[variant.get()]
    }

    /// Returns the variants that can touch a variant that exists, in this direction.
    #[expect(
        clippy::indexing_slicing,
        reason = "the solver only uses the variants of its rules and the directions of its grid"
    )]
    pub(super) fn allowed_models(
        &self,
        variant: ModelVariantIndex,
        direction: DirectionIndex,
    ) -> &[ModelVariantIndex] {
        &self.allowed_neighbours[(variant.get(), direction.get())]
    }

    pub(super) fn model_info(&self, variant: ModelVariantIndex) -> ModelInfo {
        ModelInfo {
            weight: self.weight(variant).unwrap_or_default(),
            #[cfg(feature = "models-names")]
            name: match self.names.get(variant.get()) {
                Some(Some(name)) => name.clone(),
                Some(None) | None => NO_NAME.into(),
            },
        }
    }

    #[cfg(feature = "debug-traces")]
    pub(super) fn name_or_default(&self, variant: ModelVariantIndex) -> &str {
        self.name(variant).unwrap_or(NO_NAME)
    }
}

/// What can name a variant of a model: its index, a [`Model`] or a [`ModelInstance`].
///
/// A [`Model`] or a [`ModelIndex`] can have the rotation beside it in a tuple. A [`Model`] alone
/// stands for its first allowed rotation.
pub trait ModelVariantRef<C: CoordinateSystem> {
    /// Returns the index of the variant. An index is returned without a check.
    ///
    /// # Errors
    ///
    /// Returns an error if the rules do not have this model with this rotation.
    fn to_index(&self, rules: &Rules<C>) -> Result<ModelVariantIndex, CellSetError>;
}

impl<C: CoordinateSystem> ModelVariantRef<C> for ModelVariantIndex {
    fn to_index(&self, _rules: &Rules<C>) -> Result<ModelVariantIndex, CellSetError> {
        Ok(*self)
    }
}

impl<C: CoordinateSystem, M: ModelVariantRef<C>> ModelVariantRef<C> for &M {
    fn to_index(&self, rules: &Rules<C>) -> Result<ModelVariantIndex, CellSetError> {
        (**self).to_index(rules)
    }
}

impl<C: CoordinateSystem> ModelVariantRef<C> for Model<C> {
    fn to_index(&self, rules: &Rules<C>) -> Result<ModelVariantIndex, CellSetError> {
        rules.try_variant_index(self.index(), self.first_rotation())
    }
}

impl<C, R> ModelVariantRef<C> for (ModelIndex, R)
where
    C: CoordinateSystem,
    R: Copy + Into<GridRotation>,
{
    fn to_index(&self, rules: &Rules<C>) -> Result<ModelVariantIndex, CellSetError> {
        rules.try_variant_index(self.0, self.1)
    }
}

impl<C, R> ModelVariantRef<C> for (Model<C>, R)
where
    C: CoordinateSystem,
    R: Copy + Into<GridRotation>,
{
    fn to_index(&self, rules: &Rules<C>) -> Result<ModelVariantIndex, CellSetError> {
        rules.try_variant_index(self.0.index(), self.1)
    }
}

impl<C, R> ModelVariantRef<C> for (&Model<C>, R)
where
    C: CoordinateSystem,
    R: Copy + Into<GridRotation>,
{
    fn to_index(&self, rules: &Rules<C>) -> Result<ModelVariantIndex, CellSetError> {
        rules.try_variant_index(self.0.index(), self.1)
    }
}

impl<C: CoordinateSystem> ModelVariantRef<C> for ModelInstance {
    fn to_index(&self, rules: &Rules<C>) -> Result<ModelVariantIndex, CellSetError> {
        rules.try_variant_index(self.model_index, self.rotation)
    }
}
