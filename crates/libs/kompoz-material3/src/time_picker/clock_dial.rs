//! The clock dial: its gestures (a modifier node), the clock face with its numbers and selector, the circular
//! layout of the numbers and the dial's size for the height there is.
//!
//! Translated from Jetpack Compose's `androidx/compose/material3/TimePicker.kt` (Copyright 2023 The Android Open Source
//! Project, Apache License 2.0); changed: translated to Rust and adapted for KompozR (see NOTICE).

use super::*;

/// The dial's gestures (Compose's internal data class `ClockDialModifier`): equal as its parts are (the state and
/// the spec by identity: KompozR's specs are shared objects).
#[derive(Clone)]
pub(crate) struct ClockDialModifier {
    state: Rc<AnalogTimePickerState>,
    auto_switch_to_minute: bool,
    selection: TimePickerSelectionMode,
    animation_spec: Arc<dyn AnimationSpec<f32>>,
}

impl PartialEq for ClockDialModifier {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.state, &other.state)
            && self.auto_switch_to_minute == other.auto_switch_to_minute
            && self.selection == other.selection
            && Arc::ptr_eq(&self.animation_spec, &other.animation_spec)
    }
}

impl ModifierNodeElement for ClockDialModifier {
    type Node = ClockDialNode;

    fn create(&self) -> ClockDialNode {
        ClockDialNode::new(self.state.clone(), self.auto_switch_to_minute, self.selection, self.animation_spec.clone())
    }

    fn update(&self, node: &mut ClockDialNode) {
        node.update_node(self.state.clone(), self.auto_switch_to_minute, self.selection, self.animation_spec.clone());
    }

    fn name(&self) -> &'static str {
        // (Compose shows nothing in the inspector)
        "ClockDialModifier"
    }
}

/// What the dial node's gesture coroutines share with it.
struct ClockDialShared {
    state: RefCell<Rc<AnalogTimePickerState>>,
    auto_switch_to_minute: Cell<bool>,
    animation_spec: RefCell<Arc<dyn AnimationSpec<f32>>>,
    offset_x: Cell<f32>,
    offset_y: Cell<f32>,
    center: MutableState<IntOffset>,
    handle: RefCell<Option<NodeHandle>>,
}

impl ClockDialShared {
    fn state(&self) -> Rc<AnalogTimePickerState> {
        self.state.borrow().clone()
    }

    fn animation_spec(&self) -> Arc<dyn AnimationSpec<f32>> {
        self.animation_spec.borrow().clone()
    }

    fn handle(&self) -> Option<NodeHandle> {
        self.handle.borrow().clone()
    }

    /// The distance from the middle within which a 24-hour clock's hour is the inner ring's, for the dial's size
    /// (Compose's private `maxDist`).
    fn max_dist(&self) -> f32 {
        let Some(handle) = self.handle() else { return 0.0 };
        let density = handle.require_density();
        density.to_px(MaxDistance) * density.round_to_px(self.state().current_diameter()) as f32
            / density.round_to_px(TimePickerTokens::ClockDialContainerSize) as f32
    }

    /// Clears the focus (Compose's `currentValueOf(LocalFocusManager).clearFocus()`).
    fn clear_focus(&self) {
        if let Some(handle) = self.handle() {
            handle.current_value_of(&LocalFocusManager).clear_focus(false);
        }
    }

    /// Runs `future` in the node's coroutine scope (Compose's `coroutineScope.launch`).
    fn launch(&self, future: impl Future<Output = ()> + 'static) {
        if let Some(scope) = self.handle().and_then(|h| h.coroutine_scope()) {
            scope.launch(future);
        }
    }
}

/// The dial's node (Compose's internal `ClockDialNode`): taps pick the nearest number, drags turn the selector with
/// the finger (and pick the 24-hour clock's ring under it), both delegated to pointer input nodes of their own; it
/// tells the state the dial's diameter, and turns the selector to the new selection's value when it changes.
/// (Compose's node is a pointer input node itself, forwarding its events to the two; KompozR's delegated nodes take
/// their events themselves: the same two detectors get the same events.)
pub(crate) struct ClockDialNode {
    shared: Rc<ClockDialShared>,
    selection: TimePickerSelectionMode,
    pointer_input_tap_node: Option<DelegatedNode<SuspendingPointerInputModifierNode>>,
    pointer_input_drag_node: Option<DelegatedNode<SuspendingPointerInputModifierNode>>,
}

