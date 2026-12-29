# SPDX-License-Identifier: MIT OR Apache-2.0
"""Makes the models of the hex-island example with Blender.

Run it from the root of the repository. Blender 5.3.1 made the current files, and another version
can write different ones:

    blender --background --factory-startup --python-exit-code 1 \
        --python bevy_examples/assets/hex_island/make_models.py

It writes one `.glb` file for each model, beside this script.
"""

import math
from collections.abc import Callable, Mapping
from dataclasses import dataclass
from enum import Enum
from itertools import pairwise
from pathlib import Path
from random import Random

import bmesh  # ty: ignore[import-not-found] it is a part of Blender
import bpy  # ty: ignore[import-not-found] it is a part of Blender
from mathutils import Vector  # ty: ignore[import-not-found] it is a part of Blender

# A tile is 1 wide between two opposite sides, and two of its corners point along the Y axis.
TILE_RADIUS = 1 / math.sqrt(3)
BEVEL = 0.025

WATER_TOP = 0.10
BEACH_TOP = 0.16
GRASS_TOP = 0.24
HILL_TOP = 0.50


class Paint(Enum):
    """A color, as red, green and blue."""

    DEEP_WATER = 0x2B7FB8
    SHALLOW_WATER = 0x4FC1D0
    FOAM = 0xD8F3F0
    SAND = 0xF0D9A0
    WET_SAND = 0xD9BC80
    GRASS = 0x8CC665
    LIGHT_GRASS = 0xA6D67A
    EARTH = 0xA97B50
    ROCK = 0x9A9C9E
    DARK_ROCK = 0x7B7E83
    SNOW = 0xF7FAFC
    PINE = 0x3F8F5B
    LIGHT_PINE = 0x57A866
    LEAVES = 0x6DB04C
    TRUNK = 0x8A5F3C
    WOOD = 0xB98654
    DARK_WOOD = 0x7D5536
    WALL = 0xF6EAD2
    ROOF = 0xD9604C
    BLUE_ROOF = 0x4C7FB5
    SAIL = 0xFFFDF5
    YELLOW = 0xF7CF4D
    PINK = 0xEE8FA8


def linear(channel: float) -> float:
    """Converts a channel of a color on a screen to the amount of light."""
    limit = 0.04045
    return channel / 12.92 if channel <= limit else math.pow((channel + 0.055) / 1.055, 2.4)


def material_of(paint: Paint) -> bpy.types.Material:
    material = bpy.data.materials.new(paint.name.lower())
    red, green, blue = (linear((paint.value >> shift & 0xFF) / 0xFF) for shift in (16, 8, 0))
    is_water = paint in {Paint.DEEP_WATER, Paint.SHALLOW_WATER}
    shader = material.node_tree.nodes["Principled BSDF"]
    shader.inputs["Base Color"].default_value = (red, green, blue, 1)
    shader.inputs["Roughness"].default_value = 0.35 if is_water else 0.9
    return material


@dataclass(frozen=True)
class Spot:
    """A place on a tile, from its center."""

    x: float
    y: float


@dataclass(frozen=True)
class Size:
    length: float
    width: float
    height: float


@dataclass(frozen=True)
class Ring:
    """A regular polygon that lies flat."""

    z: float
    radius: float


@dataclass(frozen=True)
class Outline:
    """The shape of each ring in a stack."""

    sides: int = 6
    turn: float = 0
    # Each corner moves by up to this part of the radius.
    wobble: float = 0


