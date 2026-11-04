Nhận phiếu. Dưới đây là khuyến nghị nghiên cứu/thiết kế UI/UX cho UDM stable Windows 11, phạm vi: không patch, không đổi repository, không mở rộng roadmap. Các con số bố cục chỉ là điểm khởi đầu để đo/UX review, chưa phải acceptance budget.

## Nguyên tắc chung

- Blocker UI stable: lỗi che trạng thái quan trọng, gây hiểu nhầm hoàn tất/toàn vẹn, freeze/crash, không thao tác được ở DPI mặc định, mất chọn/resume/không mở được file.
- Lỗi thẩm mỹ nhẹ: hoãn sau stable nếu không cản trở tác vụ.
- Ưu tiên tốc độ/stability: giảm polling, không rebuild toàn bộ table/model, không animation khi ẩn/tray.
- Tiếng Việt/English, dark/light, accent, tray, Open With, bulk selection, detail panel là hạng mục cần cho bản companion hoàn chỉnh.

---

## 1. Ánh xạ nhanh 11 vấn đề

| # | Vấn đề | Nguyên nhân khả dĩ | Khuyến nghị v1 |
|---:|---|---|---|
| 1 | Maximize không lấp đầy | Window bị ràng buộc fixed size, nhầm fullscreen/maximize, DPI/work area, manual `set_size` | Để OS quản lý maximize; không set fixed width/height cho root; chỉ đặt `min-width/min-height`; phân biệt fullscreen và maximize |
| 2 | URL header hiện trong Settings | Toolbar đặt ở root thay vì thuộc DownloadsView | Ràng buộc toolbar theo `current_view == Downloads`; Settings/About không có URL bar |
| 3-4 | Input Settings giãn 100% | Container/form thiếu `max-width`, layout stretch sai | Form Settings đặt `max-width` khoảng 560–640 px, căn trái hoặc grid 2 cột; input chỉ stretch trong form |
| 5 | Không co giãn ngang | `min-width` của window bị cộng dồn từ child cố định/list/text | Đặt `min-width: 0` cho vùng flexible/list; dùng `horizontal-stretch`; tránh fixed width cho row/column động |
| 6 | Chưa dark/light | Thiếu theme token global | Thêm `global Theme` với semantic tokens; chuyển runtime qua property; persist trong redb |
| 7 | Thiếu Open With | Context menu chưa gọi shell verb | Dùng `SHOpenWithDialog` hoặc fallback `ShellExecuteExW` verb `openas`; chỉ cho file đã hoàn tất/tồn tại |
| 8 | Popup sai vị trí | `PopupWindow` không nhận tọa độ chuột hoặc sai coordinate space | Lấy `event.position` từ `TouchArea`, map sang window nếu cần, bind vào `PopupWindow.x/y`, clamp khỏi màn hình |
| 9 | Thiếu checkbox bulk | Model chưa có selection set | Thêm cột checkbox, `selected_task_ids` trong Store, hỗ trợ Ctrl+A/Shift, bulk pause/resume/remove |
| 10 | Thiếu Task Detail | Chưa có drawer/panel và siêu dữ liệu chi tiết | Bottom drawer resizable; bổ sung `referer_url`, `priority`, `added_at`, segment stats, speed samples |
| 11 | Status bar rối | Hiển thị nội bộ DB/path/telemetry | Bỏ `db`, đường dẫn data, `no telemetry`; giữ `X active`, `Y queued`, `↓ speed`; chi tiết riêng tư chuyển sang About/Settings |

---

## 2. Slint 1.6 Window Layout & Resize trên Windows 11

### 2.1 Triệt để lỗi maximize và khóa ngang

Khuyến nghị cấu trúc root:

- `Window` chỉ đặt:
  - `min-width`: khoảng 900 px cho desktop stable, có thể thấp hơn nếu cần responsive.
  - `min-height`: khoảng 600 px.
  - `preferred-width/preferred-height`: kích thước khởi đầu.
  - Không đặt `width`/`height` cố định cho root.
  - Không đặt `max-width/max-height` nhỏ hơn màn hình trừ khi có lý do UX rõ.
