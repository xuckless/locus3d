//! How the docks look: each group of panels is a card on the window's frame, with a quiet title, or tabs when it has several
//! or one that can be closed. What the docks do is Parallax's; its own skin has no parts to style (PARALLAX.md).

use std::{rc::Rc, sync::Arc};

use parallax::{
    gpui::{AnyView, Axis, Point},
    icons::icon,
    prelude::*,
    widgets::{ControlSize, Tooltip},
};
use parallax_dock_panels::{
    BasePanelView, DockArea, DockAreaRenderer, DockContext, DockPlacement, DockSkin, DragPanel,
    DropIndicator, NodeId, PanelHandle, PanelState, TabGroupContext, TabGroupRenderer,
};
use parallax_kit_base::resizable::ResizeHandleContext;

use crate::{
    look::{BAR, CARD, FIELD, GAP, ICON, INNER, ROW, SMALL_ICON, Tone},
    panel::carried,
};

/// An area with these looks.
pub fn area(window: &mut Window, cx: &mut App) -> Entity<DockArea> {
    let mut made = None;
    let area = cx.new(|cx| {
        let skin = made.insert(DockSkin::new(cx)).clone();
        DockArea::new("editor", Some(1), window, cx).with_renderer(Rc::new(Cards(skin)))
    });
    if let Some(skin) = made {
        // The gap between the cards is line enough. The skin tells the area, which has to be there for it.
        skin.set_split_divider_line_visible(false, cx);
    }
    area
}

struct Cards(Rc<DockSkin>);

impl DockAreaRenderer for Cards {
    fn frame(&self, window: &mut Window, cx: &mut App) -> Stateful<Div> {
        // Each card has the other half around itself.
        (self.0.frame(window, cx))
            .bg(Tone::Frame.of(cx))
            .p(GAP / 2.)
            .pt_0()
    }

    fn center_frame(&self, window: &mut Window, cx: &mut App) -> Stateful<Div> {
        self.0.center_frame(window, cx)
    }

    fn split_frame(
        &self,
        node: NodeId,
        axis: Axis,
        window: &mut Window,
        cx: &mut App,
    ) -> Stateful<Div> {
        let frame = self.0.split_frame(node, axis, window, cx);
        frame.bg(Tone::Frame.of(cx))
    }

    fn render_split_handle(
        &self,
        handle: &ResizeHandleContext,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<AnyElement> {
        self.0.render_split_handle(handle, window, cx)
    }

    /// Nothing stays of a closed dock: the title bar and the View menu open it again.
    fn closed_dock_extent(&self, _: DockPlacement) -> Pixels {
        px(0.)
    }

    fn render_dock(
        &self,
        dock: &DockContext,
        content: AnyElement,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        self.0.render_dock(dock, content, window, cx)
    }

    fn build_placeholder(
        &self,
        state: &PanelState,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<Arc<dyn BasePanelView>> {
        self.0.build_placeholder(state, window, cx)
    }

    fn tab_group_renderer(&self) -> Rc<dyn TabGroupRenderer> {
        Rc::new(Card(self.0.tab_group_renderer()))
    }
}

struct Card(Rc<dyn TabGroupRenderer>);

/// A panel's tab on its way, and what the pointer carries.
struct Carried {
    panel: Arc<dyn BasePanelView>,
    grabbed: Point<Pixels>,
}

impl Render for Carried {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let title = PanelHandle::of(&self.panel).map(|panel| panel.title(window, cx));
        carried(div().children(title), self.grabbed, cx)
    }
}

/// Takes a panel that is dropped on it, before the tab `at` or after the last one.
fn takes<E: InteractiveElement + StatefulInteractiveElement>(
    element: E,
    group: &TabGroupContext,
    at: Option<usize>,
) -> E {
    if !group.is_droppable() {
        return element;
    }
    let group = group.clone();
    (element.drag_over::<DragPanel>(|style, _, _, cx| style.bg(Tone::Accent.faint(cx)))).on_drop(
        move |drag: &DragPanel, window, cx| {
            cx.stop_propagation();
            // Past the last tab of its own group it lands in the last place, not after it.
            let own = drag.source() == group.node();
            let at = at.or_else(|| own.then(|| group.panels().len() - 1));
            group.drop_panel(drag.clone(), at, true, window, cx);
        },
    )
}

impl Card {
    fn tab(
        group: &TabGroupContext,
        at: usize,
        alone: bool,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let panel = &group.panels()[at];
        let id = panel.panel_id(cx);
        let front = group.active_panel().map(|front| front.panel_id(cx)) == Some(id);
        let closable = group.is_panel_closable(id, cx);
        let handle = PanelHandle::of(panel);
        let words = handle.map(|handle| handle.title(window, cx));
        let drag = (group.is_draggable())
            .then(|| group.drag_panel(at, cx))
            .flatten();
        let carried = panel.clone();
        let (chosen, closed, middle) = (group.clone(), group.clone(), group.clone());
        let tab = div()
            .id(("tab", at))
            .flex()
            .flex_none()
            .items_center()
            .gap_1()
            .h(ROW)
            .px_2()
            .rounded(FIELD)
            .text_color(Tone::Quiet.of(cx))
            // A panel alone in its card has a title, not a tab.
            .when(!alone || closable, |tab| {
                let hover = Tone::Text.of(cx);
                tab.hover(move |style| style.text_color(hover))
                    .when(front, |tab| {
                        tab.bg(Tone::Raised.of(cx)).text_color(Tone::Text.of(cx))
                    })
                    .on_click(move |_, window, cx| chosen.select_tab(at, window, cx))
            })
            .children(words)
            .when(closable, |tab| {
                tab.pr_1()
                    .on_aux_click(move |event: &ClickEvent, window, cx| {
                        if event.is_middle_click() {
                            cx.stop_propagation();
                            middle.close(id, window, cx);
                        }
                    })
                    .child(
                        div()
                            .id(("close", at))
                            .flex()
                            .items_center()
                            .justify_center()
                            .size(ICON)
                            .rounded(INNER)
                            .hover(|style| style.bg(Tone::Line.of(cx)))
                            .child(icon("x").size(SMALL_ICON).color(Tone::Quiet.of(cx)))
                            .on_click(move |_, window, cx| {
                                cx.stop_propagation();
                                closed.close(id, window, cx);
                            }),
                    )
            })
            .when_some(drag, |tab, drag| {
                tab.on_drag(drag, move |drag, grabbed, _, cx| {
                    cx.stop_propagation();
                    drag.set_drag_offset(grabbed);
                    let panel = carried.clone();
                    cx.new(|_| Carried { panel, grabbed })
                })
            });
        takes(tab, group, Some(at)).into_any_element()
    }
}

impl TabGroupRenderer for Card {
    fn frame(&self, group: &TabGroupContext, window: &mut Window, cx: &mut App) -> Stateful<Div> {
        (self.0.frame(group, window, cx))
            .bg(Tone::Frame.of(cx))
            .p(GAP / 2.)
    }