class Model:
    """The faces of a model, each with its paint."""

    def __init__(self, seed: int) -> None:
        self.mesh = bmesh.new()
        self.paints: list[Paint] = []
        # ruff: ignore[suspicious-non-cryptographic-random-usage] it only shapes rocks and trees
        self.random = Random(seed)

    def face(self, corners: list[Vector], paint: Paint) -> None:
        if paint not in self.paints:
            self.paints.append(paint)
        face = self.mesh.faces.new([self.mesh.verts.new(corner) for corner in corners])
        face.material_index = self.paints.index(paint)

    def stack(
        self,
        at: Spot,
        rings: tuple[Ring, ...],
        paints: tuple[Paint, ...],
        outline: Outline = Outline(),
    ) -> None:
        """Adds rings on top of each other, with one paint between two rings, then one on top."""
        x, y = at.x, at.y
        sides, wobble = outline.sides, outline.wobble
        corners: list[list[Vector]] = []
        for ring in rings:
            row: list[Vector] = []
            for side in range(sides):
                angle = outline.turn + math.tau * side / sides
                radius = ring.radius * (1 + self.random.uniform(-wobble, wobble))
                lift = ring.radius * self.random.uniform(-wobble, wobble) / 2
                row.append(
                    Vector(
                        (
                            x + radius * math.cos(angle),
                            y + radius * math.sin(angle),
                            ring.z + lift,
                        )
                    )
                )
            corners.append(row)
        for (low, high), paint in zip(pairwise(corners), paints[:-1], strict=True):
            for side in range(sides):
                after = (side + 1) % sides
                self.face([low[side], low[after], high[after], high[side]], paint)
        self.face(corners[-1], paints[-1])

    def box(
        self,
        center: Vector,
        size: Size,
        paint: Paint,
        *,
        turn: float = 0,
    ) -> None:
        cos, sin = math.cos(turn), math.sin(turn)

        def corner(x: float, y: float, z: float) -> Vector:
            x, y, z = x * size.length / 2, y * size.width / 2, z * size.height / 2
            return center + Vector((x * cos - y * sin, x * sin + y * cos, z))

        for sign in (-1, 1):
            for faces in (
                [(sign, -1, -1), (sign, 1, -1), (sign, 1, 1), (sign, -1, 1)],
                [(-1, sign, -1), (1, sign, -1), (1, sign, 1), (-1, sign, 1)],
                [(-1, -1, sign), (1, -1, sign), (1, 1, sign), (-1, 1, sign)],
            ):
                self.face([corner(*place) for place in faces], paint)

    def tile(self, top: float, side: Paint, ground: Paint) -> None:
        """Adds the hex that the rest of the model stands on."""
        rings = (
            Ring(0, TILE_RADIUS),
            Ring(top - BEVEL, TILE_RADIUS),
            Ring(top, TILE_RADIUS - BEVEL),
        )
        self.stack(Spot(0, 0), rings, (side, ground, ground), Outline(turn=math.pi / 2))

    def patch(self, at: Spot, z: float, radius: float, paint: Paint) -> None:
        """Adds a flat spot on the ground."""
        ring = (Ring(z, radius), Ring(z + 0.006, radius * 0.93))
        self.stack(
            at, ring, (paint, paint), Outline(sides=7, turn=self.random.random(), wobble=0.12)
        )

    def wave(self, at: Spot, length: float, turn: float) -> None:
        """Adds a line of foam with two bends."""
        x, y = at.x, at.y
        cos, sin = math.cos(turn), math.sin(turn)
        points = [(-0.5, 0.0), (-0.2, 0.09), (0.15, 0.0), (0.5, 0.08)]

        def on_water(along: float, across: float) -> Vector:
            along, across = along * length, across * length
            return Vector((x + along * cos - across * sin, y + along * sin + across * cos, z))

        z = WATER_TOP + 0.004
        for (start, low), (end, high) in pairwise(points):
            width = 0.09
            corners = [(start, low), (end, high), (end, high + width), (start, low + width)]
            self.face([on_water(*corner) for corner in corners], Paint.FOAM)

    def rock(self, at: Spot, z: float, size: float, paint: Paint) -> None:
        rings = (Ring(z - 0.01, size), Ring(z + size * 0.6, size * 0.85), Ring(z + size, size / 2))
        turn = self.random.uniform(0, math.tau)
        self.stack(at, rings, (paint, paint, paint), Outline(sides=6, turn=turn, wobble=0.16))

    def pine(self, at: Spot, z: float, size: float) -> None:
        turn = self.random.uniform(0, math.tau)
        trunk = (Ring(z - 0.01, 0.028 * size), Ring(z + 0.1 * size, 0.022 * size))
        self.stack(at, trunk, (Paint.TRUNK, Paint.TRUNK), Outline(sides=5, turn=turn))
        layers = (
            (0.07, 0.135, 0.2, Paint.PINE),
            (0.17, 0.11, 0.17, Paint.PINE),
            (0.27, 0.08, 0.17, Paint.LIGHT_PINE),
        )
        for low, radius, height, paint in layers:
            rings = (
                Ring(z + (low + 0.02) * size, radius * 0.5 * size),
                Ring(z + low * size, radius * size),
                Ring(z + (low + height) * size, 0.006 * size),
            )
            self.stack(
                at, rings, (paint, paint, paint), Outline(sides=7, turn=turn + low * 9, wobble=0.07)
            )

    def round_tree(self, at: Spot, z: float, size: float) -> None:
        turn = self.random.uniform(0, math.tau)
        trunk = (Ring(z - 0.01, 0.025 * size), Ring(z + 0.14 * size, 0.02 * size))
        self.stack(at, trunk, (Paint.TRUNK, Paint.TRUNK), Outline(sides=5, turn=turn))
        rings = (
            Ring(z + 0.10 * size, 0.055 * size),
            Ring(z + 0.17 * size, 0.115 * size),
            Ring(z + 0.26 * size, 0.105 * size),
            Ring(z + 0.33 * size, 0.045 * size),
        )
        leaves = (Paint.LEAVES, Paint.LEAVES, Paint.LIGHT_GRASS, Paint.LIGHT_GRASS)
        self.stack(at, rings, leaves, Outline(sides=7, turn=turn, wobble=0.09))

    def palm(self, at: Spot, z: float, size: float) -> None:
        x, y = at.x, at.y
        bend = self.random.uniform(0, math.tau)
        top = Vector((x, y, z))
        for step in range(5):
            lean = 0.012 * step * size
            top = Vector((x + math.cos(bend) * lean, y + math.sin(bend) * lean, z + 0.07 * step))
            radius = (0.026 - 0.002 * step) * size
            rings = (Ring(top.z - 0.01, radius * 0.8), Ring(top.z + 0.07, radius))
            self.stack(Spot(top.x, top.y), rings, (Paint.WOOD, Paint.WOOD), Outline(sides=6))
        crown = top + Vector((0, 0, 0.07))
        for leaf in range(7):
            angle = bend + math.tau * leaf / 7
            along = Vector((math.cos(angle), math.sin(angle), 0))
            across = Vector((-along.y, along.x, 0)) * 0.035 * size
            middle = crown + along * 0.09 * size + Vector((0, 0, 0.035 * size))
            tip = crown + along * 0.19 * size - Vector((0, 0, 0.035 * size))
            paint = Paint.LEAVES if leaf % 2 else Paint.PINE
            for side in (across, -across):
                low = middle + side - Vector((0, 0, 0.018 * size))
                self.face([crown, low, middle], paint)
                self.face([middle, low, tip], paint)

    def house(
        self,
        at: Spot,
        z: float,
        size: Size,
        *,
        turn: float,
        roof: Paint,
    ) -> None:
        length, width, height = size.length, size.width, size.height
        x, y = at.x, at.y
        cos, sin = math.cos(turn), math.sin(turn)

        def place(along: float, across: float, up: float) -> Vector:
            return Vector((x + along * cos - across * sin, y + along * sin + across * cos, z + up))

        self.box(place(0, 0, height / 2), size, Paint.WALL, turn=turn)
        ridge = height + width * 0.62
        for end in (-1, 1):
            gable = [
                place(end * length / 2, -width / 2, height),
                place(end * length / 2, width / 2, height),
                place(end * length / 2, 0, ridge),
            ]
            self.face(gable, Paint.WALL)
        eaves, thickness, half_length = 0.035, 0.022, length / 2 + 0.025
        slope = (ridge - height) / (width / 2)
        for side in (-1, 1):
            below = ((side * (width / 2 + eaves), height - eaves * slope), (0.0, ridge))
            above = tuple((across, up + thickness * 1.6) for across, up in below)
            outline = (*below, *reversed(above))
            ends = [
                [place(end * half_length, across, up) for across, up in outline] for end in (-1, 1)
            ]
            for end_face in ends:
                self.face(end_face, roof)
            for start in range(4):
                after = (start + 1) % 4
                self.face(
                    [ends[0][start], ends[0][after], ends[1][after], ends[1][start]],
                    roof,
                )
        door = place(length / 2 + 0.002, 0, height * 0.36)
        self.box(door, Size(0.012, width * 0.28, height * 0.72), Paint.DARK_WOOD, turn=turn)
        for side in (-1, 1):
            window = place(-length * 0.05, side * (width / 2 + 0.002), height * 0.58)
            self.box(window, Size(length * 0.2, 0.012, height * 0.3), Paint.BLUE_ROOF, turn=turn)

    def write(self, path: Path) -> None:
        """Writes the model to a file, and removes it from the scene."""
        bmesh.ops.remove_doubles(self.mesh, verts=self.mesh.verts, dist=1e-5)
        bmesh.ops.recalc_face_normals(self.mesh, faces=self.mesh.faces)
        mesh = bpy.data.meshes.new(path.stem)
        self.mesh.to_mesh(mesh)
        self.mesh.free()
        for paint in self.paints:
            name = paint.name.lower()
            mesh.materials.append(bpy.data.materials.get(name) or material_of(paint))
        thing = bpy.data.objects.new(path.stem, mesh)
        bpy.context.scene.collection.objects.link(thing)
        bpy.ops.export_scene.gltf(filepath=str(path), export_format="GLB", export_yup=True)
        bpy.data.objects.remove(thing)


