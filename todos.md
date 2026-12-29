# To do

- **Use `bevy_ui` and `bevy_feathers` for the whole user interface, and remove `bevy_egui`.** The editor of the debug plugin (`bevy_ghx_proc_gen/src/debug_plugin/egui_editor.rs`) is the only part that uses `egui`. The cursor panel of the debug plugin, and the key hints and the status text of the examples, already use `bevy_ui`. The change also removes:
  - the feature `egui-edit` and the export of `bevy_egui`, which breaks the API;
  - `EguiPlugin` and `absorb_egui_inputs` in `bevy_examples/src/plugin.rs`.
