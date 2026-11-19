# auto_serial

繁體中文 | [English](README.en.md)

給 EVB / MCU 韌體除錯用的序列埠終端。板子重上電或 USB 重插後會自動重連，不用再手動選埠、重開連線。

提供兩個前端，共用同一套掃描、切行與高亮邏輯：

- `auto_serial_gui.exe`：視窗版（GPUI）
- `auto_serial.exe`：命令列版

<!-- TODO: 補上 GUI 截圖，建議放在 docs/images/gui.png -->
<!-- ![GUI 畫面](docs/images/gui.png) -->

和 PuTTY、Tera Term 的差別：

- 不用設定：啟動後自動找到 USB 序列埠並連線
- 多開時自動避開已被佔用的埠，每個視窗各自鎖定一個埠
- 斷線後只等原本那個埠回來，不會跑去搶別的埠
- Log 依關鍵字上色，並自動存成純文字檔

## 快速開始

**GUI**

```
auto_serial_gui.exe          自動掃描並連線
auto_serial_gui.exe COM4     只連 COM4
```

**CLI**

```
auto_serial.exe              自動掃描並連線
auto_serial.exe COM4         只連 COM4
auto_serial.exe --backspace=8    Backspace 改送 0x08（預設 0x7f，Linux tty 的 erase；可與 COM 參數並用）
```

GUI 的視窗標題是 `AutoSerial v版號`（CLI 的終端機標題連上後會再加上埠號，例如 `AutoSerial v0.2.2 - COM4`）。連上後 GUI 狀態列顯示「● 已連線 COM4 @ 115200」，同時開始把 log 寫到 `logs/` 資料夾。

## 功能

### 自動掃描與連線

- 候選裝置：USB 序列埠（有 USB VID，或描述含 `cp210`、`ftdi`、`ch340`、`uart`、`pl2303`、`prolific`），排除藍牙埠
- 依序嘗試開啟，鎖定第一個開得起來的埠；被其他程式佔用的會跳過
- 上次連線的埠記在 exe 旁邊的 `.last_com`，下次掃描時排在最前面
- 鎖定之後斷線，只會等同一個埠號重新出現

### Log 高亮

每行獨立判斷，規則寫在 `crates/core/src/highlight.rs`：

| 內容 | 範例 |
|---|---|
| 標籤 | `[LINK]`、`[BOOT]`、`[ERROR]`、`[WARN]`，其他 `[xxx]` 用一般標籤色 |
| 傳輸方向 | `RX`、`<-`、`TX`、`->` |
| 協定關鍵字 | `HELLO`、`HELLO_ACK`、`STATE` |
| 硬體與腳位 | `PB.15`、`UART3`、`M253`、`HMI` |
| 十六進位 | 幀頭 `A5`、`0x01`、資料位元組 `06 01 C0` |
| 計數警示 | `errors N`、`lost N`、`valid N`，依數值是否為 0 變色 |

範例：

```text
[LINK] RX HELLO    : A5 04 10 20 30 40 50 60 7F
[LINK] TX HELLO_ACK: A5 03 11 22 33 44 55 66
[LINK] waiting for the HMI: rx bytes 128, valid frames 0, uart errors 3, lost 1
```

配色為 Catppuccin Mocha；GUI 另有淺色主題。

### Log 存檔

- 路徑：`logs/serial_{埠}_{YYYYMMDD_HHMMSS}_pid{PID}.log`
- `logs/` 是相對於**執行時的工作目錄**，不是 exe 所在目錄；GUI 狀態列會顯示完整路徑
- 內容是不含色碼的原始文字，方便用編輯器或 grep 搜尋
- 每次連線（含斷線重連）都會開一個新檔

### GUI 專屬功能

- 工具列：埠下拉（「自動掃描」加上系統上所有 COM 埠）、速率下拉（9600 到 3000000，預設 115200）、退格下拉（`DEL 0x7F` 預設 / `BS 0x08`，立即生效）、連線 / 中斷按鈕
- 🕒 切換每行前面的接收時間（`HH:MM:SS.mmm`）
- 🗑 清除畫面、☀ / ☾ 切換深淺色主題
- 整行選取與複製
- 長行不換行，可水平捲動
- 往上捲時不會被新資料拉回底部；捲回底部後恢復自動捲動
- 捲動歷史上限 10 萬行，完整內容在 log 檔

## 操作方式

### 按鍵

| 按鍵 | GUI | CLI |
|---|---|---|
| 可列印字元 | 以 UTF-8 送到板子 | 同左 |
| Enter | 送 `\r` | 同左 |
| Backspace | 送 `0x7f`（工具列「退格」可改 `0x08`） | 送 `0x7f`（`--backspace=8` 改 `0x08`） |
| Tab | 送 `\t` | 同左 |
| Esc | 送 `0x1b` | 同左 |
| Ctrl+C | 有選取時複製；沒有選取時送 `0x03` | 結束程式 |
| Ctrl+L | 清除畫面與捲動歷史（log 檔不受影響） | 同左 |

### 滑鼠（GUI）

- 點擊：選取一行
- 拖曳：選取多行
- Shift + 點擊：延伸選取範圍
- Shift + 滾輪：水平捲動

### 狀態訊息

| 訊息 | 意思 |
|---|---|
| 搜尋裝置中 / 未偵測到相容的序列埠裝置 | 自動掃描還沒找到候選裝置 |
| 所有符合條件的裝置皆已被佔用 | 候選裝置都開不起來，2 秒後重新掃描 |
| 正在等待 COMx 上線並連線 | 鎖定的埠目前不存在（USB 沒插或板子沒上電） |
| 無法開啟 COMx: 原因 | 埠存在但開不起來，通常是被其他程式佔用 |
| ● 已連線 COMx @ 速率 | 連線中 |

