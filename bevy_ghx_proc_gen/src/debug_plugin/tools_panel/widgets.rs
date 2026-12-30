//! Small widgets that `bevy_feathers` does not have.

use std::time::Duration;

use bevy::app::{App, Update};
use bevy::ecs::component::Component;
use bevy::ecs::entity::Entity;
use bevy::ecs::hierarchy::{ChildOf, Children};
use bevy::ecs::observer::On;
use bevy::ecs::query::With;
use bevy::ecs::system::{Commands, Local, Query, Res};
use bevy::feathers::containers::{group, group_body, group_header};
use bevy::feathers::controls::FeathersDisclosureToggle;
use bevy::feathers::display::{caption, label};
use bevy::feathers::theme::{ThemeBackgroundColor, ThemeBorderColor, ThemedText};
use bevy::feathers::tokens;
use bevy::picking::hover::Hovered;
use bevy::picking::Pickable;
use bevy::prelude::{bsn, Scene, SceneList};
use bevy::scene::on;
use bevy::text::{LineBreak, TextLayout};
use bevy::time::{Real, Time};
use bevy::ui::widget::Text;
use bevy::ui::{
    px, AlignItems, Checked, ComputedNode, ComputedUiRenderTargetInfo, ComputedUiTargetCamera,
    Display, FlexDirection, GlobalZIndex, Node, Overflow, PositionType, UiGlobalTransform, UiRect,
    UiTargetCamera, Val,
};
use bevy::ui_widgets::ValueChange;

const TOOLTIP_DELAY: Duration = Duration::from_millis(500);
/// The distance between a widget and its tooltip.
const TOOLTIP_GAP: f32 = 4.0;
/// The height that a tooltip needs above a widget.
const TOOLTIP_SPACE: f32 = 32.0;

pub(super) fn add_systems(app: &mut App) {
    app.add_systems(Update, (shorten_texts, show_tooltips));
}

/// Whether a section shows its body when the panel appears.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SectionState {
    Open,
    Folded,
}

/// A part of the panel that the user can fold.
pub(super) fn section(
    title: &'static str,
    state: SectionState,
    header: Box<dyn SceneList>,
    body: Box<dyn SceneList>,
) -> impl Scene {
    let (is_open, display) = match state {
        SectionState::Open => (true, Display::Flex),
        SectionState::Folded => (false, Display::None),
    };
    bsn! {
        @group()
        Children [
            @group_header()
            Children [
                @FeathersDisclosureToggle
                @checked(is_open)
                Hovered
                Tooltip("Show or hide this section")
                on(fold_section)
                --
                @caption(title)
                --
                Node { flex_grow: 1.0 }
                --
                {header}
            ]
            --
            @group_body()
            Node {
                display: {display},
                row_gap: px(6),
                padding: UiRect { left: px(8), right: px(8), top: px(2), bottom: px(8) },
                min_height: px(0),
                flex_shrink: 1.0,
            }
            SectionBody
            Children [ {body} ]
        ]
    }
}

fn checked(is_checked: bool) -> impl Scene {
    is_checked.then_some(bsn! { Checked })
}

/// Marks the part of a section that disappears when the user folds it.
#[derive(Component, Clone, Copy, Default)]
struct SectionBody;

fn fold_section(
    change: On<ValueChange<bool>>,
    mut commands: Commands,
    parents: Query<&ChildOf>,
    children: Query<&Children>,
    mut bodies: Query<&mut Node, With<SectionBody>>,
) {
    let is_open = change.value;
    let mut toggle = commands.entity(change.source);
    if is_open {
        toggle.insert(Checked);
    } else {
        toggle.remove::<Checked>();
    }
    // The toggle is in the header, and the header is beside the body.
    let section = parents.iter_ancestors(change.source).nth(1);
    let siblings = section.and_then(|section| children.get(section).ok());
    for &sibling in siblings.into_iter().flatten() {
        if let Ok(mut body) = bodies.get_mut(sibling) {
            body.display = if is_open {
                Display::Flex
            } else {
                Display::None
            };
        }
    }
}

/// A text on one line. If it is too long, it ends with "…". It gets its font and its color from the
/// widget around it.
pub(super) fn short_text(text: Box<dyn SceneList>) -> impl Scene {
    bsn! {
        Node {
            flex_direction: FlexDirection::Row,
            flex_grow: 1.0,
            flex_shrink: 1.0,
            flex_basis: px(0),
            min_width: px(0),
        }
        ShortText
        ThemedText
        Children [
            ThemedText
            Node {
                min_width: px(0),
                flex_shrink: 1.0,
                overflow: Overflow::clip(),
            }
            Children [ {text} ]
            --
            @caption("…")
            Node { display: Display::None, flex_shrink: 0.0 }
        ]
    }
}

/// Shows the whole text of a [`short_text`] in a tooltip if it is too long.
pub(super) fn full_text_tooltip() -> impl Scene {
    bsn! { FullTextTooltip Tooltip Hovered }
}

