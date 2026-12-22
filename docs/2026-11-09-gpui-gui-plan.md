# auto_serial 增加 GPUI GUI 前端：實作規劃 (2026-11-09)

> 狀態：§7 的 D1～D7 已定案（見 §8）。Phase 0 已改用 lite 做法並完成（build passed、單元測試與 golden test 通過，**還沒有在 EVB 上實測**）。Phase 1 以後還沒開始。
> 標記說明：
> - **[已驗證]**：從本 repo 的程式碼或 docs 確認過，附 `檔案:行號`
> - **[外部來源]**：從網路查到，附連結
> - **[推論]**：我的判斷或建議，還沒有驗證
> - **[未驗證]**：查不到或不確定，實作前要先確認

---

## 0. 現況盤點

| 項目 | 現況 | 依據 |
|---|---|---|
| 程式規模 | `main.rs` 474 行、`highlighter.rs` 186 行、`theme.rs` 66 行 | [已驗證] `wc -l` |
| 相依套件 | `serialport 4.7`、`crossterm 0.28`、`chrono 0.4` | [已驗證] `Cargo.toml:6-9` |
| Release profile | `opt-level="z"`、`lto`、`codegen-units=1`、`panic="abort"`、`strip` | [已驗證] `Cargo.toml:11-16` |
| Baud | 寫死 `115_200` | [已驗證] `src/main.rs:21` |
| 裝置篩選 | 晶片關鍵字或 `usb.vid != 0`，排除 bluetooth 和「藍牙」 | [已驗證] `src/main.rs:55-89` |
| `.last_com` | 放在 exe 旁邊，用來把上次的埠排在最前面 | [已驗證] `src/main.rs:49-53`、`102-112` |
| 多開避讓 | 依序嘗試開啟，第一個開得起來的就鎖定 | [已驗證] `src/main.rs:405-436` |
| 斷線重連 | `locked_port` 設定後只等同一個埠號 | [已驗證] `src/main.rs:366-385` |
| 讀取迴圈 | 1 KB buffer、處理 UTF-8 斷字元、`\n` 切行並去掉 `\r`；timeout 時把沒有換行的文字先送出 | [已驗證] `src/main.rs:182-272` |
| Log 存檔 | `logs/` 是**相對於目前工作目錄 (cwd)**，不是 exe 所在目錄；檔名為 `serial_{port}_{YYYYMMDD_HHMMSS}_pid{PID}.log`，存純文字 | [已驗證] `src/main.rs:152-176` |
| 按鍵 | 字元直接送 UTF-8；Enter→`\r`、Backspace→`0x08`、Tab、Esc；Ctrl+C 離開；Ctrl+L 清畫面和捲動歷史 | [已驗證] `src/main.rs:279-343` |
| 高亮 | 每行獨立處理，一行內用 `prev_keyword` 判斷數字顏色；已含 `\x1b[` 的行原樣輸出；輸出 ANSI 字串 | [已驗證] `src/highlighter.rs:5-161` |
| 測試 | 只有 1 個 test，只檢查輸出含 `\x1b[`，**沒有比對完整輸出內容** | [已驗證] `src/highlighter.rs:173-185` |
| 主題 | `Theme` 的欄位是 `crossterm::style::Color`，用來描述語意（tag_link、dir_rx…） | [已驗證] `src/theme.rs:5-37` |

跟規劃前提的 context 描述比對過，**沒有不一致**的地方。

---

## 1. 目標與範圍

### GUI 第一版（Phase 1 + 2）要做的

- 啟動後自動掃描並連線，邏輯和 CLI 相同（篩選、避讓、`.last_com`、斷線只重連同一埠）
- Log 顯示：套用跟 CLI 一樣的高亮規則，新資料進來時自動捲到底
- 狀態列：目前的埠、連線狀態、log 檔路徑；視窗標題比照 CLI（`EVB Serial Log - COMx`）
- 送出按鍵到序列埠
- 清畫面
- 選取並複製 Log
- 捲動歷史設上限
- Log 存檔，規則跟 CLI 相同

### 明確不做的

