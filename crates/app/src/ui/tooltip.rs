//! tooltips for pointer hover and keyboard focus.
use super::theme::{UiTheme, primitives::surface};
use gpui_kit::base::{
    Button, ElementExt as _, Placement, Positioner, ResolvedPosition, Tooltip, TooltipDefaults,
    TooltipOverlay, TooltipRequest,
};
use gpui_kit::{
    AnyView, AnyWindowHandle, App, AppContext as _, AvailableSpace, Background, Bounds, Context,
    DispatchPhase, ElementId, Entity, EntityId, FocusHandle, Global, Hitbox, HitboxBehavior,
    InteractiveElement as _, IntoElement, MouseDownEvent, MouseExitEvent, MouseMoveEvent,
    ParentElement, PathBuilder, Pixels, ScrollEvent, SharedString, StatefulInteractiveElement as _,
    Styled as _, Subscription, Task, WeakEntity, Window, div, point, px,
};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::{Rc, Weak},
};

/// Adds a tooltip to one existing button, preserving a single focus target.
/// The button must retain its own accessible name.
pub fn tooltip(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    trigger: Button,
    window: &mut Window,
    cx: &mut App,
) -> gpui_kit::Div {
    let state = window.use_keyed_state(id.into(), cx, TooltipState::new);
    state.update(cx, |state, _| state.label = label.into());
    let focus = state.read(cx).focus.clone();
    let overlay = state.read(cx).overlay.clone();
    let hover = state.clone();
    let measured = state.clone();
    div()
        .child(
            trigger
                .track_focus(&focus)
                .on_prepaint(move |bounds, _, cx| {
                    measured.update(cx, |state, _| state.bounds = bounds)
                })
                .on_hover(move |hovered, window, cx| {
                    hover.update(cx, |state, cx| {
                        state.hovered = *hovered;
                        state.update_visibility(window, cx);
                    })
                }),
        )
        .child(overlay)
}

struct TooltipState {
    focus: FocusHandle,
    overlay: Entity<TooltipOverlay>,
    bounds: Bounds<Pixels>,
    label: SharedString,
    hovered: bool,
    active: bool,
    dismissed: bool,
    _subscriptions: [Subscription; 2],
}

/// One Escape interceptor for every tooltip in the application, instead of
/// one keystroke hook per tooltip. Active tooltips register here while shown.
#[derive(Default)]
struct EscapeDismissal {
    shown: Vec<(AnyWindowHandle, WeakEntity<TooltipState>)>,
    _subscription: Option<Subscription>,
}
impl Global for EscapeDismissal {}
impl EscapeDismissal {
    fn install(cx: &mut App) {
        if cx.default_global::<Self>()._subscription.is_some() {
            return;
        }
        let subscription = cx.intercept_keystrokes(|event, window, cx| {
            if event.keystroke.key != "escape" {
                return;
            }
            let handle = window.window_handle();
            let shown = std::mem::take(&mut cx.global_mut::<Self>().shown);
            let mut dismissed = false;
            for (owner, state) in shown {
                if owner != handle {
                    cx.global_mut::<Self>().shown.push((owner, state));
                    continue;
                }
                state
                    .update(cx, |state, cx| {
                        if state.active {
                            state.overlay.update(cx, |overlay, cx| overlay.hide(cx));
                            state.active = false;
                            state.dismissed = true;
                            dismissed = true;
                        }
                    })
                    .ok();
            }
            if dismissed {
                cx.stop_propagation();
            }
        });
        cx.global_mut::<Self>()._subscription = Some(subscription);
    }
    fn shown(window: &Window, state: WeakEntity<TooltipState>, cx: &mut App) {
        let handle = window.window_handle();
        let shown = &mut cx.global_mut::<Self>().shown;
        shown.retain(|(_, other)| {
            other.upgrade().is_some() && other.entity_id() != state.entity_id()
        });
        shown.push((handle, state));
    }
    fn hidden(state: &WeakEntity<TooltipState>, cx: &mut App) {
        cx.global_mut::<Self>()
            .shown
            .retain(|(_, other)| other.entity_id() != state.entity_id());
    }
}

