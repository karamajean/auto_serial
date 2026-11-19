# auto_serial

[繁體中文](README.md) | English

A serial terminal for EVB / MCU firmware debugging. It reconnects by itself after the board is power-cycled or the USB cable is replugged, so there is no port to pick again and no session to reopen.

Two front ends share the same scanning, line splitting and highlighting code:

- `auto_serial_gui.exe`: windowed version (GPUI)
- `auto_serial.exe`: command-line version

<!-- TODO: add a GUI screenshot, suggested path docs/images/gui.png -->
<!-- ![GUI](docs/images/gui.png) -->

How it differs from PuTTY or Tera Term:

- No setup: it finds a USB serial port and connects on start
- Several instances can run side by side; each skips ports that are already in use and locks its own
- After a disconnect it waits for the same port only and never takes another one
- Log lines are colored by keyword and saved to a plain-text file

## Quick start

**GUI**

```
auto_serial_gui.exe          scan and connect automatically
auto_serial_gui.exe COM4     connect to COM4 only
```

**CLI**

```
auto_serial.exe              scan and connect automatically
auto_serial.exe COM4         connect to COM4 only
auto_serial.exe --backspace=8    send 0x08 for Backspace (default 0x7f, the Linux tty erase; can combine with a COM argument)
```

The GUI window title is `AutoSerial v<version>` (the CLI terminal title also gets the port once connected, for example `AutoSerial v0.2.2 - COM4`). Once connected, the GUI status bar shows the port and baud rate, and the log is written to the `logs/` folder.

## Features

### Automatic scan and connect

- Candidates: USB serial ports (a USB VID is present, or the description contains `cp210`, `ftdi`, `ch340`, `uart`, `pl2303` or `prolific`); Bluetooth ports are excluded
- Ports are tried in order and the first one that opens is locked; ports held by another program are skipped
- The last connected port is stored in `.last_com` next to the exe and is tried first on the next scan
- After the lock, a disconnect only waits for that same port name to come back

### Log highlighting

Each line is handled on its own. The rules live in `crates/core/src/highlight.rs`:

| Content | Examples |
|---|---|
| Tags | `[LINK]`, `[BOOT]`, `[ERROR]`, `[WARN]`; any other `[xxx]` gets the general tag color |
| Direction | `RX`, `<-`, `TX`, `->` |
| Protocol keywords | `HELLO`, `HELLO_ACK`, `STATE` |
| Hardware and pins | `PB.15`, `UART3`, `M253`, `HMI` |
| Hex | frame header `A5`, `0x01`, data bytes `06 01 C0` |
| Counters | `errors N`, `lost N`, `valid N`, colored by whether the value is 0 |

Example:

```text
[LINK] RX HELLO    : A5 04 10 20 30 40 50 60 7F
[LINK] TX HELLO_ACK: A5 03 11 22 33 44 55 66
[LINK] waiting for the HMI: rx bytes 128, valid frames 0, uart errors 3, lost 1
```

The palette is Catppuccin Mocha; the GUI also has a light theme.

### Log files

- Path: `logs/serial_{port}_{YYYYMMDD_HHMMSS}_pid{PID}.log`
- `logs/` is relative to the **working directory at launch**, not to the exe; the GUI status bar shows the full path
- The file holds the raw text without color codes, ready for an editor or grep
- Every connection, including a reconnect, starts a new file

### GUI only

- Toolbar: port drop-down ("auto scan" plus every COM port on the system), baud drop-down (9600 to 3000000, default 115200), backspace drop-down (`DEL 0x7F` default / `BS 0x08`, takes effect immediately), connect / disconnect button
- 🕒 toggles the receive time (`HH:MM:SS.mmm`) in front of each line
- 🗑 clears the screen; ☀ / ☾ switches between the dark and light theme
- Whole-line selection and copy
- Long lines are not wrapped; the view scrolls horizontally
- Scrolling up is not interrupted by new data; scrolling back to the bottom resumes following
- Scrollback is capped at 100,000 lines; the log file keeps everything

## Usage

### Keys

| Key | GUI | CLI |
|---|---|---|
| Printable characters | Sent to the board as UTF-8 | Same |
| Enter | Sends `\r` | Same |
| Backspace | Sends `0x7f` (toolbar "退格" switches to `0x08`) | Sends `0x7f` (`--backspace=8` switches to `0x08`) |
| Tab | Sends `\t` | Same |
| Esc | Sends `0x1b` | Same |
| Ctrl+C | Copies when lines are selected; otherwise sends `0x03` | Quits the program |
| Ctrl+L | Clears the screen and scrollback (the log file is untouched) | Same |

### Mouse (GUI)

- Click: select one line
- Drag: select several lines
- Shift + click: extend the selection
- Shift + wheel: scroll horizontally

### Status messages

The messages themselves are shown in Chinese.