impl ClockDialNode {
    fn new(
        state: Rc<AnalogTimePickerState>,
        auto_switch_to_minute: bool,
        selection: TimePickerSelectionMode,
        animation_spec: Arc<dyn AnimationSpec<f32>>,
    ) -> ClockDialNode {
        ClockDialNode {
            shared: Rc::new(ClockDialShared {
                state: RefCell::new(state),
                auto_switch_to_minute: Cell::new(auto_switch_to_minute),
                animation_spec: RefCell::new(animation_spec),
                offset_x: Cell::new(0.0),
                offset_y: Cell::new(0.0),
                center: mutable_state_of(IntOffset::Zero),
                handle: RefCell::new(None),
            }),
            selection,
            pointer_input_tap_node: None,
            pointer_input_drag_node: None,
        }
    }

    /// The tap detector (Compose's `pointerInputTapNode`).
    fn tap_node(shared: Rc<ClockDialShared>) -> SuspendingPointerInputModifierNode {
        SuspendingPointerInputModifierNode::new(move |scope: PointerInputScope| {
            let (press, tap) = (shared.clone(), shared.clone());
            async move {
                scope
                    .detect_tap_gestures()
                    .on_press(move |_, offset: Offset| {
                        press.clear_focus();
                        press.offset_x.set(offset.x);
                        press.offset_y.set(offset.y);
                        async {}
                    })
                    .on_tap(move |offset: Offset| {
                        tap.clear_focus();
                        let shared = tap.clone();
                        tap.launch(async move {
                            let state = shared.state();
                            on_tap(
                                state,
                                offset.x,
                                offset.y,
                                shared.max_dist(),
                                shared.auto_switch_to_minute.get(),
                                shared.center.get(),
                                shared.animation_spec(),
                            )
                            .await;
                        });
                    })
                    .await
            }
        })
    }

    /// The drag detector (Compose's `pointerInputDragNode`).
    fn drag_node(shared: Rc<ClockDialShared>) -> SuspendingPointerInputModifierNode {
        SuspendingPointerInputModifierNode::new(move |scope: PointerInputScope| {
            let (drag, end) = (shared.clone(), shared.clone());
            async move {
                scope
                    .detect_drag_gestures(move |_, drag_amount: Offset| {
                        let shared = drag.clone();
                        drag.launch(async move {
                            shared.offset_x.set(shared.offset_x.get() + drag_amount.x);
                            shared.offset_y.set(shared.offset_y.get() + drag_amount.y);
                            let (offset_x, offset_y, center) =
                                (shared.offset_x.get(), shared.offset_y.get(), shared.center.get());
                            let state = shared.state();
                            state
                                .clone()
                                .rotate_to(
                                    atan(offset_y - center.y as f32, offset_x - center.x as f32),
                                    shared.animation_spec(),
                                    false,
                                )
                                .await;
                            move_selector(&*state, offset_x, offset_y, shared.max_dist(), center);
                        });
                    })
                    .on_drag_end(move || {
                        let shared = end.clone();
                        end.launch(async move {
                            let state = shared.state();
                            if shared.auto_switch_to_minute.get() {
                                state.set_selection(TimePickerSelectionMode::Minute);
                            }
                            state.on_gesture_end(shared.animation_spec()).await;
                        });
                    })
                    .await
            }
        })
    }

    /// Compose's `updateNode`: the new parts; a new selection turns the selector to its value.
    fn update_node(
        &mut self,
        state: Rc<AnalogTimePickerState>,
        auto_switch_to_minute: bool,
        selection: TimePickerSelectionMode,
        animation_spec: Arc<dyn AnimationSpec<f32>>,
    ) {
        *self.shared.state.borrow_mut() = state.clone();
        self.shared.auto_switch_to_minute.set(auto_switch_to_minute);
        *self.shared.animation_spec.borrow_mut() = animation_spec.clone();
        if self.selection != selection {
            self.selection = selection;
            self.shared.launch(state.animate_to_current(animation_spec));
        }
    }
}

impl ModifierNode for ClockDialNode {
    node_capabilities!(layout_aware);