impl TooltipState {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        EscapeDismissal::install(cx);
        let focus = cx.focus_handle();
        let subscriptions = [
            cx.on_focus(&focus, window, |state, window, cx| {
                state.update_visibility(window, cx)
            }),
            cx.on_blur(&focus, window, |state, window, cx| {
                state.update_visibility(window, cx)
            }),
        ];
        Self {
            focus,
            overlay: cx.new(|_| TooltipOverlay::new()),
            bounds: Bounds::default(),
            label: SharedString::default(),
            hovered: false,
            active: false,
            dismissed: false,
            _subscriptions: subscriptions,
        }
    }
    fn update_visibility(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let active = self.hovered || self.focus.is_focused(window);
        if !active {
            self.dismissed = false;
        }
        let active = active && !self.dismissed;
        if active == self.active {
            return;
        }
        self.active = active;
        if active {
            let label = self.label.clone();
            let request =
                TooltipRequest::new(self.bounds, move |_, cx| text_tooltip(label.clone(), cx));
            self.overlay
                .update(cx, |overlay, cx| overlay.request_show(request, window, cx));
            EscapeDismissal::shown(window, cx.weak_entity(), cx);
        } else {
            self.overlay.update(cx, |overlay, cx| overlay.hide(cx));
            EscapeDismissal::hidden(&cx.weak_entity(), cx);
        }
    }
}

/// Creates a tooltip view for GPUI's native `.tooltip(...)` attachment point.
/// Use this on an existing interactive control to avoid nesting another button
/// and tab stop. The host control must retain its own full accessible name.
pub fn text_tooltip(label: gpui_kit::SharedString, cx: &mut App) -> gpui_kit::AnyView {
    use gpui_kit::AppContext as _;
    cx.new(|_| TextTooltip(label)).into()
}
struct TextTooltip(gpui_kit::SharedString);
impl gpui_kit::Render for TextTooltip {
    fn render(
        &mut self,
        _: &mut gpui_kit::Window,
        cx: &mut gpui_kit::Context<Self>,
    ) -> impl gpui_kit::IntoElement {
        use gpui_kit::ParentElement as _;
        let theme = UiTheme::read(cx);
        surface::tooltip(Tooltip::new("tooltip-content"), theme).child(
            div()
                .debug_selector(|| "tooltip-label".into())
                .child(self.0.clone()),
        )
    }
}

/// How far the arrow reaches out of the bubble, and how wide its base is.
const ARROW_DEPTH: f32 = 6.;
const ARROW_WIDTH: f32 = 12.;
/// Between the arrow's tip and the trigger.
const ARROW_GAP: f32 = 2.;
/// Kept between a tooltip and the window edge.
const EDGE_MARGIN: f32 = 8.;
/// Above popups, as Base draws its own tooltips.
const TOOLTIP_PRIORITY: usize = 200;

/// Hover tooltips anchored to their trigger: centered above it with an arrow
/// pointing at it, below it when there is no room above, and kept inside the
/// window. GPUI's native `.tooltip(...)` opens wherever the pointer happens to
/// be, below and to the right of it, which reads as detached from the thing it
/// describes.
pub trait AnchoredTooltip: ParentElement + Sized {
    /// Shows `build`'s view, usually [`text_tooltip`], after the hover delay
    /// and hides it when the pointer leaves, presses or scrolls. The element
    /// keeps its own hover, click and focus behavior.
    fn anchored_tooltip(self, build: impl Fn(&mut Window, &mut App) -> AnyView + 'static) -> Self {
        self.anchored_tooltip_at(Placement::Top, build)
    }

    /// The same on the side of `placement`, or the opposite one when there is no room.
    fn anchored_tooltip_at(
        self,
        placement: Placement,
        build: impl Fn(&mut Window, &mut App) -> AnyView + 'static,
    ) -> Self {
        self.child(anchor(placement, Rc::new(build)))
    }
}
impl<T: ParentElement> AnchoredTooltip for T {}

type TipBuilder = Rc<dyn Fn(&mut Window, &mut App) -> AnyView>;

struct TriggerSpec {
    hitbox: Hitbox,
    trigger: Bounds<Pixels>,
    build: TipBuilder,
    view_id: EntityId,
}

type TriggerBatch = Rc<RefCell<Vec<TriggerSpec>>>;

enum BatchPhase {
    Prepainting,
    /// Held weakly: the batch belongs to the window listeners that read it,
    /// and goes, with its builders, when the frame holding them is replaced.
    Painting(Weak<RefCell<Vec<TriggerSpec>>>),
}

/// The one hovered trigger in the application: a pointer hovers one place at a
/// time, so one slot serves every window.
///
/// Both fields are behind `RefCell`s so the hot paths reach the coordinator
/// with `cx.global`: `default_global` and `global_mut` queue a global-observer
/// notification on every call, once per trigger per frame here.
#[derive(Default)]
struct AnchoredTips {
    active: RefCell<Option<ActiveTip>>,
    staging: RefCell<HashMap<(AnyWindowHandle, EntityId), BatchPhase>>,
}
impl Global for AnchoredTips {}

