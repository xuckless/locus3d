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
