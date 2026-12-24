//! notifications using Kit's toast queue, timers and measured stack.
use super::{
    button::{Button, ButtonSize, ButtonVariant},
    theme::{
        Direction, UiText, UiTheme,
        locale::{self, DirectionalStyled as _},
        primitives::surface,
    },
};
use gpui_icons::{LucideIcon, lucide};
use gpui_kit::base::{
    Toast, ToastManager, ToastMotion, ToastOptions, ToastStack, ToastStackState,
    ToastTransitionStatus,
};
use gpui_kit::{
    Anchor, AnyElement, App, Context, Div, ElementId, FocusHandle, FontWeight,
    InteractiveElement as _, IntoElement, ParentElement as _, Pixels, Render, SharedString, Styled,
    Task, Window, div, px, rgb,
};
use std::rc::Rc;
use std::time::{Duration, Instant};

type ActionHandler = Rc<dyn Fn(&mut Window, &mut App) + 'static>;
type DismissHandler = Rc<dyn Fn(NoticeDismissal, &mut App) + 'static>;
type Media = Rc<dyn Fn(&mut Window, &mut App) -> AnyElement + 'static>;

/// Why a notification left the screen, passed to `Notice::on_dismiss`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NoticeDismissal {
    /// The reader pressed the `action` button.
    Action,
    /// The reader pressed the `cancel` button, such as "Later".
    Cancel,
    /// The reader pressed the close button.
    Close,
    /// The timeout ran out.
    Timeout,
    /// The app called `ToastState::dismiss`.
    Dismissed,
    /// The app pushed another notification with the same ID.
    Replaced,
}

impl NoticeDismissal {
    /// Returns whether the reader dismissed the notification themselves, with
    /// the cancel or close button.
    pub fn by_reader(self) -> bool {
        matches!(self, Self::Cancel | Self::Close)
    }
}

/// Where a stack sits in the window, set for all notifications with
/// `ToastState::set_placement` and for one with `Notice::placement`.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ToastPlacement {
    /// Top left corner; new notifications enter at the top.
    TopLeft,
    /// Top edge, centered.
    TopCenter,
    /// Top right corner.
    TopRight,
    /// Bottom left corner; new notifications enter at the bottom.
    BottomLeft,
    /// Bottom edge, centered.
    BottomCenter,
    /// Bottom right corner, the default.
    #[default]
    BottomRight,
}

impl ToastPlacement {
    /// The corner on screen: left and right are the reading start and end,
    /// so they swap in right-to-left layouts.
    pub fn physical(self, direction: Direction) -> Self {
        if !direction.is_rtl() {
            return self;
        }
        match self {
            Self::TopLeft => Self::TopRight,
            Self::TopRight => Self::TopLeft,
            Self::BottomLeft => Self::BottomRight,
            Self::BottomRight => Self::BottomLeft,
            other => other,
        }
    }

    fn anchor(self) -> Anchor {
        match self {
            Self::TopLeft => Anchor::TopLeft,
            Self::TopCenter => Anchor::TopCenter,
            Self::TopRight => Anchor::TopRight,
            Self::BottomLeft => Anchor::BottomLeft,
            Self::BottomCenter => Anchor::BottomCenter,
            Self::BottomRight => Anchor::BottomRight,
        }
    }

    fn is_top(self) -> bool {
        matches!(self, Self::TopLeft | Self::TopCenter | Self::TopRight)
    }

    /// Where a stack `width` wide starts in a window `viewport` wide, `inset`
    /// from its side.
    fn left(self, viewport: Pixels, width: Pixels, inset: Pixels) -> Pixels {
        match self {
            Self::TopLeft | Self::BottomLeft => inset,
            Self::TopCenter | Self::BottomCenter => (viewport - width) / 2.,
            Self::TopRight | Self::BottomRight => viewport - width - inset,
        }
    }
}

