//! selection controls with Kit editor state, semantics and popup positioning.
use super::{
    field::FieldControl,
    input::{Input, InputEvent, InputState},
    tag::Tag,
    theme::{
        UiText, UiTheme, apply_style, locale,
        primitives::{control, focus, surface},
    },
};
use gpui_icons::{LucideIcon, lucide};
use gpui_kit::base::TestSupportExt as _;
use gpui_kit::base::{
    Button, ElementExt as _, Placement, Positioner, Select as BaseSelect,
    actions::{SelectDown, SelectUp},
};
use gpui_kit::{
    AnyElement, App, AppContext as _, Context, ElementId, Entity, EventEmitter, FocusHandle,
    Focusable, InteractiveElement as _, IntoElement, ParentElement as _, Render, RenderOnce, Role,
    ScrollStrategy, SharedString, StatefulInteractiveElement as _, StyleRefinement, Styled,
    Subscription, UniformListScrollHandle, Window, div, prelude::FluentBuilder as _, uniform_list,
};

#[derive(Clone)]
/// One selectable value and its visible label.
pub struct SelectItem {
    /// The stable value emitted when selected.
    pub value: SharedString,
    /// The visible option label.
    pub label: SharedString,
    /// Whether this option is excluded from selection.
    pub disabled: bool,
}
impl SelectItem {
    /// Creates an enabled option from its stable value and visible label.
    pub fn new(value: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self {
            value: value.into(),
            label: label.into(),
            disabled: false,
        }
    }
    /// Disables interaction and applies the disabled appearance.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}
#[derive(Clone, Debug)]
/// Notifications emitted when a selector commits a value.
pub enum SelectEvent {
    /// The newly committed value, or `None` after clearing the selection.
    ///
    /// In a multiple selection it is the value just picked or removed, or
    /// `None` after clearing them all; read the picks with
    /// `SelectState::values`.
    Change(Option<SharedString>),
}
#[derive(Clone, Copy, PartialEq, Eq)]
#[doc(hidden)]
pub enum Mode {
    Select,
    Combobox,
    Autocomplete,
}
type VisibleCache = (Mode, SharedString, u64, Vec<usize>);

/// Own the state and subscribe to `SelectEvent::Change` for committed values.
pub struct SelectState {
    items: Vec<SelectItem>,
    value: Option<SharedString>,
    input: Entity<InputState>,
    focus: FocusHandle,
    bounds: gpui_kit::Bounds<gpui_kit::Pixels>,
    open: bool,
    highlighted: Option<usize>,
    scroll: UniformListScrollHandle,
    items_version: u64,
    visible_cache: std::cell::RefCell<Option<VisibleCache>>,
    mode: Mode,
    presented: bool,
    editor_ready: bool,
    disabled: bool,
    invalid: bool,
    loading: bool,
    /// The committed value's label, kept while `set_items` lists other options.
    value_label: Option<SharedString>,
    multiple: bool,
    /// A multiple selection's picks with their labels, in pick order.
    chosen: Vec<SelectItem>,
    label: SharedString,
    placeholder: SharedString,
    style: StyleRefinement,
    _subscription: Subscription,
}
impl SelectState {
    /// Creates selector state and its Kit editor in the current window.
    pub fn new(
        items: impl IntoIterator<Item = SelectItem>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx));
        let subscription =
            cx.subscribe_in(&input, window, |this, _, event, window, cx| match event {
                InputEvent::Change if !this.disabled => {
                    this.open = true;
                    let visible = this.visible(cx);
                    this.highlighted = visible.into_iter().find(|&i| !this.items[i].disabled);
                    cx.notify();
                }
                InputEvent::Blur => this.set_open(false, window, cx),
                _ => {}
            });
        Self {
            items: items.into_iter().collect(),
            value: None,
            input,
            focus: cx.focus_handle(),
            bounds: Default::default(),
            open: false,
            highlighted: None,
            scroll: UniformListScrollHandle::new(),
            items_version: 0,
            visible_cache: std::cell::RefCell::new(None),
            mode: Mode::Select,
            presented: false,
            editor_ready: false,
            disabled: false,
            invalid: false,
            loading: false,
            value_label: None,
            multiple: false,
            chosen: Vec::new(),
            label: "Selection".into(),
            placeholder: "Select…".into(),
            style: Default::default(),
            _subscription: subscription,
        }
    }
    /// Lets the reader pick any number of options. Picks show as removable
    /// chips, a pick keeps the list open, and Backspace in an empty search
    /// removes the last pick. Read them with `values`; each pick and
    /// removal emits `SelectEvent::Change`.
    pub fn multiple(mut self, multiple: bool) -> Self {
        self.multiple = multiple;
        self
    }
    /// Returns a multiple selection's values, in the order they were picked.
    pub fn values(&self) -> Vec<SharedString> {
        self.chosen.iter().map(|item| item.value.clone()).collect()
    }
    /// Returns a multiple selection's picks with their labels.
    pub fn chosen(&self) -> &[SelectItem] {
        &self.chosen
    }
    /// Replaces a multiple selection's picks. Values that are not among the
    /// options keep the value as their label.
    pub fn set_values(
        &mut self,
        values: impl IntoIterator<Item = SharedString>,
        cx: &mut Context<Self>,
    ) {
        let mut chosen: Vec<SelectItem> = Vec::new();
        for value in values {
            if chosen.iter().any(|item| item.value == value) {
                continue;
            }
            let label = self
                .items
                .iter()
                .chain(self.chosen.iter())
                .find(|item| item.value == value)
                .map_or_else(|| value.clone(), |item| item.label.clone());
            chosen.push(SelectItem::new(value, label));
        }
        self.chosen = chosen;
        cx.notify();
    }
    fn is_chosen(&self, value: &SharedString) -> bool {
        if self.multiple {
            self.chosen.iter().any(|item| &item.value == value)
        } else {
            self.value.as_ref() == Some(value)
        }
    }
    fn remove(&mut self, value: &SharedString, cx: &mut Context<Self>) {
        if self.disabled {
            return;
        }
        self.chosen.retain(|item| &item.value != value);
        cx.emit(SelectEvent::Change(Some(value.clone())));
        cx.notify();
    }
    /// Returns the currently committed value.
    pub fn value(&self) -> Option<&SharedString> {
        self.value.as_ref()
    }
    /// Returns the retained Kit text editor used by searchable presentations.
    pub fn input(&self) -> &Entity<InputState> {
        &self.input
    }
    /// Returns whether the popup is open.
    pub fn is_open(&self) -> bool {
        self.open
    }
    /// Updates the committed selection and synchronizes the editor text.
    pub fn set_value(
        &mut self,
        value: Option<SharedString>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.value != value {
            self.value_label = None;
        }
        self.value = value;
        self.normalize_value();
        self.remember_value_label();
        self.sync_editor(window, cx);
        cx.notify();
    }
    /// Replaces the options in place, for options loaded as the reader types.
    ///
    /// The query, focus, open state and committed value stay as they are; the
    /// committed value keeps its label even when the new options leave it
    /// out. The highlighted row stays on the same value when it is still
    /// listed, and otherwise moves to the first enabled match.
    pub fn set_items(
        &mut self,
        items: impl IntoIterator<Item = SelectItem>,
        cx: &mut Context<Self>,
    ) {
        let highlighted = self
            .highlighted
            .and_then(|index| self.items.get(index))
            .map(|item| item.value.clone());
        self.items = items.into_iter().collect();
        self.items_version = self.items_version.wrapping_add(1);
        *self.visible_cache.borrow_mut() = None;
        let visible = self.visible(cx);
        self.highlighted = highlighted
            .and_then(|value| {
                visible
                    .iter()
                    .copied()
                    .find(|&i| !self.items[i].disabled && self.items[i].value == value)
            })
            .or_else(|| visible.into_iter().find(|&i| !self.items[i].disabled));
        self.remember_value_label();
        cx.notify();
    }
    /// Returns the options.
    pub fn items(&self) -> &[SelectItem] {
        &self.items
    }
    /// Shows that options are being looked up: the list reads "Loading…"
    /// until `set_loading(false)`, usually right after `set_items`.
    pub fn set_loading(&mut self, loading: bool, cx: &mut Context<Self>) {
        if self.loading != loading {
            self.loading = loading;
            cx.notify();
        }
    }
    /// Returns whether options are being looked up.
    pub fn is_loading(&self) -> bool {
        self.loading
    }
    fn remember_value_label(&mut self) {
        match &self.value {
            None => self.value_label = None,
            Some(value) => {
                if let Some(item) = self.items.iter().find(|item| &item.value == value) {
                    self.value_label = Some(item.label.clone());
                }
            }
        }
    }
    fn committed_label(&self) -> Option<SharedString> {
        let value = self.value.as_ref()?;
        self.items
            .iter()
            .find(|item| &item.value == value)
            .map(|item| item.label.clone())
            .or_else(|| self.value_label.clone())
    }
    fn normalize_value(&mut self) {
        if self.presented
            && self.mode != Mode::Autocomplete
            && self
                .value
                .as_ref()
                .is_some_and(|value| !self.items.iter().any(|item| &item.value == value))
        {
            self.value = None;
        }
    }
    fn sync_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Plain selects have no rendered editor or initialized editor font.
        if self.mode == Mode::Select || !self.editor_ready {
            return;
        }
        let text = if self.multiple {
            None
        } else {
            self.committed_label()
        };
        let text = text
            .or_else(|| {
                (self.mode == Mode::Autocomplete)
                    .then(|| self.value.clone())
                    .flatten()
            })
            .unwrap_or_default();
        if self.input.read(cx).value() != text {
            self.input
                .update(cx, |input, cx| input.set_value(text, window, cx));
        }
    }
    fn visible(&self, cx: &App) -> Vec<usize> {
        if self.mode == Mode::Select {
            return (0..self.items.len()).collect();
        }
        let raw_query = self.input.read(cx).value();
        if raw_query.is_empty() {
            return (0..self.items.len()).collect();
        }
        if let Some((mode, cached_query, version, indices)) = self.visible_cache.borrow().as_ref()
            && *mode == self.mode
            && *cached_query == raw_query
            && *version == self.items_version
        {
            return indices.clone();
        }
        // Bytes compared ignoring ASCII case when the query and the label are
        // both ASCII; otherwise both lowercased, so folds such as the Kelvin
        // sign to `k` still match.
        let query = raw_query.to_lowercase();
        let query_ascii = raw_query.is_ascii();
        let needle = raw_query.as_bytes();
        let indices: Vec<usize> = self
            .items
            .iter()
            .enumerate()
            .filter_map(|(i, item)| {
                let found = if query_ascii && item.label.is_ascii() {
                    item.label.len() >= needle.len()
                        && item
                            .label
                            .as_bytes()
                            .windows(needle.len())
                            .any(|w| w.eq_ignore_ascii_case(needle))
                } else {
                    item.label.to_lowercase().contains(&query)
                };
                found.then_some(i)
            })
            .collect();
        *self.visible_cache.borrow_mut() =
            Some((self.mode, raw_query, self.items_version, indices.clone()));
        indices
    }
    fn set_open(&mut self, open: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.disabled && open {
            return;
        }
        if self.open == open {
            return;
        }
        self.open = open;
        if open {
            if self.mode != Mode::Select {
                self.input
                    .update(cx, |input, cx| input.set_value("", window, cx));
            }
            let visible = self.visible(cx);
            self.highlighted = visible
                .iter()
                .copied()
                .find(|&i| {
                    !self.items[i].disabled
                        && (self.multiple || Some(&self.items[i].value) == self.value.as_ref())
                })
                .or_else(|| visible.iter().copied().find(|&i| !self.items[i].disabled));
            if let Some(target) = self.highlighted
                && let Some(row) = visible.iter().position(|&i| i == target)
            {
                self.scroll.scroll_to_item(row, ScrollStrategy::Nearest);
            }
        } else {
            self.sync_editor(window, cx);
        }
        cx.notify();
    }
    fn navigate(&mut self, direction: isize, window: &mut Window, cx: &mut Context<Self>) {
        if self.disabled {
            return;
        }
        if !self.open {
            self.set_open(true, window, cx);
            return;
        }
        let visible = self.visible(cx);
        let enabled: Vec<_> = visible
            .iter()
            .copied()
            .filter(|&i| !self.items[i].disabled)
            .collect();
        if enabled.is_empty() {
            return;
        }
        let current = enabled
            .iter()
            .position(|i| Some(*i) == self.highlighted)
            .unwrap_or(0);
        let next = match direction {
            -2 => 0,
            2 => enabled.len() - 1,
            _ => (current as isize + direction).rem_euclid(enabled.len() as isize) as usize,
        };
        self.highlighted = Some(enabled[next]);
        if let Some(row) = visible.iter().position(|i| *i == enabled[next]) {
            self.scroll.scroll_to_item(row, ScrollStrategy::Nearest);
        }
        cx.notify();
    }
    fn choose(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        // A row's index is from the render it was clicked in; `set_items` may
        // have shortened the list since.
        let Some(item) = self.items.get(index).cloned() else {
            return;
        };
        if self.disabled || item.disabled {
            return;
        }
        if self.multiple {
            let value = item.value.clone();
            if self.is_chosen(&item.value) {
                self.chosen.retain(|chosen| chosen.value != item.value);
            } else {
                self.chosen.push(item);
            }
            if self.mode != Mode::Select && !self.input.read(cx).value().is_empty() {
                self.input
                    .update(cx, |input, cx| input.set_value("", window, cx));
                self.open = true;
            }
            self.focus_handle(cx).focus(window, cx);
            cx.emit(SelectEvent::Change(Some(value)));
            cx.notify();
            return;
        }
        self.set_value(Some(item.value), window, cx);
        self.open = false;
        self.focus_handle(cx).focus(window, cx);
        cx.emit(SelectEvent::Change(self.value.clone()));
    }
    fn confirm(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.open {
            self.set_open(true, window, cx);
            return;
        }
        if let Some(index) = self.highlighted {
            self.choose(index, window, cx);
        } else if self.mode == Mode::Autocomplete {
            self.value = Some(self.input.read(cx).value());
            self.open = false;
            cx.emit(SelectEvent::Change(self.value.clone()));
            cx.notify();
        }
    }
    fn clear(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.chosen.clear();
        self.set_value(None, window, cx);
        self.set_open(true, window, cx);
        self.input.read(cx).focus_handle(cx).focus(window, cx);
        cx.emit(SelectEvent::Change(None));
    }
    /// The search shows the placeholder until a multiple selection has a
    /// pick, whose chip then says what the field holds.
    fn sync_placeholder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let placeholder = if self.multiple && !self.chosen.is_empty() {
            SharedString::default()
        } else {
            self.placeholder.clone()
        };
        if self.input.read(cx).presentation().placeholder() != &placeholder {
            self.input.update(cx, |input, cx| {
                input.set_placeholder(placeholder, window, cx)
            });
        }
    }
    fn chosen_text(&self) -> Option<SharedString> {
        (!self.chosen.is_empty()).then(|| {
            self.chosen
                .iter()
                .map(|item| item.label.as_ref())
                .collect::<Vec<_>>()
                .join(", ")
                .into()
        })
    }
}
impl EventEmitter<SelectEvent> for SelectState {}

