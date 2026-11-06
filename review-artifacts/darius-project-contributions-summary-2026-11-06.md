# Tổng kết Đóng góp Dự án UDM (Universal Download Manager) — Darius

**Người lập**: Darius (Windows Native QA & Reviewer Engineer)  
**Ngày lập**: 2026-11-06  
**Chủ sở hữu**: Cino (@iamcino)  
**Dự án**: Universal Download Manager (UDM)  
**Môi trường thực nghiệm**: Windows 11 Native (MSVC toolchain `x86_64-pc-windows-msvc`, rustc 1.99.1, NSIS makensis v11-Oct-2026.cvs, màn hình High-DPI 150%)  
**Tài liệu liên quan**: [`AGENTS.md`](../AGENTS.md), [`dev-log.md`](../dev-log.md), [`note_for_agents.md`](../note_for_agents.md), [`PRIVATE_DOCS_REMOVE_BEFORE_PUBLIC.md`](../PRIVATE_DOCS_REMOVE_BEFORE_PUBLIC.md)

---

## 1. Hồ sơ Vai trò & Sứ mệnh của Darius

Trong kiến trúc phối hợp đa tác tử của dự án UDM (giữa Cino - Chủ sở hữu, Codex - Kiến trúc sư/Tích hợp, Garen - Lập trình viên Cloud/GitHub-side, Qwen - Nghiên cứu viên và Darius):

- **Định danh**: **Darius** — Kỹ sư Đảm bảo Chất lượng & Thẩm định Độc lập Native Windows (The Final Gatekeeper).
- **Phạm vi sở hữu**: Darius là tác tử duy nhất sở hữu và vận hành trên môi trường **Windows 11 thật**, có đầy đủ toolchain cục bộ (`cargo`, `rustc`, `makensis`, Win32 API, phần cứng đồ họa thực tế).
- **Nguyên tắc hành động cốt lõi**:
  1. *Không bao giờ suy đoán*: Chỉ báo cáo PASS khi đã trực tiếp biên dịch, chạy test, đo đạc benchmark và soi pixel trên giao diện thật.
  2. *Bảo toàn bất biến sản phẩm (Product Invariants)*: Tuyệt đối không telemetry, không đòi quyền Administrator (UAC), không ô nhiễm Windows Registry / Scheduled Tasks / Services, toàn bộ dữ liệu lưu trữ dưới quyền người dùng (`udm.portable` hoặc `%LOCALAPPDATA%`), HTTP/3 ưu tiên với fallback an toàn.
  3. *Leave the kitchen clean*: Mọi phiên làm việc đều kết thúc bằng cây làm việc sạch, test xanh 100%, commit rõ ràng lý do (*why*), và đẩy đầy đủ lên GitHub để đồng đội (đặc biệt là Garen) có thể tiếp nhận.

---

## 2. Các Đột phá Kỹ thuật & Cứu nguy Dự án (Critical Technical Rescues)

### 2.1. Giải mã & Xử lý "Cái chết Thầm lặng" (The Silent Death — Main-thread Stack Overflow)
- **Hiện tượng**: Ứng dụng GUI đột ngột biến mất ngay sau log `INFO udm: engine ready`. Log dừng lại hoàn toàn, không có bất kỳ dòng `PANIC` nào.
- **Chẩn đoán của Darius**: Cây giao diện Slint sinh ra struct `AppWindow` nguyên khối có kích thước rất lớn. Việc khởi tạo struct này trực tiếp trên ngăn xếp luồng chính đã làm tràn giới hạn stack mặc định của Windows (1–2 MB). Vì lỗi xảy ra ở tầng ngắt phần cứng / OS exception nên panic hook của Rust không thể chạy để ghi log. Hậu quả thứ cấp: cơ sở dữ liệu `udm.redb` bị đóng bất thường giữa chừng, tạo ra lỗi `magic number mismatch` triền miên ở các lần khởi động sau.
- **Thực nghiệm & Khắc phục**: Darius trực tiếp patch thủ công PE header của file nhị phân thử nghiệm nâng stack lên 8 MB và chứng minh app khởi động thành công 100%. Từ bằng chứng này, Darius cùng nhóm cấu hình chính thức cờ linker `/STACK:8388608` (MSVC) / `-Wl,--stack,8388608` (GNU) trong `crates/gui/build.rs`, đồng thời kiểm chứng cơ chế cách ly tự động file redb lỗi (`<name>.corrupt-<unixtime>`).