def deep_water(model: Model) -> None:
    model.tile(WATER_TOP, Paint.DEEP_WATER, Paint.DEEP_WATER)


def deep_water_waves(model: Model) -> None:
    deep_water(model)
    model.wave(Spot(-0.14, 0.13), 0.24, 0.1)
    model.wave(Spot(0.15, -0.14), 0.3, 0.1)


def shallow_water(model: Model) -> None:
    model.tile(WATER_TOP, Paint.SHALLOW_WATER, Paint.SHALLOW_WATER)


def shallow_water_waves(model: Model) -> None:
    shallow_water(model)
    model.wave(Spot(0.1, 0.17), 0.24, -0.1)
    model.wave(Spot(-0.12, -0.12), 0.2, -0.1)


def shallow_water_rocks(model: Model) -> None:
    model.tile(WATER_TOP, Paint.SHALLOW_WATER, Paint.SHALLOW_WATER)
    for at, size in ((Spot(-0.1, 0.05), 0.13), (Spot(0.09, -0.06), 0.09), (Spot(0.03, 0.15), 0.06)):
        model.patch(at, WATER_TOP, size * 1.35, Paint.FOAM)
        model.rock(at, WATER_TOP, size, Paint.ROCK)


def reeds(model: Model) -> None:
    model.tile(WATER_TOP, Paint.SHALLOW_WATER, Paint.SHALLOW_WATER)
    for at in (Spot(-0.18, 0.12), Spot(0.15, 0.17), Spot(0.05, -0.2)):
        model.patch(at, WATER_TOP, 0.1, Paint.WET_SAND)
        for stem in range(6):
            angle = math.tau * stem / 6 + model.random.random()
            place = Spot(at.x + 0.05 * math.cos(angle), at.y + 0.05 * math.sin(angle))
            height = WATER_TOP + model.random.uniform(0.15, 0.27)
            blade = (Ring(WATER_TOP, 0.011), Ring(height, 0.005))
            model.stack(place, blade, (Paint.LEAVES, Paint.LEAVES), Outline(sides=3, turn=angle))
            if stem % 2 == 0:
                head = (Ring(height, 0.013), Ring(height + 0.05, 0.011))
                model.stack(place, head, (Paint.DARK_WOOD, Paint.DARK_WOOD), Outline(sides=5))