    fn on_attach(&mut self, cx: &NodeCx) {
        *self.shared.handle.borrow_mut() = Some(cx.handle());
        // (Compose delegates as it is made; a node has its context once attached)
        if self.pointer_input_tap_node.is_none() {
            self.pointer_input_tap_node = Some(cx.delegate(ClockDialNode::tap_node(self.shared.clone())));
            self.pointer_input_drag_node = Some(cx.delegate(ClockDialNode::drag_node(self.shared.clone())));
        }
    }
}

impl LayoutAwareModifierNode for ClockDialNode {
    fn on_remeasured(&mut self, size: IntSize) {
        self.shared.center.set(size.center());
        if let Some(handle) = self.shared.handle() {
            let diameter = handle.require_density().to_dp(size.width as f32);
            self.shared.state().set_current_diameter(diameter);
        }
    }
}

/// The dial (Compose's internal `ClockFace`): a circle in the dial's color with the selector drawn over it, the
/// hours (on a 24-hour clock 1..=12 outside, 13..=23 and 00 inside) or the minutes in fives round it, crossfading
/// between the two; taps and drags on it pick (see [`ClockDialNode`]). A focus group: the keyboard's focus goes round
/// its numbers (the first's previous the last, the last's next the first; on a 24-hour clock's hours through the
/// inner ring too).
#[kompozable]
pub(crate) fn ClockFace(
    modifier: Modifier,
    state: Rc<AnalogTimePickerState>,
    colors: TimePickerColors,
    auto_switch_to_minute: bool,
) {
    let focus_manager = LocalFocusManager.current();

    let first_outer_req = remember(FocusRequester::new);
    let last_outer_req = remember(FocusRequester::new);
    let first_inner_req = remember(FocusRequester::new);
    let last_inner_req = remember(FocusRequester::new);

    // TODO Load the motionScheme tokens from the component tokens file
    let dial = ClockDialModifier {
        state: state.clone(),
        auto_switch_to_minute,
        selection: state.selection(),
        animation_spec: MotionSchemeKeyTokens::DefaultSpatial.value::<f32>(),
    };
    Crossfade(
        state.clock_face_values(),
        modifier = modifier
            .background(colors.clock_dial_color, Arc::new(CircleShape))
            .then_element(dial)
            .draw_selector(state.clone(), colors)
            .focus_group(),
        animation_spec = MotionSchemeKeyTokens::DefaultEffects.value::<f32>(),
        content = move |screen: &'static [i32]| {
            let is_active_screen = std::ptr::eq(screen, state.clock_face_values());
            let is_minute = state.selection() == TimePickerSelectionMode::Minute;
            let is_24_hour = state.is24hour() && state.selection() == TimePickerSelectionMode::Hour;
            let (state, focus_manager) = (state.clone(), focus_manager.clone());
            let (first_outer_req, last_outer_req, first_inner_req, last_inner_req) =
                (first_outer_req.clone(), last_outer_req.clone(), first_inner_req.clone(), last_inner_req.clone());
            CircularLayout(
                Modifier.size(TimePickerTokens::ClockDialContainerSize).semantics(|s| s.selectable_group()),
                OuterCircleToSizeRatio,
                move || {
                    let (state, focus_manager) = (state.clone(), focus_manager.clone());
                    let (first_outer_req, last_outer_req, first_inner_req, last_inner_req) = (
                        first_outer_req.clone(),
                        last_outer_req.clone(),
                        first_inner_req.clone(),
                        last_inner_req.clone(),
                    );
                    KompozitionLocalProvider(
                        &[LocalContentColor.provides(colors.clock_dial_content_color_for(false))],
                        move || {
                            let last_index = screen.len() - 1;
                            for (index, value) in screen.iter().enumerate() {
                                let outer_value = if !state.is24hour() || is_minute { *value } else { *value % 12 };

                                let mut number = Modifier.semantics(move |s| s.set_traversal_index(index as f32 + 1.0));
                                if index == 0 {
                                    number = number.focus_requester(&first_outer_req);
                                }
                                if index == last_index {
                                    number = number.focus_requester(&last_outer_req);
                                }
                                let (focus_state, first_outer, last_outer, first_inner, last_inner) = (
                                    state.clone(),
                                    first_outer_req.clone(),
                                    last_outer_req.clone(),
                                    first_inner_req.clone(),
                                    last_inner_req.clone(),
                                );
                                number = number.focus_properties(move |p| {
                                    // The focus goes round: on a 24-hour clock's hours from the outer ring to the
                                    // inner one and back.
                                    let inner = focus_state.is24hour() && !is_minute;
                                    if index == 0 {
                                        p.previous = if inner { last_inner.clone() } else { last_outer.clone() };
                                    }
                                    if index == last_index {
                                        p.next = if inner { first_inner.clone() } else { first_outer.clone() };
                                    }
                                });
                                ClockText(
                                    number,
                                    state.clone(),
                                    outer_value,
                                    auto_switch_to_minute,
                                    focus_manager.clone(),
                                    is_active_screen,
                                );
                            }

                            if is_24_hour {
                                let (state, focus_manager) = (state.clone(), focus_manager.clone());
                                let (first_outer_req, last_outer_req, first_inner_req, last_inner_req) = (
                                    first_outer_req.clone(),
                                    last_outer_req.clone(),
                                    first_inner_req.clone(),
                                    last_inner_req.clone(),
                                );
                                CircularLayout(
                                    Modifier
                                        .layout_id(LayoutId::InnerCircle)
                                        .size(TimePickerTokens::ClockDialContainerSize)
                                        .background(Color::Transparent, Arc::new(CircleShape)),
                                    InnerCircleToSizeRatio,
                                    move || {
                                        let last_index = ExtraHours.len() - 1;
                                        for (index, inner_value) in ExtraHours.iter().enumerate() {
                                            let flat_index = index + 12;
                                            let is_first = index == 0;
                                            let is_last = index == last_index;

                                            let mut number = Modifier
                                                .semantics(move |s| s.set_traversal_index(flat_index as f32 + 1.0));
                                            if is_first {
                                                number = number.focus_requester(&first_inner_req);
                                            }
                                            if is_last {
                                                number = number.focus_requester(&last_inner_req);
                                            }
                                            let (last_outer, first_outer) =
                                                (last_outer_req.clone(), first_outer_req.clone());
                                            number = number.focus_properties(move |p| {
                                                if is_first {
                                                    p.previous = last_outer.clone();
                                                }
                                                if is_last {
                                                    p.next = first_outer.clone();
                                                }
                                            });
                                            ClockText(
                                                number,
                                                state.clone(),
                                                *inner_value,
                                                auto_switch_to_minute,
                                                focus_manager.clone(),
                                                is_active_screen,
                                            );
                                        }
                                    },
                                );
                            }
                        },
                    );
                },
            );
        },
    );
}
/// The dial's selector drawing (Compose's private `Modifier.drawSelector`).
trait DrawSelectorModifier {
    /// Draws the selector over the dial (Compose's private `Modifier.drawSelector`): the circle under it cleared, the
    /// numbers drawn, the selector's circle XOR-ed over them, its line from the middle and the middle's dot, then
    /// what the selector covers of the number in the selected content color under it all.
    fn draw_selector(self, state: Rc<AnalogTimePickerState>, colors: TimePickerColors) -> Modifier;
}