- Root layout phải chiếm toàn bộ cửa sổ:
  - Dùng `VerticalLayout` hoặc `Rectangle` nền bind theo window.
  - Vùng nội dung chính có `horizontal-stretch: 1`, `vertical-stretch: 1`.
  - List/table/download area phải có `min-width: 0`, `min-height: 0` để cho phép co lại.
- Không gọi `Window::set_size()` lặp lại theo resize event nếu không cần thiết. Chỉ dùng cho initial size hoặc restore saved size.
- Nếu dùng custom title bar/resize handle:
  - Không tự tính maximize bằng screen bounds.
  - Nếu buộc phải tự xử lý, dùng work area của monitor, không dùng full monitor bounds.
  - Ưu tiên để OS maximize; chỉ can thiệp khi backend không expose state phù hợp.

### 2.2 Maximize khác fullscreen

- Maximize: lấp đầy work area, chừa taskbar.
- Fullscreen: che taskbar, thường dùng cho media/game.
- UDM companion nên mặc định maximize, không fullscreen.
- Nếu code hiện tại gọi fullscreen khi user bấm maximize, đây là bug ngữ nghĩa.

### 2.3 Settings form không tràn ngang

Khuyến nghị:

- Settings view dùng container giữa:
  - `max-width`: 560–640 px.
  - `horizontal-alignment`: start/center tùy triết lý; nên căn trái cho form dài.
  - Padding nhất quán.
- Row setting dạng grid:
  - Cột label cố định hoặc `min-width` hợp lý.
  - Cột input `horizontal-stretch: 1` nhưng bị giới hạn bởi container max-width.
- Destination path và User-Agent không nên là input toàn cửa sổ.
- Đường dẫn dài: dùng ellipsis + tooltip, không wrap phá layout.

### 2.4 Header URL chỉ thuộc DownloadsView

- Root giữ `current_view` enum: `Downloads`, `Settings`, `AboutPrivacy`.
- URL toolbar chỉ render khi `current_view == Downloads`.
- Settings/About có header riêng nếu cần, không chứa Add/URL input.
- Điều này cũng giảm nhầm ngữ cảnh và tiết kiệm không gian dọc.

### 2.5 Tiêu chí kiểm chứng

- Resize từ 900 px đến 4K không vỡ layout.
- Maximize phủ work area, restore về kích thước trước đó đúng.
- Không có child nào làm window min-width khóa cứng ở giá trị quá lớn.
- Tên file dài, URL dài, error dài không đẩy layout tràn.
- DPI 100/125/150/200% không lệch nghiêm trọng.

---

## 3. Popup menu bám theo con trỏ chuột trong Slint 1.6

### 3.1 Mô hình tọa độ

- `TouchArea.pointer-event(event)` cung cấp vị trí chuột tương đối theo phần tử touch.
- `PopupWindow.x/y` thường tính theo coordinate space của cha trực tiếp.
- Nếu `PopupWindow` là con của root/window, cần tọa độ window.
- Nếu `PopupWindow` nằm trong cùng row/container với `TouchArea`, có thể dùng tọa độ local.
- An toàn nhất: map tọa độ sự kiện sang window rồi đặt popup ở root.

### 3.2 Cú pháp tham chiếu, không phải patch

```slint
// Minh họa ngữ pháp Slint 1.6, cần đối chiếu docs/version chính xác.
component DownloadRow inherits Rectangle {
    property <string> task-id;
    pointer-event(event) => {
        if event.kind == PointerEventKind.pointer_press &&
           event.button == PointerEventButton.right {
            let p = self.map-to-window(event.position);
            app.context-menu-x = p.x;
            app.context-menu-y = p.y;
            app.context-menu-task = task-id;
            app.context-menu-visible = true;
        }
    }
}

PopupWindow {
    visible: app.context-menu-visible;
    x: app.context-menu-x;
    y: app.context-menu-y;
    close-on-click: true;
}
```