#[cfg(test)]
mod tests {
    use super::*;
    #[gpui_kit::test]
    fn choosing_an_option_without_a_rendered_editor(cx: &mut gpui_kit::TestAppContext) {
        let window = cx.add_empty_window();
        window.update(|window, cx| {
            super::super::theme::init(cx);
            let state =
                cx.new(|cx| SelectState::new([SelectItem::new("pear", "Pear")], window, cx));
            state.update(cx, |state, cx| state.choose(0, window, cx));
            assert_eq!(state.read(cx).value().map(|v| v.as_ref()), Some("pear"));
            assert!(state.read(cx).input.read(cx).value().is_empty());
        });
    }

    #[gpui_kit::test]
    fn a_row_from_before_the_items_shrank_does_nothing(cx: &mut gpui_kit::TestAppContext) {
        let window = cx.add_empty_window();
        window.update(|window, cx| {
            super::super::theme::init(cx);
            let state = cx.new(|cx| {
                SelectState::new(
                    [
                        SelectItem::new("apple", "Apple"),
                        SelectItem::new("pear", "Pear"),
                        SelectItem::new("plum", "Plum"),
                    ],
                    window,
                    cx,
                )
            });
            state.update(cx, |state, cx| {
                state.set_items([SelectItem::new("fig", "Fig")], cx);
                state.choose(2, window, cx);
            });
            assert_eq!(state.read(cx).value(), None);
        });
    }

