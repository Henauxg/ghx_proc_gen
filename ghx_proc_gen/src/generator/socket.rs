//! Sockets, which say how the sides of the models connect.

use std::collections::HashMap;

use ghx_grid::cartesian::coordinates::{Cartesian2D, Cartesian3D};
use ghx_grid::coordinate_system::CoordinateSystem;
use ghx_grid::hex::coordinates::{Hex2D, Hex3D};
use ghx_grid::rotation::{GridRotation, Rotation, RotationIndex};

use super::model::ModelTemplate;
use super::rotation;
use crate::RulesBuilderError;

/// Creates sockets, and the connections between them.
///
/// Two models can touch each other if a socket on the side of the first one is connected to a
/// socket on the facing side of the second one. Connections go both ways. A socket is only
/// connected to itself if you add this connection.
///
/// ```
/// use ghx_proc_gen::generator::socket::SocketCollection;
///
/// let mut sockets = SocketCollection::new();
/// let (grass, sand, water) = (sockets.create(), sockets.create(), sockets.create());
/// // Sand touches everything. Water does not touch grass.
/// sockets.add_connections([
///     (sand, vec![grass, sand, water]),
///     (grass, vec![grass]),
///     (water, vec![water]),
/// ]);
/// ```
#[derive(Clone, Debug, Default)]
pub struct SocketCollection {
    sockets_count: u32,
    requests: Vec<ConnectionRequest>,
}

/// A connection to add when the rules are built. Only the rules have a coordinate system, which
/// says which rotations exist.
#[derive(Clone, Debug)]
enum ConnectionRequest {
    /// Connects two sockets that are not turned.
    Fixed { from: Socket, to: Socket },
    /// Connects `from` with each socket of `to`, for each rotation of the socket of `to`.
    Rotated {
        from: Socket,
        /// How much more `from` is turned than the other socket.
        relative_rotations: RelativeRotations,
        to: Vec<Socket>,
    },
}

#[derive(Clone, Debug)]
enum RelativeRotations {
    All,
    Only(Vec<GridRotation>),
}

impl SocketCollection {
    /// Creates an empty collection.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates a socket.
    #[must_use]
    pub fn create(&mut self) -> Socket {
        let socket = Socket {
            index: self.sockets_count,
            rotation_index: RotationIndex::new(0),
        };
        self.sockets_count += 1;
        socket
    }

    /// Connects the socket `from` with each socket of `to`.
    pub fn add_connection(
        &mut self,
        from: Socket,
        to: impl IntoIterator<Item = Socket>,
    ) -> &mut Self {
        for to in to {
            self.requests.push(ConnectionRequest::Fixed { from, to });
        }
        self
    }

    /// Calls [`add_connection`](Self::add_connection) for each pair.
    pub fn add_connections<T: IntoIterator<Item = Socket>>(
        &mut self,
        connections: impl IntoIterator<Item = (Socket, T)>,
    ) -> &mut Self {
        for (from, to) in connections {
            self.add_connection(from, to);
        }
        self
    }

    /// Connects every rotation of the socket `from` with every rotation of each socket of `to`.
    ///
    /// Use it for the sockets on the rotation axis of the rules, such as the top and the bottom of
    /// a model. These sockets turn with their model.
    /// [`add_connection`](Self::add_connection) only connects them when neither model is turned.
    ///
    /// ```
    /// use ghx_proc_gen::generator::model::ModelCollection;
    /// use ghx_proc_gen::generator::socket::{SocketCollection, SocketsCartesian3D};
    ///
    /// let mut sockets = SocketCollection::new();
    /// let (side, top, bottom) = (sockets.create(), sockets.create(), sockets.create());
    ///
    /// let mut models = ModelCollection::new();
    /// models
    ///     .create(SocketsCartesian3D::Simple {
    ///         x_pos: side,
    ///         x_neg: side,
    ///         z_pos: side,
    ///         z_neg: side,
    ///         y_pos: top,
    ///         y_neg: bottom,
    ///     })
    ///     .with_all_rotations();
    ///
    /// // The model can stand on itself, whatever the rotations of both.
    /// sockets.add_rotated_connection(top, [bottom]);
    /// ```
    pub fn add_rotated_connection(
        &mut self,
        from: Socket,
        to: impl IntoIterator<Item = Socket>,
    ) -> &mut Self {
        self.requests.push(ConnectionRequest::Rotated {
            from,
            relative_rotations: RelativeRotations::All,
            to: to.into_iter().collect(),
        });
        self
    }

