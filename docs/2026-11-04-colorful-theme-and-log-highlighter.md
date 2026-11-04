# 2026-11-04 終端彩色主題、快捷清屏與多實例日誌存檔技術總結

## 1. 核心需求與目標
- 將 `auto_serial` 終端單色文字輸出改為現代化暗色主題（Catppuccin Mocha 配色）。
- 針對板端韌體與 HMI 模組輸出之 Serial Log，進行即時詞法分析與關鍵字著色高亮。
- 支援長時間運行時之終端快捷清屏功能（清除畫面與 Scrollback 歷史緩衝區）。
- 支援背景自動記錄日誌至檔案，並徹底解決 Windows 多實例同時執行時的檔名衝突與保留字問題。

---

## 2. 針對 Log 結構提煉之關鍵字與色彩對映

針對典型通訊範例 Log：
```text
[LINK] RX HELLO    : A5 04 10 20 30 40 50 60 7F
[LINK] HMI is ready (demo frame: type 0x7E): PA.2 now drives UART3 TX
[LINK] <- HELLO: proto 9, HMI fw 0.1, DEV mode
[LINK] TX HELLO_ACK: A5 03 11 22 33 44 55 66
[LINK] -> HELLO_ACK (proto 9, M253 fw 0.1) + STATE
[LINK] TX STATE    : A5 02 AA BB CC DD EE F0    [BOOT] Demo output off
[LINK] waiting for the HMI: rx bytes 128, valid frames 0, uart errors 3, lost 1
```

提煉出以下語法高亮維度：
1. **模組與階段標籤 (Tag Framing)**：
   - `[LINK]`: 藍寶石藍 (`#74C7EC` / Sapphire)
   - `[BOOT]`: 翠綠 (`#A6E3A1` / Green)
   - `[ERROR]`, `[FAIL]`: 亮紅 (`#F38BA8` / Red)
   - `[` 與 `]`: 暗灰色邊框，降低框線視覺干擾，突顯標籤字詞。
2. **傳輸方向 (Directions)**：
   - `RX`, `<-`: 接收方向，亮青色粗體 (`#94E2D5` / Teal Bold)。
   - `TX`, `->`: 發送方向，粉紫紅粗體 (`#F5C2E7` / Pink Bold)。
3. **通訊協定命令與狀態 (Commands & Modes)**：
   - `HELLO`, `HELLO_ACK`, `STATE`: 協定關鍵字，亮紫粗體 (`#CBA6F7` / Mauve Bold)。
   - `DEV mode`, `proto`, `fw`: 淺紫色與輔助標籤。
4. **硬體與腳位識別 (Hardware & Pins)**：
   - `PB.15` (符合 `P[A-Z]\.\d+` 模式)、`UART3`、`M253`、`HMI`: 天藍色粗體 (`#89DCEB` / Sky Bold)。
5. **封包 Payload (Hex Stream)**：
   - 幀頭 `A5` / `0x[0-9a-fA-F]+`: 金黃色粗體 (`#F9E2AF` / Gold Bold)。
   - 封包資料 Hex Bytes (如 `06`, `01`, `C0` 等二位元十六進位字串): 蜜桃橘 (`#FAB387` / Peach)。
6. **除錯統計指標 (Counters & Alerts)**：
   - `uart errors <N>`: 當數值大於 0 時，整組字詞與數值觸發鮮紅粗體警報；為 0 時呈現平淡綠色。
   - `lost <N>`: 當數值大於 0 時，呈現亮黃色警報。
   - `valid frames <N>`: 成功計數呈綠色，0 則呈低對比灰色。
7. **背景雜訊抑制 (Noise Reduction)**：
   - `waiting for the HMI:`: 大量重複的等待語句改為低對比灰色 (`#6C7086`)，避免大量洗版時分散視線，同時讓後方出現的錯誤指標直接跳出。

---

## 3. 清除長時間執行畫面 (`Ctrl + L`)

在 Raw Mode 下攔截 `Ctrl + L` 快捷鍵：
1. 呼叫 `crossterm::terminal::Clear(ClearType::All)` 清空可見視窗。
2. 游標復位 `crossterm::cursor::MoveTo(0, 0)`。
3. 輸出 ANSI 跳脫序列 `\x1b[3J`，強制清空 Windows Terminal / Unix 終端的回捲緩衝區（Scrollback History），徹底釋放終端記憶體與排版。

---

## 4. 多實例獨立日誌儲存（避免 Windows 檔名衝突陷阱）

針對多個 `auto_serial` 同時執行的情境：
1. **Windows 保留裝置檔名防禦**：
   - Windows 系統中禁止直接使用 `COM1` ~ `COM9` 作為檔案名稱（例如 `COM3.log` 會導致作業系統錯誤）。
   - 採用前綴 `serial_`，將主檔名改為 `serial_{safe_port}_...` 避開 Windows 核心保留字衝突。
2. **多實例隔離命名公式**：
   - 格式：`logs/serial_{safe_port}_{YYYYMMDD_HHMMSS}_pid{PID}.log`
   - 範例：`logs/serial_COM3_20261104_143100_pid15892.log`
   - 埠號（Port）天然隔離不同設備；進程 ID（PID）與時間戳保證即便同秒啟動或頻繁重連也不會相互覆蓋或發生檔案鎖死（File Lock）。
3. **螢幕彩色與日誌分離**：
   - 終端螢幕維持 Catppuccin 高亮彩色顯示。
   - 日誌檔案以 `BufWriter` 高效寫入**純淨無 ANSI 色碼之原始字串**，便於 VS Code、Notepad++ 或 grep 正則檢索。