- 不做 baud、資料位元、流量控制等設定介面（放到 Phase 3）
- 不做多分頁、搜尋、過濾（放到 Phase 3）
- 不做完整的終端機模擬（游標移動、清行等 VT 控制碼都不處理）
- 不改 CLI 的任何行為
- 不做安裝程式、自動更新、跨平台打包
- 不做 hex view、傳檔、巨集送出

---

## 2. 目標架構

### 2.1 模組切分

```
core (不依賴 crossterm，也不依賴 gpui)
├── scan        parse_candidate / get_candidate_devices / .last_com / try_open_port
├── session     讀取 thread、UTF-8 與切行、Log 存檔、接收寫入命令
├── highlight   highlight_spans(line) -> Vec<Span>
└── event       Event / Command 型別

cli frontend (crossterm)   = 現在的 main.rs 行為
├── 把 Event 印到 stdout
├── Span 加上 TermTheme（crossterm::Color）轉成 ANSI，結果要跟現在逐 byte 相同
└── raw mode 鍵盤 → Command::Write

gpui frontend
├── LogView：ring buffer + 只畫看得到的行（virtualized list）
├── StatusBar
├── Span 加上 GuiTheme（GPUI 的顏色型別）轉成 styled text
└── 鍵盤事件 → Command::Write
```

**[推論] 重點設計：Span 只帶語意，不帶顏色。**
`highlight_spans` 只回傳 `StyleKind`（例如 `TagLink`、`DirRx`、`MetricErr`、`Dim`），每個前端再自己對應顏色。這樣 core 不需要依賴 crossterm 或 gpui，兩邊的主題顏色也能共用同一份 Catppuccin 數值。

```rust
// [推論] 草案，Phase 0 實作時再調整
pub enum StyleKind {
    Bracket, TagLink, TagBoot, TagGeneral, TagErr, TagWarn,
    DirRx, DirTx, ProtoKeyword, ModeLabel, MetricLabel,
    HwPin, HexHeader, HexByte,
    MetricOk, MetricOkBold, MetricWarnBold, MetricErrBold,
    Dim, Plain,
}
pub struct Span { pub range: std::ops::Range<usize>, pub kind: StyleKind, pub bold: bool }
pub enum Highlighted { Spans(Vec<Span>), RawAnsi }   // 原本就含 \x1b[ 的行
```

### 2.2 core 對外的事件與命令

```rust
// [推論] 草案
pub enum Event {
    PortListUpdated(Vec<PortStatus>),            // 掃描結果：埠名、描述、可連線或被占用
    AllBusy,                                     // 全部被占用，2 秒後重掃
    Waiting { port: String },                    // locked 後等待重新上線
    Connected { port: String, log_path: Option<PathBuf> },
    Lines(Vec<String>),                          // 完整的行（已去掉 \r）
    Partial(String),                             // timeout 時送出的沒有換行文字（例如 shell 提示字元）
    Disconnected { port: String },
    Error(String),
}
pub enum Command {
    Write(Vec<u8>),
    Stop,
}
```

`Partial` 要特別注意 **[已驗證]**：CLI 在 timeout 時會把沒有換行的文字直接印出並清空 buffer（`src/main.rs:236-250`），後面收到的字會接在終端機同一行。
GUI 沒有「游標還停在同一行」這個概念，所以 LogView 要維護一個「最後一行還沒結束」的狀態：`Partial` 接在最後一行後面，等收到 `Lines` 時再把那一行補完。這是 GUI 跟 CLI 唯一需要不同語意處理的地方。

### 2.3 執行緒與 channel 模型

```
[scan/connect thread] ──Event──┐
[serial read thread]  ──Event──┼──> channel ──> [GPUI foreground task] ──> LogView.append + 通知重繪
                               │
[GPUI key handler] ──Command──> channel ──> [serial write]（握有 port 的 clone）
```