    #[gpui_kit::test]
    fn replacing_items_keeps_the_query_highlight_and_selection(cx: &mut gpui_kit::TestAppContext) {
        let window = cx.add_empty_window();
        window.update(|window, cx| {
            super::super::theme::init(cx);
            let state = cx.new(|cx| {
                SelectState::new(
                    [
                        SelectItem::new("ann", "Ann"),
                        SelectItem::new("anna", "Anna"),
                    ],
                    window,
                    cx,
                )
            });
            state.update(cx, |state, cx| {
                state.mode = Mode::Combobox;
                state.editor_ready = true;
                state.presented = true;
                state.set_value(Some("ann".into()), window, cx);
                state.set_open(true, window, cx);
                state
                    .input
                    .update(cx, |input, cx| input.set_value("an", window, cx));
                state.highlighted = Some(1);
                state.set_loading(true, cx);
                state.set_items(
                    [
                        SelectItem::new("andy", "Andy"),
                        SelectItem::new("anna", "Anna"),
                    ],
                    cx,
                );
                state.set_loading(false, cx);
                assert_eq!(state.input.read(cx).value().as_ref(), "an");
                assert!(state.is_open());
                assert_eq!(state.highlighted, Some(1), "Anna stays highlighted");
                assert_eq!(state.value().map(|v| v.as_ref()), Some("ann"));
                state.set_open(false, window, cx);
                assert_eq!(
                    state.input.read(cx).value().as_ref(),
                    "Ann",
                    "the committed value keeps its label"
                );
                state.set_items([SelectItem::new("bob", "Bob")], cx);
                assert_eq!(state.highlighted, None);
            });
        });
    }