/// One notification: a title, optional description and leading media, up to
/// two buttons and an auto-dismiss timeout.
#[derive(Clone)]
pub struct Notice {
    title: SharedString,
    description: SharedString,
    timeout: Option<Duration>,
    action: Option<(SharedString, ActionHandler)>,
    cancel: Option<SharedString>,
    on_dismiss: Option<DismissHandler>,
    placement: Option<ToastPlacement>,
    media: Option<Media>,
}
impl std::fmt::Debug for Notice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Notice")
            .field("title", &self.title)
            .field("description", &self.description)
            .field("timeout", &self.timeout)
            .field("action", &self.action.as_ref().map(|(label, _)| label))
            .field("cancel", &self.cancel)
            .field("on_dismiss", &self.on_dismiss.is_some())
            .field("placement", &self.placement)
            .field("media", &self.media.is_some())
            .finish()
    }
}
impl Notice {
    /// Creates a notification that dismisses itself after four seconds.
    pub fn new(title: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
            description: SharedString::default(),
            timeout: Some(Duration::from_secs(4)),
            action: None,
            cancel: None,
            on_dismiss: None,
            placement: None,
            media: None,
        }
    }
    pub fn success(title: impl Into<SharedString>) -> Self {
        Self::with_icon(title, LucideIcon::CircleCheck, 0x00c950)
    }
    pub fn error(title: impl Into<SharedString>) -> Self {
        Self::with_icon(title, LucideIcon::OctagonX, 0xfb2c36)
    }
    pub fn info(title: impl Into<SharedString>) -> Self {
        Self::with_icon(title, LucideIcon::Info, 0x00a6f4)
    }
    fn with_icon(title: impl Into<SharedString>, icon: LucideIcon, color: u32) -> Self {
        Self::new(title).media(move |_, cx| {
            lucide(icon)
                .size(UiTheme::read(cx).space(4.))
                .text_color(rgb(color))
        })
    }
    /// Adds a button, such as "Undo", "Retry" or "Show in folder". Pressing it
    /// runs `handler` and dismisses the notification. Hovering the stack
    /// pauses the timeout so the button can be reached.
    pub fn action(
        mut self,
        label: impl Into<SharedString>,
        handler: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        self.action = Some((label.into(), Rc::new(handler)));
        self
    }
    /// Adds a secondary button, such as "Dismiss", that only closes the notification.
    pub fn cancel(mut self, label: impl Into<SharedString>) -> Self {
        self.cancel = Some(label.into());
        self
    }
    /// Runs once when the notification starts to leave, with the reason, so
    /// the app can tell "Later" or the close button apart from the action or
    /// a timeout. It runs after the current update, so it may push again.
    pub fn on_dismiss(mut self, handler: impl Fn(NoticeDismissal, &mut App) + 'static) -> Self {
        self.on_dismiss = Some(Rc::new(handler));
        self
    }
    /// Secondary text below the title.
    pub fn description(mut self, description: impl Into<SharedString>) -> Self {
        self.description = description.into();
        self
    }
    /// Shows this notification at `placement` instead of where
    /// `ToastState::set_placement` puts the others, such as one that needs an
    /// answer at the top while the rest stay in a corner. Each position is a
    /// stack of its own: hovering one spreads it out and pauses its timeouts
    /// alone.
    pub fn placement(mut self, placement: ToastPlacement) -> Self {
        self.placement = Some(placement);
        self
    }
    /// Leads the notification with an element, such as an `Avatar` or an icon,
    /// beside the title and description. It is built again for every frame.
    pub fn media<E: IntoElement>(
        mut self,
        media: impl Fn(&mut Window, &mut App) -> E + 'static,
    ) -> Self {
        self.media = Some(Rc::new(move |window, cx| {
            media(window, cx).into_any_element()
        }));
        self
    }
    /// Dismisses the notification after `timeout`.
    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.timeout = Some(timeout);
        self
    }
    /// Keeps the notification until the user dismisses it.
    pub fn persistent(mut self) -> Self {
        self.timeout = None;
        self
    }
}
/// Poll interval while a hovered stack holds its timers, the only state the
/// manager cannot announce ahead of time.
const PAUSED_POLL: Duration = Duration::from_millis(100);

/// The notifications at one position. Each position keeps its own time, so
/// hovering one holds only what is in it.
struct Stack {
    /// `None` follows `ToastState::set_placement`.
    placement: Option<ToastPlacement>,
    manager: ToastManager<SharedString, Notice>,
    layout: ToastStackState,
    focus: FocusHandle,
    /// When each mounted toast next changes phase, by ID. Entry and exit
    /// transitions end after the motion durations; a shown toast ends when its
    /// timeout runs out, which a hovered stack pushes back.
    deadlines: Vec<(SharedString, Instant)>,
}

impl Stack {
    fn new(placement: Option<ToastPlacement>, motion: ToastMotion, cx: &mut App) -> Self {
        Self {
            placement,
            manager: ToastManager::new(motion),
            layout: Default::default(),
            focus: cx.focus_handle(),
            deadlines: Vec::new(),
        }
    }
    fn contains(&self, id: &str) -> bool {
        self.manager
            .iter()
            .any(|(other, _, phase)| other.as_ref() == id && phase != ToastTransitionStatus::Ending)
    }
    fn set_deadline(&mut self, id: SharedString, at: Instant) {
        self.deadlines.retain(|(other, _)| *other != id);
        self.deadlines.push((id, at));
    }
    /// Keeps the remaining time of shown toasts while the stack is hovered:
    /// their deadlines move with the clock.
    fn hold(&mut self, wait: Duration) {
        if !self.layout.is_expanded() {
            return;
        }
        let shown: Vec<SharedString> = self
            .manager
            .iter()
            .filter(|(_, _, phase)| *phase == ToastTransitionStatus::Present)
            .map(|(id, _, _)| id.clone())
            .collect();
        for (id, at) in &mut self.deadlines {
            if shown.contains(id) {
                *at += wait;
            }
        }
    }
}