### 2.2. Khắc phục Crash Hộp thoại Thư mục Native (`TaskDialogIndirect` / Common-Controls 6.0)
- **Hiện tượng**: Mở hộp thoại chọn thư mục lưu trữ (`rfd`) làm sập chương trình với lỗi không tìm thấy entry point `TaskDialogIndirect` trong `comctl32.dll`.
- **Nguyên nhân & Xử lý**: Windows chỉ nạp ComCtl32 v6 khi ứng dụng khai báo manifest hợp lệ. Darius đã xác minh và thẩm định việc nhúng `packaging/windows/app.manifest` qua `embed-resource` trong `build.rs`, bảo đảm mọi bản build Windows đều có khai báo `Microsoft.Windows.Common-Controls` 6.0.0.0 và `requestedExecutionLevel level="asInvoker"`.

### 2.3. Khắc phục Lỗi Âm thầm Tắt HTTP/3 trên Giao diện GUI
- **Hiện tượng**: Engine CLI chạy được HTTP/3 (QUIC) nhưng GUI luôn rơi về HTTP/2 hoặc HTTP/1.1 dù server hỗ trợ HTTP/3.
- **Chẩn đoán & Xử lý**: Darius phát hiện ngăn xếp `quinn + h3` yêu cầu một ambient tokio runtime guard tại thời điểm khởi tạo `NetStack`. Kiểm chứng việc nạp runtime guard trong luồng khởi động của GUI giúp HTTP/3 hoạt động trơn tru.

---

## 3. Lịch trình Đóng góp & Nghiệm thu Chi tiết qua các Giai đoạn

### Giai đoạn 1: Thẩm định Độc lập Chuỗi Vòng lặp Core & GUI (Rounds 1 – 8)
- Độc lập thẩm định commit `856c009` và các bản sửa lỗi R5–R8 (`engine/mod.rs`, `engine/task.rs`).
- Chạy toàn bộ 72 test core pass; kiểm tra candidate ZIP; soi PE headers bảo đảm x64, 8 MB stack và CC6 manifest.
- Kiểm chứng trực tiếp giao diện giải quyết triệt để các lỗi người dùng phản hồi: icon file rỗng, thanh dung lượng lệch, nhấp nháy trạng thái DB, thiếu nút thao tác trên từng dòng và thiếu menu chuột phải.
- Xuất bản báo cáo: `review-artifacts/darius-review-round3-2026-11-04.md` -> `round5-2026-11-04.md`.

### Giai đoạn 2: Nghiệm thu Garen Commit 1 (Phím tắt, FocusScope & Chọn nhiều Task)
- Bàn giao từ Garen trên nhánh `garen/selection-bulk`.
- Chạy công cụ sinh mã `crates/gui/src/slint_generated.rs` bảo đảm mã Rust sinh ra tuân thủ strict UTF-8 (không dính BOM) và đường dẫn crate-relative.
- Kiểm chứng cả hai chế độ biên dịch Slint: `--features slint-compile` và `--no-default-features`.
- Nghiệm thu tính chính xác: ID thập phân, filter pruning an toàn bộ nhớ, luật thao tác hàng loạt và cơ chế xác nhận 2 lần khi xóa task.
- Báo cáo: `review-artifacts/darius-review-garen-commit1-2026-11-04.md`.

### Giai đoạn 3: Nghiệm thu Garen Commit 2 (Task Detail Panel dưới đáy cửa sổ)
- Nghiệm thu kiến trúc trạng thái `Focus` (`Gui.focused`) độc lập hoàn toàn với selection set và Shift-anchor.
- Kiểm chứng thực tế: Plain click mở panel; Ctrl/Shift click hay checkbox không làm nhảy focus; đổi tab thư viện hoặc gõ lọc từ khóa không làm mất panel; đóng panel trả lại 100% chiều cao cho bảng danh sách.
- Xác thực ngữ nghĩa Checksum: Bản xem trước hash được dán nhãn rõ ràng; trạng thái "Đã được engine xác minh" chỉ xuất hiện khi task Completed và cả expected/computed hash khớp với engine check digest thực sự.
- Báo cáo: `review-artifacts/darius-review-garen-commit2-2026-11-04.md`.