    #[gpui_kit::test]
    fn a_multiple_selection_toggles_picks_and_keeps_their_labels(
        cx: &mut gpui_kit::TestAppContext,
    ) {
        let window = cx.add_empty_window();
        window.update(|window, cx| {
            super::super::theme::init(cx);
            let state = cx.new(|cx| {
                SelectState::new(
                    [
                        SelectItem::new("apple", "Apple"),
                        SelectItem::new("pear", "Pear"),
                        SelectItem::new("plum", "Plum"),
                    ],
                    window,
                    cx,
                )
                .multiple(true)
            });
            state.update(cx, |state, cx| {
                state.mode = Mode::Combobox;
                state.editor_ready = true;
                state.set_open(true, window, cx);
                state.choose(2, window, cx);
                state.choose(0, window, cx);
                assert!(state.is_open(), "a pick keeps the list open");
                assert_eq!(state.values(), vec!["plum", "apple"]);
                assert_eq!(state.value(), None);
                state.choose(2, window, cx);
                assert_eq!(state.values(), vec!["apple"], "picking again removes it");
                state.set_values(["pear".into(), "kiwi".into(), "pear".into()], cx);
                state.set_items([SelectItem::new("fig", "Fig")], cx);
                let labels: Vec<_> = state
                    .chosen()
                    .iter()
                    .map(|item| item.label.clone())
                    .collect();
                assert_eq!(labels, vec!["Pear", "kiwi"], "labels outlive the options");
                assert!(state.input.read(cx).value().is_empty());
            });
        });
    }