def beach(model: Model) -> None:
    model.tile(BEACH_TOP, Paint.WET_SAND, Paint.SAND)


def beach_palms(model: Model) -> None:
    model.tile(BEACH_TOP, Paint.WET_SAND, Paint.SAND)
    model.palm(Spot(-0.12, 0.08), BEACH_TOP, 1.25)
    model.palm(Spot(0.14, -0.1), BEACH_TOP, 1)
    model.rock(Spot(0.16, 0.18), BEACH_TOP, 0.05, Paint.ROCK)


def meadow(model: Model) -> None:
    model.tile(GRASS_TOP, Paint.EARTH, Paint.GRASS)
    model.patch(Spot(-0.14, 0.12), GRASS_TOP, 0.11, Paint.LIGHT_GRASS)
    model.patch(Spot(0.16, -0.12), GRASS_TOP, 0.08, Paint.LIGHT_GRASS)


def flowers(model: Model) -> None:
    meadow(model)
    places = (
        Spot(-0.2, 0.1),
        Spot(-0.1, 0.19),
        Spot(-0.07, 0.05),
        Spot(0.2, -0.08),
        Spot(0.1, -0.17),
        Spot(0.03, 0.27),
    )
    for rank, at in enumerate(places):
        head = GRASS_TOP + 0.055
        stem = (Ring(GRASS_TOP, 0.007), Ring(head, 0.006))
        model.stack(at, stem, (Paint.LEAVES, Paint.LEAVES), Outline(sides=3))
        paint = (Paint.YELLOW, Paint.PINK, Paint.SNOW)[rank % 3]
        petals = (Ring(head, 0.012), Ring(head + 0.018, 0.028), Ring(head + 0.026, 0.012))
        model.stack(at, petals, (paint, paint, paint), Outline(sides=6))