impl AnchoredTips {
    fn get(cx: &mut App) -> &Self {
        if !cx.has_global::<Self>() {
            cx.set_global(Self::default());
        }
        cx.global::<Self>()
    }

    /// Takes the active tip if `take` says so, returning the view to redraw
    /// when it had shown. The old tip is dropped outside the borrow.
    fn take_active_if(cx: &mut App, take: impl FnOnce(&ActiveTip) -> bool) -> Option<EntityId> {
        let taken = {
            let mut active = Self::get(cx).active.borrow_mut();
            if active.as_ref().is_some_and(take) {
                active.take()
            } else {
                None
            }
        };
        taken.and_then(|active| active.view.is_some().then_some(active.view_id))
    }
}

struct ActiveTip {
    window: AnyWindowHandle,
    view_id: EntityId,
    trigger: Bounds<Pixels>,
    hitbox: Hitbox,
    /// Built once the delay passes, then kept so the tip does not rebuild on
    /// every frame.
    view: Option<AnyView>,
    dismissed: bool,
    _delay: Option<Task<()>>,
}

impl ActiveTip {
    fn is(&self, window: AnyWindowHandle, trigger: Bounds<Pixels>) -> bool {
        self.window == window && self.trigger == trigger
    }
}

fn contains(outer: Bounds<Pixels>, inner: Bounds<Pixels>) -> bool {
    outer.left() <= inner.left()
        && outer.top() <= inner.top()
        && outer.right() >= inner.right()
        && outer.bottom() >= inner.bottom()
}

