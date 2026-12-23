# Parallax: gaps the editor met

Against Parallax 0.10.1; each was still there in the checkout at 1da5fcb0. One entry, one pull request. When a fix is released, drop the workaround and the entry.

## 1. The title bar's close button does not ask

- **Needed:** `Window::on_window_should_close` to run however the window is closed, so the editor can warn about unsaved changes.
- **Happens:** with `WindowChrome::Client`, the button that `Scaffold` draws calls `window.remove_window()`. The callback never runs and the window is gone. The compositor's own close does ask.
- **Reproduce:** open a window with `WindowChrome::Client.options(..)` and a `Scaffold`, call `window.on_window_should_close(cx, |_, _| false)`, click the close button. The window closes.
- **Fix:** `crates/widgets/src/scaffold/title_bar.rs:219`, `WindowButton::Close => window.remove_window()`. GPUI has no public way to ask, because `on_window_should_close` (`upstream/gpui/src/window.rs`) gives the closure straight to the platform window. Keep the closure in `Window` too, add `Window::request_close(cx)` that asks it and removes the window only on `true`, and call that from the button.
- **Workaround:** `src/main.rs`: the model outlives the window. `on_window_closed` opens the window again with the question when there are unsaved changes (`QuitMode::Explicit`). It flashes, and the panels' layout starts over.

## 2. The command palette ignores Enter, Up and Down

- **Needed:** type, press Enter, run the command.
- **Happens:** nothing. The palette binds `enter`, `up` and `down` in the context `Command`, but the focus is in its search `TextField`, deeper in the tree, whose own bindings for the same keys win. The field emits `TextFieldEvent::Submit`, and `CommandState::on_query_input_event` drops everything but `Change`. Enter was seen to do nothing; Up and Down follow from the same bindings.
- **Reproduce:** a searchable `Command` with one item and an `on_confirm`; focus it, press Enter. `on_confirm` does not run.
- **Fix:** `plugins/command-palette/src/state.rs`, `init`: bind the three keys in `Command > TextField` as well as `Command`. A test should send the keys through the window with the field focused.
- **Workaround:** `src/main.rs` adds those bindings after `parallax_command_palette::init`.

## 3. Palette rows cannot show keys bound in the app's context

- **Needed:** each action's key beside its name, as in the menus.
- **Happens:** `CommandItem::action` looks the key up from the palette's own focus. The palette is in a dialog, outside the app's key context, so a binding such as `Editor && !TextField` is not found. Confirming also sends the action to that focus, where the app does not hear it.
- **Reproduce:** bind an action in the context `App`, put `key_context("App")` on the main view, show a palette with that action in `Modals::open`. The row has no key and confirming does not reach the main view's `on_action`.
- **Fix:** `Command::action_context(FocusHandle)`, as `DropdownMenu` has, used in `keybinding_for`'s lookup and in `confirm` (`plugins/command-palette/src/state.rs`, `command.rs`).
- **Workaround:** `palette_row` in `src/editor.rs` draws the whole row, and `on_confirm` runs the action.

## 4. A dropdown's trigger cannot fill its row

- **Needed:** an enum's button in the inspector as wide as the number and text boxes above and below it.
- **Happens:** `DropdownMenu` wraps the trigger in a plain `div()`, and its `Styled` styles the open menu. A width on the button has nothing to fill, so it stays as wide as its text.
- **Reproduce:** `div().w(px(300.)).child(DropdownMenu::new("m").trigger(Button::new("b").label("One").w_full()))`.
- **Fix:** `crates/widgets/src/menu.rs`, `DropdownMenu::render`: a style for the wrapper (`trigger_style`, or `.w_full()` when the trigger asks for it), passed on to `Popup`.
- **Workaround:** none; the buttons are as wide as their text.

## 5. An app cannot tell which of two equal GPUs draws it

- **Needed:** the identity of the GPU that draws the window, so that the engine's process picks the same one. They share frames in its memory.
- **Happens:** `Window::gpu_specs()` gives `GpuSpecs` with names only. Two cards of one model have the same, and the engine may take the other.
- **Reproduce:** print `window.gpu_specs()` on a machine with two equal cards. (Read from the code: there is only one card here.)
- **Fix:** add `device_pci_bus_id` to `GpuSpecs` and fill it from wgpu's `AdapterInfo`, which has it, where the wgpu renderer makes the specs. The engine's wgpu has the same field, so the two can be compared.
- **Workaround:** `src/shell.rs` passes the name on, and the engine ends with a message when it got a GPU of another name. Two equal cards are not told apart.