def forest(model: Model) -> None:
    model.tile(GRASS_TOP, Paint.EARTH, Paint.GRASS)
    trees = (
        (Spot(-0.2, 0.12), 1.15),
        (Spot(0.05, 0.24), 0.9),
        (Spot(0.21, 0.04), 1.2),
        (Spot(-0.02, -0.03), 0.95),
    )
    for at, size in (*trees, (Spot(-0.19, -0.18), 0.85), (Spot(0.1, -0.25), 1.05)):
        model.pine(at, GRASS_TOP, size)


def grove(model: Model) -> None:
    model.tile(GRASS_TOP, Paint.EARTH, Paint.GRASS)
    for at, size in ((Spot(-0.17, 0.1), 1.2), (Spot(0.14, 0.15), 0.95), (Spot(0.04, -0.18), 1.1)):
        model.round_tree(at, GRASS_TOP, size)
    model.rock(Spot(0.25, -0.1), GRASS_TOP, 0.045, Paint.ROCK)


def hill(model: Model) -> None:
    model.tile(HILL_TOP, Paint.ROCK, Paint.GRASS)
    model.patch(Spot(0.13, 0.13), HILL_TOP, 0.1, Paint.LIGHT_GRASS)
    model.rock(Spot(-0.14, 0.02), HILL_TOP, 0.12, Paint.ROCK)
    model.rock(Spot(-0.02, -0.12), HILL_TOP, 0.07, Paint.DARK_ROCK)


def mountain(model: Model) -> None:
    model.tile(HILL_TOP, Paint.ROCK, Paint.ROCK)
    slope = (
        Ring(HILL_TOP - 0.02, 0.46),
        Ring(HILL_TOP + 0.22, 0.32),
        Ring(HILL_TOP + 0.45, 0.19),
        Ring(HILL_TOP + 0.68, 0.04),
    )
    paints = (Paint.DARK_ROCK, Paint.ROCK, Paint.SNOW, Paint.SNOW)
    model.stack(Spot(0.02, 0), slope, paints, Outline(sides=8, wobble=0.12))
    low = (
        Ring(HILL_TOP - 0.02, 0.22),
        Ring(HILL_TOP + 0.18, 0.15),
        Ring(HILL_TOP + 0.33, 0.03),
    )
    model.stack(
        Spot(-0.24, -0.15), low, (Paint.ROCK, Paint.DARK_ROCK, Paint.ROCK), Outline(wobble=0.12)
    )