/// An invisible layer over the trigger that watches the pointer without
/// taking it, and draws the tooltip on top of everything while it is due.
///
/// Triggers painted in the same view batch share four window listeners instead
/// of registering four per trigger. Hover is read in the mouse listeners,
/// against the frame the pointer moved over: a hitbox inserted during prepaint
/// is not in that frame's hit test yet, so asking it there always says "not
/// hovered".
fn anchor(placement: Placement, build: TipBuilder) -> impl IntoElement {
    gpui_kit::canvas(
        move |trigger, window, cx| {
            let hitbox = window.insert_hitbox(trigger, HitboxBehavior::Normal);
            let handle = window.window_handle();
            let view_id = window.current_view();
            let tips = AnchoredTips::get(cx);
            let view = if let Some(active) = tips.active.borrow_mut().as_mut()
                && active.is(handle, trigger)
            {
                active.hitbox = hitbox.clone();
                (!active.dismissed).then(|| active.view.clone()).flatten()
            } else {
                None
            };
            tips.staging
                .borrow_mut()
                .insert((handle, view_id), BatchPhase::Prepainting);
            let overlay = view.map(|view| {
                let mut overlay = bubble(view, trigger, placement, cx).into_any_element();
                overlay.prepaint_as_root(trigger.origin, AvailableSpace::min_size(), window, cx);
                overlay
            });
            (hitbox, overlay)
        },
        move |trigger, (hitbox, overlay), window, cx| {
            if let Some(mut overlay) = overlay {
                overlay.paint(window, cx);
            }
            let view_id = window.current_view();
            let handle = window.window_handle();
            let spec = TriggerSpec {
                hitbox,
                trigger,
                build,
                view_id,
            };
            let batch: TriggerBatch = {
                let mut staging = AnchoredTips::get(cx).staging.borrow_mut();
                if let Some(BatchPhase::Painting(batch)) = staging.get(&(handle, view_id))
                    && let Some(batch) = batch.upgrade()
                {
                    batch.borrow_mut().push(spec);
                    return;
                }
                // The view's first trigger this frame. Forget the batches
                // whose frame is gone: views no longer drawn, windows closed.
                staging.retain(|_, phase| match phase {
                    BatchPhase::Prepainting => true,
                    BatchPhase::Painting(batch) => batch.strong_count() > 0,
                });
                let batch = Rc::new(RefCell::new(vec![spec]));
                staging.insert(
                    (handle, view_id),
                    BatchPhase::Painting(Rc::downgrade(&batch)),
                );
                batch
            };
            let move_batch = batch.clone();
            window.on_mouse_event(move |_: &MouseMoveEvent, phase, window, cx| {
                if phase == DispatchPhase::Bubble {
                    hover_batch(&move_batch.borrow(), window, cx);
                }
            });
            // The pointer can leave the window from over the trigger, with no
            // move outside it to say so.
            window.on_mouse_event(move |_: &MouseExitEvent, phase, window, cx| {
                if phase == DispatchPhase::Bubble {
                    exit_window(window, cx);
                }
            });
            window.on_mouse_event(move |_: &MouseDownEvent, phase, window, cx| {
                if phase == DispatchPhase::Capture {
                    dismiss_active_if_hovered(window, cx);
                }
            });
            window.on_mouse_event(move |_: &ScrollEvent, phase, window, cx| {
                if phase == DispatchPhase::Capture {
                    dismiss_active_if_hovered(window, cx);
                }
            });
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

/// Starts the delay when the pointer enters a trigger in `batch` and forgets
/// the tip when it leaves. Among overlapping triggers in the batch, the
/// innermost hovered one wins; across batches, `Bubble` runs innermost first
/// and an outer batch yields while an inner active hitbox remains hovered.
fn hover_batch(batch: &[TriggerSpec], window: &mut Window, cx: &mut App) {
    let handle = window.window_handle();
    let mut winner: Option<&TriggerSpec> = None;
    for spec in batch.iter().rev() {
        if !spec.hitbox.is_hovered(window) {
            continue;
        }
        if winner
            .is_none_or(|best| contains(best.trigger, spec.trigger) && best.trigger != spec.trigger)
        {
            winner = Some(spec);
        }
    }
    let Some(hit) = winner else {
        let notify = AnchoredTips::take_active_if(cx, |active| {
            active.window == handle && !active.hitbox.is_hovered(window)
        });
        if let Some(view_id) = notify {
            cx.notify(view_id);
        }
        return;
    };
    let keep = AnchoredTips::get(cx)
        .active
        .borrow()
        .as_ref()
        .is_some_and(|active| {
            active.is(handle, hit.trigger)
                || active.window == handle
                    && active.hitbox.is_hovered(window)
                    && contains(hit.trigger, active.trigger)
        });
    if keep {
        return;
    }
    let prev_notify = AnchoredTips::take_active_if(cx, |_| true);
    if let Some(prev_view) = prev_notify {
        cx.notify(prev_view);
    }
    let delay = TooltipDefaults::global(cx).show_delay();
    let build = hit.build.clone();
    let trigger = hit.trigger;
    let view_id = hit.view_id;
    let hitbox = hit.hitbox.clone();
    let task = window.spawn(cx, async move |cx| {
        cx.background_executor().timer(delay).await;
        cx.update(|window, cx| {
            let due = AnchoredTips::get(cx)
                .active
                .borrow()
                .as_ref()
                .is_some_and(|active| active.is(handle, trigger) && !active.dismissed);
            if due {
                let view = build(window, cx);
                if let Some(active) = AnchoredTips::get(cx).active.borrow_mut().as_mut() {
                    active.view = Some(view);
                }
                cx.notify(view_id);
            }
        })
        .ok();
    });
    let _previous = AnchoredTips::get(cx).active.replace(Some(ActiveTip {
        window: handle,
        view_id,
        trigger,
        hitbox,
        view: None,
        dismissed: false,
        _delay: Some(task),
    }));
}

fn exit_window(window: &mut Window, cx: &mut App) {
    let handle = window.window_handle();
    let notify = AnchoredTips::take_active_if(cx, |active| active.window == handle);
    if let Some(view_id) = notify {
        cx.notify(view_id);
    }
}

fn dismiss_active_if_hovered(window: &mut Window, cx: &mut App) {
    let handle = window.window_handle();
    let target = cx.try_global::<AnchoredTips>().and_then(|tips| {
        tips.active
            .borrow()
            .as_ref()
            .filter(|active| active.window == handle && active.hitbox.is_hovered(window))
            .map(|active| (active.trigger, active.view_id))
    });
    if let Some((trigger, view_id)) = target
        && dismiss(handle, trigger, cx)
    {
        cx.notify(view_id);
    }
}

fn dismiss(window: AnyWindowHandle, trigger: Bounds<Pixels>, cx: &mut App) -> bool {
    let (had_view, _dropped) = {
        let mut active = AnchoredTips::get(cx).active.borrow_mut();
        match active.as_mut() {
            Some(active) if active.is(window, trigger) => {
                active.dismissed = true;
                (
                    active.view.is_some(),
                    (active.view.take(), active._delay.take()),
                )
            }
            _ => return false,
        }
    };
    had_view
}

/// The tip placed on its side of the trigger with the arrow drawn from the
/// edge facing it, at the trigger's center (or as near as the corners allow
/// when the tip is pushed in from the window edge).
fn bubble(
    view: AnyView,
    trigger: Bounds<Pixels>,
    placement: Placement,
    cx: &App,
) -> impl IntoElement {
    let theme = UiTheme::read(cx);
    let fill = theme.colors.foreground;
    let stroke = fill;
    let corner = theme.radius.md;
    let resolved = Rc::new(Cell::new(None));
    let placed = resolved.clone();
    gpui_kit::deferred(
        Positioner::side(trigger)
            .placement(placement)
            .offset(px(ARROW_DEPTH + ARROW_GAP))
            .margin(px(EDGE_MARGIN))
            .on_position(move |position| placed.set(Some(position)))
            .child(
                div()
                    .debug_selector(|| "anchored-tooltip".into())
                    .relative()
                    .child(view)
                    .child(
                        gpui_kit::canvas(
                            |_, _, _| {},
                            move |_, _, window, _| {
                                let Some(ResolvedPosition {
                                    bounds,
                                    placement: Some(placement),
                                }) = resolved.get()
                                else {
                                    return;
                                };
                                paint_arrow(
                                    bounds, placement, trigger, corner, fill, stroke, window,
                                );
                            },
                        )
                        .absolute()
                        .top_0()
                        .left_0()
                        .size_full(),
                    ),
            ),
    )
    .with_priority(TOOLTIP_PRIORITY)
}

fn paint_arrow(
    bubble: Bounds<Pixels>,
    placement: Placement,
    trigger: Bounds<Pixels>,
    corner: Pixels,
    fill: impl Into<Background> + Copy,
    stroke: impl Into<Background> + Copy,
    window: &mut Window,
) {
    let half = px(ARROW_WIDTH / 2.);
    // `edge` is the side facing the trigger and `out` a pixel towards it; the arrow sits at
    // `center` along that side.
    let sideways = matches!(placement, Placement::Left | Placement::Right);
    let (low, high, center) = if sideways {
        (bubble.top(), bubble.bottom(), trigger.center().y)
    } else {
        (bubble.left(), bubble.right(), trigger.center().x)
    };
    let (low, high) = (low + corner + half, high - corner - half);
    let center = if low > high {
        // Too low for the corners; the middle is flat enough.
        (low + high) / 2.
    } else {
        center.clamp(low, high)
    };
    let (edge, out) = match placement {
        Placement::Top => (bubble.bottom(), px(1.)),
        Placement::Bottom => (bubble.top(), px(-1.)),
        Placement::Left => (bubble.right(), px(1.)),
        Placement::Right => (bubble.left(), px(-1.)),
    };
    let at = |along: Pixels, across: Pixels| {
        if sideways {
            point(across, along)
        } else {
            point(along, across)
        }
    };
    // The border-colored triangle, then the fill inset by about a pixel
    // along its slanted sides. Both start a pixel inside the bubble, so the
    // fill covers the bubble's border where the arrow leaves it.
    let triangle = |inset: f32| {
        let base = edge - out;
        let mut path = PathBuilder::fill();
        path.move_to(at(center - half + px(inset), base));
        path.line_to(at(center + half - px(inset), base));
        path.line_to(at(center, edge + out * (ARROW_DEPTH - inset)));
        path.close();
        path.build().ok()
    };
    if let Some(path) = triangle(0.) {
        window.paint_path(path, stroke);
    }
    if let Some(path) = triangle(1.4) {
        window.paint_path(path, fill);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::{IntoElement, Modifiers, Render, Styled, TestAppContext, px};
    use std::time::Duration;

    #[gpui_kit::test]
    fn focus_and_hover_show_tooltip_and_escape_dismisses_it(cx: &mut TestAppContext) {
        struct Probe;
        impl Render for Probe {
            fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
                div()
                    .child(tooltip(
                        "test-tooltip",
                        "Help",
                        Button::new("help").size(px(100.)).child("Help"),
                        window,
                        cx,
                    ))
                    .child(Button::new("after").child("After"))
            }
        }
        cx.update(super::super::theme::init);
        let (_, visual) = cx.add_window_view(|_, _| Probe);
        visual.update(|window, cx| {
            window.activate_window();
            window.draw(cx).clear(cx);
        });
        visual.simulate_mouse_move(
            gpui_kit::point(px(200.), px(200.)),
            None,
            Modifiers::default(),
        );
        visual.simulate_keystrokes("tab");
        visual.executor().advance_clock(Duration::from_millis(550));
        visual.update(|window, cx| window.draw(cx).clear(cx));
        assert!(visual.debug_bounds("tooltip-label").is_some());
        visual.simulate_keystrokes("escape");
        assert!(visual.debug_bounds("tooltip-label").is_none());
        visual.simulate_keystrokes("tab shift-tab");
        visual.executor().advance_clock(Duration::from_millis(550));
        visual.update(|window, cx| window.draw(cx).clear(cx));
        assert!(visual.debug_bounds("tooltip-label").is_some());
        visual.simulate_keystrokes("tab");
        visual.update(|window, cx| window.draw(cx).clear(cx));
        assert!(visual.debug_bounds("tooltip-label").is_none());
        // Hover the first control while keyboard focus stays on the second.
        visual.simulate_mouse_move(
            gpui_kit::point(px(10.), px(10.)),
            None,
            Modifiers::default(),
        );
        visual.executor().advance_clock(Duration::from_millis(550));
        visual.update(|window, cx| window.draw(cx).clear(cx));
        assert!(visual.debug_bounds("tooltip-label").is_some());
        visual.simulate_keystrokes("escape");
        assert!(visual.debug_bounds("tooltip-label").is_none());
    }

    #[gpui_kit::test]
    fn anchored_tooltips_sit_centered_above_and_flip_below_at_the_top(cx: &mut TestAppContext) {
        struct Probe;
        impl Render for Probe {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                div()
                    .size_full()
                    .child(
                        div()
                            .id("top")
                            .absolute()
                            .top(px(0.))
                            .left(px(100.))
                            .size(px(40.))
                            .anchored_tooltip(|_, cx| text_tooltip("Top".into(), cx)),
                    )
                    .child(
                        div()
                            .id("middle")
                            .absolute()
                            .top(px(300.))
                            .left(px(300.))
                            .size(px(40.))
                            .anchored_tooltip(|_, cx| text_tooltip("Middle".into(), cx)),
                    )
            }
        }
        cx.update(super::super::theme::init);
        let (_, visual) = cx.add_window_view(|_, _| Probe);
        visual.update(|window, cx| window.draw(cx).clear(cx));
        let mut show = |at: gpui_kit::Point<Pixels>| {
            visual.simulate_mouse_move(at, None, Modifiers::default());
            visual.executor().advance_clock(Duration::from_millis(550));
            visual.run_until_parked();
            visual.update(|window, cx| window.draw(cx).clear(cx));
            visual.debug_bounds("anchored-tooltip")
        };

        let tip = show(gpui_kit::point(px(320.), px(320.))).expect("shown after the delay");
        assert!(tip.bottom() < px(300.), "{tip:?}");
        assert!((tip.center().x - px(320.)).abs() < px(1.), "{tip:?}");

        let tip = show(gpui_kit::point(px(120.), px(20.))).expect("shown below the top one");
        assert!(tip.top() > px(40.), "{tip:?}");
        assert!((tip.center().x - px(120.)).abs() < px(1.), "{tip:?}");

        visual.simulate_mouse_move(
            gpui_kit::point(px(600.), px(600.)),
            None,
            Modifiers::default(),
        );
        visual.update(|window, cx| window.draw(cx).clear(cx));
        assert!(visual.debug_bounds("anchored-tooltip").is_none());
    }

    #[gpui_kit::test]
    fn anchored_tooltips_hide_when_the_pointer_leaves_the_window(cx: &mut TestAppContext) {
        struct Probe;
        impl Render for Probe {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                div().size_full().child(
                    div()
                        .id("edge")
                        .absolute()
                        .top(px(0.))
                        .left(px(0.))
                        .size(px(40.))
                        .anchored_tooltip(|_, cx| text_tooltip("Edge".into(), cx)),
                )
            }
        }
        cx.update(super::super::theme::init);
        let (_, visual) = cx.add_window_view(|_, _| Probe);
        visual.update(|window, cx| window.draw(cx).clear(cx));
        visual.simulate_mouse_move(gpui_kit::point(px(5.), px(20.)), None, Modifiers::default());
        visual.executor().advance_clock(Duration::from_millis(550));
        visual.run_until_parked();
        visual.update(|window, cx| window.draw(cx).clear(cx));
        assert!(visual.debug_bounds("anchored-tooltip").is_some());

        // Out of the window across its left edge: no move lands outside the
        // trigger first.
        visual.simulate_event(gpui_kit::MouseExitEvent {
            position: gpui_kit::point(px(-1.), px(20.)),
            pressed_button: None,
            modifiers: Modifiers::default(),
        });
        visual.update(|window, cx| window.draw(cx).clear(cx));
        assert!(visual.debug_bounds("anchored-tooltip").is_none());
    }

    #[gpui_kit::test]
    fn anchored_tooltip_before_show_delay_does_not_redraw_on_scroll_click_or_exit(
        cx: &mut TestAppContext,
    ) {
        use std::sync::atomic::{AtomicUsize, Ordering};
        struct Trigger {
            renders: Rc<AtomicUsize>,
        }
        impl Render for Trigger {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                self.renders.fetch_add(1, Ordering::Relaxed);
                div()
                    .id("trigger")
                    .size(px(40.))
                    .anchored_tooltip(|_, cx| text_tooltip("Tip".into(), cx))
            }
        }
        struct Probe {
            trigger: gpui_kit::Entity<Trigger>,
        }
        impl Render for Probe {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                div().size_full().child(
                    div().absolute().top(px(100.)).left(px(100.)).child(
                        self.trigger
                            .clone()
                            .cached(gpui_kit::StyleRefinement::default().size(px(40.))),
                    ),
                )
            }
        }
        cx.update(super::super::theme::init);
        let renders = Rc::new(AtomicUsize::new(0));
        let counter = renders.clone();
        let (_, visual) = cx.add_window_view(move |_, cx| Probe {
            trigger: cx.new(|_| Trigger { renders: counter }),
        });
        visual.update(|window, cx| window.draw(cx).clear(cx));
        let baseline = renders.load(Ordering::Relaxed);

        // Hover enters: starts timer, no view yet.
        visual.simulate_mouse_move(
            gpui_kit::point(px(120.), px(120.)),
            None,
            Modifiers::default(),
        );
        // Leave before delay: should not notify.
        visual.simulate_mouse_move(
            gpui_kit::point(px(300.), px(300.)),
            None,
            Modifiers::default(),
        );
        visual.update(|window, cx| window.draw(cx).clear(cx));
        assert_eq!(renders.load(Ordering::Relaxed), baseline);

        // Re-enter and press before delay: should not notify, and cancels timer.
        visual.simulate_mouse_move(
            gpui_kit::point(px(120.), px(120.)),
            None,
            Modifiers::default(),
        );
        visual.simulate_mouse_down(
            gpui_kit::point(px(120.), px(120.)),
            gpui_kit::MouseButton::Left,
            Modifiers::default(),
        );
        visual.update(|window, cx| window.draw(cx).clear(cx));
        assert_eq!(renders.load(Ordering::Relaxed), baseline);

        // Leave, re-enter, and scroll before delay: should not notify, and cancels timer.
        visual.simulate_mouse_move(
            gpui_kit::point(px(300.), px(300.)),
            None,
            Modifiers::default(),
        );
        visual.simulate_mouse_move(
            gpui_kit::point(px(120.), px(120.)),
            None,
            Modifiers::default(),
        );
        visual.simulate_event(gpui_kit::ScrollEvent {
            position: gpui_kit::point(px(120.), px(120.)),
            delta: gpui_kit::ScrollDelta::Lines(gpui_kit::point(0., 1.)),
            modifiers: Modifiers::default(),
            touch_phase: gpui_kit::TouchPhase::Moved,
            ..Default::default()
        });
        visual.update(|window, cx| window.draw(cx).clear(cx));
        assert_eq!(renders.load(Ordering::Relaxed), baseline);

        // Advance past delay: dismissed tooltip should stay hidden and not notify.
        visual.executor().advance_clock(Duration::from_millis(550));
        visual.run_until_parked();
        visual.update(|window, cx| window.draw(cx).clear(cx));
        assert!(visual.debug_bounds("anchored-tooltip").is_none());
        assert_eq!(renders.load(Ordering::Relaxed), baseline);

        // Leave, re-enter, and let the tooltip appear.
        visual.simulate_mouse_move(
            gpui_kit::point(px(300.), px(300.)),
            None,
            Modifiers::default(),
        );
        visual.simulate_mouse_move(
            gpui_kit::point(px(120.), px(120.)),
            None,
            Modifiers::default(),
        );
        visual.executor().advance_clock(Duration::from_millis(550));
        visual.run_until_parked();
        visual.update(|window, cx| window.draw(cx).clear(cx));
        assert!(visual.debug_bounds("anchored-tooltip").is_some());
        let shown = renders.load(Ordering::Relaxed);
        assert!(shown > baseline);

        // Scrolling while visible DOES notify and hide it.
        visual.simulate_event(gpui_kit::ScrollEvent {
            position: gpui_kit::point(px(120.), px(120.)),
            delta: gpui_kit::ScrollDelta::Lines(gpui_kit::point(0., 1.)),
            modifiers: Modifiers::default(),
            touch_phase: gpui_kit::TouchPhase::Moved,
            ..Default::default()
        });
        visual.update(|window, cx| window.draw(cx).clear(cx));
        assert!(visual.debug_bounds("anchored-tooltip").is_none());
        assert!(renders.load(Ordering::Relaxed) > shown);
    }

    /// A tip that names itself, so a test can tell which trigger won.
    struct Tip(&'static str);
    impl Render for Tip {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let name = self.0;
            div()
                .debug_selector(move || format!("tip-{name}"))
                .size(px(20.))
        }
    }

    fn tip(name: &'static str) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
        move |_, cx| cx.new(|_| Tip(name)).into()
    }

    struct Inner;
    impl Render for Inner {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
                .id("inner")
                .size(px(40.))
                .anchored_tooltip(tip("inner"))
        }
    }

    /// An outer trigger in one view around an inner trigger in another.
    struct Nested(gpui_kit::Entity<Inner>);
    impl Render for Nested {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().size_full().child(
                div()
                    .id("outer")
                    .absolute()
                    .top(px(100.))
                    .left(px(100.))
                    .size(px(120.))
                    .child(self.0.clone())
                    .anchored_tooltip(tip("outer")),
            )
        }
    }

    fn show_at(visual: &mut gpui_kit::VisualTestContext, at: gpui_kit::Point<Pixels>) {
        visual.simulate_mouse_move(at, None, Modifiers::default());
        visual.executor().advance_clock(Duration::from_millis(550));
        visual.run_until_parked();
        visual.update(|window, cx| window.draw(cx).clear(cx));
    }

    /// The inner trigger's tip wins over the one around it, though they are
    /// in different views, and each window keeps its own triggers.
    #[gpui_kit::test]
    fn nested_triggers_across_views_and_windows(cx: &mut TestAppContext) {
        cx.update(super::super::theme::init);
        let mut windows = [(); 2].map(|_| {
            let window = cx.add_window(|_, cx| Nested(cx.new(|_| Inner)));
            gpui_kit::VisualTestContext::from_window(window.into(), cx)
        });
        for visual in &mut windows {
            visual.update(|window, cx| window.draw(cx).clear(cx));
        }
        for visual in &mut windows {
            show_at(visual, gpui_kit::point(px(110.), px(110.)));
            assert!(visual.debug_bounds("tip-inner").is_some(), "inner wins");
            assert!(visual.debug_bounds("tip-outer").is_none());
            show_at(visual, gpui_kit::point(px(200.), px(200.)));
            assert!(visual.debug_bounds("tip-outer").is_some(), "outer alone");
            assert!(visual.debug_bounds("tip-inner").is_none());
            show_at(visual, gpui_kit::point(px(400.), px(400.)));
            assert!(visual.debug_bounds("anchored-tooltip").is_none());
        }
    }

    struct Child(Rc<()>);
    impl Render for Child {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let token = self.0.clone();
            div()
                .id("child")
                .size(px(20.))
                .anchored_tooltip(move |_, cx| {
                    let _ = &token;
                    text_tooltip("Child".into(), cx)
                })
        }
    }

    /// Views whose triggers draw and go, frame after frame.
    struct Churn {
        children: Vec<gpui_kit::Entity<Child>>,
    }
    impl Render for Churn {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
                .size_full()
                .child(
                    div()
                        .id("stays")
                        .size(px(20.))
                        .anchored_tooltip(|_, cx| text_tooltip("Stays".into(), cx)),
                )
                .children(self.children.iter().cloned())
        }
    }

    /// The coordinator keeps a frame's trigger batches only while that frame
    /// is on screen: views that stop drawing triggers leave no entry and no
    /// builder behind.
    #[gpui_kit::test]
    fn the_coordinator_forgets_triggers_that_go(cx: &mut TestAppContext) {
        cx.update(super::super::theme::init);
        let token = Rc::new(());
        let (churn, visual) = cx.add_window_view(|_, _| Churn {
            children: Vec::new(),
        });
        for _ in 0..5 {
            visual.update(|_, cx| {
                churn.update(cx, |churn, cx| {
                    churn.children = (0..3).map(|_| cx.new(|_| Child(token.clone()))).collect();
                    cx.notify();
                })
            });
            visual.update(|window, cx| window.draw(cx).clear(cx));
        }
        let staged = |visual: &mut gpui_kit::VisualTestContext| {
            visual.update(|_, cx| cx.global::<AnchoredTips>().staging.borrow().len())
        };
        assert!(staged(visual) <= 4, "one batch per view drawn now");

        visual.update(|_, cx| {
            churn.update(cx, |churn, cx| {
                churn.children.clear();
                cx.notify();
            })
        });
        visual.update(|window, cx| window.draw(cx).clear(cx));
        visual.update(|_, cx| churn.update(cx, |_, cx| cx.notify()));
        visual.update(|window, cx| window.draw(cx).clear(cx));
        visual.run_until_parked();
        assert_eq!(staged(visual), 1, "only the view still drawing a trigger");
        assert_eq!(
            Rc::strong_count(&token),
            1,
            "no builder of a vanished trigger is kept"
        );
    }
}