/// Own this entity in the application and mount it once above the page content.
pub struct ToastState {
    /// The first is where notifications go that name no position of their own.
    stacks: Vec<Stack>,
    motion: ToastMotion,
    timer: Option<Task<()>>,
    placement: ToastPlacement,
    inset: Option<(Pixels, Pixels)>,
    placement_insets: Vec<(ToastPlacement, (Pixels, Pixels))>,
}
impl ToastState {
    /// Creates an empty notification queue and its focus handle.
    pub fn new(cx: &mut Context<Self>) -> Self {
        let motion = ToastMotion::sonner();
        Self {
            stacks: vec![Stack::new(None, motion, cx)],
            motion,
            timer: None,
            placement: ToastPlacement::default(),
            inset: None,
            placement_insets: Vec::new(),
        }
    }
    /// Moves the stack to another corner or edge of the window. Notifications
    /// with a `Notice::placement` of their own stay where they are.
    pub fn set_placement(&mut self, placement: ToastPlacement, cx: &mut Context<Self>) {
        self.placement = placement;
        // One position is one stack: what is already there joins it.
        let there = self
            .stacks
            .iter()
            .position(|stack| stack.placement == Some(placement));
        if let Some(there) = there {
            let there = self.stacks.remove(there);
            for (id, notice, phase) in there.manager.iter() {
                if phase != ToastTransitionStatus::Ending {
                    self.enter(0, id.clone(), notice.clone(), Instant::now(), cx);
                }
            }
            self.schedule(cx);
        }
        cx.notify();
    }
    /// Sets the stack's distance from the window's side and from its top or
    /// bottom edge, such as to clear a composer. The default is 16px each.
    pub fn set_inset(&mut self, horizontal: Pixels, vertical: Pixels, cx: &mut Context<Self>) {
        self.inset = Some((horizontal, vertical));
        cx.notify();
    }
    /// Sets the distance from the window's side and from its top or bottom
    /// edge for one position, such as to keep `TopCenter` below a title bar.
    /// It comes before `set_inset`, which only moves the stack that
    /// `set_placement` places; other positions start 16px from the edges.
    pub fn set_placement_inset(
        &mut self,
        placement: ToastPlacement,
        horizontal: Pixels,
        vertical: Pixels,
        cx: &mut Context<Self>,
    ) {
        let inset = (horizontal, vertical);
        if self.placement_insets.contains(&(placement, inset)) {
            return;
        }
        self.placement_insets
            .retain(|(other, _)| *other != placement);
        self.placement_insets.push((placement, inset));
        cx.notify();
    }
    /// Returns whether a notification with this ID is queued or on screen and
    /// not already leaving.
    pub fn contains(&self, id: &str) -> bool {
        self.stacks.iter().any(|stack| stack.contains(id))
    }
    /// Replaces an existing ID or adds a new notification. A replacement with
    /// another `Notice::placement` moves there.
    pub fn push(&mut self, id: impl Into<SharedString>, notice: Notice, cx: &mut Context<Self>) {
        let id = id.into();
        let own = notice
            .placement
            .filter(|placement| *placement != self.placement);
        let index = self.stacks.iter().position(|stack| stack.placement == own);
        let index = index.unwrap_or_else(|| {
            self.stacks.push(Stack::new(own, self.motion, cx));
            self.stacks.len() - 1
        });
        let now = Instant::now();
        for other in (0..self.stacks.len()).filter(|other| *other != index) {
            self.leave(other, &id, NoticeDismissal::Replaced, now, cx);
        }
        self.enter(index, id, notice, now, cx);
        self.schedule(cx);
        cx.notify();
    }
    fn enter(
        &mut self,
        index: usize,
        id: SharedString,
        notice: Notice,
        now: Instant,
        cx: &mut App,
    ) {
        let timeout = notice.timeout;
        let stack = &mut self.stacks[index];
        let showing = stack.contains(&id);
        let replaced = stack
            .manager
            .push(id.clone(), notice, ToastOptions { timeout }, now);
        if let Some(replaced) = replaced.filter(|_| showing) {
            Self::notify_dismissed(&replaced, NoticeDismissal::Replaced, cx);
        }
        stack.set_deadline(id, now + self.motion.duration);
    }
    /// Removes the notification with this ID.
    pub fn dismiss(&mut self, id: &SharedString, cx: &mut Context<Self>) {
        self.dismiss_with(id, NoticeDismissal::Dismissed, cx);
    }
    fn dismiss_with(&mut self, id: &SharedString, reason: NoticeDismissal, cx: &mut Context<Self>) {
        let now = Instant::now();
        let mut changed = false;
        for index in 0..self.stacks.len() {
            changed |= self.leave(index, id, reason, now, cx);
        }
        if changed {
            self.schedule(cx);
            cx.notify();
        }
    }
    /// Starts a notification's exit from one stack; `false` if it is not there
    /// or already leaving.
    fn leave(
        &mut self,
        index: usize,
        id: &SharedString,
        reason: NoticeDismissal,
        now: Instant,
        cx: &mut App,
    ) -> bool {
        let stack = &mut self.stacks[index];
        if !stack.manager.dismiss(id, now) {
            return false;
        }
        if let Some(notice) = stack.manager.get(id) {
            Self::notify_dismissed(notice, reason, cx);
        }
        stack.set_deadline(id.clone(), now + self.motion.exit_duration);
        true
    }
    fn notify_dismissed(notice: &Notice, reason: NoticeDismissal, cx: &mut App) {
        if let Some(handler) = notice.on_dismiss.clone() {
            cx.defer(move |cx| handler(reason, cx));
        }
    }
    /// Moves the managers' clocks forward and records when each next needs to
    /// move.
    fn advance(&mut self, now: Instant, cx: &mut Context<Self>) {
        for stack in &mut self.stacks {
            let paused = stack.layout.is_expanded();
            let advance = stack.manager.advance(now, paused);
            for id in advance.presented {
                match stack.manager.get(&id).and_then(|notice| notice.timeout) {
                    Some(timeout) => stack.set_deadline(id, now + timeout),
                    None => stack.deadlines.retain(|(other, _)| *other != id),
                }
            }
            for id in advance.ending {
                if let Some(notice) = stack.manager.get(&id) {
                    Self::notify_dismissed(notice, NoticeDismissal::Timeout, cx);
                }
                stack.set_deadline(id, now + self.motion.exit_duration);
            }
            for (id, _) in &advance.removed {
                stack.deadlines.retain(|(other, _)| other != id);
            }
            if !advance.removed.is_empty() && stack.manager.is_empty() {
                // An empty stack is not drawn, so it would never hear that the
                // pointer left and would hold the next notification.
                stack.layout = ToastStackState::default();
            }
            if advance.changed {
                cx.notify();
            }
        }
    }
    /// Sleeps until the next deadline, or polls while a hover pauses the timers.
    fn schedule(&mut self, cx: &mut Context<Self>) {
        let now = Instant::now();
        let deadlines = self.stacks.iter().flat_map(|stack| &stack.deadlines);
        let Some(next) = deadlines.map(|(_, at)| *at).min() else {
            self.timer = None;
            return;
        };
        let held = self
            .stacks
            .iter()
            .any(|stack| stack.layout.is_expanded() && !stack.deadlines.is_empty());
        let mut wait = next.saturating_duration_since(now) + Duration::from_millis(1);
        if held {
            wait = PAUSED_POLL;
        }
        self.timer = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(wait).await;
            this.update(cx, |state, cx| {
                let now = Instant::now();
                for stack in &mut state.stacks {
                    stack.hold(wait);
                }
                state.advance(now, cx);
                state.schedule(cx);
            })
            .ok();
        }));
    }
    /// Returns whether the notification queue is empty.
    pub fn is_empty(&self) -> bool {
        self.stacks.iter().all(|stack| stack.manager.is_empty())
    }
    fn insets(&self, stack: &Stack, theme: &UiTheme) -> (Pixels, Pixels) {
        let placement = stack.placement.unwrap_or(self.placement);
        let own = self
            .placement_insets
            .iter()
            .find(|(at, _)| *at == placement);
        own.map(|(_, inset)| *inset)
            .or(self.inset.filter(|_| stack.placement.is_none()))
            .unwrap_or((theme.space(6.), theme.space(6.)))
    }
    /// One position's notifications, `width` wide and not placed yet.
    fn stack(
        &self,
        index: usize,
        placement: ToastPlacement,
        width: Pixels,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> ToastStack {
        let theme = UiTheme::read(cx).clone();
        let colors = theme.colors;
        let dir = theme.direction;
        let close_label = locale::text(cx, UiText::CloseNotification);
        let part = &self.stacks[index];
        let key = part.placement.map_or(0, |placement| 1 + placement as usize);
        let mut stack = ToastStack::new(("toasts", key), part.layout.clone())
            .placement(placement.anchor())
            .focus_handle(part.focus.clone())
            .w(width);
        let front = part.manager.visible(3).last().map(|(id, ..)| id.clone());
        for (id, notice, phase) in part.manager.visible(3) {
            // Those behind it only show an edge until the stack spreads out.
            let closable = part.layout.is_expanded() || front.as_ref() == Some(id);
            let dismiss = id.clone();
            let state = cx.entity().downgrade();
            let button = |key: &'static str,
                          label: SharedString,
                          variant: ButtonVariant,
                          reason: NoticeDismissal,
                          handler: Option<ActionHandler>| {
                let dismiss = id.clone();
                let state = state.clone();
                Button::new(ElementId::from((ElementId::from(id.clone()), key)))
                    .variant(variant)
                    .size(ButtonSize::Xs)
                    .label(label)
                    .on_click(move |_, window, cx| {
                        if let Some(handler) = &handler {
                            handler(window, cx);
                        }
                        state
                            .update(cx, |state, cx| state.dismiss_with(&dismiss, reason, cx))
                            .ok();
                    })
            };
            // In tab order the buttons come before the close button.
            let buttons = (notice.action.is_some() || notice.cancel.is_some()).then(|| {
                div()
                    .flex_row_in(dir)
                    .items_center()
                    .gap(theme.space(2.))
                    .pt(theme.space(2.))
                    .children(notice.action.clone().map(|(label, handler)| {
                        button(
                            "action",
                            label,
                            ButtonVariant::Default,
                            NoticeDismissal::Action,
                            Some(handler),
                        )
                    }))
                    .children(notice.cancel.clone().map(|label| {
                        button(
                            "cancel",
                            label,
                            ButtonVariant::Outline,
                            NoticeDismissal::Cancel,
                            None,
                        )
                    }))
            });
            let close = Button::new(ElementId::from((ElementId::from(id.clone()), "close")))
                .aria_label(close_label.clone())
                .variant(ButtonVariant::Ghost)
                .absolute()
                .top(-theme.space(1.75))
                .inset_start(dir, -theme.space(1.75))
                .size(ButtonSize::IconXs)
                .w(theme.space(5.))
                .h(theme.space(5.))
                .rounded_full()
                .border_color(colors.border)
                .bg(colors.popover)
                .on_click(move |_, _, cx| {
                    state
                        .update(cx, |state, cx| {
                            state.dismiss_with(&dismiss, NoticeDismissal::Close, cx)
                        })
                        .ok();
                })
                .child(
                    lucide(LucideIcon::X)
                        .size(theme.space(3.))
                        .text_color(colors.popover_foreground),
                );
            // One leaving a position can meet its replacement in another.
            let presence = super::theme::presence(
                ElementId::from((
                    ElementId::from((ElementId::from(id.clone()), "presence")),
                    key.to_string(),
                )),
                phase != ToastTransitionStatus::Ending,
                window,
                cx,
            );
            let toast = Toast::new(id.clone())
                .transition_status(phase)
                .relative()
                .occlude()
                .w_full();
            // An empty description keeps its line, as notices without media
            // always had it; beside media the buttons move up.
            let described = notice.media.is_none() || !notice.description.is_empty();
            let text = |content: Div| {
                content
                    .flex()
                    .flex_col()
                    .gap(theme.space(0.5))
                    .text_size(theme.text(13.))
                    .child(
                        div()
                            .font_weight(FontWeight::MEDIUM)
                            .line_height(theme.text(19.5))
                            .child(notice.title.clone()),
                    )
                    .children(described.then(|| {
                        div()
                            .line_height(theme.text(18.2))
                            .text_color(colors.muted_foreground)
                            .child(notice.description.clone())
                    }))
                    .children(buttons)
            };
            let content = match &notice.media {
                Some(media) => div()
                    .flex_row_in(dir)
                    .items_center()
                    .gap(theme.space(2.5))
                    .child(div().flex_shrink_0().child(media(window, cx)))
                    .child(text(div().flex_1().min_w_0())),
                None => text(div()),
            };
            let toast = surface::toast(toast, &theme)
                .p(theme.space(4.))
                .opacity(presence.progress)
                .child(content)
                .children(closable.then_some(close));
            stack = stack.item(id.clone(), toast);
        }
        stack
    }
    /// The stacks along the top or the bottom edge. Where two would lie over
    /// each other, as on a phone, they follow one another away from the edge,
    /// with the notifications that named no position of their own last.
    fn edge(&self, top: bool, window: &mut Window, cx: &mut Context<Self>) -> Vec<Div> {
        let theme = UiTheme::read(cx).clone();
        let viewport = window.viewport_size();
        let gap = theme.space(4.);
        let mut placed: Vec<(usize, ToastPlacement, Pixels, Pixels, Pixels)> = Vec::new();
        for (index, stack) in self.stacks.iter().enumerate() {
            let placement = stack.placement.unwrap_or(self.placement);
            if placement.is_top() != top || stack.manager.is_empty() {
                continue;
            }
            let (inset_x, inset_y) = self.insets(stack, &theme);
            let width = (viewport.width - inset_x * 2.).min(theme.space(89.));
            let placement = placement.physical(theme.direction);
            let left = placement.left(viewport.width, width, inset_x);
            placed.push((index, placement, left, width, inset_y));
        }
        // The first stack is the one without a position of its own.
        placed.sort_by_key(|(index, ..)| *index == 0);
        let crowded = placed
            .iter()
            .enumerate()
            .any(|(at, (_, _, left, width, _))| {
                placed[at + 1..]
                    .iter()
                    .any(|(_, _, other, other_width, _)| {
                        *left < *other + *other_width + gap && *other < *left + *width + gap
                    })
            });
        let at_edge = |part: Div, inset: Pixels| {
            let part = part.absolute();
            if top {
                part.top(inset)
            } else {
                part.bottom(inset)
            }
        };
        if !crowded {
            return placed
                .into_iter()
                .map(|(index, placement, left, width, inset)| {
                    let stack = self.stack(index, placement, width, window, cx);
                    at_edge(div(), inset).left(left).child(stack)
                })
                .collect();
        }
        let inset = placed.first().map_or(px(0.), |(.., inset)| *inset);
        if !top {
            placed.reverse();
        }
        let mut column = at_edge(div(), inset).left_0().flex().flex_col().gap(gap);
        for (index, placement, left, width, _) in placed {
            let stack = self.stack(index, placement, width, window, cx);
            column = column.child(div().ml(left).child(stack));
        }
        vec![column]
    }
}
impl Render for ToastState {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let viewport = window.viewport_size();
        // In tab order the top comes before the bottom, as on screen.
        let top = self.edge(true, window, cx);
        let bottom = self.edge(false, window, cx);
        gpui_kit::deferred(
            gpui_kit::anchored()
                .position(gpui_kit::point(px(0.), px(0.)))
                .child(
                    div()
                        .w(viewport.width)
                        .h(viewport.height)
                        .children(top)
                        .children(bottom),
                ),
        )
        .with_priority(20)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::{AppContext as _, TestAppContext};