impl DrawSelectorModifier for Modifier {
    fn draw_selector(self, state: Rc<AnalogTimePickerState>, colors: TimePickerColors) -> Modifier {
        self.draw_with_content(move |scope| {
            let selector_pos = selector_pos(&state);
            let selector_offset_px = Offset::new(scope.to_px(selector_pos.x), scope.to_px(selector_pos.y));

            let selector_radius = scope.to_px(TimePickerTokens::ClockDialSelectorHandleContainerSize) / 2.0
                * scope.round_to_px(state.current_diameter()) as f32
                / scope.round_to_px(TimePickerTokens::ClockDialContainerSize) as f32;
            let selector_color = colors.selector_color;

            // clear out the selector section
            named_args!(scope.draw_circle(
                Color::Black,
                radius = selector_radius,
                center = selector_offset_px,
                blend_mode = BlendMode::Clear
            ));

            // draw the text composables
            scope.draw_content();

            // draw the selector and clear out the numbers overlapping
            named_args!(scope.draw_circle(
                selector_color,
                radius = selector_radius,
                center = selector_offset_px,
                blend_mode = BlendMode::Xor
            ));

            let stroke_width = scope.to_px(TimePickerTokens::ClockDialSelectorTrackContainerWidth);
            let current_angle = state.current_angle();
            let line_length = selector_offset_px
                - Offset::new(selector_radius * cosf(current_angle), selector_radius * sinf(current_angle));

            // draw the selector line
            let center = scope.center();
            named_args!(scope.draw_line(
                selector_color,
                center,
                line_length,
                stroke_width = stroke_width,
                blend_mode = BlendMode::SrcOver
            ));

            // draw the selector small dot
            let dot_radius = scope.to_px(TimePickerTokens::ClockDialSelectorCenterContainerSize) / 2.0;
            named_args!(scope.draw_circle(selector_color, radius = dot_radius, center = center));

            // draw the portion of the number that was overlapping
            named_args!(scope.draw_circle(
                colors.clock_dial_content_color_for(true),
                radius = selector_radius,
                center = selector_offset_px,
                blend_mode = BlendMode::DstOver
            ));
        })
    }
}