Nếu phiên bản Slint đang dùng không có `map-to-window`, fallback:

- Đặt `PopupWindow` trong cùng coordinate space với row.
- Hoặc tính offset bằng cách cộng vị trí tương đối của row trong list viewport.
- Không hardcode `(20px, 10px)`.

### 3.3 Clamp để không tràn màn hình

Trước khi mở menu:

- Ước lượng menu width/height.
- Giới hạn `x <= window_width - menu_width - margin`.
- Giới hạn `y <= window_height - menu_height - margin`.
- Nếu menu là native popup có thể vượt window, vẫn nên clamp theo work area để tránh biến mất sau taskbar/edge.

### 3.4 Hành vi menu ngữ cảnh

- Click phải vào row:
  - Nếu row chưa được chọn: chọn row đó rồi mở menu.
  - Nếu row đã nằm trong selection: menu áp dụng cho toàn bộ selection.
- Keyboard `ContextMenu` key nên mở menu tại vị trí row đang focus, không nhất thiết tại chuột.
- Menu tối thiểu: Open File, Open With..., Open Folder, Copy URL, Copy Path, Pause/Resume, Remove, Verify checksum nếu có.

---

## 4. Tích hợp “Open With…” trên Windows 11

### 4.1 Khuyến nghị chính

Dùng Win32/Shell API:

- `SHOpenWithDialog` với struct `OPENASINFO`.
- Flags gợi ý:
  - `OAIF_ALLOW_REGISTRATION`
  - `OAIF_REGISTER`
- Truyền đường dẫn file Unicode đã hoàn tất và tồn tại.
- Chủ sở hữu dialog nên là HWND của cửa sổ UDM nếu có thể.

Lý do:

- Đây là đường dẫn shell chuẩn cho hộp thoại Open With.
- Tránh phụ thuộc `rundll32.exe`.
- Kiểm soát lỗi, owner window, Unicode tốt hơn.

### 4.2 Fallback

Nếu `SHOpenWithDialog` không khả dụng hoặc fail:

- Dùng `ShellExecuteExW` với verb `openas` và mask phù hợp, ví dụ `SEE_MASK_INVOKEIDLIST`.
- Đây là fallback shell verb, cần test trên Windows 11 x64.

### 4.3 Không khuyến nghị `OpenAs_RunDLL`

`rundll32.exe shell32.dll,OpenAs_RunDLL <path>` có thể hoạt động nhưng không nên là giải pháp chính:

- Phụ thuộc command line parser.
- Khó xử lý path có space/quote/unicode dài.
- Khó lấy owner window và lỗi trả về.
- Ít kiểm soát hơn so với API trực tiếp.

Nếu bắt buộc dùng cho debug, phải tạo argument list an toàn, không nối chuỗi shell tùy tiện.

### 4.4 Yêu cầu runtime

- COM phải được khởi tạo đúng apartment, thường là STA cho shell dialog.
- Không yêu cầu admin.
- Không ghi registry từ phía UDM; nếu user chọn “always use”, đó là hành động của shell/user.
- Chỉ bật Open With cho file đã download xong và tồn tại.
- Nếu file bị khóa/xóa/di chuyển: hiển thị lỗi rõ, không mở dialog mù.

### 4.5 Test tối thiểu

- File `.exe`, `.zip`, `.mkv`, `.txt`, path Unicode tiếng Việt, path dài.
- File chưa tồn tại.
- File đang bị app khác khóa.
- UDM ở tray/window minimized.
- Không làm treo download worker khi dialog mở.

---

## 5. Kiến trúc Task Detail Panel

### 5.1 Bottom drawer hay right sidebar?

Khuyến nghị v1: **Bottom Drawer chia dọc**, tỷ lệ mặc định khoảng 35–45%, không nhất thiết 60/40 cứng.

Lý do:

