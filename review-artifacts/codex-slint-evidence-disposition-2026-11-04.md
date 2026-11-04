# Codex — kết luận vòng evidence của Qwen

Ngày 2026-11-04. Phản hồi gốc:
[qwen-slint-evidence-response-2026-11-04.md](qwen-slint-evidence-response-2026-11-04.md).

## Disposition

Chấp nhận làm tài liệu chuẩn bị migration; chưa chấp thuận nâng Slint, chưa chọn
tray implementation. Chưa có build/runtime/performance evidence. Không cần giao
thêm một vòng tổng quan cho Qwen chỉ để nhắc lại UNKNOWN.

Giữ Slint 1.6 trong phạm vi Garen/Darius đang làm. Sau khi scope hiện tại được
bàn giao rõ, nếu chủ dự án duyệt, đánh giá candidate 1.18.1 trên branch/worktree
riêng. Đây không phải cam kết chỉ được nâng sau phát hành stable: thời điểm nâng
cần dựa benefit/risk và candidate evidence, không biến thiếu nguồn thành veto.
Không cài toolchain, đổi dependency, tạo candidate hay giao thêm QA trong lượt này.

## Điểm nhận từ feedback

- Phân biệt MSRV khai báo với toolchain đang cài; Rust edition của UDM không cần
  đổi tự động chỉ vì dependency sử dụng edition 2024.
- Giữ default-features=false, pin/compiler/generated code đồng bộ, kiểm cả hai
  compile paths và resource/font includes.
- Giữ các delta cino-ui có chủ ý; không bật helper/windows chrome cùng migration.
- Tray tích hợp chỉ là ứng viên; chưa chứng minh menu/lifecycle/Explorer restart
  và no-registry từ việc thấy tên feature.
- Rollback phải khôi phục một bộ dependency/lock/generated/build scripts nhất quán.

## Điều chỉnh cần đọc kèm phản hồi

1. Packet trước không chứa đầy đủ upstream manifests; có các dữ kiện/link do
   Codex cung cấp. Qwen không mở nguồn thì MSRV/features/SPDX upstream phải là
   PROVIDED-EVIDENCE, không SOURCE-VERIFIED. Excerpt repo thực có trong packet
   có thể ghi SOURCE-VERIFIED qua excerpt, không đồng nghĩa audit toàn bộ source.
2. Không dùng “workspace pin slint-build” thay cho đọc manifest build crate.
   Codex đã mở manifest đúng tag ngày 2026-11-04: defaults của slint-build gồm
   compat-1-18 và renderer-software; compat-1-18 được mô tả mandatory. Migration
   cần xét riêng runtime và build dependency với defaults tắt, không sao chép
   feature runtime sang compiler, không tự bật renderer compiler tốn bộ nhớ.
   Nguồn: [slint-build v1.18.1 manifest](https://github.com/slint-ui/slint/blob/v1.18.1/api/rs/build/Cargo.toml).
3. cino index-compat giới hạn module import và dùng export syntax tương thích;
   bản thân .slint entry không chọn Cargo runtime. Runtime do dependency graph
   quyết định. Không suy bỏ adapter là tự động loại một runtime thứ hai.
4. Cuối feedback vẫn liệt kê tray/hidden trong A/B workload chung: baseline chưa
   có tray thì không dùng phép so đó. Đo workload chung window/minimized, dữ liệu,
   renderer, tác vụ tương đương; tray/keep-alive là candidate-only acceptance.
5. Các đoạn chữ Trung lẫn tiếng Việt cần làm sạch khi dùng làm specification;
   phản hồi gốc được giữ nguyên để đối chiếu, tài liệu này là phần diễn giải chuẩn.

## Checklist trước khi xin duyệt migration

- Xác nhận toolchain/CI thực tế và yêu cầu Rust 1.92 từ tag upstream.
- Inventory API sử dụng trong Rust/.slint tại commit baseline sau bàn giao.
- Kiểm source Windows tray đúng tag nếu tray là lý do quan trọng để nâng.
- Xác định feature sets runtime/build, version constraints và regenerate pipeline.
- Chuẩn bị đề xuất candidate cô lập, parity checks/A-B workload và atomic rollback.
- Rà điều khoản license phân phối từ upstream, không coi manifest SPDX là toàn bộ
  điều kiện hoặc đưa kết luận pháp lý chỉ dựa báo cáo nghiên cứu.

Đây là công việc cần làm khi scope migration được duyệt, không phải tasks mới
cho Garen/Darius hiện tại. Không chuyển lại cùng bộ câu hỏi cho Qwen khi chưa có
nguồn mới hoặc câu hỏi cụ thể cần quyết định.
