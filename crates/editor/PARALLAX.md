# Parallax: gaps the editor met

Against Parallax at bf147518, after 0.10.1; each is still there. One entry, one pull request. When a fix is released, drop the workaround and the entry.

## 1. An app cannot tell which of two equal GPUs draws it

- **Needed:** the identity of the GPU that draws the window, so that the engine's process picks the same one. They share frames in its memory.
- **Happens:** `Window::gpu_specs()` gives `GpuSpecs` with names only. Two cards of one model have the same, and the engine may take the other.
- **Reproduce:** print `window.gpu_specs()` on a machine with two equal cards. (Read from the code: there is only one card here.)
- **Fix:** add `device_pci_bus_id` to `GpuSpecs` and fill it from wgpu's `AdapterInfo`, which has it, where the wgpu renderer makes the specs. The engine's wgpu has the same field, so the two can be compared.
- **Workaround:** `src/shell.rs` passes the name on, and the engine ends with a message when it got a GPU of another name. Two equal cards are not told apart.

## 2. A key event does not tell which key it is

- **Needed:** the key's place on the keyboard, and the left Shift apart from the right, as a game binds W A S D by place.
- **Happens:** `Keystroke::key` is what the key types in the layout in use. On a French keyboard the key at W's place comes as `z`. Modifiers come as four flags in `ModifiersChangedEvent`, so left and right are one.
- **Reproduce:** with the layout `fr`, press the key where a US keyboard has W in a focused element with `on_key_down` and print `event.keystroke.key`. (Read from the code: only a US layout was tried here.)
- **Fix:** a `code` beside `keystroke` in `KeyDownEvent` and `KeyUpEvent` (`upstream/gpui/src/interactive.rs`), named as the W3C's `KeyboardEvent.code` does. Wayland gives the key code to `wl_keyboard::Event::Key` in `upstream/gpui_platform_linux/src/linux/wayland/client.rs`, which drops it after `keystroke_from_xkb`. That also drops the presses of modifiers; an event of their own is needed for them.
- **Workaround:** `src/keys.rs` takes the places of a US keyboard, and every modifier for the left one.

## 3. The palette's scrollbar covers the rows' keys

- **Needed:** each action's key whole, in a palette long enough to scroll.
- **Happens:** the scrollbar lies over the right end of the rows, where the default row draws the key: "Ctrl+N" loses its last letter. Nothing of `Command` or `CommandItem` styles the row or its padding.
- **Reproduce:** a `Command` with twenty items that each have a bound `action`, as wide as a dialog, with a mouse.
- **Fix:** `plugins/command-palette/src/state.rs`, where the list gets its `Scrollbar::vertical`: keep the bar's width free at the end of the rows while the list scrolls.
- **Workaround:** `palette_row` in `src/editor.rs` draws the whole row, with the key clear of the bar.

## 4. The code editor and the widgets cannot be in one app

- **Needed:** `plugins/code-editor` beside Parallax's own widgets.
- **Happens:** the plugin registers the actions `ui::SelectLeft` and its neighbours a second time, and GPUI ends the app at launch: "Action with name `ui::SelectLeft` already registered".
- **Reproduce:** an app on `parallax` with the plugin as a dependency and one of its types used.
- **Fix:** `plugins/code-editor/src/support/actions.rs` takes the actions of `parallax::widgets::actions` instead of its own.
- **Workaround:** the crate `code-editor/` here builds the plugin's own files from its checkout with that one module replaced. Its list of modules and dependencies must follow the plugin's.

## 5. Keys do not always reach a text in a dock

- **Needed:** Enter, Ctrl+S and every other bound key in a focused text, always.
- **Happens:** at times only letters arrive. A dock's tab group tracks the focus handle of its panel (`plugins/kit-base/src/dock/tab_group.rs`, `track_focus(&focus_handle)`), which a panel that is one text also draws. When the group is drawn anew and the panel comes from the cache, the group's place in the tree of keys is the newest, and GPUI sends keys to the newest: the panel's contexts and actions are not on the way.
- **Reproduce:** a panel whose `focus_handle` is its editor's, with completions. Type `f(`, wait, type `"`, wait for the list, press Enter: the list stays.
- **Fix:** `DispatchTree::focusable_node_id` in GPUI's `key_dispatch.rs` takes, of the places with one handle, the innermost and not the last.
- **Workaround:** the panel in `src/text.rs` has a handle of its own, which hands the focus on. The other panels still share theirs with the docks; no key was seen lost there.