    fn phases(state: &ToastState) -> Vec<(SharedString, ToastTransitionStatus)> {
        state.stacks[0]
            .manager
            .iter()
            .map(|(id, _, phase)| (id.clone(), phase))
            .collect()
    }

    #[gpui_kit::test]
    fn notices_present_time_out_and_leave_on_their_deadlines(cx: &mut TestAppContext) {
        cx.update(super::super::theme::init);
        let state = cx.update(|cx| cx.new(ToastState::new));
        state.update(cx, |state, cx| {
            state.push(
                "saved",
                Notice::new("Saved").timeout(Duration::from_secs(2)),
                cx,
            );
            state.push("pinned", Notice::new("Pinned").persistent(), cx);
            // Read the clock after pushing: a push starts its timers from
            // the real clock, and on a slow runner a clock read before it
            // falls short of the entry motion's deadline.
            let start = Instant::now();
            assert_eq!(
                state.stacks[0].deadlines.len(),
                2,
                "both wait for their entry motion"
            );
            assert!(state.timer.is_some());

            state.advance(start + Duration::from_millis(401), cx);
            assert!(
                phases(state)
                    .iter()
                    .all(|(_, phase)| *phase == ToastTransitionStatus::Present)
            );
            // Only the timed notice still has a deadline.
            assert_eq!(state.stacks[0].deadlines.len(), 1);
            assert_eq!(state.stacks[0].deadlines[0].0, "saved");

            state.advance(start + Duration::from_millis(2402), cx);
            assert_eq!(
                phases(state),
                [
                    ("saved".into(), ToastTransitionStatus::Ending),
                    ("pinned".into(), ToastTransitionStatus::Present)
                ]
            );
            state.advance(start + Duration::from_millis(2603), cx);
            assert_eq!(
                phases(state),
                [("pinned".into(), ToastTransitionStatus::Present)]
            );
            assert!(state.stacks[0].deadlines.is_empty());

            state.dismiss(&"pinned".into(), cx);
            assert_eq!(state.stacks[0].deadlines.len(), 1);
            state.advance(start + Duration::from_millis(2804), cx);
            assert!(state.is_empty());
            state.schedule(cx);
            assert!(state.timer.is_none(), "nothing left to wait for");
        });
    }