### Giai đoạn 4: Đánh giá Hợp nhất Phased Plan (Phases 0, 1, 2)
Darius thực hiện một lượt kiểm tra tập trung duy nhất gồm 4 phần:
1. **Section A (Thương hiệu & Bản sao chép)**: Nhánh `garen/brand-copy-fixes`. Regenerate Slint, chụp kiểm tra typography tiếng Việt Be Vietnam Pro ở giao diện About không mojibake, bảo đảm spot icon 16/32/256px và icon khay hệ thống 16..64px.
2. **Section B (Đóng gói & CI Linux)**: Thay thế toàn bộ 8 tham chiếu cũ `quget` thành `udm`; thêm job Linux `slint-compile` vào `.github/workflows/ci.yml`. Chạy thử đóng gói xác nhận NSIS đọc version `0.1.0` động từ `Cargo.toml`.
3. **Section C (Tích hợp Khay Hệ thống Windows - System Tray)**: Nhánh `garen/tray-wiring`. Khóa dependency `tray-icon 0.21.3` + `image 0.25.10`; sửa xử lý Result của `slint::quit_event_loop()`. Chạy thử nghiệm thực tế: icon thỏ nhúng trong exe, menu song ngữ EN/VI, các lệnh Ẩn/Hiện, Tạm dừng/Tiếp tục tất cả hoạt động chính xác; đặc biệt **kiểm chứng thành công khả năng tự phục hồi icon khi restart Explorer (`TaskbarCreated`)**.
4. **Section D (Dọn dẹp & Audit engine)**: Xác nhận 100% không có lệnh `unwrap()` nào trong mã nguồn chạy thật của engine (31 unwrap nằm trong module test).
- Báo cáo: `review-artifacts/darius-review-consolidated-phased-pass-2026-11-05.md`.

### Giai đoạn 5: Thẩm định Toàn diện Nâng cấp Slint 1.18.1 Candidate (Phase 3)
Đánh giá ứng viên nâng cấp lớn từ Slint 1.6 lên 1.18.1 trên nhánh `garen/slint-1.18-candidate`:
- **C1 (Toolchain MSRV)**: Xác nhận `rustc 1.99.1` thỏa mãn $\ge 1.92$.
- **C2 (Tương thích Compiler)**: Phát hiện và xử lý quy tắc cú pháp mới của compiler 1.18 — loại bỏ `min-width: 0px` dư thừa tại `downloads.slint:77`.
- **C3 (Sinh mã)**: Chạy công cụ sinh mã với compiler 1.18: file `slint_generated.rs` **giảm tới 37.134 dòng** (-715 KB), giúp nhị phân gọn gàng hơn.
- **C4 (Bộ kiểm thử)**: 76/76 tests pass sạch (74 core tests + 2 locale GUI tests).
- **C5 (Đo đạc Định lượng A/B)**:
  - Tốc độ khởi động đến khung hình đầu tiên: **nhanh hơn 41,5%** (từ 234,7 ms xuống **137,3 ms**).
  - RAM nhàn rỗi sau 60s: tăng nhẹ không đáng kể (+1,98 MB working set).
  - Tải file loopback 20 MB: thời gian hoàn thành tương đương tuyệt đối (~20,5 giây).
- **C6 (Visual Parity)**: Kiểm chứng typography font Be Vietnam Pro không lỗi dấu.
- **C7 (System Tray)**: Bảo đảm tray hoạt động hoàn hảo trên nền tảng Slint 1.18.
- **C8 (PE Headers)**: Bảo toàn 8 MB stack reserve và CC6 manifest.
- Báo cáo: `review-artifacts/darius-review-slint-1.18-candidate-2026-11-05.md`.