    /// Calls [`add_rotated_connection`](Self::add_rotated_connection) for each pair.
    pub fn add_rotated_connections<T: IntoIterator<Item = Socket>>(
        &mut self,
        connections: impl IntoIterator<Item = (Socket, T)>,
    ) -> &mut Self {
        for (from, to) in connections {
            self.add_rotated_connection(from, to);
        }
        self
    }

    /// Connects the sockets like [`add_rotated_connection`](Self::add_rotated_connection), but only
    /// if `from` is turned by one of `relative_rotations` more than the other socket.
    ///
    /// For example, `CartesianRotation::Rot90` connects them if the model of `from` is turned by
    /// 90° more than the other model, whatever the rotation of the other model.
    ///
    /// Use the rotations of the coordinate system of the rules, such as `HexRotation` for a hex
    /// grid. Otherwise, the rules cannot be built.
    pub fn add_constrained_rotated_connection(
        &mut self,
        from: Socket,
        relative_rotations: impl IntoIterator<Item = impl Into<GridRotation>>,
        to: impl IntoIterator<Item = Socket>,
    ) -> &mut Self {
        let relative_rotations: Vec<GridRotation> =
            relative_rotations.into_iter().map(Into::into).collect();
        self.requests.push(ConnectionRequest::Rotated {
            from,
            relative_rotations: RelativeRotations::Only(relative_rotations),
            to: to.into_iter().collect(),
        });
        self
    }

    /// Creates the connections of the rotations that exist in the coordinate system `C`.
    pub(super) fn connections<C: CoordinateSystem>(
        &self,
    ) -> Result<Connections, RulesBuilderError> {
        let mut connections = Connections::default();
        for request in &self.requests {
            match request {
                &ConnectionRequest::Fixed { from, to } => connections.connect(from, to),
                ConnectionRequest::Rotated {
                    from,
                    relative_rotations,
                    to,
                } => {
                    // The order of the connections changes what a seed generates.
                    for &to_rotation in C::Rotation::ALL {
                        for from_rotation in relative_rotations.rotations_of_from(to_rotation)? {
                            let from = from.rotated(from_rotation);
                            for to in to {
                                connections.connect(from, to.rotated(to_rotation));
                            }
                        }
                    }
                }
            }
        }
        Ok(connections)
    }

    pub(super) fn is_empty(&self) -> bool {
        self.sockets_count == 0
    }
}

impl RelativeRotations {
    /// Returns the rotations of the socket `from` that fit with this rotation of the other one.
    fn rotations_of_from<R: Rotation>(&self, to_rotation: R) -> Result<Vec<R>, RulesBuilderError> {
        match self {
            Self::All => Ok(R::ALL.to_vec()),
            Self::Only(rotations) => rotations
                .iter()
                .map(|&rotation| {
                    let relative: R = rotation::from_grid_rotation(rotation)
                        .ok_or(RulesBuilderError::InvalidRotation(rotation))?;
                    Ok(relative.rotated(to_rotation))
                })
                .collect(),
        }
    }
}

/// The sockets connected to each socket, in the order in which they were connected.
#[derive(Default)]
pub(super) struct Connections(HashMap<Socket, Vec<Socket>>);

impl Connections {
    /// Returns the sockets connected to `socket`.
    pub(super) fn of(&self, socket: Socket) -> &[Socket] {
        self.0.get(&socket).map_or(&[], Vec::as_slice)
    }

    fn connect(&mut self, from: Socket, to: Socket) {
        self.connect_one_way(from, to);
        self.connect_one_way(to, from);
    }

    fn connect_one_way(&mut self, from: Socket, to: Socket) {
        let connected_sockets = self.0.entry(from).or_default();
        if !connected_sockets.contains(&to) {
            connected_sockets.push(to);
        }
    }
}

/// A type of connection on a side of a model. A side can have several sockets, or none.
///
/// Create it with [`SocketCollection::create`]. The collection also says which sockets connect.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Socket {
    index: u32,
    /// The rotation of the model, for a socket on the rotation axis. Otherwise, no rotation. It is
    /// an index in [`Rotation::ALL`], because a socket has no coordinate system.
    rotation_index: RotationIndex,
}

impl Socket {
    pub(super) fn rotated<R: Rotation>(self, by: R) -> Self {
        let rotation = R::ALL
            .get(self.rotation_index.get())
            .copied()
            .unwrap_or_default();
        Self {
            rotation_index: rotation.rotated(by).index(),
            ..self
        }
    }
}