    /// Tab from the stack reaches a notice's action before its close button,
    /// and pressing it runs the handler and dismisses the notice
    /// (karyalabs/gpuicn#95).
    #[gpui_kit::test]
    fn an_action_runs_and_dismisses_its_notice(cx: &mut TestAppContext) {
        use gpui_kit::{KeyDownEvent, KeyUpEvent, Keystroke};
        cx.update(super::super::theme::init);
        let ran = Rc::new(std::cell::Cell::new(0));
        let count = ran.clone();
        let (state, cx) = cx.add_window_view(|window, cx| {
            window.activate_window();
            ToastState::new(cx)
        });
        state.update(cx, |state, cx| {
            state.push(
                "download",
                Notice::new("review-notes.pdf")
                    .description("Saved to Downloads")
                    .persistent()
                    .action("Show in folder", move |_, _| count.set(count.get() + 1))
                    .cancel("Dismiss"),
                cx,
            )
        });
        cx.update(|window, cx| window.draw(cx).clear(cx));
        cx.update(|window, cx| {
            let focus = state.read(cx).stacks[0].focus.clone();
            focus.focus(window, cx);
            window.draw(cx).clear(cx);
        });
        cx.simulate_keystrokes("tab");
        cx.update(|window, cx| window.draw(cx).clear(cx));
        let keystroke = Keystroke::parse("enter").unwrap();
        cx.simulate_event(KeyDownEvent {
            keystroke: keystroke.clone(),
            is_held: false,
            prefer_character_input: false,
        });
        cx.simulate_event(KeyUpEvent { keystroke });
        assert_eq!(ran.get(), 1, "the action ran");
        state.update(cx, |state, _| {
            assert!(
                state.stacks[0]
                    .manager
                    .iter()
                    .all(|(_, _, phase)| phase == ToastTransitionStatus::Ending),
                "the notice is leaving"
            );
        });
    }