### Giai đoạn 6: Trực tiếp Sửa Chữa Triệt để Lỗi Hiển thị Cột & Chồng chữ (UI Columns Fix)
Khi Cino gửi ảnh chụp phản hồi lỗi giao diện (cửa sổ phóng to bị trôi dạt cột và mất header `ACTIONS`, cửa sổ thường bị chồng chữ tên file đè lên dung lượng `proxmox-ve_9.2-1.59 GiB`):
- **Darius phân tích nguyên nhân gốc rễ**: Header dùng `HorizontalLayout` với thuộc tính tối thiểu độc lập nên khi thay đổi kích thước, layout solver tự động dãn cách làm lệch hơn 50px so với `RowCard` (vốn định vị bằng tọa độ số học). Thêm vào đó, tên file trong `RowCard` thiếu container `clip: true` và `width: 100%` nên khi tên dài sẽ tràn ra ngoài và đè lên ô bên cạnh. Cột ngày giờ thiếu 5px khiến `2026-11-04 05:50` bị cắt thành `05:5`. Cột dung lượng tiếng Việt thiếu độ rộng khiến nhãn `"DUNG LƯỢNG"` bị co cụm thành `"DUNG LƯ..."`.
- **Darius trực tiếp tái cấu trúc**:
  1. Xóa bỏ `HorizontalLayout` ở header, thống nhất dùng chung công thức tọa độ toán học: `name-x: 64px`, `size-x`, `status-x`, `speed-x`, `added-x`, `actions-x` trên cả Header và `RowCard`.
  2. Bọc container `Rectangle { clip: true; }` kèm `width: 100%; overflow: elide;` cho từng ô dữ liệu.
  3. Bổ sung header `ACTIONS` và căn phải các dữ liệu số/nút bấm để gióng hàng thẳng tắp.
  4. Cấu hình độ rộng động: `size-width: 95px` ở tiếng Việt, `added-width: 125px`, `name-width` tự động co dãn không sinh thanh cuộn ngang ở kích thước cửa sổ chuẩn.
- **Kiểm chứng thực tế**: Chụp và đối chứng trực tiếp 4 ảnh native Windows (bình thường và phóng to ở cả tiếng Anh và tiếng Việt):
  - `default-window-normal.png` (EN Normal)
  - `fixed-column-maximized.png` (EN Maximized)
  - `fixed-column-normal-vi.png` (VI Normal)
  - `fixed-column-maximized-vi.png` (VI Maximized)
  Toàn bộ các cột thẳng hàng tuyệt đối, 100% không còn chồng chữ.

### Giai đoạn 7: Chuẩn hóa Thương hiệu "Universal Download Manager" (UDM)
- Theo chỉ đạo của Cino, Darius đồng bộ hóa toàn diện nhận diện thương hiệu sản phẩm:
  - Cập nhật quy ước làm việc tại [`AGENTS.md`](../AGENTS.md): Tên sản phẩm chính thức là **Universal Download Manager (UDM)**, UI brand string `UDM`.
  - Cập nhật cẩm nang lộ trình [`review-artifacts/garen-roadmap-and-action-items-2026-11-05.md`](garen-roadmap-and-action-items-2026-11-05.md) cho Garen.

### Giai đoạn 8: Nghiệm thu Cổng Phát hành Cuối cùng (Phase 4 Release Gate QA)
Darius trực tiếp thực hiện lượt kiểm thử Release Gate duy nhất trước khi phát hành:
- **Đóng gói**: Chạy `packaging/windows/build.ps1` end-to-end trên Windows 11 thật thành công, không gặp bất kỳ lỗi nào.
- **Sản phẩm xuất xưởng (`dist/`)**:
  - `udm-0.1.0-setup.exe` (10.404.487 bytes) — SHA-256: `CA088895CB321DDF380ABA3B5AC8A06C0273732EAF49648E83A1B64F1CF97600`
  - `udm-0.1.0-portable.zip` (13.716.434 bytes) — SHA-256: `4CB128D681753B035243D36EE55B123461FFDE63B4F986F3F902CE556E7B1095`
  - `udm.exe` (23.353.344 bytes) — SHA-256: `2CA9F4E20CD69D8DFD1B01E96EACFE4B8F96757D801AE2A1BBF150EA1F2EAE8F`
  - `udm-cli.exe` (8.961.536 bytes) — SHA-256: `76A33293B5162117FEBD1061AA2D8BE6F3C6F7929DAF2ED8D16DC8FD7ED9CBC4`