    fn render_tab_bar(
        &self,
        group: &TabGroupContext,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let shown: Vec<usize> = (group.panels().iter().enumerate())
            .filter(|(_, panel)| panel.visible(cx))
            .map(|(at, _)| at)
            .collect();
        let tabs: Vec<_> = (shown.iter())
            .map(|at| Self::tab(group, *at, shown.len() == 1, window, cx))
            .collect();
        let front = group.active_panel();
        let extra = front
            .and_then(PanelHandle::of)
            .and_then(|handle| handle.title_suffix(window, cx));
        let zoomable = front.is_some_and(|panel| panel.zoomable(cx));
        let (image, words) = match group.is_zoomed() {
            true => ("minimize-2", "Back to its place"),
            false => ("maximize-2", "Fill the window"),
        };
        let zoom = zoomable.then(|| {
            let group = group.clone();
            let button = Button::new("zoom")
                .icon(icon(image).size(SMALL_ICON).color(Tone::Quiet.of(cx)))
                .accessibility_label(words)
                .variant(ButtonVariant::Ghost)
                .size(ControlSize::Small)
                .on_click(move |_, window, cx| group.toggle_zoom(window, cx));
            Tooltip::new("zoom-tip", words).trigger(button)
        });
        let rest = takes(div().id("after-tabs").flex_1().h_full(), group, None);
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap_0p5()
            .h(BAR)
            .px_1()
            .rounded_t(CARD)
            .bg(Tone::Panel.of(cx))
            .text_sm()
            .child(
                div()
                    .id("tabs")
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .items_center()
                    .gap_0p5()
                    .overflow_x_scroll()
                    .children(tabs)
                    .child(rest),
            )
            .children(extra)
            .children(zoom)
            .into_any_element()
    }

    fn content_frame(&self, _: &TabGroupContext, _: &mut Window, cx: &mut App) -> Stateful<Div> {
        div().id("card").bg(Tone::Panel.of(cx)).rounded_b(CARD)
    }

    fn render_active_panel(
        &self,
        panel: AnyView,
        group: &TabGroupContext,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        // GPUI clips to rectangles. A ring in the frame's tone, whose inner edge is the card's, lies over what would stand
        // out of the round corners; the rest of it is outside, where it is cut away.
        let ring = CARD * 0.5;
        div()
            .relative()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .child(self.0.render_active_panel(panel, group, window, cx))
            .child(
                div()
                    .absolute()
                    .left(-ring)
                    .right(-ring)
                    .bottom(-ring)
                    // The upper corners are the title's.
                    .top(-CARD * 2.)
                    .border(ring)
                    .rounded(CARD + ring)
                    .border_color(Tone::Frame.of(cx)),
            )
            .into_any_element()
    }

    fn render_drop_indicator(
        &self,
        indicator: DropIndicator,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<AnyElement> {
        self.0.render_drop_indicator(indicator, window, cx)
    }

    fn render_empty(
        &self,
        group: &TabGroupContext,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<AnyElement> {
        self.0.render_empty(group, window, cx)
    }
}