    type Reasons = Rc<std::cell::RefCell<Vec<(&'static str, NoticeDismissal)>>>;

    fn record(reasons: &Reasons, id: &'static str) -> impl Fn(NoticeDismissal, &mut App) + use<> {
        let reasons = reasons.clone();
        move |reason, _| reasons.borrow_mut().push((id, reason))
    }

    /// The app hears why each notice left and can ask whether one is still
    /// showing (karyalabs/gpuicn#122).
    #[gpui_kit::test]
    fn on_dismiss_reports_timeouts_replacements_and_dismissals(cx: &mut TestAppContext) {
        cx.update(super::super::theme::init);
        let reasons = Reasons::default();
        let state = cx.update(|cx| cx.new(ToastState::new));
        state.update(cx, |state, cx| {
            state.push(
                "saved",
                Notice::new("Saved")
                    .timeout(Duration::from_secs(2))
                    .on_dismiss(record(&reasons, "saved")),
                cx,
            );
            state.push(
                "update",
                Notice::new("Update ready")
                    .persistent()
                    .on_dismiss(record(&reasons, "first update")),
                cx,
            );
            assert!(state.contains("saved") && state.contains("update"));
            assert!(!state.contains("other"));
            // Pushing the same ID again replaces the notice.
            state.push(
                "update",
                Notice::new("Update ready")
                    .persistent()
                    .on_dismiss(record(&reasons, "update")),
                cx,
            );
            // After the pushes, which start their timers from the real
            // clock.
            let start = Instant::now();
            state.advance(start + Duration::from_millis(401), cx);
            state.advance(start + Duration::from_millis(2402), cx);
            assert!(
                !state.contains("saved"),
                "a leaving notice no longer counts"
            );
            assert!(state.contains("update"));
            state.dismiss(&"update".into(), cx);
            assert!(!state.contains("update"));
            // A second dismissal of a leaving notice reports nothing.
            state.dismiss(&"update".into(), cx);
        });
        let reported = reasons.borrow().clone();
        assert_eq!(
            reported,
            [
                ("first update", NoticeDismissal::Replaced),
                ("saved", NoticeDismissal::Timeout),
                ("update", NoticeDismissal::Dismissed),
            ]
        );
    }

    /// "Later" and the close button report that the reader dismissed the
    /// notice, which the action does not (karyalabs/gpuicn#122).
    #[gpui_kit::test]
    fn buttons_report_which_one_dismissed_the_notice(cx: &mut TestAppContext) {
        use gpui_kit::{KeyDownEvent, KeyUpEvent, Keystroke};
        cx.update(super::super::theme::init);
        let reasons = Reasons::default();
        let (state, cx) = cx.add_window_view(|window, cx| {
            window.activate_window();
            ToastState::new(cx)
        });
        let press = |cx: &mut gpui_kit::VisualTestContext, tabs: usize| {
            cx.update(|window, cx| {
                let focus = state.read(cx).stacks[0].focus.clone();
                focus.focus(window, cx);
                window.draw(cx).clear(cx);
            });
            for _ in 0..tabs {
                cx.simulate_keystrokes("tab");
                cx.update(|window, cx| window.draw(cx).clear(cx));
            }
            let keystroke = Keystroke::parse("enter").unwrap();
            cx.simulate_event(KeyDownEvent {
                keystroke: keystroke.clone(),
                is_held: false,
                prefer_character_input: false,
            });
            cx.simulate_event(KeyUpEvent { keystroke });
        };
        let notice = |id: &'static str| {
            Notice::new("Update ready")
                .persistent()
                .action("Restart to update", |_, _| {})
                .cancel("Later")
                .on_dismiss(record(&reasons, id))
        };
        // Tab order: action, cancel, close.
        for (id, tabs) in [("action", 1), ("later", 2), ("close", 3)] {
            state.update(cx, |state, cx| state.push(id, notice(id), cx));
            cx.update(|window, cx| window.draw(cx).clear(cx));
            press(cx, tabs);
            cx.run_until_parked();
            assert!(!state.read_with(cx, |state, _| state.contains(id)));
            // Let the notice leave so the next one is alone in the stack.
            state.update(cx, |state, cx| {
                state.advance(Instant::now() + Duration::from_secs(1), cx)
            });
        }
        let reported = reasons.borrow().clone();
        assert_eq!(
            reported,
            [
                ("action", NoticeDismissal::Action),
                ("later", NoticeDismissal::Cancel),
                ("close", NoticeDismissal::Close),
            ]
        );
        assert!(NoticeDismissal::Cancel.by_reader() && !NoticeDismissal::Action.by_reader());
    }