/// A number on the dial (Compose's private `ClockText`): 48 dp, described as a time ("9 o'clock", "13 hours", "30
/// minutes"), selected while the selector's middle is over it; a click (accessibility's: moving on to the minutes
/// as a tap would) or Enter or Space when focused (staying on the hours) picks it as a tap on the dial there would,
/// at once. It takes the focus out of touch mode on the shown screen while the dial's numbers do
/// ([`AnalogTimePickerState::is_dial_focusable`]); the selected number is the dial's focus requester's and takes the
/// focus when the dial's numbers become focusable. The arrow keys move the focus on (down, right) or back (up,
/// left); Tab leaves the dial — to the minute box from the hours, from the minutes to the AM/PM toggle (on a
/// 24-hour clock past the minute box), Shift+Tab back to the box being picked.
#[kompozable]
fn ClockText(
    modifier: Modifier,
    state: Rc<AnalogTimePickerState>,
    value: i32,
    auto_switch_to_minute: bool,
    focus_manager: FocusManager,
    is_active_screen: bool,
) {
    let input_mode_manager = LocalInputModeManager.current();
    let style = TimePickerTokens::ClockDialLabelTextFont.value();
    let density = LocalDensity.current();
    let max_dist = density.to_px(MaxDistance);
    let center: MutableState<Offset> = remember(|| mutable_state_of(Offset::Zero));
    let parent_center: MutableState<IntOffset> = remember(|| mutable_state_of(IntOffset::Zero));
    let bounds_in_parent: MutableState<Rect> = remember(|| mutable_state_of(Rect::Zero));
    let interaction_source = remember(MutableInteractionSource::new);
    let scope = remember_coroutine_scope();
    let content_description = number_content_description(state.selection(), state.is24hour(), value);

    let text = to_local_string_min(value, 1, &default_locale());
    let is_the_selected_value =
        remember_keyed((state.selection(), state.hour(), state.minute(), state.is24hour(), value), || {
            if state.selection() == TimePickerSelectionMode::Hour {
                if state.is24hour() { value == state.hour() } else { value == hour_for_display(&*state) }
            } else {
                // (Kotlin's `round`: halves to even)
                let closest_minute = ((state.minute() as f32 / 5.0).round_ties_even() * 5.0) as i32 % 60;
                value == closest_minute
            }
        });
    let selected = {
        let (state, bounds_in_parent) = (state.clone(), bounds_in_parent.clone());
        remember_keyed(StateKey(state.clone()), move || {
            derived_state_of(move || {
                let selector_pos = selector_pos(&state);
                let offset = Offset::new(density.to_px(selector_pos.x), density.to_px(selector_pos.y));
                bounds_in_parent.get().contains(offset)
            })
        })
    };

    let on_clock_text_click: Rc<dyn Fn(bool)> = {
        let (state, center, parent_center, scope) =
            (state.clone(), center.clone(), parent_center.clone(), scope.clone());
        Rc::new(move |auto_switch: bool| {
            let (state, center, parent_center) = (state.clone(), center.get(), parent_center.get());
            scope.launch(async move {
                on_tap(
                    state,
                    center.x,
                    center.y,
                    max_dist,
                    auto_switch,
                    parent_center,
                    Arc::new(SnapSpec::<f32>::new(0)),
                )
                .await;
            });
        })
    };

    if is_the_selected_value && is_active_screen {
        let state = state.clone();
        LaunchedEffect(state.is_dial_focusable(), async move {
            if state.is_dial_focusable() {
                state.dial_focus_requester.request_focus();
            }
        });
    }

    let mut number = modifier;
    if is_the_selected_value {
        number = number.focus_requester(&state.dial_focus_requester);
    }
    let positioned = (parent_center.clone(), bounds_in_parent.clone(), center.clone());
    let keys = (interaction_source.clone(), scope.clone(), center.clone(), on_clock_text_click.clone(), state.clone());
    let can_focus_state = state.clone();
    let click = on_clock_text_click;
    // TODO Load the motionScheme tokens from the component tokens file
    Box(
        content_alignment = Alignment::Center,
        modifier = number
            .on_globally_positioned(move |it| {
                let (parent_center, bounds_in_parent, center) = &positioned;
                parent_center.set(it.parent_coordinates().map_or(IntOffset::Zero, |p| p.size().center()));
                bounds_in_parent.set(it.bounds_in_parent());
                center.set(bounds_in_parent.get().center());
            })
            .minimum_interactive_component_size()
            .size(MinimumInteractiveSize)
            .on_key_event(move |it: &KeyEvent| {
                let (interaction_source, scope, center, on_clock_text_click, state) = &keys;
                if it.r#type == KeyEventType::KeyDown {
                    // The arrow keys navigation should follow the same flow as tabbing navigation.
                    // Down/Right moves focus forward and Up/Left moves focus backwards.
                    if matches!(
                        it.key,
                        Key::DirectionDown | Key::NumPadDirectionDown | Key::DirectionRight | Key::NumPadDirectionRight
                    ) {
                        focus_manager.move_focus(FocusDirection::Next);
                        return true;
                    } else if matches!(
                        it.key,
                        Key::DirectionUp | Key::NumPadDirectionUp | Key::DirectionLeft | Key::NumPadDirectionLeft
                    ) {
                        focus_manager.move_focus(FocusDirection::Previous);
                        return true;
                    }

                    // Tab leaves the dial: Shift+Tab back to the box being picked, Tab on to the next part.
                    if it.key == Key::Tab {
                        if it.is_shift_pressed() {
                            state.set_is_dial_focusable(false);
                            if state.selection() == TimePickerSelectionMode::Hour {
                                state.hour_node_focus_requester.request_focus();
                            } else {
                                state.minute_node_focus_requester.request_focus();
                            }
                        } else if state.selection() == TimePickerSelectionMode::Hour {
                            state.minute_node_focus_requester.request_focus();
                        } else if state.is24hour() {
                            // No AM/PM toggle: past the minute box.
                            state.minute_node_focus_requester.request_focus();
                            focus_manager.move_focus(FocusDirection::Next);
                        } else {
                            state.am_pm_node_focus_requester.request_focus();
                        }
                        return true;
                    }
                }
                if is_click(it) {
                    on_clock_text_click(false);
                    // Make sure indication is cleared.
                    let (source, center) = (interaction_source.clone(), center.get());
                    scope.launch(async move {
                        source.emit(PressInteraction::Release::new(PressInteraction::Press::new(center))).await
                    });
                    return true;
                }
                false
            })
            .focus_properties(move |p| {
                p.can_focus = is_active_screen
                    && can_focus_state.is_dial_focusable()
                    && input_mode_manager.input_mode() != InputMode::Touch;
            })
            .indication(interaction_source.clone(), Some(ripple(radius = MinimumInteractiveSize / 2.0)))
            .focusable(true, Some(interaction_source.clone()))
            .semantics(
                merge_descendants = true,
                properties = move |s| {
                    let click = click.clone();
                    s.on_click(None, move || {
                        click(auto_switch_to_minute);
                        true
                    });
                    s.set_selected(selected.value());
                },
            ),
        content = move || {
            Text(
                text.clone(),
                modifier =
                    Modifier.clear_and_set_semantics(move |s| s.set_content_description(content_description.clone())),
                style = style.clone(),
            );
        },
    );
}
/// An analog state as a key: by identity (Compose's `remember(state)` of a class without `equals`).
#[derive(Clone)]
struct StateKey(Rc<AnalogTimePickerState>);

