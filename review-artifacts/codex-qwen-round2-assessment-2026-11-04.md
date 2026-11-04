# Codex review — Qwen vòng 2 popup/tray và Slint migration

Ngày 2026-11-04. Tài liệu đánh giá, không chấp thuận triển khai hoặc thay đổi roadmap.

## Kết luận

Chấp nhận các đính chính về tooltip, registration/Registry, linkUrl/srcUrl,
EXE resource và không tự tạo task từ paste. Chấp nhận cách ghi UNKNOWN/NOT RUN.
Chưa chấp nhận đây là nghiên cứu hoàn tất: thiếu nguồn repo và phần lớn câu trả
lời trọng tâm vẫn chưa xác minh. Đánh giá tính khả thi migration chưa đủ để chốt
nâng ngay hoặc bắt buộc hoãn tới sau stable. Trước mắt giữ baseline, không nâng
trong lúc Garen/Darius đang thực hiện phần của họ; đây là quyết định điều phối,
không phải kết luận rằng 1.18.1 kém ổn định.

## Trùng lặp và khoảng trống

- Phần popup/tray còn lặp lại vòng 1; vòng sau chỉ cần trả các bằng chứng thiếu.
- Không có exact tray crate/version/MSRV/source audit: chưa chọn được direct API
  hay hidden message thread. Không coi thread phụ “an toàn hơn” khi chưa so lifecycle.
- MSRV, system-tray và startup fix không cần chờ runtime để xác minh tài liệu.
- Khuyến nghị “không nâng trước stable” chưa dựa trên inventory API delta hoặc
  benefit/cost thực tế. Độ mới version không chứng minh tăng hay giảm stability.
- A/B không có tray ở baseline: chỉ so workload chung; đánh giá tray candidate
  riêng. Không so idle không-tray với active-tray rồi kết luận renderer regressed.
- HICON ownership không thể nói chung app luôn sở hữu: cần phân biệt shared handle,
  LoadIcon/LoadImage flags, handle cũ trả về và handle do app tạo. Chưa nhận cleanup
  contract làm đặc tả code khi chưa có nguồn.
- Không coi signing process hay CLI --show đã có trong UDM khi không có bằng chứng.

## Codex xác minh thêm từ nguồn tag 1.18.1

Kiểm tra tài liệu ngày 2026-11-04, chưa build/run candidate:

1. [Workspace manifest](https://github.com/slint-ui/slint/blob/v1.18.1/Cargo.toml):
   upstream rust-version 1.92, edition 2024. UDM root manifest khai báo 1.85;
   cần đánh giá toolchain/CI, không suy máy hiện tại chỉ có Rust 1.85.
2. [Rust API manifest](https://github.com/slint-ui/slint/blob/v1.18.1/api/rs/slint/Cargo.toml):
   có system-tray và SystemTrayIcon; default features gồm tray và các feature khác.
   Sự tồn tại feature không chứng minh Explorer restart/menu/lifetime đều đạt.
3. [Changelog](https://github.com/slint-ui/slint/blob/v1.18.1/CHANGELOG.md):
   mục 1.18.1 ghi sửa winit software window trắng lúc startup. Chưa chứng minh
   UDM gặp cùng root cause hoặc sẽ được sửa sau nâng.
4. Docs.rs invoke_from_event_loop 1.6.0 không truy cập được bằng công cụ web trong
   lần kiểm tra này. Không đánh dấu API đó DOC-VERIFIED từ một link lỗi.

## Hành động

Lưu phản hồi gốc, cung cấp file source packet tự chứa có excerpt repo và dữ kiện
upstream đã kiểm tra. Qwen chỉ cần hoàn tất 4 nhóm bằng chứng trong packet, không
viết lại toàn bộ vòng 2, không tự tạo thêm quyết định sản phẩm.
Garen/Darius tiếp tục công việc đã nhận; không giao lại QA hoặc sửa source.