def village(model: Model) -> None:
    model.tile(GRASS_TOP, Paint.EARTH, Paint.GRASS)
    model.patch(Spot(0.03, 0), GRASS_TOP, 0.2, Paint.SAND)
    model.house(Spot(-0.17, 0.13), GRASS_TOP, Size(0.26, 0.19, 0.13), turn=-0.5, roof=Paint.ROOF)
    model.house(Spot(0.17, 0.16), GRASS_TOP, Size(0.2, 0.17, 0.15), turn=-2.2, roof=Paint.BLUE_ROOF)
    model.house(Spot(0.02, -0.22), GRASS_TOP, Size(0.24, 0.18, 0.12), turn=1.5, roof=Paint.ROOF)
    model.round_tree(Spot(-0.25, -0.13), GRASS_TOP, 0.8)


def jetty(model: Model) -> None:
    """The land is on the side that +X points to."""
    model.tile(WATER_TOP, Paint.SHALLOW_WATER, Paint.SHALLOW_WATER)
    deck = BEACH_TOP + 0.012
    planks = 9
    for plank in range(planks):
        x = 0.46 - plank * 0.075
        width = 0.17 + model.random.uniform(-0.012, 0.012)
        model.box(Vector((x, 0, deck)), Size(0.064, width, 0.022), Paint.WOOD)
    for x in (0.36, 0.08, -0.13):
        for y in (-0.095, 0.095):
            post = (Ring(0.02, 0.018), Ring(deck + 0.06, 0.016))
            model.stack(Spot(x, y), post, (Paint.DARK_WOOD, Paint.DARK_WOOD))


def jetty_boat(model: Model) -> None:
    boat(model, Spot(-0.1, -0.26), 0.62)


def boat(model: Model, at: Spot, size: float) -> None:
    x, y = at.x, at.y
    # The half width of the hull at some points along its length.
    hull = ((-0.26, 0.07), (-0.12, 0.105), (0.08, 0.1), (0.22, 0.05), (0.3, 0.004))

    def place(along: float, across: float, up: float) -> Vector:
        return Vector((x + along * size, y + across * size, WATER_TOP + up * size))

    for (start, narrow), (end, wide) in pairwise(hull):
        for side in (-1, 1):
            low = (place(start, side * narrow * 0.6, -0.02), place(end, side * wide * 0.6, -0.02))
            high = (place(end, side * wide, 0.1), place(start, side * narrow, 0.1))
            model.face([*low, *high], Paint.ROOF)
        deck = [(start, -narrow), (end, -wide), (end, wide), (start, narrow)]
        model.face([place(along, across, 0.085) for along, across in deck], Paint.WOOD)
    stern, half_width = hull[0]
    back = [(-1, 0.1), (1, 0.1), (0.6, -0.02), (-0.6, -0.02)]
    model.face([place(stern, side * half_width, up) for side, up in back], Paint.ROOF)
    mast = place(0.02, 0, 0)
    rings = (Ring(mast.z, 0.012 * size), Ring(mast.z + 0.56 * size, 0.008 * size))
    model.stack(Spot(mast.x, mast.y), rings, (Paint.DARK_WOOD, Paint.DARK_WOOD), Outline(sides=5))
    sails = (
        ((0.0, 0.0, 0.53), (0.0, 0.0, 0.17), (-0.24, 0.05, 0.17)),
        ((0.04, 0.0, 0.47), (0.04, 0.0, 0.17), (0.25, 0.03, 0.15)),
    )
    for sail in sails:
        corners = [place(*corner) for corner in sail]
        # A sail has two sides.
        model.face(corners, Paint.SAIL)
        back_side = [corner + Vector((0, -0.004, 0)) for corner in reversed(corners)]
        model.face(back_side, Paint.SAIL)


def sail_boat(model: Model) -> None:
    boat(model, Spot(-0.02, 0), 1)