impl PartialEq for StateKey {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

/// Children evenly round a circle of radius the layout's height times `radius_to_size_ratio`, the first at 12
/// o'clock (Compose's private `CircularLayout`); the inner circle's layout in the middle.
#[kompozable]
fn CircularLayout(modifier: Modifier, radius_to_size_ratio: f32, content: impl Fn() + 'static) {
    Layout(
        modifier = modifier,
        content = content,
        measure_policy = measure_policy(move |scope, measurables, constraints| {
            let radius_px = constraints.max_height as f32 * radius_to_size_ratio;
            let item_constraints = named_args!(constraints.copy(min_width = 0, min_height = 0));
            let is = |m: &dyn Measurable, id: LayoutId| m.layout_id().is_some_and(|i| i.is(&id));
            let placeables: Vec<_> = measurables
                .iter()
                .copied()
                .filter(|m| !is(*m, LayoutId::Selector) && !is(*m, LayoutId::InnerCircle))
                .map(|measurable| measurable.measure(item_constraints))
                .collect();
            let selector_measurable = measurables.iter().copied().find(|m| is(*m, LayoutId::Selector));
            let inner_measurable = measurables.iter().copied().find(|m| is(*m, LayoutId::InnerCircle));
            let theta = FullCircle / placeables.len() as f32;
            let selector_placeable = selector_measurable.map(|m| m.measure(item_constraints));
            let inner_circle_placeable = inner_measurable.map(|m| m.measure(item_constraints));

            scope.layout(constraints.min_width, constraints.min_height, move |p| {
                if let Some(selector_placeable) = &selector_placeable {
                    p.place(selector_placeable, 0, 0);
                }

                for (i, it) in placeables.iter().enumerate() {
                    let center_offset_x = constraints.max_width / 2 - it.width() / 2;
                    let center_offset_y = constraints.max_height / 2 - it.height() / 2;
                    // (Kotlin's `theta * i - QuarterCircle`: a Double, as QuarterCircle is)
                    let angle = (theta * i as f32) as f64 - QuarterCircle;
                    let offset_x = radius_px as f64 * angle.cos() + center_offset_x as f64;
                    let offset_y = radius_px as f64 * angle.sin() + center_offset_y as f64;
                    p.place(it, round_to_int(offset_x), round_to_int(offset_y));
                }

                if let Some(inner_circle_placeable) = &inner_circle_placeable {
                    p.place(
                        inner_circle_placeable,
                        (constraints.min_width - inner_circle_placeable.width()) / 2,
                        (constraints.min_height - inner_circle_placeable.height()) / 2,
                    );
                }
            })
        }),
    );
}

/// The side-by-side dial's size for the height there is (Compose's internal `ClockFaceSizeModifier`): its full size
/// from 384 dp, its middle one from 330 dp, else its smallest. (Compose's, a class without `equals`, is another
/// modifier each composition, its node updated with nothing to update; this one is equal to itself: the same layout.)
#[derive(Clone, PartialEq)]
pub(crate) struct ClockFaceSizeModifier;

impl ModifierNodeElement for ClockFaceSizeModifier {
    type Node = ClockFaceSizeModifier;
    fn create(&self) -> ClockFaceSizeModifier {
        ClockFaceSizeModifier
    }
    fn update(&self, _: &mut ClockFaceSizeModifier) {}
    fn name(&self) -> &'static str {
        "ClockFaceSizeModifier"
    }
}

impl ModifierNode for ClockFaceSizeModifier {
    node_capabilities!(layout);
}

impl LayoutModifierNode for ClockFaceSizeModifier {
    fn measure(
        &mut self,
        scope: &MeasureScope,
        measurable: &dyn Measurable,
        constraints: Constraints,
    ) -> MeasureResult {
        let max = scope.to_dp(constraints.max_height as f32);
        let size = scope.round_to_px(if max >= TimePickerMaxHeight {
            TimePickerTokens::ClockDialContainerSize
        } else if max >= TimePickerMidHeight {
            ClockDialMidContainerSize
        } else {
            ClockDialMinContainerSize
        });

        let placeable = measurable.measure(Constraints::fixed(size, size));
        scope.layout(placeable.width(), placeable.height(), move |p| p.place(&placeable, 0, 0))
    }
}
