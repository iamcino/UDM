# Codex — disposition memo Qwen tray/multi-path

2026-11-05. Original: qwen-tray-multipath-memo-2026-11-05.md.
Đây là review nghiên cứu, chưa duyệt code, phase timing hoặc default UX mới.
Chấp nhận làm architecture/risk memo, chưa coi là verified implementation spec.
Qwen không tự mở nhiều nguồn, chưa source audit stack độc lập hoặc chạy runtime.

## Nhận các hướng chính

- Một popup active-download tái sử dụng; menu/popup chung state adapter, bounded
  tasks/refresh, không timer mỗi task hoặc render/animation khi ẩn.
- Close/minimize/startup là settings độc lập; không hide khi tray mất đường truy
  cập; Exit thực sự thoát; startup opt-in per-user và tôn trọng Windows disable.
- Tách streams/connections/address families/application range lanes; Happy
  Eyeballs không phải bandwidth aggregation, không hứa throughput cộng dồn.
- Phân kỳ đo baseline → pool/single-flight → bounded dual-stack selection →
  opt-in multi-family → mixed transport nếu benefit và integrity được chứng minh.
- Lease/query-status/idempotency cho browser handoff; giữ recovery record khi
  browser đã cancel, không orphan-delete lời hứa nhận file; fail-closed updater.

## Các chỉnh sửa bắt buộc trước dùng làm specification

1. **Không tự hoãn yêu cầu dark/light.** Owner đã yêu cầu tray menu theo theme.
   Native OS menu mặc định + themed popup là fallback có tradeoff, không mặc định
   đáp ứng menu dark/light theo app. Chưa chốt hoãn sau stable hoặc experimental
   toggle. Cần so documented crate/menu capability, guarded undocumented native
   theme, custom themed surface + native accessibility fallback. Không copy
   uxtheme ABI theo ordinal chỉ vì export hiện diện. Qwen recommendation không
   phải owner approval thay requirement.
2. **Tốc độ/status trong menu vẫn là requirement.** Đề xuất bỏ summary nếu API
   thiếu phải được owner cân nhắc; không âm thầm bỏ. Kiểm khả năng read-only items
   ở exact crate, update-on-open/defer safe và task-ID mapping trước khi từ chối.
3. **Validator mismatch:** không chỉ invalidate uncommitted hoặc bỏ Verified.
   Fence/stop affected writes, giữ identity của partial cũ, không ghép bytes thuộc
   representation mới. Muốn restart phải có state/path cleanup rõ; giữ partial
   để recover/discard theo policy, không báo Completed với mixed contents. Weak
   ETag/same-size không đủ. Nếu không xác nhận identity, từ chối mixing/safe restart.
4. **416 không phải completion shortcut.** Coverage đầy đủ phải đi cùng identity,
   length, committed-byte checks và các finalization/hash rules như bình thường;
   không tin header 416 mới để hợp thức hóa partial của version cũ.
5. **GOAWAY là HTTP/3 frame.** Chặn nhận request mới trên connection theo semantics,
   để requests đã được chấp nhận hoàn tất nếu có thể; chỉ retry/reassign các request
   không được xử lý hoặc đã fail, có ownership fencing. Không gọi QUIC GOAWAY hoặc
   hủy mọi stream chỉ vì nhận frame graceful shutdown.
6. **Pool/lane identity:** family thôi chưa đủ khi host có nhiều A/AAAA. Phân
   biệt origin/authority, actual remote socket address/Alt-Svc endpoint, local
   endpoint/source binding, protocol/ALPN, proxy và TLS/session/privacy partition
   khi cần. Representation context/range validators thường thuộc task/request,
   không mặc định nhân một pool riêng cho mỗi ETag. Host/SNI/TLS giữ origin đúng.
7. **H3 là UDP/QUIC.** Bảng “nhiều H3 connections” không gọi TCP connections là H3.
   Multi-connection không đồng nghĩa multi-path QUIC hay nhiều OS threads.
8. **Browser recovery không dừng ở giữ Pending.** Commit/abort/query cần durable
   tombstone/idempotence; trường hợp browser đã cancel nhưng commit mất phải có
   đường recovery user thấy được. Lease timeout không xóa intent, không tự start
   nếu browser có thể đã resume; phân biệt canceled/completed/interrupted event.
   Không hứa exactly-once giữa hai process nếu chưa chứng minh crash protocol.
9. **Defaults chỉ là đề xuất.** Close-to-tray ON; minimize/startup/start-minimized
   OFF là đề xuất hợp lý cần owner chốt. Fallback X khi tray fail phải rõ và không
   mất đường truy cập; không vô hiệu quyền Exit của user. Không bật startup hoặc
   sửa Windows StartupApproved để làm demo.
10. **Giữ gate UI trước đó:** native resize/corner hit area/maximize/restore/snap,
    Clear finished nhìn thấy và click được ở min-width, bulk 0/1/n, detail open,
    EN/VI/dark/light/DPI 100–200%. Không tăng min-width/clip toolbar để né lỗi.
    U1 0a41cca chưa chứng minh gate này PASS; Darius review vẫn pending.

## Trạng thái quyết định

| Hạng mục | Đã yêu cầu | Chưa chốt |
|---|---|---|
| Tray dark/light | Có, giữ nguyên | Cơ chế/theme fallback và giới hạn OS |
| Close/minimize/startup options | Có | Defaults và gesture popup/main |
| Popup + menu file/status/speed | Có | Layout bound, refresh cadence, accessibility evidence |
| IPv6/H3 preference và fallback | Có | Exact budgets, APIs và failure timeouts |
| Dual-family/mixed-protocol ranges | Yêu cầu nghiên cứu | Có ship/phase nào; opt-in khi proof integrity+benefit |
| Release/public | Chưa yêu cầu | Sau các scope sửa/tính năng được chốt và QA lại |

Codex đề xuất chốt product defaults và làm tray/lifecycle cùng gate UI trước,
sau đó engine baseline/pool/dual-stack trước aggregation. Đây là đề xuất, chưa
khởi động source mới. Không yêu cầu Qwen viết lại cả memo; chỉ hỏi sâu khi cần
source/API cụ thể hoặc có prototype evidence để phản biện.

## Nguồn Codex kiểm tra ngày 2026-11-05

- [RFC 9110 combining parts](https://www.rfc-editor.org/rfc/rfc9110.html#section-15.3.7.3): partial responses chỉ kết hợp an toàn với cùng strong validator; áp cùng representation context.
- [RFC 9114 connection shutdown](https://www.rfc-editor.org/rfc/rfc9114.html#section-5.2): xử lý GOAWAY và request processing, không coi graceful signal là mất mọi stream.

Đây là kiểm tra tài liệu, không runtime/benchmark/OS QA. Không thay source U1,
không tạo Registry/startup, không đổi networking, không ký hoặc publish.
