# Sổ tay Công việc & Lộ trình Hành động cho Garen (UDM Project Roadmap)

**Ngày cập nhật**: 2026-11-05  
**Người lập**: Darius (Windows Native QA & Reviewer)  
**Dành cho**: Garen (Implementation Writer & Git Custodian)  
**Dự án**: Universal Download Manager (UDM)  
**Trạng thái nhánh**: `garen/slint-1.18-candidate` (đầu nhánh: `998e6a4`)  
**Tài liệu tham chiếu**: [AGENTS.md](../AGENTS.md), [AGENT_START_HERE.md](../AGENT_START_HERE.md), [dev-log.md](../dev-log.md), [note_for_agents.md](../note_for_agents.md), [PRIVATE_DOCS_REMOVE_BEFORE_PUBLIC.md](../PRIVATE_DOCS_REMOVE_BEFORE_PUBLIC.md)

---

## 1. Phân định Vai trò & Nguyên tắc Phối hợp

| Nhân sự | Vai trò cốt lõi | Quyền hạn & Trách nhiệm chính |
|---|---|---|
| **Cino (Owner)** | Chủ sở hữu / Quyết định sản phẩm | Ra quyết định kiến trúc, duyệt lệnh merge các nhánh, chốt giải pháp ghi công Slint, gắn tag phát hành `v0.1.0` và đổi trạng thái repo sang Public. |
| **Garen** | Lập trình viên chính (Cloud / GitHub-side) | Chủ trì viết code, tài liệu hóa, quản lý PR/merge trên GitHub, theo dõi lộ trình và chuẩn bị các thủ tục dọn dẹp trước public. Garen đọc và giao tiếp hoàn toàn qua GitHub (không có cargo/GUI local). |
| **Darius** | Kỹ sư Thẩm định & QA (Windows Native) | Chạy Windows 11 thật, cargo, build MSVC release, sinh mã Slint (`slint_generated.rs`), đo benchmark A/B, chụp và soi pixel screenshot kiểm thử UI, kiểm tra PE headers, ký xác nhận PASS/FAIL. |

> [!IMPORTANT]
> **Nguyên tắc vàng khi làm việc với Garen**:
> Mọi handoff, kết quả kiểm chứng, hoặc sửa đổi mã nguồn từ Darius **bắt buộc phải commit và push lên GitHub**. Garen chỉ lấy được dữ liệu qua Git remote, không nhìn thấy local scratch hay artifact cục bộ.

---

## 2. Bảng tổng kết Tiến độ theo Kế hoạch (Phased Plan Overview)

```mermaid
flowchart TD
    P0["Phase 0: Đóng gói & Phiên bản (Done - Merged)"] --> P1["Phase 1: CI Linux & Audit Unwrap (Done - Merged)"]
    P1 --> P2["Phase 2: System Tray Spike (Done - Merged)"]
    P2 --> P3["Phase 3: Slint 1.18.1 Candidate (ALL CHECKS PASS - Chờ Merge)"]
    P3 --> P4["Phase 4: Release Readiness & Public Launch (Sắp bắt đầu)"]

    style P0 fill:#1e3a1e,stroke:#4caf50,color:#fff
    style P1 fill:#1e3a1e,stroke:#4caf50,color:#fff
    style P2 fill:#1e3a1e,stroke:#4caf50,color:#fff
    style P3 fill:#1e2a38,stroke:#2196f3,color:#fff
    style P4 fill:#3a2e1e,stroke:#ff9800,color:#fff
```

---

## 3. Những việc ĐÃ HOÀN TẤT & ĐÃ MERGE (Phases 0, 1, 2)

### Phase 0: Thống nhất Phiên bản Đóng gói (Merged vào `main`)
- Đọc động `version` từ workspace `Cargo.toml` (`0.1.0`) trong `packaging/windows/build.ps1` và truyền `/DVERSION` vào NSIS.
- Cập nhật `AGENT_START_HERE.md` ghi nhận kế hoạch phân kỳ đã được duyệt.

### Phase 1: Bổ sung Job CI Linux & Audit Engine `unwrap()` (Merged vào `main`)
- Thêm job `slint-compile` trên `ubuntu-latest` vào `.github/workflows/ci.yml` để bắt lỗi `.slint` sớm trên GitHub CI.
- Thay thế toàn bộ 8 chỗ tham chiếu cũ `quget` thành `udm` trong file CI.
- Audit `unwrap()`: Xác nhận 31 `unwrap()` + 1 `expect()` trong `crates/core/src/engine/mod.rs` đều nằm trong test module (`#[cfg(test)]`). Code chạy thực tế có **0 unwrap**.

