# mem_search

A real-time memory scanning GUI tool for Linux processes. Search, inspect, and edit process memory with an interactive interface built with [egui](https://github.com/emilk/egui).

## Features

- **Process Attachment** — Attach to a running process by PID or pick from a filtered process list
- **Multi-type Search** — Search memory as u8/u16/u32/u64, i8/i16/i32/i64, f32/f64, or ASCII strings
- **Incremental Results** — Search results stream in progressively, with a progress bar showing scan status
- **Live Value Display** — Values at found addresses are re-read from the process every frame (200 per cycle)
- **Inline Editing** — Double-click a value to edit it in-place; writes use `process_vm_writev` (requires ptrace)
- **Refine** — Filter existing results by a new value without a full rescan
- **Toast Notifications** — Errors and status messages appear as animated toasts with progress bars
- **Log Panel** — Timestamped event log with PID and process name context

## Usage

```
cargo run --release
```

1. Enter a PID and click **Set PID**, or click **Choose...** to pick from a process list
2. Select a search type from the dropdown (u64, ASCII, etc.)
3. Enter a value (decimal, `0x`-prefixed hex, or plain string for ASCII)
4. Click **Search** — results appear incrementally in the right panel
5. Double-click the **Value** column to edit an address inline
6. Use **Refine** to narrow existing results by a different value

## Requirements

- Linux with `/proc` filesystem
- `process_vm_readv`/`process_vm_writev` support (root may be required for write)

## Build

```
cargo build --release
```

---

*This project was generated with assistance from [opencode](https://opencode.ai) using the **big-pickle** model.*