    #[gpui_kit::test]
    fn reopening_combobox_starts_with_all_options(cx: &mut gpui_kit::TestAppContext) {
        let window = cx.add_empty_window();
        window.update(|window, cx| {
            super::super::theme::init(cx);
            let state = cx.new(|cx| {
                SelectState::new(
                    [
                        SelectItem::new("apple", "Apple"),
                        SelectItem::new("pear", "Pear"),
                    ],
                    window,
                    cx,
                )
            });
            state.update(cx, |state, cx| {
                state.mode = Mode::Combobox;
                state.editor_ready = true;
                state.set_value(Some("pear".into()), window, cx);
                assert_eq!(state.input.read(cx).value().as_ref(), "Pear");

                state.set_open(true, window, cx);
                assert_eq!(state.visible(cx), vec![0, 1]);
                state
                    .input
                    .update(cx, |input, cx| input.set_value("app", window, cx));
                assert_eq!(state.visible(cx), vec![0]);

                state.set_open(false, window, cx);
                assert_eq!(state.input.read(cx).value().as_ref(), "Pear");
                state.set_open(true, window, cx);
                assert_eq!(state.visible(cx), vec![0, 1]);
            });
        });
    }

    #[gpui_kit::test]
    fn filtering_ignores_case_whichever_side_is_ascii(cx: &mut gpui_kit::TestAppContext) {
        let window = cx.add_empty_window();
        window.update(|window, cx| {
            super::super::theme::init(cx);
            let state = cx.new(|cx| {
                SelectState::new(
                    [
                        SelectItem::new("cafe", "Café"),
                        SelectItem::new("kelvin", "\u{212A}elvin"),
                        SelectItem::new("general", "General"),
                    ],
                    window,
                    cx,
                )
            });
            state.update(cx, |state, cx| {
                state.mode = Mode::Combobox;
                state.editor_ready = true;
                state.set_open(true, window, cx);
                for (query, expected) in [
                    ("CAF", vec![0]),
                    ("CAFÉ", vec![0]),
                    ("kel", vec![1]),
                    ("GEN", vec![2]),
                    ("É", vec![0]),
                    ("\u{212A}", vec![1]),
                ] {
                    state
                        .input
                        .update(cx, |input, cx| input.set_value(query, window, cx));
                    assert_eq!(state.visible(cx), expected, "query {query:?}");
                }
            });
        });
    }

    #[gpui_kit::test]
    fn large_select_virtualizes_and_navigates(cx: &mut gpui_kit::TestAppContext) {
        use gpui_kit::test::TestQueryExt as _;
        cx.update(super::super::theme::init);
        struct Host(Entity<SelectState>);
        impl Render for Host {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                div().w(gpui_kit::px(300.)).child(Select::new(&self.0))
            }
        }
        let (host, cx) = cx.add_window_view(|window, cx| {
            let state = cx.new(|cx| {
                SelectState::new(
                    (0..5000).map(|i| SelectItem::new(format!("v-{i}"), format!("Option {i}"))),
                    window,
                    cx,
                )
            });
            Host(state)
        });
        host.read_with(cx, |host, _| host.0.clone())
            .update(cx, |state, cx| {
                state.highlighted = None;
                state.open = true;
                cx.notify();
            });
        cx.run_until_parked();
        cx.update(|window, _| {
            assert_eq!(window.find_all_by_label("Option 0").len(), 1);
            assert_eq!(window.find_all_by_label("Option 4999").len(), 0);
        });
        let state = host.read_with(cx, |host, _| host.0.clone());

        // Opening with a value far down the list scrolls it into view.
        cx.update(|window, cx| {
            state.update(cx, |state, cx| {
                state.set_open(false, window, cx);
                state.set_value(Some("v-4000".into()), window, cx);
                state.set_open(true, window, cx);
            });
        });
        cx.run_until_parked();
        cx.update(|window, cx| {
            assert_eq!(state.read(cx).highlighted, Some(4000));
            let row = window.find_by_label("Option 4000");
            let list = &window.find_all_by_role(Role::ListBox)[0];
            assert!(
                list.bounds().top() <= row.bounds().top()
                    && row.bounds().bottom() <= list.bounds().bottom(),
                "the chosen row is in view: {:?} in {:?}",
                row.bounds(),
                list.bounds()
            );
            assert!(window.find_all_by_label("Option 0").is_empty());
        });

