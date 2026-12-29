//! What to spawn for each model.

use std::collections::HashMap;
use std::ops::{Deref, DerefMut};

use bevy::ecs::system::EntityCommands;
use bevy::math::Vec3;
use ghx_proc_gen::generator::model::ModelIndex;
use ghx_proc_gen::ghx_grid::position::GridDelta;
use ghx_proc_gen::ghx_grid::rotation::GridRotation;

/// An asset that adds its components to the entity of a cell, such as the handle of a scene or of
/// an image.
pub trait BundleInserter: Sync + Send + Default + 'static {
    /// Adds the components to the entity, with a transform.
    ///
    /// `rotation` is counter-clockwise, seen from the end of the rotation axis of the rules.
    fn insert_bundle(
        &self,
        commands: &mut EntityCommands,
        translation: Vec3,
        scale: Vec3,
        rotation: GridRotation,
    );
}

/// An asset of a model. Each time that a cell gets this model, the asset is spawned as one entity.
///
/// A model can have several assets.
#[derive(Clone, Debug)]
pub struct ModelAsset<A: BundleInserter> {
    /// The asset.
    pub assets_bundle: A,
    /// Adds other components to the entity.
    pub spawn_commands: fn(&mut EntityCommands),
    /// How many cells away from its cell the asset is. On a hex grid, it is the difference from a
    /// cell on an even row. The rotation of the model does not turn it.
    pub grid_offset: GridDelta,
    /// How far from the centre of its cell the asset is, in addition to `grid_offset`.
    pub world_offset: Vec3,
}

/// The assets of each model. A model without assets is not in this map, or has an empty list.
#[derive(Clone, Debug, Default)]
pub struct ModelsAssets<A: BundleInserter> {
    map: HashMap<ModelIndex, Vec<ModelAsset<A>>>,
}

impl<A: BundleInserter> Deref for ModelsAssets<A> {
    type Target = HashMap<ModelIndex, Vec<ModelAsset<A>>>;

    fn deref(&self) -> &Self::Target {
        &self.map
    }
}

impl<A: BundleInserter> DerefMut for ModelsAssets<A> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.map
    }
}

impl<A: BundleInserter> ModelsAssets<A> {
    /// Creates a collection without assets.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates a collection from the assets of each model.
    #[must_use]
    pub fn new_from_map(map: HashMap<ModelIndex, Vec<ModelAsset<A>>>) -> Self {
        Self { map }
    }

    /// Adds an asset at the centre of the cells of a model.
    ///
    /// [`Model::index`](ghx_proc_gen::generator::model::Model::index) returns the index of a model.
    pub fn add_asset(&mut self, index: ModelIndex, asset: A) {
        let model_asset = ModelAsset {
            assets_bundle: asset,
            grid_offset: GridDelta::default(),
            world_offset: Vec3::ZERO,
            spawn_commands: |_| {},
        };
        self.add(index, model_asset);
    }

    /// Adds an asset to a model.
    pub fn add(&mut self, index: ModelIndex, model_asset: ModelAsset<A>) {
        self.map.entry(index).or_default().push(model_asset);
    }
}