/// The sockets of a model for a 2D square grid.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SocketsCartesian2D {
    /// The same socket on every side.
    Mono(Socket),
    /// One socket on each side.
    Simple {
        /// The socket on the X+ side.
        x_pos: Socket,
        /// The socket on the X- side.
        x_neg: Socket,
        /// The socket on the Y+ side.
        y_pos: Socket,
        /// The socket on the Y- side.
        y_neg: Socket,
    },
    /// Any number of sockets on each side.
    Multiple {
        /// The sockets on the X+ side.
        x_pos: Vec<Socket>,
        /// The sockets on the X- side.
        x_neg: Vec<Socket>,
        /// The sockets on the Y+ side.
        y_pos: Vec<Socket>,
        /// The sockets on the Y- side.
        y_neg: Vec<Socket>,
    },
}

impl SocketsCartesian2D {
    /// Creates a template with these sockets, the default weight and no rotation.
    #[must_use]
    pub fn into_template(self) -> ModelTemplate<Cartesian2D> {
        // The sides are in the order of the directions of `Cartesian2D`.
        let sockets = match self {
            Self::Mono(socket) => vec![vec![socket]; 4],
            Self::Simple {
                x_pos,
                x_neg,
                y_pos,
                y_neg,
            } => {
                vec![vec![x_pos], vec![y_pos], vec![x_neg], vec![y_neg]]
            }
            Self::Multiple {
                x_pos,
                x_neg,
                y_pos,
                y_neg,
            } => vec![x_pos, y_pos, x_neg, y_neg],
        };
        ModelTemplate::new(sockets)
    }
}

impl From<SocketsCartesian2D> for ModelTemplate<Cartesian2D> {
    fn from(sockets: SocketsCartesian2D) -> Self {
        sockets.into_template()
    }
}

/// The sockets of a model for a 3D square grid.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SocketsCartesian3D {
    /// The same socket on every side.
    Mono(Socket),
    /// One socket on each side.
    Simple {
        /// The socket on the X+ side.
        x_pos: Socket,
        /// The socket on the X- side.
        x_neg: Socket,
        /// The socket on the Z+ side.
        z_pos: Socket,
        /// The socket on the Z- side.
        z_neg: Socket,
        /// The socket on the Y+ side.
        y_pos: Socket,
        /// The socket on the Y- side.
        y_neg: Socket,
    },
    /// Any number of sockets on each side.
    Multiple {
        /// The sockets on the X+ side.
        x_pos: Vec<Socket>,
        /// The sockets on the X- side.
        x_neg: Vec<Socket>,
        /// The sockets on the Z+ side.
        z_pos: Vec<Socket>,
        /// The sockets on the Z- side.
        z_neg: Vec<Socket>,
        /// The sockets on the Y+ side.
        y_pos: Vec<Socket>,
        /// The sockets on the Y- side.
        y_neg: Vec<Socket>,
    },
}

impl SocketsCartesian3D {
    /// Creates a template with these sockets, the default weight and no rotation.
    #[must_use]
    pub fn into_template(self) -> ModelTemplate<Cartesian3D> {
        // The sides are in the order of the directions of `Cartesian3D`.
        let sockets = match self {
            Self::Mono(socket) => vec![vec![socket]; 6],
            Self::Simple {
                x_pos,
                x_neg,
                z_pos,
                z_neg,
                y_pos,
                y_neg,
            } => vec![
                vec![x_pos],
                vec![y_pos],
                vec![x_neg],
                vec![y_neg],
                vec![z_pos],
                vec![z_neg],
            ],
            Self::Multiple {
                x_pos,
                x_neg,
                z_pos,
                z_neg,
                y_pos,
                y_neg,
            } => {
                vec![x_pos, y_pos, x_neg, y_neg, z_pos, z_neg]
            }
        };
        ModelTemplate::new(sockets)
    }
}

impl From<SocketsCartesian3D> for ModelTemplate<Cartesian3D> {
    fn from(sockets: SocketsCartesian3D) -> Self {
        sockets.into_template()
    }
}

