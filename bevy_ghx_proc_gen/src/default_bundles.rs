//! Implementations of [`BundleInserter`] for common assets.
//!
//! Images turn around the Z axis, and the others around the Y axis. If your models turn, the rules
//! must use the same axis. By default, it is Z in 2D and Y in 3D.

use bevy::asset::Handle;
use bevy::ecs::system::EntityCommands;
use bevy::image::Image;
use bevy::math::{Quat, Vec3};
use bevy::mesh::{Mesh, Mesh3d};
use bevy::pbr::{Material, MeshMaterial3d, StandardMaterial};
use bevy::sprite::Sprite;
use bevy::transform::components::Transform;
use bevy::world_serialization::{WorldAsset, WorldAssetRoot};
use ghx_proc_gen::ghx_grid::rotation::GridRotation;

use crate::assets::BundleInserter;

/// Spawns a sprite, which turns around the Z axis.
impl BundleInserter for Handle<Image> {
    fn insert_bundle(
        &self,
        commands: &mut EntityCommands,
        translation: Vec3,
        scale: Vec3,
        rotation: GridRotation,
    ) {
        commands.insert((
            Transform::from_translation(translation)
                .with_scale(scale)
                .with_rotation(Quat::from_rotation_z(rotation.rad())),
            Sprite::from_image(self.clone()),
        ));
    }
}

/// Spawns a scene, which turns around the Y axis.
impl BundleInserter for Handle<WorldAsset> {
    fn insert_bundle(
        &self,
        commands: &mut EntityCommands,
        translation: Vec3,
        scale: Vec3,
        rotation: GridRotation,
    ) {
        commands.insert((
            turned_around_y(translation, scale, rotation),
            WorldAssetRoot(self.clone()),
        ));
    }
}

/// A mesh with any material.
#[derive(Default, Clone, Debug)]
pub struct MaterialMesh<M: Material> {
    /// The mesh.
    pub mesh: Handle<Mesh>,
    /// The material.
    pub material: Handle<M>,
}

/// Spawns the mesh, which turns around the Y axis.
impl<M: Material + Default> BundleInserter for MaterialMesh<M> {
    fn insert_bundle(
        &self,
        commands: &mut EntityCommands,
        translation: Vec3,
        scale: Vec3,
        rotation: GridRotation,
    ) {
        commands.insert((
            turned_around_y(translation, scale, rotation),
            Mesh3d(self.mesh.clone()),
            MeshMaterial3d(self.material.clone()),
        ));
    }
}

/// A mesh with a [`StandardMaterial`].
#[derive(Default, Clone, Debug, PartialEq, Eq)]
pub struct PbrMesh {
    /// The mesh.
    pub mesh: Handle<Mesh>,
    /// The material.
    pub material: Handle<StandardMaterial>,
}

/// Spawns the mesh, which turns around the Y axis.
impl BundleInserter for PbrMesh {
    fn insert_bundle(
        &self,
        commands: &mut EntityCommands,
        translation: Vec3,
        scale: Vec3,
        rotation: GridRotation,
    ) {
        commands.insert((
            turned_around_y(translation, scale, rotation),
            Mesh3d(self.mesh.clone()),
            MeshMaterial3d(self.material.clone()),
        ));
    }
}

fn turned_around_y(translation: Vec3, scale: Vec3, rotation: GridRotation) -> Transform {
    Transform::from_translation(translation)
        .with_scale(scale)
        .with_rotation(Quat::from_rotation_y(rotation.rad()))
}