    type Bounds = gpui_kit::Bounds<Pixels>;

    /// A window this wide with the state in it.
    fn window(
        cx: &mut TestAppContext,
        width: f32,
    ) -> (
        gpui_kit::Entity<ToastState>,
        &mut gpui_kit::VisualTestContext,
    ) {
        cx.update(super::super::theme::init);
        let (state, cx) = cx.add_window_view(|window, cx| {
            window.activate_window();
            ToastState::new(cx)
        });
        cx.simulate_resize(gpui_kit::size(px(width), px(800.)));
        (state, cx)
    }

    fn draw(cx: &mut gpui_kit::VisualTestContext) {
        // Measured on the first frame, placed on the next.
        for _ in 0..3 {
            cx.update(|window, cx| window.draw(cx).clear(cx));
        }
    }

    /// A notice whose media, 20px square, says where it is.
    fn marked(title: &'static str) -> Notice {
        Notice::new(title)
            .persistent()
            .media(move |_, _| div().size(px(20.)).debug_selector(move || title.into()))
    }

    fn at(cx: &mut gpui_kit::VisualTestContext, title: &'static str) -> Bounds {
        cx.debug_bounds(title)
            .unwrap_or_else(|| panic!("{title} is not shown"))
    }

    /// A notice goes to its own position and leaves the others where
    /// `set_placement` has them, each with its own inset.
    #[gpui_kit::test]
    fn a_notice_shows_at_its_own_position(cx: &mut TestAppContext) {
        let (state, cx) = window(cx, 1280.);
        state.update(cx, |state, cx| {
            state.set_placement_inset(ToastPlacement::TopCenter, px(16.), px(48.), cx);
            state.push("saved", marked("saved"), cx);
            state.push(
                "question",
                marked("question").placement(ToastPlacement::TopCenter),
                cx,
            );
        });
        draw(cx);
        let (saved, question) = (at(cx, "saved"), at(cx, "question"));
        // 356px wide and 24px from the corner, 16px of padding and a 1px border.
        assert_eq!(saved.left(), px(1280. - 24. - 356. + 17.));
        assert!(saved.top() > px(600.), "{saved:?}");
        // In the middle, below the inset.
        assert_eq!(question.left(), px(462. + 17.));
        assert_eq!(question.top(), px(48. + 17.));

        // The inset of the stack that `set_placement` places is its own.
        state.update(cx, |state, cx| state.set_inset(px(40.), px(120.), cx));
        draw(cx);
        assert_eq!(at(cx, "saved").left(), px(1280. - 40. - 356. + 17.));
        assert_eq!(at(cx, "question"), question);
    }

    /// Each position is a stack: hovering one spreads it out and holds its
    /// timeouts, and the other's go on.
    #[gpui_kit::test]
    fn hovering_one_position_holds_only_its_own_timeouts(cx: &mut TestAppContext) {
        let (state, cx) = window(cx, 1280.);
        let timed = |title| marked(title).timeout(Duration::from_secs(2));
        state.update(cx, |state, cx| {
            for id in ["one", "two"] {
                state.push(id, timed(id), cx);
            }
            for id in ["three", "four"] {
                let notice = timed(id).placement(ToastPlacement::TopCenter);
                state.push(id, notice, cx);
            }
        });
        draw(cx);
        let start = Instant::now();
        state.update(cx, |state, cx| {
            state.advance(start + Duration::from_millis(401), cx)
        });
        let over = at(cx, "four").center();
        cx.simulate_mouse_move(over, None, gpui_kit::Modifiers::default());
        draw(cx);
        state.update(cx, |state, cx| {
            let expanded = |index: usize| state.stacks[index].layout.is_expanded();
            assert!(!expanded(0) && expanded(1));
            state.advance(start + Duration::from_millis(2402), cx);
            assert!(!state.contains("one") && !state.contains("two"));
            assert!(state.contains("three") && state.contains("four"));
        });
        // Closed under the pointer: the next one there is not held.
        state.update(cx, |state, cx| {
            for id in ["three", "four"] {
                state.dismiss(&id.into(), cx);
            }
            state.advance(Instant::now() + Duration::from_secs(9), cx);
            assert!(state.is_empty());
            assert!(!state.stacks[1].layout.is_expanded());
        });
    }