- 序列埠讀寫維持用 `std::thread`，跟現在一樣。core 不引入 async runtime **[推論]**
- Event channel 要選一個「同步端送、async 端收」都能用的實作，例如 `async-channel` 或 `flume`。實際用哪一個，要看 GPUI 的 executor 怎麼等待 future，**[未驗證]**
- GPUI 端開一個常駐的 foreground task：先 `recv().await` 等到第一個 Event，再用 `try_recv()` 把 channel 裡剩下的全部取出，一次加進 LogView，最後只通知重繪一次。具體的 GPUI API 名稱要看選定版本的文件，**[未驗證]**
- 批次策略 **[推論]**：115200 baud 大約 11.5 KB/s，換算約每秒 100～1000 行。讀取端本來就是每次 read 1 KB 一批，UI 端再把 channel 裡累積的一次取完，就已經足夠，不需要額外計時節流。等 Phase 1 實測後再決定要不要加 16 ms 的節流
- 寫入端：`Command::Write` 由 session 持有的 port clone 執行，寫入失敗就視為斷線，跟現在 `src/main.rs:316-342` 的行為一樣

---

## 3. CLI 保留方案（待決策）

| | A. Cargo workspace 多個 crate | B. 同一個 crate，多個 bin + `gui` feature |
|---|---|---|
| 結構 | `crates/core`、`crates/cli`、`crates/gui` | `src/lib.rs`（core）、`src/main.rs`（cli）、`src/bin/gui.rs`；`gpui` 設為 optional，gui bin 加 `required-features = ["gui"]` |
| 相依隔離 | 好：cli crate 的 `Cargo.toml` 完全不會出現 gpui | 中：同一份 `[dependencies]`，要靠 feature 控制 |
| 編譯 CLI | `cargo build -p cli` 不會編到 gpui | 預設不開 `gui` feature 就不會編到 gpui；開了 feature 則兩個 bin 都要等 gpui 編完 |
| Release profile | 可以對不同 package 設 `[profile.release.package.<name>]`；CLI 維持 `opt-level="z"`，GUI 可以改成 `3` | profile 是整個 package 共用，GUI 也會被 `opt-level="z"` 壓。可能影響繪圖效能 **[推論]** |
| Cargo.lock | 共用一份，gpui 相依會進 lock | 同左 |
| 改動量 | 大：要搬目錄、改 `Cargo.toml` 結構 | 小：多一個 `lib.rs` 和 `src/bin/` |
| CLI 執行檔大小 | **不會增加**：CLI crate 沒有 gpui 相依 | 不開 feature 時**不會增加**。開了 feature 一起 build 時，CLI bin 沒有引用 gpui，連結器應該會把它排除，**[推論，要實測]** |

結論：兩個方案都可以讓 CLI 大小維持不變。A 是結構上保證，B 要靠 feature 正確設定，而且要實測。

我的建議是 **A（workspace）**。理由：
1. GUI 和 CLI 可以用不同的 `opt-level`
2. 隔離是結構上保證的，不會因為不小心開了 feature 讓 CLI 變大
3. gpui 升版造成的編譯錯誤只會影響 gui crate

缺點是 Phase 0 要多搬一次目錄。如果你想先把改動壓到最小，可以先用 B，Phase 1 之後再搬。

> 依照你的 CLAUDE.md（「不要自行引入 build variant」），兩個方案都需要你同意後才會動手。

---

## 4. GPUI 相依方式

### 4.1 查到的版本現況