## 6. A code editor has no height in a panel

- **Needed:** an editor as tall as its panel, with its context menu.
- **Happens:** the editor puts itself in a `ContextMenu` and gives that its own size, but `ContextMenu::style` is the style of the menu that opens. The editor is two lines high, and its menu as large as the editor should be.
- **Reproduce:** `Editor::new(&state).h(relative(1.))` in a `flex_1` container, then a right click.
- **Fix:** let `ContextMenu` take a style for what it is around, and use it in `plugins/code-editor/src/editor_view`.
- **Workaround:** `src/text.rs` empties the editor's menu and puts a `ContextMenu` of its own in the one cell of a grid, which stretches it.

## 7. The code editor's font may not be there

- **Needed:** letters of one width on any Linux.
- **Happens:** the editor takes the first of the theme's `mono_families`, installed or not, and the list begins with fonts of macOS. The text comes in the font for everything else.
- **Reproduce:** an editor on a Linux without Menlo.
- **Fix:** `plugins/code-editor/src/editor_view/editor.rs` takes `TextTokens::usable_mono`, as the widgets do, with DejaVu Sans Mono, Noto Sans Mono and Liberation Mono in the list.
- **Workaround:** `src/editor.rs` looks for the first that is there and gives the theme the list from it on.

## 8. A panel cannot ask before it is closed

- **Needed:** a question about unsaved changes when a tab is closed.
- **Happens:** `Panel::on_removed` comes when it has happened. Nothing is asked before.
- **Reproduce:** close a tab of a `DockArea` with its button.
- **Fix:** a `fn may_close(&mut self, window, cx) -> bool` on `Panel`, true by default, asked in `plugins/kit-base/src/dock/tab_group.rs` before a close.
- **Workaround:** `src/editor.rs` puts the closed panel back and then asks.

## 9. `Placement` is not exported by the docks

- **Needed:** to split a dock at a side.
- **Happens:** `InsertTarget::Split` of `parallax-dock-panels` takes the `Placement` of `parallax-kit-base`, which it does not export; the `Placement` of `parallax` is another type.
- **Reproduce:** write `InsertTarget::Split` with only `parallax` and `parallax-dock-panels` as dependencies.
- **Fix:** `pub use parallax_kit_base::Placement;` in `plugins/dock-panels/src/lib.rs`.
- **Workaround:** a dependency on `parallax-kit-base`.

## 10. The docks' tabs and lines cannot be restyled

- **Needed:** round tabs, a plain title for a panel that is alone, cards with a gap between them.
- **Happens:** the skin's tab bar has no parts in `ThemeStyles`, as the other widgets have. The edge of a dock draws a line in `colors.border` that `set_split_divider_line_visible(false)` does not turn off: that is only for splits.
- **Reproduce:** a `DockArea` with a dock on each side, and the lines of the splits turned off.
- **Fix:** parts for the bar, a tab and its close button in `plugins/dock-panels/src/tab_panel.rs`; the same switch in `DockSkin::render_resize_handle` of `src/dock.rs`.
- **Workaround:** `src/docks.rs` has a renderer of its own around the skin, with the tab bar written anew. The theme's `border` is the frame's colour, so that the line is not seen.

## 11. Round corners do not clip what is inside

- **Needed:** a panel's content cut to its card's corners, whatever it draws.
- **Happens:** `overflow_hidden` clips to the rectangle; `rounded` rounds only the element's own background and border.
- **Reproduce:** `div().rounded(px(8.)).overflow_hidden()` around a child with a background.
- **Fix:** corner radii in GPUI's `ContentMask`, and in the shaders' clip.
- **Workaround:** `src/docks.rs` lays a ring in the frame's colour over the corners. It needs one colour behind all cards.

## 12. The pointer cannot be caught

- **Needed:** while the game plays in the view, a pointer that is hidden, stays where it is and tells only how far it was moved. Else a camera that turns by the mouse stops at the edge of the screen.
- **Happens:** GPUI has places of the pointer and no motions, and nothing to lock it. `hide_cursor_until_mouse_moves` only hides it.
- **Reproduce:** search `upstream/gpui/src/platform.rs` for a way to lock it.
- **Fix:** `Window::lock_pointer` and `unlock_pointer`, and an event with the motion. On Wayland `zwp_pointer_constraints_v1` and `zwp_relative_pointer_v1` in `gpui_platform_linux`; the other platforms have the same as winit uses.
- **Workaround:** none. The view goes by the places; the engine's own window catches the pointer.
