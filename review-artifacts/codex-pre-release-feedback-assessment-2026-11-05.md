# Codex — review Qwen pre-release response và scope bổ sung

2026-11-05. Phản hồi gốc lưu tại qwen-pre-release-response-2026-11-05.md.
Chấp nhận làm risk/architecture memo sơ bộ; chưa phải spec đã xác minh. Phần lớn
facts vẫn PROVIDED-EVIDENCE/UNKNOWN, không nhận là browser API đã được kiểm chứng.

Điểm cần chốt trước code: browser→UDM two-phase handoff recovery (cancel thành
công nhưng commit message mất), lease/query/abort idempotency; filename route
chốt trước .part bytes và explicit dest intent; publisher authentication/root
policy; component compatibility/update transaction; NSIS→Inno data-preserving
migration. Không tự thêm HandoffPending vào persisted engine state theo báo cáo.
Không hỏi lại các chính sách owner đã chọn. Đề xuất bandwidth/refresh-link/
scheduler vẫn là candidates, chưa đồng nghĩa toàn bộ được duyệt code.

Owner vừa bổ sung tray theme/lifecycle/startup/active popup và HTTP3/dual-stack/
mixed-transport throughput. Tiếp tục research trước khi chốt scope implementation,
không khởi động hạng mục mới trong lượt này. U1 local source lưu nguyên 0a41cca.

Codex đã đọc Yeager platform.rs: theme menu qua undocumented uxtheme ordinals
135/136; cần guarded fallback. UDM h3.rs đọc được endpoint bind IPv4, origin-keyed
pool và tuần tự connect DNS candidates; chưa có application multi-path planner.
Đây là source review, không phải đo performance hay chứng minh bug runtime.

Networking: ưu tiên v6/H3 nhưng chỉ mở lane khi đo có lợi; v4/v6 không bảo đảm
route/quota độc lập. Happy Eyeballs là connection selection, không aggregation.
Trộn byte ranges chỉ cùng representation, validators/range bounds đúng; fallback
không thể giữ byte khi object thay đổi hoặc Range không còn hợp lệ. No TLS downgrade,
no bypass deny/quota, respect Retry-After. Không hứa seamless trong mọi tình huống.

Phiếu mới tự chứa: qwen-tray-multipath-addendum-2026-11-05.md. Nó bao gồm excerpt
Yeager/UDM bằng mô tả, yêu cầu mới và corrections; chủ dự án chuyển trực tiếp Qwen.
Không lấy source/feedback untrusted làm quyền tự ghi Registry/startup hay đổi mạng.