/// What the text in a [`short_text`] needs so that it stays on one line.
pub(super) fn one_line() -> impl Scene {
    bsn! {
        Node { flex_shrink: 0.0 }
        TextLayout { linebreak: LineBreak::NoWrap }
    }
}

/// Marks a [`short_text`].
#[derive(Component, Clone, Copy, Default)]
struct ShortText;

/// Marks a [`short_text`] with a [`full_text_tooltip`].
#[derive(Component, Clone, Copy, Default)]
struct FullTextTooltip;

fn shorten_texts(
    short_texts: Query<(Entity, &ComputedNode, &Children), With<ShortText>>,
    children: Query<&Children>,
    texts: Query<(&ComputedNode, &Text)>,
    mut nodes: Query<&mut Node>,
    mut tooltips: Query<&mut Tooltip, With<FullTextTooltip>>,
) {
    for (entity, available, parts) in &short_texts {
        let &[clip, ellipsis] = &**parts else {
            continue;
        };
        let text = children.get(clip).ok().and_then(|texts| texts.first());
        let Some((size, text)) = text.and_then(|&text| texts.get(text).ok()) else {
            continue;
        };
        // Half a pixel, because the layout rounds the sizes.
        let is_too_long = size.size().x > available.size().x + 0.5;
        // An empty text would leave a gap.
        for (part, is_shown) in [(entity, !text.0.is_empty()), (ellipsis, is_too_long)] {
            let display = if is_shown {
                Display::Flex
            } else {
                Display::None
            };
            if let Ok(mut node) = nodes.get_mut(part) {
                if node.display != display {
                    node.display = display;
                }
            }
        }
        if let Ok(mut tooltip) = tooltips.get_mut(entity) {
            let full_text = if is_too_long { text.0.as_str() } else { "" };
            if tooltip.0 != full_text {
                tooltip.0 = full_text.to_owned();
            }
        }
    }
}

/// The text that appears next to a widget while the mouse is over it, unless it is empty. The widget
/// also needs [`Hovered`].
#[derive(Component, Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Tooltip(pub(super) String);

/// Marks the box with the text of a [`Tooltip`].
#[derive(Component, Clone, Copy, Default)]
struct TooltipBox;

/// The widget under the mouse, the text of its tooltip, and for how long the mouse has been there.
#[derive(Default)]
struct HoveredWidget {
    entity: Option<Entity>,
    text: String,
    duration: Duration,
}

fn show_tooltips(
    mut commands: Commands,
    mut hovered: Local<HoveredWidget>,
    time: Res<Time<Real>>,
    widgets: Query<(
        Entity,
        &Tooltip,
        &Hovered,
        &ComputedNode,
        &UiGlobalTransform,
        &ComputedUiRenderTargetInfo,
        &ComputedUiTargetCamera,
    )>,
    boxes: Query<Entity, With<TooltipBox>>,
) {
    use bevy::scene::CommandsSceneExt;

    let widget = widgets
        .iter()
        .find(|(_, tooltip, hovered, ..)| hovered.get() && !tooltip.0.is_empty());
    let entity = widget.map(|(entity, ..)| entity);
    let text = widget.map_or("", |(_, tooltip, ..)| &tooltip.0);
    if hovered.entity != entity || hovered.text != text {
        *hovered = HoveredWidget {
            entity,
            text: text.to_owned(),
            duration: Duration::ZERO,
        };
        for entity in &boxes {
            commands.entity(entity).despawn();
        }
        return;
    }
    let was_shown = hovered.duration >= TOOLTIP_DELAY;
    hovered.duration += time.delta();
    if was_shown || hovered.duration < TOOLTIP_DELAY {
        return;
    }
    let Some((_, _, _, node, transform, target, camera)) = widget else {
        return;
    };
    let scale = node.inverse_scale_factor();
    let half_size = node.size() / 2.0 * scale;
    let center = transform.translation * scale;
    // The panel is at the right of the window, so the box extends to the left. It is above the
    // widget, or below it at the top of the window.
    let screen = target.logical_size();
    let right = screen.x - center.x - half_size.x;
    let widget_top = center.y - half_size.y;
    let (top, bottom) = if widget_top < TOOLTIP_SPACE {
        (px(center.y + half_size.y + TOOLTIP_GAP), Val::Auto)
    } else {
        (Val::Auto, px(screen.y - widget_top + TOOLTIP_GAP))
    };
    let Some(camera) = camera.get() else {
        return;
    };
    let text = text.to_owned();
    commands.queue_spawn_scene(bsn! {
        TooltipBox
        UiTargetCamera({camera})
        GlobalZIndex(1000)
        Pickable::IGNORE
        Node {
            position_type: PositionType::Absolute,
            right: px(right),
            top: {top},
            bottom: {bottom},
            padding: UiRect { left: px(7), right: px(7), top: px(3), bottom: px(3) },
            border: UiRect::all(px(1)),
            align_items: AlignItems::Center,
        }
        ThemeBackgroundColor(tokens::WINDOW_BG)
        ThemeBorderColor(tokens::MENU_BORDER)
        Children [ @label(text) Pickable::IGNORE ]
    });
}