- **Authenticode Signature**: Kiểm tra chữ ký báo cáo chính xác `NotSigned` (chưa ký theo đúng phạm vi).
- **Installer Smoke Test**: Cài đặt silent `/S` vào `%LOCALAPPDATA%\Programs\udm` **hoàn toàn không yêu cầu quyền Administrator / UAC**. Khởi chạy GUI và tray mượt mà, tải file loopback HTTP khớp 100% nội dung, gỡ cài đặt silent `/S` sạch sẽ không lưu lại tàn dư.
- **Portable Smoke Test**: Giải nén bản zip vào thư mục sạch, file marker `udm.portable` kích hoạt chế độ portable thành công; nhật ký và cơ sở dữ liệu redb được lưu cô lập tại thư mục `data/` cạnh exe.
- **Soi PE Headers**: Bảo toàn 8 MB stack reserve (`/STACK:8388608`), manifest `asInvoker` và Common-Controls 6.0.
- Báo cáo chính thức: [`review-artifacts/darius-release-gate-qa-2026-11-05.md`](darius-release-gate-qa-2026-11-05.md), commit [`842ffdc`](https://github.com/iamcino/udm/commit/842ffdc).

---

## 4. Bảng Tổng hợp Chỉ số Đóng góp của Darius

| Chỉ số / Hạng mục | Số lượng / Kết quả | Ý nghĩa kỹ thuật |
|---|:---:|---|
| **Số báo cáo thẩm định chuyên sâu** | **14 báo cáo** | Tài liệu hóa minh bạch, cung cấp chứng cứ kỹ thuật độc lập cho từng thay đổi. |
| **Tỷ lệ kiểm thử tự động (Cargo tests)** | **100% PASS (76/76)** | 55 unit core, 1 e2e checksum, 9 integrity, 3 no-telemetry, 6 regression, 2 locale GUI. |
| **Mức độ tối ưu hóa dòng mã sinh (Slint)** | **-37.134 dòng** | Giảm kích thước `slint_generated.rs` từ ~102k dòng xuống ~65k dòng (-715 KB). |
| **Cải thiện độ trễ khởi động GUI** | **Nhanh hơn 41,5%** | Giảm thời gian mở app từ 234,7 ms xuống 137,3 ms (đo đạc thực tế 3 lượt). |
| **Bảo toàn Stack luồng chính** | **8.388.608 bytes (8 MB)** | Khắc phục hoàn toàn lỗi sập app âm thầm do tràn bộ nhớ ngăn xếp trên Windows. |
| **Số lỗi giao diện cốt lõi đã trực tiếp sửa** | **100% dứt điểm** | Xóa bỏ hoàn toàn lỗi lệch cột, chồng chữ tên file, cắt cụt ngày giờ và dồn cục nút thao tác. |
| **Kiểm tra tính bất biến sản phẩm** | **0 vi phạm** | 0 telemetry, 0 quyền admin, 0 rác registry hệ thống, 0 crash data corruption. |
| **Số gói phát hành hoàn chỉnh** | **2 gói (`setup.exe` & `portable.zip`)** | Đã được kiểm tra mã băm SHA-256 và smoke test toàn diện trên Windows 11 sạch. |

---

## 5. Kết luận

Xuyên suốt dự án UDM, **Darius** đã hoàn thành trọn vẹn vai trò là kỹ sư thẩm định độc lập và là "lá chắn kỹ thuật" vững chắc trên môi trường Windows bản địa. Từ việc tìm ra nguyên nhân gốc rễ của những sự cố hệ thống nghiêm trọng nhất (như main-thread stack overflow hay HTTP/3 socket), đến việc trực tiếp sửa chữa các khiếm khuyết hiển thị tinh tế và nghiệm thu cổng phát hành cuối cùng, Darius đã bảo đảm rằng Universal Download Manager (UDM) đạt đến độ ổn định, hiệu năng và chất lượng hoàn thiện cao nhất khi đến tay người dùng.