    /// An ID is one notice wherever it shows: pushing it with another
    /// position moves it, and dismissing it needs no position.
    #[gpui_kit::test]
    fn an_id_moves_between_positions(cx: &mut TestAppContext) {
        let (state, cx) = window(cx, 1280.);
        let reasons = Reasons::default();
        state.update(cx, |state, cx| {
            state.push(
                "call",
                marked("corner").on_dismiss(record(&reasons, "corner")),
                cx,
            );
            state.push(
                "call",
                marked("top")
                    .placement(ToastPlacement::TopCenter)
                    .on_dismiss(record(&reasons, "top")),
                cx,
            );
            assert!(state.contains("call"));
        });
        draw(cx);
        state.update(cx, |state, cx| {
            // The old one has left and the new one stays.
            state.advance(Instant::now() + Duration::from_millis(300), cx);
            assert!(state.stacks[0].manager.is_empty() && state.contains("call"));
            state.dismiss(&"call".into(), cx);
            assert!(!state.contains("call"));
        });
        assert_eq!(
            *reasons.borrow(),
            [
                ("corner", NoticeDismissal::Replaced),
                ("top", NoticeDismissal::Dismissed),
            ]
        );
    }

    /// Moving all notices to where one already is makes them one stack.
    #[gpui_kit::test]
    fn one_position_is_one_stack(cx: &mut TestAppContext) {
        let (state, cx) = window(cx, 1280.);
        let reasons = Reasons::default();
        state.update(cx, |state, cx| {
            state.push("corner", marked("corner"), cx);
            state.push(
                "top",
                marked("top")
                    .placement(ToastPlacement::TopCenter)
                    .on_dismiss(record(&reasons, "top")),
                cx,
            );
            state.set_placement(ToastPlacement::TopCenter, cx);
            assert_eq!(state.stacks.len(), 1);
            state.push(
                "next",
                marked("next").placement(ToastPlacement::TopCenter),
                cx,
            );
            assert_eq!(state.stacks.len(), 1);
            assert!(
                ["corner", "top", "next"]
                    .iter()
                    .all(|id| state.contains(id))
            );
        });
        draw(cx);
        assert!(reasons.borrow().is_empty(), "nothing was dismissed");
    }

    /// Where two positions on one edge would lie over each other they follow
    /// one another, the named one at the edge.
    #[gpui_kit::test]
    fn positions_that_meet_on_a_phone_do_not_overlap(cx: &mut TestAppContext) {
        for (all, own) in [
            (ToastPlacement::TopLeft, ToastPlacement::TopCenter),
            (ToastPlacement::BottomCenter, ToastPlacement::BottomRight),
        ] {
            let (state, cx) = window(cx, 390.);
            state.update(cx, |state, cx| {
                state.set_placement(all, cx);
                state.push("other", marked("other"), cx);
                state.push("own", marked("own").placement(own), cx);
            });
            draw(cx);
            // Let the stacks settle at their measured heights.
            for _ in 0..3 {
                cx.executor().advance_clock(Duration::from_secs(1));
                draw(cx);
            }
            let (other, own_at) = (at(cx, "other"), at(cx, "own"));
            assert_eq!(other.left(), own_at.left(), "both span the window");
            let apart = if own.is_top() {
                assert_eq!(own_at.top(), px(41.));
                other.top() - own_at.top()
            } else {
                own_at.top() - other.top()
            };
            // A notice of 20px in 17px of padding and border, and the gap.
            assert_eq!(apart, px(54. + 16.), "{own:?}");
        }
    }

    /// Beside media a missing description leaves no gap over the buttons.
    #[gpui_kit::test]
    fn media_without_a_description_leaves_no_gap(cx: &mut TestAppContext) {
        use gpui_kit::test::TestQueryExt as _;
        let (state, cx) = window(cx, 1280.);
        let mut button = |id: &'static str, description: &'static str| {
            state.update(cx, |state, cx| {
                let notice = marked(id).description(description).action(id, |_, _| {});
                let notice = notice.placement(ToastPlacement::TopCenter);
                state.push("one", notice, cx)
            });
            draw(cx);
            let media = at(cx, id);
            let button = cx.update(|window, _| window.find_by_label(id).bounds());
            button.top() - media.top()
        };
        let (bare, described) = (button("bare", ""), button("described", "More"));
        assert!(described > bare + px(9.), "{described} {bare}");
    }

    /// The top's controls come before the bottom's in tab order, and each
    /// notice is an alert whose media does not get in the way.
    #[gpui_kit::test]
    fn tab_goes_from_the_top_to_the_bottom(cx: &mut TestAppContext) {
        use gpui_kit::test::TestQueryExt as _;
        let (state, cx) = window(cx, 1280.);
        let pressed: Rc<std::cell::RefCell<Vec<&'static str>>> = Rc::default();
        state.update(cx, |state, cx| {
            for (id, placement) in [("bottom", None), ("top", Some(ToastPlacement::TopCenter))] {
                let log = pressed.clone();
                let mut notice = marked(id).action(id, move |_, _| log.borrow_mut().push(id));
                notice.placement = placement;
                state.push(id, notice, cx);
            }
        });
        draw(cx);
        let alerts = cx.update(|window, _| {
            let all = window.elements();
            all.iter()
                .filter(|element| element.role() == Some(gpui_kit::Role::Alert))
                .count()
        });
        assert_eq!(alerts, 2);
        // From nowhere: the top's action and close, then the bottom's action.
        for tabs in [1, 2] {
            for _ in 0..tabs {
                cx.simulate_keystrokes("tab");
                draw(cx);
            }
            let keystroke = gpui_kit::Keystroke::parse("enter").unwrap();
            cx.simulate_event(gpui_kit::KeyDownEvent {
                keystroke: keystroke.clone(),
                is_held: false,
                prefer_character_input: false,
            });
            cx.simulate_event(gpui_kit::KeyUpEvent { keystroke });
            draw(cx);
        }
        assert_eq!(*pressed.borrow(), ["top", "bottom"]);
    }
}