        // Up from the first row, pressed with focus on the select, wraps to
        // the last row and scrolls to it.
        cx.update(|window, cx| {
            state.update(cx, |state, cx| {
                state.set_open(false, window, cx);
                state.set_value(None, window, cx);
                state.set_open(true, window, cx);
            });
            window.focus(&state.focus_handle(cx), cx);
        });
        cx.run_until_parked();
        cx.update(|window, cx| {
            assert_eq!(state.read(cx).highlighted, Some(0));
            assert_eq!(window.find_all_by_label("Option 0").len(), 1);
        });
        cx.simulate_keystrokes("up");
        cx.run_until_parked();
        cx.update(|window, cx| {
            assert_eq!(state.read(cx).highlighted, Some(4999));
            let row = window.find_by_label("Option 4999");
            let list = &window.find_all_by_role(Role::ListBox)[0];
            assert!(
                row.bounds().bottom() <= list.bounds().bottom(),
                "the last row is in view: {:?} in {:?}",
                row.bounds(),
                list.bounds()
            );
        });

        // While loading, the status row and the rows together stay inside
        // the popup: End scrolls the last row to the bottom of the rows,
        // which end inside the popup.
        cx.update(|_, cx| state.update(cx, |state, cx| state.set_loading(true, cx)));
        cx.run_until_parked();
        cx.simulate_keystrokes("home");
        cx.run_until_parked();
        cx.simulate_keystrokes("end");
        cx.run_until_parked();
        cx.update(|window, cx| {
            assert_eq!(state.read(cx).highlighted, Some(4999));
            let list = &window.find_all_by_role(Role::ListBox)[0];
            let lowest = window
                .find_all_by_role(Role::ListBoxOption)
                .iter()
                .map(|row| row.bounds().bottom())
                .fold(gpui_kit::px(0.), gpui_kit::Pixels::max);
            assert!(
                lowest <= list.bounds().bottom(),
                "rows end at {lowest:?}, below the popup {:?}",
                list.bounds()
            );
        });
    }
}
impl Focusable for SelectState {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        if self.mode == Mode::Select {
            self.focus.clone()
        } else {
            self.input.read(cx).focus_handle(cx)
        }
    }
}
impl Render for SelectState {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = UiTheme::read(cx).clone();
        let colors = theme.colors;
        let id = ElementId::from(("select", cx.entity_id()));
        let editing = self.mode != Mode::Select;
        if editing && self.multiple {
            self.sync_placeholder(window, cx);
        }
        let focused = self.focus_handle(cx).is_focused(window) && !self.disabled;
        let accessibility_label = if self.invalid {
            locale::text(cx, UiText::InvalidSelection(self.label.clone()))
        } else {
            self.label.clone()
        };
        let state = cx.entity();
        let open_state = state.clone();
        let measured = state.clone();
        let trigger = if editing {
            let clear = Button::new((id.clone(), "clear"))
                .focusable(false)
                .disabled(self.disabled)
                .accessibility_label(locale::text(cx, UiText::ClearSelection))
                .size(theme.space(6.))
                .on_click(cx.listener(|this, _, window, cx| this.clear(window, cx)))
                .child(
                    lucide(LucideIcon::X)
                        .size(theme.space(3.5))
                        .text_color(colors.muted_foreground),
                );
            let toggle = Button::new((id.clone(), "toggle"))
                .focusable(false)
                .disabled(self.disabled)
                .accessibility_label(locale::text(cx, UiText::ShowOptions))
                .size(theme.space(6.))
                .on_click(cx.listener(|this, _, window, cx| {
                    this.input.read(cx).focus_handle(cx).focus(window, cx);
                    this.set_open(!this.open, window, cx);
                }))
                .child(
                    lucide(LucideIcon::ChevronDown)
                        .size(theme.space(4.))
                        .text_color(colors.muted_foreground),
                );
            div()
                .flex()
                .items_center()
                .w_full()
                .rounded(theme.radius.lg)
                .border_1()
                .border_color(if self.invalid {
                    colors.destructive
                } else {
                    colors.input
                })
                .when(focused, |d| {
                    d.border_color(if self.invalid {
                        colors.destructive
                    } else {
                        colors.ring
                    })
                })
                .bg(colors.background)
                .pr(theme.space(1.))
                .child(
                    div()
                        .flex()
                        .flex_1()
                        .flex_wrap()
                        .items_center()
                        .min_w_0()
                        .when(self.multiple && !self.chosen.is_empty(), |chips| {
                            chips
                                .gap(theme.space(1.))
                                .pl(theme.space(1.))
                                .py(theme.space(1.))
                        })
                        .children(
                            self.multiple
                                .then(|| {
                                    self.chosen.iter().map(|item| {
                                        let state = cx.entity();
                                        let value = item.value.clone();
                                        Tag::new(
                                            (
                                                ElementId::from((id.clone(), "chip")),
                                                item.value.clone(),
                                            ),
                                            item.label.clone(),
                                        )
                                        .on_remove(
                                            move |_, _, cx| {
                                                state.update(cx, |this, cx| this.remove(&value, cx))
                                            },
                                        )
                                    })
                                })
                                .into_iter()
                                .flatten(),
                        )
                        .child(
                            div().flex_1().min_w(theme.space(20.)).child(
                                Input::new(&self.input)
                                    .aria_label(self.label.clone())
                                    .disabled(self.disabled)
                                    .invalid(self.invalid)
                                    .bordered(false),
                            ),
                        ),
                )
                .child(clear)
                .child(toggle)
                .into_any_element()
        } else {
            let picked = if self.multiple {
                self.chosen_text()
            } else {
                self.committed_label()
            };
            let has_value = picked.is_some();
            let text = picked.unwrap_or_else(|| self.placeholder.clone());
            let trigger = div()
                .id((id.clone(), "trigger"))
                .flex()
                .items_center()
                .justify_between()
                .w_full()
                .h(theme.space(9.))
                .pl(theme.space(2.5))
                .pr(theme.space(2.));
            let trigger = control::frame(trigger, &theme, self.invalid);
            focus::field_shown(trigger, &theme, focused, self.invalid)
                .text_color(if has_value {
                    colors.foreground
                } else {
                    colors.muted_foreground
                })
                .when(!self.disabled, |d| {
                    d.cursor_pointer()
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.focus.focus(window, cx);
                            this.set_open(!this.open, window, cx);
                        }))
                })
                .child(div().flex_1().min_w_0().truncate().child(text))
                .child(
                    lucide(LucideIcon::ChevronDown)
                        .size(theme.space(4.))
                        .text_color(colors.muted_foreground),
                )
                .into_any_element()
        };
        let mut content = div().w_full().child(trigger);
        if self.open && !self.disabled {
            let visible = self.visible(cx);
            let visible_len = visible.len();
            let row_h = theme.space(8.);
            let max_rows_h = theme.space(60.) - theme.space(2.) - gpui_kit::px(2.);
            let mut list = div()
                .id((id.clone(), "list"))
                .test_support()
                .role(Role::ListBox)
                .aria_label(self.label.clone())
                .w(self.bounds.size.width.max(theme.space(48.)))
                .max_h(theme.space(60.))
                .flex()
                .flex_col()
                .map(|list| surface::popover(list, &theme))
                .p(theme.space(1.))
                .on_mouse_down_out(cx.listener(|this, _, window, cx| {
                    this.set_open(false, window, cx);
                }));
            if visible.is_empty() || self.loading {
                list = list.child(
                    div()
                        .id((id.clone(), "status"))
                        .role(Role::Status)
                        .flex_shrink_0()
                        .p(theme.space(3.))
                        .text_color(colors.muted_foreground)
                        .child(if self.loading {
                            "Loading…"
                        } else {
                            "No results found."
                        }),
                );
            }
            if visible_len > 0 {
                let row_id = id.clone();
                let row_theme = theme.clone();
                let visible = std::rc::Rc::new(visible);
                let rows = uniform_list(
                    (id.clone(), "rows"),
                    visible_len,
                    cx.processor(move |this, range: std::ops::Range<usize>, _, cx| {
                        range
                            .filter_map(|row_ix| {
                                let &i = visible.get(row_ix)?;
                                let item = &this.items[i];
                                let chosen = this.is_chosen(&item.value);
                                Some(
                                    Button::new((row_id.clone(), item.value.clone()))
                                        .role(Role::ListBoxOption)
                                        .focusable(false)
                                        .disabled(item.disabled)
                                        .accessibility_label(item.label.clone())
                                        .aria_selected(chosen)
                                        .w_full()
                                        .justify_start()
                                        .h(row_h)
                                        .px(row_theme.space(2.))
                                        .rounded(row_theme.radius.sm)
                                        .when(Some(i) == this.highlighted, |b| {
                                            b.bg(row_theme.colors.accent)
                                                .text_color(row_theme.colors.accent_foreground)
                                        })
                                        .when(item.disabled, |b| {
                                            b.opacity(0.5).cursor_not_allowed()
                                        })
                                        .on_hover(cx.listener(move |this, hovered, _, cx| {
                                            if *hovered
                                                && !this.items[i].disabled
                                                && this.highlighted != Some(i)
                                            {
                                                this.highlighted = Some(i);
                                                cx.notify();
                                            }
                                        }))
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            this.choose(i, window, cx)
                                        }))
                                        .child(item.label.clone())
                                        .when(chosen, |row| {
                                            row.child(
                                                div().flex_1().flex().justify_end().child(
                                                    lucide(LucideIcon::Check)
                                                        .size(row_theme.space(4.))
                                                        .text_color(row_theme.colors.foreground),
                                                ),
                                            )
                                        }),
                                )
                            })
                            .collect::<Vec<_>>()
                    }),
                )
                .track_scroll(&self.scroll)
                .w_full()
                .h((row_h * visible_len as f32).min(max_rows_h));
                list = list.child(rows);
            }
            content = content.child(
                gpui_kit::deferred(
                    Positioner::side(self.bounds)
                        .placement(Placement::Bottom)
                        .offset(theme.space(1.))
                        .occlude()
                        .child(list),
                )
                .with_priority(gpui_kit::base::POPUP_PRIORITY),
            );
        }
        let root = BaseSelect::new(id.clone())
            .key_context(if editing { "Combobox" } else { "Select" })
            .open(self.open)
            .disabled(self.disabled)
            .accessibility_label(accessibility_label)
            .accessibility_value(
                if self.multiple {
                    self.chosen_text()
                } else {
                    self.committed_label()
                }
                .unwrap_or_default(),
            )
            .when(!editing, |s| s.focus_handle(&self.focus))
            .on_open_change(move |open, window, cx| {
                open_state.update(cx, |state, cx| state.set_open(open, window, cx))
            })
            .on_confirm(move |window, cx| {
                state.update(cx, |this, cx| this.confirm(window, cx));
                cx.stop_propagation();
            })
            .child(content);
        apply_style(
            div()
                .id((id, "keyboard"))
                .relative()
                .font_family(theme.fonts.body.clone())
                .text_size(theme.text(14.))
                .when(self.disabled, |d| d.opacity(0.5))
                .on_prepaint(move |bounds, window, cx| {
                    measured.update(cx, |this, _| {
                        if this.bounds != bounds {
                            this.bounds = bounds;
                            window.request_animation_frame();
                        }
                    })
                })
                .capture_action(cx.listener(|this, _: &SelectUp, window, cx| {
                    this.navigate(-1, window, cx);
                    cx.stop_propagation();
                }))
                .capture_action(cx.listener(|this, _: &SelectDown, window, cx| {
                    this.navigate(1, window, cx);
                    cx.stop_propagation();
                }))
                .capture_key_down(cx.listener(|this, event: &gpui_kit::KeyDownEvent, _, cx| {
                    if this.multiple
                        && this.mode != Mode::Select
                        && event.keystroke.key == "backspace"
                        && !event.keystroke.modifiers.modified()
                        && this.input.read(cx).value().is_empty()
                        && let Some(last) = this.chosen.last().map(|item| item.value.clone())
                    {
                        this.remove(&last, cx);
                        cx.stop_propagation();
                    }
                }))
                .on_key_down(cx.listener(
                    move |this, event: &gpui_kit::KeyDownEvent, window, cx| {
                        if !editing && !event.keystroke.modifiers.modified() {
                            match event.keystroke.key.as_str() {
                                "home" => this.navigate(-2, window, cx),
                                "end" => this.navigate(2, window, cx),
                                _ => return,
                            }
                            cx.stop_propagation();
                        }
                    },
                ))
                .child(root),
            &self.style,
        )
    }
}

