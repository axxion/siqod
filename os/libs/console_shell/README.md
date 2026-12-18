# `console_shell`

Pure Siqod user-space console, keyboard, shell parser, and init/service manager models (`caps.allow = []`, zero `unsafe`):

- `ps2_kbd`: PS/2 scancode decoder supporting both Set 1 and Set 2 (`0xF0` break, `0xE0` extended), Shift/Ctrl/CapsLock modifier tracking, and key-repeat detection.
- `line_edit`: Bounded interactive line editor (cursor movement, mid-line insert, Backspace/Delete, 32-entry command history).
- `shell_parse`: Zero-trap shell command parser supporting single/double quotes, backslash escapes, pipelines (`|`), and I/O redirections (`<`, `>`, `>>`).
- `init_mgr`: Dependency-ordered init/service manager with cycle detection, topological startup, bounded restart policy with backoff, and reverse-order shutdown.