## GUI 與 CLI 的差異

| 項目 | GUI | CLI |
|---|---|---|
| 速率 | 工具列可選 | 固定 115200 |
| 手動選埠 | 下拉選單或命令列參數 | 命令列參數 |
| Ctrl+C | 複製或送 `0x03` | 結束程式 |
| 已含 ANSI 色碼的行 | 去掉色碼，以純文字顯示 | 原樣輸出，由終端機上色 |
| Backspace、`\r` 等控制字元 | 自行處理（見已知限制） | 由終端機處理 |
| 時間戳 | 可切換顯示 | 無 |
| 選取複製 | 整行選取 | 用終端機本身的選取 |

## 從原始碼建置

需求：

- Windows
- Rust toolchain 由 `rust-toolchain.toml` 固定為 1.99.1（GUI 相依的 `gpui-kit 0.9.0` 需要較新的編譯器），裝有 rustup 時會自動使用

```
cargo build --release                      只建置 CLI（workspace 預設）
cargo build --release -p auto_serial_gui   建置 GUI
cargo test --workspace                     執行全部測試
```

產出在 `target/release/auto_serial.exe` 與 `target/release/auto_serial_gui.exe`。

注意事項：

- GUI 正在執行時，cargo 無法覆寫 exe，要先關掉視窗再建置
- 在設了 `NO_COLOR` 的 shell 裡執行測試，CLI 的 golden test 會失敗，因為 crossterm 不輸出色碼

## 專案結構

```
crates/
├── core/   與前端無關的共用邏輯，不依賴任何終端或 GUI 套件
│   ├── scan.rs        候選裝置篩選、.last_com、開啟序列埠
│   ├── linesplit.rs   位元組流切行（處理跨封包的 UTF-8 與沒有換行的文字）
│   ├── highlight.rs   把一行文字切成帶語意角色的區段
│   ├── logfile.rs     log 檔名
│   └── timestamp.rs   時間戳
├── cli/    命令列前端（crossterm）
└── gui/    視窗前端（GPUI）
    ├── runner.rs      背景執行緒：掃描、連線、讀取、寫 log 檔
    ├── app.rs         主視窗：工具列、log 清單、狀態列
    ├── text.rs        把原始文字轉成可顯示的文字
    ├── input.rs       按鍵對應到送出的位元組
    ├── selection.rs   整行選取與複製
    └── theme.rs       配色
```

GUI 的資料流：

```
序列埠 → runner 執行緒（切行、寫 log 檔）→ channel → UI 每 16 ms 取一次 → 高亮 → 只畫看得到的行
```

## 已知限制

- GUI 不是完整的終端機模擬：只處理 Backspace、`\r`（回到行首覆寫）和 `ESC [ K`（清到行尾），其他控制碼與 ANSI 色碼會被去掉
- 不送方向鍵與功能鍵；GUI 的 Ctrl 組合鍵除了 Ctrl+C、Ctrl+L 之外都不送
- GUI 不支援中文輸入法輸入
- 資料格式固定 8N1，沒有流量控制設定
- 時間戳只顯示在畫面上，不寫進 log 檔，複製出來的文字也不含時間戳
- 非法的 UTF-8 位元組會被丟棄，不適合用來看二進位資料

## 相關文件

- [專案功能與多開機制](docs/2026-11-03-project-analysis.md)
- [彩色主題、清屏與 log 存檔](docs/2026-11-04-colorful-theme-and-log-highlighter.md)
- [GUI 前端規劃與實作紀錄](docs/2026-11-09-gpui-gui-plan.md)

## 更新紀錄

### 0.2.2

- Backspace 送出的位元組可選，預設改為 `0x7f`（Linux tty 的 erase）：GUI 工具列「退格」下拉選 `DEL 0x7F` / `BS 0x08`，CLI 用 `--backspace=8` 改送 `0x08`。原本固定送 `0x08`，既有只認 `0x08` 的板子要手動切回
- GUI 支援 `ESC [ J`（清到畫面尾端）：busybox ash 把 Backspace 回顯成 `\b ESC[J`，之前刪掉的字仍留在畫面上
- GUI 在 log 區按滑鼠右鍵會複製選取的行，行為同 Ctrl+C；沒有選取時不做事，也不會送 `0x03`
- GUI 選取改依滑鼠位置判斷：從空白處開始，或拖曳經過空白、行尾之後，不再卡住

### 0.2.1

- 修正按鍵輸入偶爾卡 1~2 秒的問題（GUI 與 CLI）：Windows 的序列埠 handle 是同步的，讀取執行緒的 `read` 會擋住按鍵寫入。現在讀取逾時縮短為 5 ms，且只在有資料時才讀取
- 視窗標題改為 `AutoSerial v版號`（GUI 與 CLI 一致）；GUI 標題不再附埠號，狀態列右側的版號移除
- GUI 工具列暫時停用視窗尺寸顯示

### 0.2.0

- GUI 視窗標題與狀態顯示版號
- GUI 每行可顯示接收時間戳
- GUI 支援 shell 行編輯，並加強序列埠異常的處理
- GUI 候選裝置清單只在內容改變時才回報
- 加入 MIT 授權與繁體中文、英文 README

## 授權

[MIT](LICENSE)