#[derive(IntoElement)]
/// A single-choice popup backed by retained selector state.
pub struct Select {
    state: Entity<SelectState>,
    #[doc(hidden)]
    pub mode: Mode,
    label: Option<SharedString>,
    placeholder: Option<SharedString>,
    disabled: bool,
    invalid: bool,
    style: StyleRefinement,
}
impl Select {
    /// Creates a single-choice trigger for retained selector state.
    pub fn new(state: &Entity<SelectState>) -> Self {
        Self {
            state: state.clone(),
            mode: Mode::Select,
            label: None,
            placeholder: None,
            disabled: false,
            invalid: false,
            style: Default::default(),
        }
    }
    /// Sets the accessible name of the control.
    pub fn aria_label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }
    /// Sets the text shown when no value is selected.
    pub fn placeholder(mut self, value: impl Into<SharedString>) -> Self {
        self.placeholder = Some(value.into());
        self
    }
    /// Disables interaction and applies the disabled appearance.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
    /// Applies validation error colors and announces invalidity in the accessible name.
    pub fn invalid(mut self, invalid: bool) -> Self {
        self.invalid = invalid;
        self
    }
}
impl Styled for Select {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}
impl RenderOnce for Select {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let label = self
            .label
            .unwrap_or_else(|| locale::text(cx, UiText::Selection));
        let placeholder = self
            .placeholder
            .unwrap_or_else(|| locale::text(cx, UiText::SelectPlaceholder));
        self.state.update(cx, |state, cx| {
            let mode_changed = !state.presented || state.mode != self.mode;
            state.mode = self.mode;
            state.presented = true;
            if mode_changed {
                state.normalize_value();
                if state.mode != Mode::Select && !state.editor_ready {
                    // Kit resolves the inherited editor font during first paint; sync after it.
                    cx.on_next_frame(window, |state, window, cx| {
                        state.editor_ready = true;
                        state.sync_editor(window, cx);
                        cx.notify();
                    });
                } else {
                    state.sync_editor(window, cx);
                }
            }
            state.disabled = self.disabled;
            state.invalid = self.invalid;
            state.label = label;
            state.placeholder = placeholder;
            state.style = self.style;
            state.sync_placeholder(window, cx);
        });
        self.state
    }
}

impl FieldControl for Select {
    fn field_focus_handle(&self, cx: &App) -> FocusHandle {
        let state = self.state.read(cx);
        if self.mode == Mode::Select {
            state.focus.clone()
        } else {
            state.input.read(cx).focus_handle(cx)
        }
    }

    fn into_field_control(self, label: SharedString, disabled: bool, invalid: bool) -> AnyElement {
        self.aria_label(label)
            .disabled(disabled)
            .invalid(invalid)
            .into_any_element()
    }
}