def mill(model: Model) -> None:
    """The height of the hub is in the example, which puts the sails there."""
    meadow(model)
    tower = (
        Ring(GRASS_TOP - 0.01, 0.15),
        Ring(GRASS_TOP + 0.05, 0.14),
        Ring(GRASS_TOP + 0.4, 0.095),
    )
    walls = (Paint.ROCK, Paint.WALL, Paint.WALL)
    model.stack(Spot(0, 0), tower, walls, Outline(sides=8, turn=math.pi / 8))
    roof = (
        Ring(GRASS_TOP + 0.39, 0.115),
        Ring(GRASS_TOP + 0.41, 0.115),
        Ring(GRASS_TOP + 0.54, 0.01),
    )
    paints = (Paint.ROOF, Paint.ROOF, Paint.ROOF)
    model.stack(Spot(0, 0), roof, paints, Outline(sides=8, turn=math.pi / 8))
    door = Vector((0.135, 0, GRASS_TOP + 0.075))
    model.box(door, Size(0.03, 0.07, 0.13), Paint.DARK_WOOD)
    axle = Vector((0.1, 0, GRASS_TOP + 0.35))
    model.box(axle, Size(0.1, 0.025, 0.025), Paint.DARK_WOOD)
    model.round_tree(Spot(-0.2, 0.24), GRASS_TOP, 0.8)


def mill_sails(model: Model) -> None:
    """The sails turn around the X axis."""
    front = 0.155
    model.box(Vector((front, 0, 0)), Size(0.03, 0.045, 0.045), Paint.DARK_WOOD)
    model.box(Vector((front, 0, 0)), Size(0.012, 0.016, 0.5), Paint.DARK_WOOD)
    model.box(Vector((front, 0, 0)), Size(0.012, 0.5, 0.016), Paint.DARK_WOOD)
    along, aside = 0.155, 0.035
    for sign in (-1, 1):
        upright = Vector((front, sign * aside, sign * along))
        model.box(upright, Size(0.006, 0.055, 0.17), Paint.SAIL)
        flat = Vector((front, -sign * along, sign * aside))
        model.box(flat, Size(0.006, 0.17, 0.055), Paint.SAIL)


def cloud(model: Model) -> None:
    puffs = ((Spot(0, 0), 0.42), (Spot(0.48, 0.06), 0.3), (Spot(-0.46, -0.04), 0.33))
    for at, size in (*puffs, (Spot(0.14, -0.26), 0.26), (Spot(-0.2, 0.24), 0.28)):
        rings = (
            Ring(0, size * 0.75),
            Ring(size * 0.25, size),
            Ring(size * 0.6, size * 0.85),
            Ring(size * 0.9, size * 0.4),
        )
        paints = (Paint.SNOW, Paint.SNOW, Paint.SNOW, Paint.SNOW)
        turn = model.random.uniform(0, math.tau)
        model.stack(at, rings, paints, Outline(sides=8, turn=turn, wobble=0.05))


MODELS: Mapping[str, Callable[[Model], None]] = {
    "deep_water": deep_water,
    "deep_water_waves": deep_water_waves,
    "shallow_water": shallow_water,
    "shallow_water_waves": shallow_water_waves,
    "shallow_water_rocks": shallow_water_rocks,
    "reeds": reeds,
    "beach": beach,
    "beach_palms": beach_palms,
    "meadow": meadow,
    "flowers": flowers,
    "forest": forest,
    "grove": grove,
    "hill": hill,
    "mountain": mountain,
    "village": village,
    "jetty": jetty,
    "jetty_boat": jetty_boat,
    "sail_boat": sail_boat,
    "mill": mill,
    "mill_sails": mill_sails,
    "cloud": cloud,
}


def main() -> None:
    bpy.ops.wm.read_factory_settings(use_empty=True)
    folder = Path(__file__).parent
    for seed, (name, build) in enumerate(MODELS.items()):
        model = Model(seed)
        build(model)
        model.write(folder / f"{name}.glb")


if __name__ == "__main__":
    main()