- Gần với tham chiếu FDM.
- Giữ nguyên chiều ngang cho bảng download, quan trọng khi có nhiều cột: checkbox, filename, status, progress, speed, size.
- Dễ triển khai hơn trong `VerticalLayout`.
- Phù hợp cửa sổ ngang rộng.

Right sidebar phù hợp hơn nếu:

- Cửa sổ hẹp.
- Detail panel dạng form dài.
- Muốn giữ danh sách ở trên liên tục.

Nhưng sidebar ăn chiều ngang bảng download và dễ gây khóa resize nếu không xử lý min-width tốt. Vì vậy hoãn sidebar cho v1, trừ khi UX test cho thấy bottom drawer kém.

### 5.2 Layout Slint khuyến nghị

Cấu trúc DownloadsView:

```text
VerticalLayout
├── URL Toolbar (chỉ Downloads)
├── DownloadsTable / ListView   vertical-stretch: 1, min-height: 0
├── Optional Divider / DragHandle
└── TaskDetailPanel             visible: selected_task != none
    ├── Header: icon, filename, close ×
    ├── Tabs: General | Progress
    └── Content
```

Thuộc tính detail panel:

- `min-height`: khoảng 180 px.
- `preferred-height`: 35–45% chiều cao window.
- `max-height`: 65–70% window.
- Người dùng có thể kéo divider; lưu chiều cao vào redb.
- Khi đóng drawer, table chiếm toàn bộ chiều cao.
- Khi window nhỏ, drawer có thể tự collapse để tránh chèn ép table.

Nếu Slint 1.6 chưa có `Splitter` phù hợp, dùng custom drag handle:

- `TouchArea` trên divider.
- Cập nhật `detail-height` theo delta chuột.
- Clamp trong min/max.
- Không update quá dày; coalesce theo frame hoặc 30–60 Hz tối đa khi kéo.

### 5.3 Dữ liệu cần bổ sung trong `udm-core` / Store

Untuk tab General:

- `task_id`
- `filename`
- `destination_dir`
- `final_path`
- `total_size`
- `downloaded_bytes`
- `added_at`
- `completed_at` optional
- `source_url` / `file_url`
- `referer_url` / `web_page_url`
- `priority`: Low / Normal / High
- `status`
- `error` optional
- `checksum_state`
- `mime_type` hoặc extension để chọn icon

Untuk tab Progress:

- `segments[]`:
  - `segment_id`
  - `range_start`
  - `range_end`
  - `downloaded`
  - `state`: pending/running/paused/failed/completed
  - `retries`
  - `speed` optional
- `speed_samples[]` cho chart:
  - timestamp
  - bytes_per_sec
- Tổng tốc độ current.
- ETA có thể display-only, tính từ speed sliding window.

### 5.4 Priority có nên thật không?

- Nếu scheduler chưa hỗ trợ, không nên hiển thị priority như đã có tác dụng.
- Khuyến nghị v1:
  - thêm field `priority` trong data model;
  - UI cho phép chọn;
  - backend áp dụng đơn giản: sắp xếp queued tasks theo priority rồi FIFO;
  - không preempt download đang chạy trừ khi có thiết kế an toàn.
- Nếu chưa kịp, hide priority hoặc ghi chú “sắp xếp hàng đợi”.

### 5.5 Selection và bulk actions

- Store giữ `selected_task_ids: HashSet<TaskId>`.
- Row checkbox bind theo selection set, không phụ thuộc index vì list có thể virtualize/sort/filter.
- Hỗ trợ:
  - Click checkbox: toggle.
  - Ctrl+click: toggle.
  - Shift+click: range select theo thứ tự hiển thị.
  - Ctrl+A: select all filtered rows.
  - Esc: clear selection.
- Bulk action:
  - Pause selected.
  - Resume selected.
  - Remove selected.
  - Open folder selected? Có thể hạn chế để tránh spam.
- Context menu phải tôn trọng selection:
  - Nếu row click thuộc selection: action trên tất cả selection.
  - Nếu không: chọn row đó rồi action single.

### 5.6 Hiệu năng