| 套件 | 查到的資訊 | 標記 |
|---|---|---|
| `gpui`（crates.io） | 有下游 crate 相依 `gpui = "0.2"`，也有指定 `0.2.2` 的；搜尋結果裡沒有 crates.io 官方頁面 | [外部來源，間接] [guise-ui](https://docs.rs/crate/guise-ui/1.5.0)、[gpui_tea Cargo.toml](https://docs.rs/crate/gpui_tea/0.1.0/source/Cargo.toml) |
| `gpui-ce` | 社群 fork，以 `gpui = { package = "gpui-ce", version = "0.3" }` 的方式發佈 | [外部來源] [docs.rs gpui-ce 0.3.2](https://docs.rs/crate/gpui-ce/0.3.2) |
| `gpui-component` | docs.rs 上有 0.4.0、0.4.1；同 repo 的 `gpui-component-assets`、`gpui-wry` 已經是 0.5.0（2025-12），主 crate 可能也已經到 0.5.x | [外部來源] [0.4.1 README](https://docs.rs/crate/gpui-component/0.4.1/source/README.md)、[GitHub](https://github.com/longbridge/gpui-component)；0.5.x [未驗證] |
| `gpui-component` 要搭配哪個 gpui 版本 | 沒查到 | [未驗證] |
| GPUI 在 Windows 的狀態 | 我的資訊是 Zed 在 2025 年推出 Windows 版、GPUI 在 Windows 用 DirectX，但這次沒有查到來源 | [未驗證] |
| 會用到的 API：virtualized list、styled text、key event、foreground task、clipboard | 名稱要以選定版本的 docs.rs 或 examples 為準 | [未驗證] |

### 4.2 選項比較

| 方式 | 優點 | 缺點 |
|---|---|---|
| crates.io 的 `gpui` | 版本號清楚、`cargo` 可以快取 | 更新比 Zed 主線慢；和 `gpui-component` 的版本要對上 [未驗證] |
| git 相依 + 固定 `rev` | 跟 Zed 主線一致，examples 對得上 | 要抓整個 Zed repo，編譯時間長；升版就是換 rev，常常會壞 |
| `gpui-ce`（社群 fork） | 有在 crates.io 發佈 | 多一層維護風險；和 `gpui-component` 不一定相容 [未驗證] |

我的建議 **[推論]**：
1. 先看 `gpui-component` 最新版 README 寫的 gpui 相依方式，**直接用它指定的那個 gpui**，避免版本對不上
2. 不管哪種方式，`Cargo.lock` 都要 commit；git 相依的話要寫死 `rev`，不要用 branch

### 4.3 要不要用 gpui-component

| | 用 | 不用 |
|---|---|---|
| 能省的工作 | 輸入框（含 IME）、按鈕、分頁、捲軸、可能有可選取文字的元件 [未驗證] | — |
| 代價 | 多一個不穩定的相依；版本被綁在它支援的 gpui 版本 | 選取複製、捲軸、輸入框都要自己做 |

我的建議 **[推論]**：Phase 1 先**不用**，只用 gpui 本身做 LogView，先把基本可行性和 build 時間測出來。進 Phase 2 前，先用 2 小時評估它能不能解決文字選取，再決定要不要引入。

---

## 5. 分階段計畫

### Phase 0：拆出 core + highlighter 改成輸出 span（CLI 行為完全不變，可以單獨合併）

| 項目 | 內容 |
|---|---|
| 會改的檔案（方案 B 的路徑；選 A 時目錄不同、拆法一樣） | `src/lib.rs`（新增）、`src/core/scan.rs`、`src/core/session.rs`、`src/core/event.rs`（新增）、`src/highlighter.rs`（改成輸出 span）、`src/theme.rs`（把 `StyleKind` 對應到 crossterm 顏色）、`src/main.rs`（只留 CLI 前端）、`Cargo.toml`（只有選 A 時才改） |
| 交付 | core 不依賴 crossterm；CLI 改成「收 Event → 印出」 |
| 驗收條件 | ① 動手**之前**，先把 7 行範例 log 現在的 `highlight_line` 輸出存成 golden test；重構後輸出要逐 byte 相同（`cargo test` 通過）<br>② `cargo build --release` 0 warning、0 error<br>③ 和重構前相比，release 執行檔大小差異 ≤ 5%<br>④ 在 EVB 上實測：能收到 Log，拔掉再插回會自動重連到同一個埠<br>⑤ 開兩個 CLI：第二個會自動避開第一個占用的埠<br>⑥ Ctrl+L、Ctrl+C、Enter、Backspace、Tab 的行為和重構前一樣<br>⑦ 用 `cargo tree -p <core>` 確認裡面沒有 crossterm |

### Phase 1：GPUI 最小原型

| 項目 | 內容 |
|---|---|
| 會改的檔案 | 新增 gui crate 或 `src/bin/gui.rs`、`src/gui/log_view.rs`、`src/gui/theme.rs`；`Cargo.toml` 加入 gpui 相依（要等你同意） |
| 交付 | 單一視窗：自動連線、顯示 Log 並套用高亮、自動捲到底、狀態列；原本就含 ANSI 的行先把色碼去掉，顯示純文字 |
| 驗收條件 | ① GUI 的 `cargo build --release` 0 error；記錄冷編譯時間和執行檔大小<br>② 在 EVB 上實測：Log 和 CLI 同時看，內容一致（比對兩邊的 log 檔）<br>③ 拔掉再插回會自動重連，視窗不會凍結<br>④ 用 PC 端另一個埠回送，持續送 1000 行/秒、維持 60 秒，UI 不會卡住，記憶體不會一直漲（這時還沒有上限，要記錄成長量）<br>⑤ 從 Explorer 雙擊啟動時，log 檔要出現在預期的位置（見風險 R6）<br>⑥ CLI 的大小和行為沒有改變（Phase 0 的驗收 ③～⑥ 再跑一次） |

### Phase 2：送出按鍵、清畫面、選取複製、捲動歷史上限

| 項目 | 內容 |
|---|---|
| 會改的檔案 | `src/gui/log_view.rs`、`src/gui/input.rs`（新增）、`src/gui/app.rs` |
| 交付 | 鍵盤直通（方式依 §7-D1 決定）、清畫面快捷鍵、選取複製、ring buffer 上限（預設值依 §7-D5） |
| 驗收條件 | ① 在 EVB 的 shell 上：輸入指令加 Enter，行為和 CLI 一樣；Tab 補完、Backspace 都正常<br>② 清畫面後，畫面和 ring buffer 都清空，**log 檔不受影響**<br>③ 選取多行後複製，貼到 Notepad 的內容等於 log 檔對應的那幾行（不含色碼）<br>④ 超過上限後，行數維持在上限，記憶體不再成長（1000 行/秒、跑 10 分鐘）<br>⑤ 使用者往上捲時，不會被新資料拉回底部；捲回底部後恢復自動捲動 |

### Phase 3（選配）：多分頁、搜尋過濾、baud 設定

| 項目 | 內容 |
|---|---|
| 會改的檔案 | `src/gui/tabs.rs`、`src/gui/search.rs`（新增）；`core::scan` 加上「排除同一個 process 裡其他分頁已鎖定的埠」；session 改成可以指定 baud |
| 交付 | 一個分頁鎖一個埠、搜尋/過濾、baud 設定 |
| 驗收條件 | ① 開兩個分頁：各自鎖定不同的埠；拔掉其中一個，只有那個分頁進入等待重連，另一個不受影響<br>② GUI 和 CLI 同時開：不會搶同一個埠<br>③ 過濾只影響顯示，log 檔仍然是完整內容<br>④ 改 baud 後重新連線，能正確收到資料（用 2 種 baud 實測） |

---

## 6. 風險表

| # | 風險 | 影響 | 緩解方式 | 判定失敗、改用 egui 的條件 |
|---|---|---|---|---|
| R1 | GPUI API 不穩定，升版就壞 | 維護成本高 | 固定版本或 rev、commit `Cargo.lock`；GPUI 相關程式碼只放在 gui 層 | — |
| R2 | 在 Windows 上 build 不起來（toolchain、Windows SDK、shader 編譯） | Phase 1 無法開始 | Phase 1 第一步只跑官方 hello world example | 環境設定超過 **1 個工作天**還是 build 不過 |
| R3 | 文字選取複製要自己做，工作量很大 | Phase 2 延後 | 先做「整行為單位」的選取（點擊拖曳選行、Ctrl+Shift+C 複製），之後再考慮字元層級 | 整行選取做了 **3 個工作天**還沒完成 |
| R4 | 大量 Log 時 UI 卡頓 | 無法使用 | ring buffer、virtualized list、批次 append；高亮放在背景 thread 先算好 | 1000 行/秒時，UI 輸入延遲 > 100 ms，或明顯掉 frame，而且批次和節流都調過了 |
| R5 | 執行檔大小、編譯時間 | 散佈不方便、迭代變慢 | GUI 和 CLI 分開散佈，CLI 不受影響 | 不是失敗條件，記錄下來就好 |
| R6 | `logs/` 是相對於 cwd **[已驗證 `src/main.rs:152`]**；GUI 從 Explorer 或捷徑啟動時，cwd 可能跟預期不同 | log 檔跑到奇怪的位置 | GUI 的狀態列顯示 log 的絕對路徑；要不要改成 exe 旁邊，列為待決策（§7-D6） | — |
| R7 | Ctrl+C 在 GUI 是複製，和 CLI 的「離開」衝突；送 `0x03` 給板子的需求也要考慮 | 操作習慣不一致 | 見 §7-D2 | — |
| R8 | 原本就含 ANSI 色碼的行 | 第一版顯示會掉顏色 | Phase 1 先去掉色碼；之後如果需要再用 `vte` 解析 SGR | — |
| R9 | IME（中文輸入） | 只影響輸入框模式 | 逐字送出的模式不需要 IME；如果選輸入框，就靠 gpui-component 或 GPUI 的 InputHandler [未驗證] | — |
| R10 | 整體進度 | — | — | Phase 1 + Phase 2 合計超過預估的 2 倍（以 §5 估計約 6～8 個工作天為基準）就停下來評估改用 egui。core 和 Phase 0 的成果在 egui 也能直接沿用 |

---

## 7. 待決策事項

| # | 要決定的事 | 選項 | 我的建議與理由 |
|---|---|---|---|
| D1 | 鍵盤直通的方式 | (a) 逐字送出，和 CLI 一樣 (b) 底部輸入框，按 Enter 才送 (c) 兩種都做，可切換 | **(a)**。EVB 上常有 shell（Tab 補完、方向鍵、Backspace），逐字送出最接近現在的使用習慣，也不用處理 IME。(b) 等到真的需要送中文或要指令歷史時再加 |
| D2 | GUI 的快捷鍵 | Ctrl+C 要用來複製、離開，還是送 `0x03` 給板子 | Ctrl+C **有選取時複製、沒選取時送 `0x03`**；離開就是關視窗；清畫面維持 Ctrl+L。理由：符合 GUI 慣例，也保留中斷板子程式的能力。目前的 CLI 版本沒有送 `0x03` 的功能 **[已驗證 `src/main.rs:285-294`]**，所以這是 GUI 的行為選擇，CLI 不改 |
| D3 | CLI 保留方案 | A workspace / B 同一個 crate 多個 bin | **A**，理由見 §3 |
| D4 | 要不要用 gpui-component | 用 / 不用 / Phase 2 再評估 | **Phase 2 再評估**，理由見 §4.3 |
| D5 | 捲動歷史上限 | 例如 10 萬行 / 50 萬行 / 可設定 | **10 萬行**，先寫死。以 1000 行/秒計算可以保留約 100 秒；完整內容本來就在 log 檔 [推論] |
| D6 | GUI 的 log 目錄 | 跟 CLI 一樣用 cwd 的 `logs/` / 改成 exe 旁邊的 `logs/` | **維持跟 CLI 一樣**（cwd），只在狀態列顯示絕對路徑。理由：不改 core 的行為；如果真的出問題再兩邊一起改 |
| D7 | GPUI 的來源 | crates.io `gpui` / git rev / `gpui-ce` | **用 gpui-component README 指定的那個**，理由見 §4.2 |

---

## 8. 定案紀錄（2026-11-09）

| # | 決定 |
|---|---|
| D1 | 逐字送出，和 CLI 一樣 |
| D2 | Ctrl+C：有選取時複製，沒選取時送 `0x03`；關視窗就是離開；Ctrl+L 清畫面 |
| D3 | A：Cargo workspace（`crates/core`、`crates/cli`，之後加 `crates/gui`）；`default-members = ["crates/cli"]` |
| D4、D7 | 用 `gpui-kit = { version = "=0.9.0", default-features = false }`，只拿 GPUI 和 `gpui-base`，不含 `gpui-component`。依據：`longbridge/gpui-component` 已改名為 `gpui-kit`，README 指示只要相依 `gpui-kit`，它會鎖定 `gpui-pre =0.3.11` 並 re-export **[外部來源]** [crates.io gpui-kit](https://crates.io/crates/gpui-kit)、[docs.rs gpui-kit 0.9.0](https://docs.rs/crate/gpui-kit/latest)。這一列取代 §4.1、§4.2 的版本資訊 |
| D5 | 捲動歷史上限先寫死 10 萬行 |
| D6 | log 目錄維持 cwd 的 `logs/`，GUI 在狀態列顯示絕對路徑 |

### Phase 0 的實際做法（lite，取代 §5 Phase 0 的原規劃）

為了不影響 CLI，**不改 CLI 的控制流程**（掃描重連迴圈、`run_session` 的 thread 結構、raw mode、按鍵處理、所有訊息），只把以下部分搬進 `auto_serial_core`：

| core 模組 | 內容 | 測試 |
|---|---|---|
| `scan` | `CandidateDevice`、`get_config_path`、`get_candidate_devices`、`try_open_port`、`BAUD` | 邏輯原封不動搬過去 |
| `highlight` | 規則和判斷順序不變，改成輸出 `Highlighted::{Spans, RawAnsi}`，搭配語意 `StyleKind` | spans 是否覆蓋整行 + CLI golden test |
| `linesplit` | `LineSplitter`：UTF-8 斷字元、切行、沒有換行的文字、結束時剩下的文字 | 6 個單元測試 |
| `logfile` | `prepare_log_path` | 1 個單元測試 |

CLI 的 `highlighter.rs` 改成「core span + `Theme::color(StyleKind)` → ANSI」。
`crates/cli/tests/golden.rs` 用 23 個案例，比對原版（e2096b2）`highlight_line` 的輸出，結果逐 byte 相同。

Phase 1 的 GUI 會自己寫一份 event-driven 的 runner，共用 core 的函式。§2.2 的 Event / Command 型別就放在 GUI 這邊，不放進 core。

### Phase 1 的實際做法

| 項目 | 內容 |
|---|---|
| Toolchain | `gpui-pre 0.3.11` 用到 `std::hint::cold_path`，1.94.1 無法編譯。新增 `rust-toolchain.toml`，固定用 **1.99.1**（另外安裝，全域預設的 stable 不變） |
| 相依 | `crates/gui`：`gpui-kit = { version = "=0.9.0", default-features = false }`、`serialport`、`auto_serial_core` |
| `runner.rs` | 背景 thread，連線策略和 CLI 相同；用 `std::sync::mpsc` 送出 `Event`（PortList / NoDevice / AllBusy / Waiting / Connected / Lines / Partial / Disconnected）；log 檔的寫法和 CLI 相同 |
| `app.rs` | UI 端每 16 ms 把 channel 裡的事件一次取完、套用，只通知重繪一次；`uniform_list` 只畫看得到的行，每行固定高度、不換行；只有原本就在最底部時才自動捲到底；歷史上限 10 萬行；`Partial` 會和下一段文字接成同一行 |
| `text.rs` | 去掉 ANSI 色碼、Tab 換成 4 個空格、其他控制字元刪掉；原本含 ANSI 的行以純文字顯示，不套高亮 |
| DPI | `gpui-pre` 預設的 `windows-manifest` feature 已經嵌入 PerMonitorV2 manifest，**不需要**另外處理（已確認 exe 內含 `dpiAwareness`） |
| 驗證方式附註 | 截圖驗證時，截圖用的程式本身要是 DPI-aware，否則在 150% 縮放下只會截到視窗左上角，看起來像版面被切掉 |

### Phase 2 的實際做法

| 項目 | 內容 |
|---|---|
| 送出按鍵 | `runner` 在連線期間提供 `SharedWriter`（port 的 `try_clone`），斷線時清成 `None`。`input.rs` 的對應方式和 CLI 相同：可列印字元送 UTF-8、Enter→`\r`、Backspace→`0x08`、Esc→`0x1b`、Tab→`\t`；方向鍵、F 鍵、Ctrl/Alt 組合鍵都忽略 |
| 按鍵優先權 | gpui-base 的 `Root` 把 `tab` 綁成切換焦點、`ctrl-c` 綁成複製。GPUI 是先比對 keybinding 再觸發 `on_key_down`，所以在更深一層的 key context `SerialLog` 綁定 `tab`→SendTab、`shift-tab`→忽略、`ctrl-c`→CopyOrInterrupt、`ctrl-l`→ClearScreen |
| D2 Ctrl+C | 有選取時：複製選取的行（CRLF 分隔、不含色碼），並清除選取；沒有選取時：送出 `0x03` |
| 清畫面 | Ctrl+L 清空畫面、歷史和選取，**log 檔不受影響** |
| 選取 | 以整行為單位（風險 R3 的做法）：點擊選一行、拖曳選多行、Shift+點擊延伸；每行用遞增的序號識別，被歷史上限移除的行不影響選取。沒有使用 gpui-base 的 `SelectableText`：它不支援高亮，而且共用 handle 時，後註冊的 row 會覆蓋前面的 |
| 焦點 | 開啟視窗時就把焦點設在 Log 畫面，按鍵不用先點視窗；點擊任何一行也會取回焦點 |
| 驗證（這台電腦沒接板子，螢幕鎖定） | 用 `PostMessage` 送鍵盤/滑鼠訊息，搭配暫時加入、驗證後已移除的測試程式（印出送出的 bytes、注入範例 Log）：a/Enter/Tab/Backspace/Esc 送出的 bytes 正確、方向鍵被忽略、拖曳選取有底色、沒選取時 Ctrl+C 送出 `0x03`、有選取時 Ctrl+C 的剪貼簿內容正確、Ctrl+L 清空畫面。**實際接序列埠的送收還沒有在 EVB 上驗證** |
| 已知限制 | 不支援中文輸入法輸入（D1）；選取是整行，不是字元；複製出來的 Tab 已經變成 4 個空格 |
| EVB 實測（2026-11-10） | MA35D1 EVB 上 GUI 自動連上 COM4、開機訊息高亮、log 寫入正常（tested on hardware） |

### Phase 2 之後的修正與 Phase 3 部分項目（2026-11-10）

| 項目 | 內容 |
|---|---|
| 長行 | 不換行，改成水平捲動：`uniform_list` 用 `Unconstrained` 寬度，以最寬的一行（CJK 算 2 格估算）決定捲動範圍；疊一層 gpui-base `Scrollbar`，Shift+滾輪也能左右捲 |
| 狀態列 | 狀態與快捷鍵提示固定寬度，log 路徑用中間省略（`text_ellipsis_middle`），資料夾和檔名都看得到 |
| 工具列 | 上方新增：**埠**下拉（「自動掃描」+ 系統上所有 COM port，每秒重新掃描一次）、**速率**下拉（9600～3000000，預設 115200）、**連線/中斷**按鈕。換埠或換速率時，若正在連線就立即重新連線 |
| 自動掃描 | 行為同 CLI：只挑 USB 候選裝置、跳過被佔用的、記在 `.last_com`，連上後鎖定該埠等它重連。手動選埠時下拉清單列出所有 COM port（不只 USB） |
| runner 重啟 | 每次連線有一個 generation 編號，UI 忽略舊 run 的事件；停止用 `AtomicBool`，等待與讀取迴圈約 50 ms 內會發現；新 run 先 `join` 舊的 thread，確保 port 已釋放再開。`SharedWriter` 也帶 generation，舊 run 結束時不會清掉新 run 的 handle |
| core | 新增 `try_open_port_at(port, baud)`；原本的 `try_open_port` 改成呼叫它並固定 115200，CLI 行為不變 |
| 指令列參數 | `auto_serial_gui COMx` 仍可用，會預先選好該埠 |
| 驗證 | 用 `PostMessage` 點擊：埠下拉列出 COM4、選 COM4 後重連、改 921600 後重連、中斷/連線切換，狀態列與標題正確（COM4 有接 EVB，但沒有在 921600 下實際收資料） |
| 測試環境附註 | 在設了 `NO_COLOR` 的 shell 裡跑 `cargo test`，crossterm 不輸出顏色碼，golden test 會失敗；這是環境問題，在沒有 `NO_COLOR` 的 shell 下全部通過 |

---

## 附錄：本文件沒有做的事

- 沒有修改任何程式碼、`Cargo.toml` 或 `Cargo.lock`，也沒有執行 `cargo build` 或 `cargo add`
- §4 的 GPUI 版本資訊只來自一次網路搜尋，實作前要再到 crates.io 和 GitHub releases 確認一次
