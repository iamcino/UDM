# Mục lục tài liệu UDM / UDM Documentation Index

**Trang tổng hợp tài liệu dành cho người dùng và nhà phát triển Universal Download Manager.**

## Dành cho người dùng

- [README (Tiếng Việt)](../README.md) · [README (English)](../README.en.md) - Tổng quan, cài đặt, hướng dẫn sử dụng nhanh, tích hợp trình duyệt, Settings và xử lý sự cố.
- [Vận hành và khắc phục sự cố](OPERATIONS.md) - Sao lưu dữ liệu, chế độ portable/all-users/per-user, phục hồi tải xuống và gỡ cài đặt.
- [Hướng dẫn tiện ích trình duyệt](../extension/README.md) - Cài đặt tiện ích Chromium/Gecko, danh sách loại trừ và giới hạn hiện tại.
- [Nhật ký thay đổi (Tiếng Việt)](../CHANGELOG.vi.md) · [Changelog (English)](../CHANGELOG.md) - Lịch sử thay đổi từng phiên bản.

## Quyền riêng tư và cửa hàng tiện ích

- [Chính sách quyền riêng tư (Ứng dụng máy tính)](PRIVACY.md) - Dữ liệu cục bộ, cập nhật, khóa registry và xóa dữ liệu.
- [Chính sách quyền riêng tư tiện ích (Tiếng Việt)](store/PRIVACY.vi.md) · [English](store/PRIVACY.en.md) - Chính sách áp dụng cho bản nộp Chrome Web Store, Firefox AMO và Edge Add-ons.
- [Tài liệu nộp cửa hàng tiện ích](store/README.md) - Chỉ mục gói nộp store (`LISTINGS.md`, `COMPLIANCE.md`, `RUNBOOK.md`, `ASSETS.md`).

## Dành cho nhà phát triển

- [Hướng dẫn biên dịch (Build)](BUILD.md) - Công cụ Rust, lệnh `cargo`, kiểm thử và đóng gói bộ cài Windows.
- [Kiến trúc hệ thống](ARCHITECTURE.md) - Các crate (`usagi`, `udm-gui`, `udm-cli`, `udm-host`), lưu trữ `redb` và giao tiếp named pipe.
- [Thiết kế giao diện (Design)](DESIGN.md) - Bố cục Slint, khay hệ thống, popup và quy ước UI.
- [Lõi Usagi (Engine)](ENGINE.md) - Phân đoạn tải xuống, kiểm tra validator, giao thức HTTP/1.1-2-3 và độ bền checkpoint.
- [Tham chiếu kỹ thuật](REFERENCES.md) - Chuẩn giao thức, thư viện nguồn mở và điểm vào tài liệu.

- [Download capture (0.7.0)](DOWNLOAD-CAPTURE.md) / [Tiếng Việt](DOWNLOAD-CAPTURE.vi.md)
- [Regression notes](regression-notes.md) - Failure modes behind existing tests: handoff geometry, installer locks, list actions, range continuation.