- Detail panel chỉ subscribe task đang chọn.
- Table chỉ update row thay đổi.
- Speed chart chỉ render khi drawer mở và window visible.
- Khi minimized/tray: ngừng chart animation, giảm update xuống state-change hoặc 0.2–1 Hz.
- Không clone toàn bộ segment history cho mỗi UI tick.

---

## 6. Hệ thống Dark / Light Theme Tokens trong Slint 1.6

### 6.1 Kiến trúc global Theme

Khuyến nghị dùng một `global Theme` duy nhất:

```slint
export global Theme {
    in property <int> mode; // 0=light, 1=dark, 2=system
    in property <bool> system-dark;
    in property <color> user-accent;
    in property <bool> has-user-accent;

    readonly property <bool> dark:
        mode == 1 || (mode == 2 && system-dark);

    property <color> bg: dark ? #0f1115 : #f7f7f8;
    property <color> surface: dark ? #161922 : #ffffff;
    property <color> surface-alt: dark ? #1d2230 : #f0f1f4;
    property <color> text-primary: dark ? #e8eaf0 : #111318;
    property <color> text-secondary: dark ? #a8afc0 : #5b6270;
    property <color> border: dark ? #2a3140 : #d9dde5;
    property <color> focus-ring: dark ? #7aa2f7 : #2563eb;
    property <color> accent: has-user-accent ? user-accent : (dark ? #7aa2f7 : #2563eb);
    property <color> success: dark ? #4ade80 : #16a34a;
    property <color> warning: dark ? #fbbf24 : #d97706;
    property <color> danger: dark ? #f87171 : #dc2626;
    property <color> selection: dark ? #264f78 : #dbeafe;
    property <color> hover: dark ? #1f2638 : #eef1f6;
    property <color> pressed: dark ? #2a334a : #e2e6ee;
}
```

Đây là minh họa token, không phải palette cuối cùng.

### 6.2 Chuyển đổi runtime không restart

- Rust giữ `ThemeMode { Light, Dark, System }`.
- Khi user đổi trong Settings:
  - cập nhật state trong redb;
  - set `Theme.mode`;
  - nếu System, set `Theme.system-dark` theo detection;
  - Slint tự invalidate và repaint.
- Không cần recreate window/component.
- Window background nên bind `Theme.bg`.

### 6.3 System theme trên Windows 11

Có ba mức:

1. Manual Light/Dark: bắt buộc cho v1.
2. System: tùy chọn, cần xác định nguồn đọc.
3. Follow Windows accent: tùy chọn, dễ gây xung đột tương phản; hoãn hoặc chỉ áp dụng cho accent user chọn.

Nguồn system theme:

- WinRT `UISettings` nếu khả dụng và phù hợp ràng buộc.
- Registry read `AppsUseLightTheme` nếu quy ước chỉ cấm ghi registry, không cấm đọc.
- Nếu quy ước no-registry nghiêm ngặt hơn, chỉ dùng manual toggle hoặc cần chủ dự án chốt ngoại lệ đọc system theme.

Khuyến nghị v1:

- Mặc định có Light/Dark manual.
- System sync là optional nếu không vi phạm quy ước và không gây block/flicker.
- Persist lựa chọn trong redb, không registry.

### 6.4 Accent an toàn

- Accent chỉ dùng cho:
  - selection,
  - focus ring,
  - progress highlight,
  - primary button.
- Không override:
  - warning,
  - danger,
  - success semantic nếu làm mất ý nghĩa.
- Thông tin quan trọng không chỉ phân biệt bằng màu:
  - thêm icon,
  - text status,
  - pattern/shape cho error/warning.
- Contrast text trên accent phải đủ đọc; nếu user chọn accent quá nhạt/đậm, tự động chọn text màu tương phản hoặc chặn accent không đạt ngưỡng.

### 6.5 Test theme

- Light/Dark ở DPI 100/125/150/200%.
- Tray menu, context menu, tooltip, dialog lỗi.
- Tên file dài, đường dẫn dài, số tốc độ lớn.
- Không flash trắng khi switch dark.
- Idle CPU không tăng do animation transition quá mức; transition ngắn hoặc tắt khi reduced motion.