| Message | Meaning |
|---|---|
| 搜尋裝置中 / 未偵測到相容的序列埠裝置 | Auto scan has not found a candidate yet |
| 所有符合條件的裝置皆已被佔用 | No candidate could be opened; scanning again in 2 seconds |
| 正在等待 COMx 上線並連線 | The locked port is not present (USB unplugged or board not powered) |
| 無法開啟 COMx: reason | The port is present but cannot be opened, usually because another program holds it |
| ● 已連線 COMx @ baud | Connected |

## GUI versus CLI

| Item | GUI | CLI |
|---|---|---|
| Baud rate | Chosen in the toolbar | Fixed at 115200 |
| Picking a port | Drop-down or command-line argument | Command-line argument |
| Ctrl+C | Copy, or send `0x03` | Quit |
| Lines that already carry ANSI colors | Color codes removed, shown as plain text | Passed through; the terminal colors them |
| Backspace, `\r` and other control characters | Handled by the GUI (see Known limitations) | Handled by the terminal |
| Timestamps | Can be toggled | None |
| Selection and copy | Whole lines | The terminal's own selection |

## Building from source

Requirements:

- Windows
- The Rust toolchain is pinned to 1.99.1 by `rust-toolchain.toml` (`gpui-kit 0.9.0`, used by the GUI, needs a recent compiler); rustup picks it up automatically

```
cargo build --release                      CLI only (workspace default)
cargo build --release -p auto_serial_gui   GUI
cargo test --workspace                     all tests
```

The binaries are `target/release/auto_serial.exe` and `target/release/auto_serial_gui.exe`.

Notes:

- cargo cannot overwrite the GUI exe while it is running; close the window before building
- In a shell with `NO_COLOR` set, the CLI golden test fails because crossterm emits no color codes

## Project layout

```
crates/
├── core/   front-end independent logic; no terminal or GUI dependency
│   ├── scan.rs        candidate filtering, .last_com, opening the port
│   ├── linesplit.rs   byte stream to lines (UTF-8 split across chunks, text without a newline)
│   ├── highlight.rs   splits a line into spans with a semantic role
│   ├── logfile.rs     log file naming
│   └── timestamp.rs   timestamps
├── cli/    command-line front end (crossterm)
└── gui/    windowed front end (GPUI)
    ├── runner.rs      background thread: scan, connect, read, write the log file
    ├── app.rs         main window: toolbar, log list, status bar
    ├── text.rs        raw text to displayable text
    ├── input.rs       keystrokes to the bytes sent
    ├── selection.rs   whole-line selection and copy
    └── theme.rs       colors
```

Data flow in the GUI:

```
serial port → runner thread (split lines, write log file) → channel → UI drains every 16 ms → highlight → only visible lines are drawn
```

## Known limitations

- The GUI is not a full terminal emulator: it handles Backspace, `\r` (overwrite from the start of the line) and `ESC [ K` (erase to end of line); other control codes and ANSI colors are removed
- Arrow keys and function keys are not sent; in the GUI no Ctrl combination other than Ctrl+C and Ctrl+L is sent
- The GUI does not accept IME input
- The data format is fixed at 8N1, with no flow control setting
- Timestamps are shown on screen only; they are not written to the log file or included in copied text
- Invalid UTF-8 bytes are dropped, so this is not suitable for viewing binary data

## Related documents

These are written in Traditional Chinese.

- [Features and multi-instance behavior](docs/2026-11-03-project-analysis.md)
- [Color theme, clear screen and log files](docs/2026-11-04-colorful-theme-and-log-highlighter.md)
- [GUI front end: plan and implementation notes](docs/2026-11-09-gpui-gui-plan.md)

## Changelog

### 0.2.2

- The byte sent for Backspace is now selectable and defaults to `0x7f` (the Linux tty erase character): choose `DEL 0x7F` / `BS 0x08` in the GUI toolbar "退格" drop-down, or pass `--backspace=8` to the CLI to send `0x08`. It used to be fixed at `0x08`, so boards that only accept `0x08` need the setting switched back
- The GUI now handles `ESC [ J` (erase to end of screen): busybox ash echoes Backspace as `\b ESC[J`, so deleted characters used to stay on screen
- Right-clicking in the GUI log copies the selected lines, like Ctrl+C; with nothing selected it does nothing and never sends `0x03`
- GUI selection now follows the mouse position: starting on blank space, or dragging over blank space or past the end of a line, no longer stalls

### 0.2.1

- Fixed key input occasionally stalling for 1-2 seconds (GUI and CLI): Windows serial handles are synchronous, so the reader thread's `read` blocked key writes. The read timeout is now 5 ms and data is read only when it is pending
- The window title is now `AutoSerial v<version>` in both the GUI and the CLI; the GUI title no longer includes the port, and the version at the right of the status bar is removed
- The window size readout in the GUI toolbar is disabled for now

### 0.2.0

- The GUI window title and status show the version
- The GUI can show a receive timestamp on each line
- The GUI supports shell line editing and handles serial port errors more robustly
- The GUI reports the candidate device list only when it changes
- Added the MIT license and the Traditional Chinese and English READMEs

## License

[MIT](LICENSE)