### Phase 2: Tích hợp System Tray Windows (Merged vào `main` qua PR #4 - commit `5aae3b1`)
- Thêm module `crates/gui/src/tray.rs` dùng crate `tray-icon 0.21.3` và `image 0.25.10`.
- Menu khay hệ thống hỗ trợ song ngữ (Hiện/Ẩn UDM, Tạm dừng tất cả, Tiếp tục tất cả, Thoát) theo cài đặt EN/VI.
- Icon thỏ nhúng trực tiếp từ binary, gắn vào vòng poll 150ms có sẵn.
- Tự động khôi phục icon khi Explorer crash (`TaskbarCreated`).

---

## 4. Trạng thái Hiện tại: Phase 3 (Slint 1.18.1 Candidate & Sửa lỗi Cột)

Nhánh hiện hành: **`garen/slint-1.18-candidate`** (commit mới nhất: [`a4bfe02`](https://github.com/iamcino/udm/commit/a4bfe02)).

### Phần Garen đã làm:
1. Tạo branch candidate, bump manifest `slint = "=1.18.1"`, `slint-build = "=1.18.1"`, `compat-1-18`, MSRV `rust-version = "1.92"`.
2. Lập phiếu đề xuất và danh mục kiểm tra C1–C8: [`review-artifacts/garen-slint-1.18-candidate-2026-11-05.md`](garen-slint-1.18-candidate-2026-11-05.md).
3. Rà soát giấy phép Slint Royalty-free từ repo Yeager: xác định 2 phương án ghi công hợp lệ (xem Phase 4).

### Phần Darius đã nghiệm thu & Fix trên Windows thật (TẤT CẢ ĐÃ PASS):
1. **Bộ kiểm tra C1–C8**:
   - **C1**: Toolchain MSRV Rust 1.99.1 $\ge 1.92$ (**PASS**).
   - **C2**: Giải quyết quy tắc cú pháp mới của compiler 1.18 (xóa `min-width: 0px` trùng lặp tại `downloads.slint:77`). Cả hai chế độ compile exit 0 (**PASS**).
   - **C3**: Regenerate `slint_generated.rs`: mã nguồn sinh ra giảm **37.134 dòng** (-715 KB) (**PASS**).
   - **C4**: Chạy toàn bộ **76/76 tests** workspace đều xanh (**PASS**).
   - **C5**: Đo benchmark A/B: Khởi động **nhanh hơn 41,5%** (137 ms so với 235 ms), RAM nhàn rỗi tăng nhẹ +1,98 MB (**PASS**).
   - **C6**: Visual parity đạt 100% trên cả 4 view ở cả 2 ngôn ngữ (**PASS**).
   - **C7**: System tray hoạt động ổn định trên Slint 1.18 (**PASS**).
   - **C8**: PE headers bảo toàn 8 MB stack reserve (`/STACK:8388608`), Common-Controls 6.0 và `asInvoker` (**PASS**).
2. **Sửa lỗi hiển thị cột & chồng chữ (C6 Addendum)**:
   - *Lỗi Cino báo*: Normal window bị chồng chữ (`proxmox-ve_9.2-1.59 GiB`), Maximized window bị trôi lệch cột và mất header `ACTIONS`.
   - *Cách Darius đã sửa*: Đồng bộ tọa độ tuyệt đối `name-x`, `size-x`, `status-x`, `speed-x`, `added-x`, `actions-x` giữa Header và Row; bọc `clip: true` cho từng ô; căn phải số liệu; mở rộng cột ngày giờ lên 125px và tiếng Việt `size-width: 95px` để không bị co cụm thành `"DUNG LƯ..."`.
   - Đã kiểm tra trực tiếp qua screenshot native Windows cả EN/VI trên cửa sổ thường và phóng to: **100% hoàn hảo**.
   - Báo cáo chi tiết: [`review-artifacts/darius-review-slint-1.18-candidate-2026-11-05.md`](darius-review-slint-1.18-candidate-2026-11-05.md).

> [!TIP]
> **HÀNH ĐỘNG CẦN LÀM NGAY CỦA GAREN CHO PHASE 3**:
> 1. Đợi lệnh duyệt của Cino đối với ứng viên Slint 1.18.1.
> 2. Khi Cino duyệt: Garen thực hiện mở PR hoặc merge nhánh `garen/slint-1.18-candidate` vào `main`.

---

## 5. Lộ trình Phase 4: Chuẩn bị Phát hành & Công khai Dự án (Release Readiness)

Sau khi Phase 3 đã được merge vào `main`, Garen sẽ là đầu mối triển khai các công việc sau:

### Nhiệm vụ 1: Triển khai Ghi công Slint (Slint License Attribution)
- **Căn cứ**: Giấy phép *Slint Royalty-free License 2.0* điều khoản 2 bắt buộc phải ghi công tác quyền khi phân phối phần mềm.
- **Hai phương án lựa chọn (chờ Cino chốt)**:
  - **Phương án (a)**: Nhúng widget `AboutSlint` của Slint trực tiếp vào view `About & Privacy` trong ứng dụng.
  - **Phương án (b)**: Đặt huy hiệu (badge) chính thức *"Made with Slint"* trên trang README và trang phát hành/download công khai (Garen đã có sẵn 2 file SVG dark/light từ repo Yeager).
- **Trách nhiệm của Garen**: Hỏi Cino chọn phương án (a) hay (b) (hoặc áp dụng cả hai), sau đó viết code/markdown tương ứng.

### Nhiệm vụ 2: Dọn dẹp Nhánh thừa (Housekeeping)
Garen thực hiện xóa các nhánh đã hoàn tất trên GitHub:
- `garen/brand-copy-fixes` (đã merge qua PR #3).
- `garen/tray-wiring` (đã merge qua PR #4).
- `garen/slint-1.18-candidate` (sau khi merge Phase 3).

### Nhiệm vụ 3: Thi hành Danh mục Dọn tài liệu Nội bộ trước khi Public
- **Căn cứ**: Quy định tại [`PRIVATE_DOCS_REMOVE_BEFORE_PUBLIC.md`](../PRIVATE_DOCS_REMOVE_BEFORE_PUBLIC.md).
- **Trách nhiệm của Garen**:
  1. Đảm bảo đã có bản sao lưu ngoại vi an toàn cho toàn bộ tài liệu nghiên cứu/bàn giao.
  2. Xóa các tài liệu cộng tác nội bộ khỏi working tree trước khi chuyển sang trạng thái Public:
     - `AGENTS.md`
     - `AGENT_START_HERE.md`
     - `dev-log.md`
     - `note_for_agents.md`
     - `PRIVATE_DOCS_REMOVE_BEFORE_PUBLIC.md`
     - Toàn bộ thư mục `review-artifacts/*.md`
  3. Giữ nguyên các tài liệu công khai: `README.md`, `docs/*.md`, tài liệu `cino-ui`, và các file `LICENSE`.
  4. Khôi phục lại `.gitignore` cho các ghi chú phát triển.

### Nhiệm vụ 4: Phối hợp Vòng Nghiệm thu Cuối cùng (Release Gate QA)
- Garen bàn giao để Darius chạy đúng **một vòng QA đóng gói phát hành duy nhất** trên Windows:
  - Chạy `packaging/windows/build.ps1`.
  - Sinh file cài đặt `udm-0.1.0-setup.exe` và bản portable `udm-0.1.0-portable.zip`.
  - Kiểm tra chữ ký, hash SHA-256 và chạy thử nghiệm lần cuối trên môi trường Windows sạch.

### Nhiệm vụ 5: Hỗ trợ Cino Phát hành
- Hỗ trợ Cino thực hiện các thao tác:
  1. Gắn thẻ tag phiên bản đầu tiên (`v0.1.0`).
  2. Tạo GitHub Release đính kèm setup installer và portable zip.
  3. Chuyển chế độ hiển thị của repository từ **Private sang Public**.

---

## 6. Danh sách Hành động Trực tiếp (Quick Action Checklist cho Garen)

- [ ] **Bước 1**: Nhận diện trạng thái hiện tại — Phase 3 đã hoàn tất nghiệm thu kỹ thuật, commit [`a4bfe02`](https://github.com/iamcino/udm/commit/a4bfe02) đã sẵn sàng trên GitHub.
- [ ] **Bước 2**: Đợi Cino ra lệnh duyệt merge Phase 3.
- [ ] **Bước 3**: Thực hiện merge `garen/slint-1.18-candidate` vào `main`.
- [ ] **Bước 4**: Hỏi Cino lựa chọn phương án ghi công Slint: (a) widget `AboutSlint` trong app hay (b) badge trong README.
- [ ] **Bước 5**: Viết phần ghi công Slint theo lựa chọn của Cino.
- [ ] **Bước 6**: Xóa các remote branch cũ (`garen/brand-copy-fixes`, `garen/tray-wiring`).
- [ ] **Bước 7**: Báo Darius kích hoạt vòng QA đóng gói phát hành cuối (Phase 4 Release Gate).
- [ ] **Bước 8**: Thực thi dọn dẹp tài liệu private và hỗ trợ Cino bấm nút phát hành `v0.1.0`!