---

## 7. Status bar tối giản

Khuyến nghị hiển thị:

```text
● 3 active · 2 queued · ↓ 12.4 MB/s
```

Hoặc tiếng Việt:

```text
3 đang tải · 2 chờ · ↓ 12,4 MB/s
```

Bỏ khỏi status bar:

- `db 68.0 KiB`
- đường dẫn data nội bộ
- `no telemetry`
- portable path dài

Giữ ở nơi khác:

- About & Privacy: cam kết no telemetry, no admin, no services.
- Settings: portable mode, data dir, DB size nếu cần diagnostic.
- Diagnostic log/export nếu user chủ động mở.

Update status bar:

- Coalesce 1 Hz khi active.
- Immediate khi state change quan trọng: completed, failed, paused, resumed.
- Không update theo từng byte.

---

## 8. Release gate UI/UX tối thiểu cho stable

| Gate | Bằng chứng cần có | Tiêu chí đạt |
|---|---|---|
| Window/resize | Test manual hoặc harness resize/maximize/DPI | Maximize đúng work area; resize 900 px–4K không khóa; Settings không tràn input |
| Context menu | Test click phải, keyboard menu, Open With | Menu tại chuột; Open With mở đúng file; không crash khi file missing |
| Bulk/detail | Test select all, shift, ctrl, drawer | Selection đúng khi sort/filter; detail hiển thị General/Progress; không rebuild toàn table |
| Theme/localization | Screenshot/automated UI check Light/Dark EN/VI | Không thiếu chuỗi, không vỡ dấu tiếng Việt, accent không đè warning/danger |
| Idle/performance | Counter CPU/RAM khi window mở/tray/detail mở/đóng | Idle tray không regressed; chart chỉ chạy khi cần; progress không trễ quá ngưỡng UX đã đo |

---

## 9. Điều chưa biết / cần xác minh với stack hiện tại

1. Slint 1.6.0 chính xác có `map-to-window`, `PopupWindow` coordinate semantics, `Splitter`, tab component phù hợp hay chưa.
2. Backend windowing hiện tại của Slint 1.6 trong UDM có expose maximize state hay chỉ fullscreen; nếu thiếu, cần đánh giá dùng HWND/Win32 `ShowWindow(SW_MAXIMIZE)`.
3. `SHOpenWithDialog` hành vi khi gọi từ thread khác UI thread và owner HWND của Slint software renderer.
4. System theme detection có được phép đọc registry/WinRT theo quy ước no-registry hiện hành hay không.
5. Chi phí render bottom drawer + speed chart trên software renderer khi nhiều task active.
6. Priority có được scheduler hỗ trợ an toàn trong v1 hay chỉ display/ordering queued.
7. Localization runtime switch có cần cho stable hay restart chấp nhận được; đây vẫn là quyết định sản phẩm chưa chốt.

---

## Nguồn đối chiếu khuyến nghị

Ngày kiểm tra: 2026-11-04. Chưa chạy benchmark/test mới trong lượt này.

- Slint 1.6 docs / API:
  - `https://slint.dev/docs`
  - `https://docs.rs/slint/1.6.0/slint/`
  - Cần đối chiếu mục: Window properties, Layouts, TouchArea, PopupWindow, Globals, styling/theming.
- Microsoft Win32 Shell:
  - `SHOpenWithDialog`
  - `ShellExecuteExW`
  - `OPENASINFO`
  - COM initialization / STA.
  - `https://learn.microsoft.com/en-us/windows/win32/api/`
- Microsoft Windows DPI / work area:
  - DPI awareness context.
  - Monitor work area APIs.
  - `https://learn.microsoft.com/en-us/windows/win32/hidpi/`
- Sản phẩm/UX tham chiếu:
  - FDM-style bottom detail panel, bulk checkbox, contextual toolbar. Chỉ tham chiếu bố cục, không sao chép asset/bản quyền.