/// The sockets of a model for a 2D hex grid. The sides have the names of the directions of
/// [`HexDirection`](ghx_grid::hex::direction::HexDirection).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SocketsHex2D {
    /// The same socket on every side.
    Mono(Socket),
    /// One socket on each side.
    Simple {
        /// The socket on the side `Side0`.
        side0: Socket,
        /// The socket on the side `Side1`.
        side1: Socket,
        /// The socket on the side `Side2`.
        side2: Socket,
        /// The socket on the side `Side3`.
        side3: Socket,
        /// The socket on the side `Side4`.
        side4: Socket,
        /// The socket on the side `Side5`.
        side5: Socket,
    },
    /// Any number of sockets on each side.
    Multiple {
        /// The sockets on the side `Side0`.
        side0: Vec<Socket>,
        /// The sockets on the side `Side1`.
        side1: Vec<Socket>,
        /// The sockets on the side `Side2`.
        side2: Vec<Socket>,
        /// The sockets on the side `Side3`.
        side3: Vec<Socket>,
        /// The sockets on the side `Side4`.
        side4: Vec<Socket>,
        /// The sockets on the side `Side5`.
        side5: Vec<Socket>,
    },
}

impl SocketsHex2D {
    /// Creates a template with these sockets, the default weight and no rotation.
    #[must_use]
    pub fn into_template(self) -> ModelTemplate<Hex2D> {
        // The sides are in the order of the directions of `Hex2D`.
        let sockets = match self {
            Self::Mono(socket) => vec![vec![socket]; 6],
            Self::Simple {
                side0,
                side1,
                side2,
                side3,
                side4,
                side5,
            } => vec![
                vec![side0],
                vec![side1],
                vec![side2],
                vec![side3],
                vec![side4],
                vec![side5],
            ],
            Self::Multiple {
                side0,
                side1,
                side2,
                side3,
                side4,
                side5,
            } => vec![side0, side1, side2, side3, side4, side5],
        };
        ModelTemplate::new(sockets)
    }
}

impl From<SocketsHex2D> for ModelTemplate<Hex2D> {
    fn from(sockets: SocketsHex2D) -> Self {
        sockets.into_template()
    }
}

/// The sockets of a model for a 3D hex grid. The sides have the names of the directions of
/// [`HexDirection`](ghx_grid::hex::direction::HexDirection).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SocketsHex3D {
    /// The same socket on every side, on the top and on the bottom.
    Mono(Socket),
    /// One socket on each side, on the top and on the bottom.
    Simple {
        /// The socket on the side `Side0`.
        side0: Socket,
        /// The socket on the side `Side1`.
        side1: Socket,
        /// The socket on the side `Side2`.
        side2: Socket,
        /// The socket on the side `Side3`.
        side3: Socket,
        /// The socket on the side `Side4`.
        side4: Socket,
        /// The socket on the side `Side5`.
        side5: Socket,
        /// The socket on the top.
        up: Socket,
        /// The socket on the bottom.
        down: Socket,
    },
    /// Any number of sockets on each side, on the top and on the bottom.
    Multiple {
        /// The sockets on the side `Side0`.
        side0: Vec<Socket>,
        /// The sockets on the side `Side1`.
        side1: Vec<Socket>,
        /// The sockets on the side `Side2`.
        side2: Vec<Socket>,
        /// The sockets on the side `Side3`.
        side3: Vec<Socket>,
        /// The sockets on the side `Side4`.
        side4: Vec<Socket>,
        /// The sockets on the side `Side5`.
        side5: Vec<Socket>,
        /// The sockets on the top.
        up: Vec<Socket>,
        /// The sockets on the bottom.
        down: Vec<Socket>,
    },
}

impl SocketsHex3D {
    /// Creates a template with these sockets, the default weight and no rotation.
    #[must_use]
    pub fn into_template(self) -> ModelTemplate<Hex3D> {
        // The sides are in the order of the directions of `Hex3D`.
        let sockets = match self {
            Self::Mono(socket) => vec![vec![socket]; 8],
            Self::Simple {
                side0,
                side1,
                side2,
                side3,
                side4,
                side5,
                up,
                down,
            } => vec![
                vec![side0],
                vec![side1],
                vec![side2],
                vec![side3],
                vec![side4],
                vec![side5],
                vec![up],
                vec![down],
            ],
            Self::Multiple {
                side0,
                side1,
                side2,
                side3,
                side4,
                side5,
                up,
                down,
            } => vec![side0, side1, side2, side3, side4, side5, up, down],
        };
        ModelTemplate::new(sockets)
    }
}

impl From<SocketsHex3D> for ModelTemplate<Hex3D> {
    fn from(sockets: SocketsHex3D) -> Self {
        sockets.into_template()
    }
}
