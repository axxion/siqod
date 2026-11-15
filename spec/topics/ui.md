# Topic: ui (placeholder)

The user-interface stack (`std.gfx`, `std.ui`, effect `!ui`) is being built (docs/ui-design.md, task 5.6). This sheet becomes the model's rules, the widget list and one worked screen when task 5.6w lands. Until then:

- `!ui` is the effect `std.ui` needs; a package must allow it in `[caps]`.
- `siq api std.gfx` lists what exists today (software rendering, images, paths); `siq api std.ui` lists the widgets when they exist.
- Build UI programs for a target with `siq topic targets`.
