# Codex — Tiếp nhận nghiên cứu Qwen vòng 2

Ngày 2026-11-04. Nguồn Qwen được giữ nguyên tại
`qwen-research-response-round2-2026-11-04.md`. Văn bản này là đánh giá và định
hướng triển khai của Codex; không phải bằng chứng code đã đạt release gates.

## Kết luận

Đủ cơ sở khép vòng nghiên cứu tổng quát và chuyển sang review code/thiết kế cụ
thể. Không cần chuyển thêm bộ câu hỏi tổng quát vòng 3 cho Qwen. Nếu implementation
phát sinh lựa chọn khó, chỉ gửi proposal/diff và câu hỏi phản biện có phạm vi hẹp.

Tiếp nhận: phân biệt progress hiển thị/flush/sync/persist; checkpoint batch;
process kill khác OS crash/power loss; ETag khác kiểm tra file local; If-Range
với strong validator; tách connection/request/stream/buffer; Alt-Svc giữ origin
và tôn trọng proxy theo request; đo bằng raw samples và version thực tế.

## Điều chỉnh cuối trước triển khai

1. **Không bắt buộc single-writer.** N worker ghi các range không chồng lấn có
   thể công bố các mốc an toàn độc lập. Các mốc không cùng thời điểm không tự
   làm checkpoint sai. Điều cần chứng minh là ownership, file/resource identity,
   flush/sync ordering và snapshot DB không đi trước dữ liệu được bảo đảm.
   Coordinator là một thiết kế thuận tiện, không phải điều kiện duy nhất đúng.
   Single-writer/channel có thể thêm copy, hàng đợi và nghẽn ghi; nếu thử phải có
   backpressure và giới hạn tổng byte queued, không chỉ giới hạn số message.
2. **Không thiếu checksum tham chiếu không có nghĩa phải cấm resume.** Cần xét
   riêng remote validator và local digest. Digest local lưu cùng checkpoint có
   thể phát hiện byte persisted bị thay sau đó, dù không xác thực nguồn gốc.
   Thiếu cả reference lẫn local digest thì không bảo đảm phát hiện local corruption.
   Giữ resume là chức năng quan trọng; không tự thêm block cứng hoặc dialog ở
   mọi lần restart. Chính sách cụ thể cần thiết kế và review trước khi code.
3. **Checkpoint bảo đảm tiến độ đã lưu, không hứa giữ mọi byte vừa nhận.** Sau
   crash có thể tải lại byte sau checkpoint. Phân biệt process kill với OS crash
   và thiết bị mất điện; không dùng kết quả process-kill làm bằng chứng power-loss.
   Hash đọc lại qua filesystem không thay sync, không mặc nhiên đọc physical media.
4. **Sửa đơn vị CPU.** Với counter classic Process % Processor Time, raw=100%
   tương đương một logical CPU bận toàn thời gian; raw/N là phần trăm tổng năng
   lực N logical CPU, không phải phần trăm của một CPU. Ví dụ raw=100 trên máy
   16 logical CPU -> khoảng 6.25% tổng máy. Cần ghi counter/provider và normalization.
   Median của per-run p95 là median-of-run-p95, không gọi là p95 across runs.
5. **Sửa dẫn chiếu HTTP.** RFC 9110 Content-Range nằm ở §14.4; §10.2.2 là Location.
   200 khi request Range không chứng minh tài nguyên đã đổi: có thể server chỉ
   bỏ qua Range. Điều bất biến là không append full body ở offset cũ. Với 206,
   phân biệt response sai với response là tập con hợp lệ mà UDM không hỗ trợ;
   chính sách stricter của client không được gắn nhãn quy định RFC một cách sai.
6. **Giữ phạm vi dual-stack hiện hữu.** Qwen vòng 2 ghi “hoãn HEv2” ở một chỗ,
   khác kết luận trước. Hiểu là hoãn tự xây scheduler Happy Eyeballs đầy đủ;
   không tắt khả năng thư viện đang có, không hoãn sửa IPv4/IPv6 fallback bị lỗi.
   HTTP/3 hiện có vẫn thuộc v1, cùng fallback HTTPS hợp lệ.
7. **Chưa đổi các quyết định UX của chủ dự án.** EN/VI, dark/light/accent, logo,
   tray/menu là phạm vi yêu cầu. Close-to-tray default và language-switch restart
   chưa chốt. Runtime/installer không tự được ngoại lệ registry. Accent pinned
   taskbar và animation nâng cao không phải điều kiện phát hành.

## Năm nhóm điều kiện phát hành do Codex tổng hợp

| Nhóm | Bằng chứng bắt buộc |
|---|---|
| 1. File và lifecycle | Byte chính xác, không false Completed; checkpoint/recovery; file mất/truncate; task trùng tên; remove không hồi sinh; cancel/shutdown/rename có quy tắc phục hồi; không xóa file không thuộc task |
| 2. HTTP và integrity | 200/206/416 và validator đúng; nội dung đổi giữa request; checksum khớp/lệch/đọc lỗi; phân biệt Completed với Verified; H1/H2/H3, TLS, proxy và dual-stack fallback |
| 3. Hiệu năng và tài nguyên | Baseline Windows 11 với raw CPU/RAM/I/O/handles/threads; idle window/tray, active, checksum, history; completion time và goodput; ngân sách từ đo thực tế, không dùng số giả thuyết làm release target |
| 4. UI và companion | English/Việt đầy đủ, dark/light/accent dễ đọc, DPI/chuỗi dài, thao tác download/context menu; logo và tray icon rõ; tray/menu phục hồi sau Explorer restart; close/exit rõ ràng, không mất điểm truy cập |
| 5. Delivery và review | Windows 11 portable fresh start/upgrade, dữ liệu đúng thư mục; không telemetry/admin/registry/services theo quy ước; artifact khớp source; tác giả và reviewer khác nhau; ghi rõ test chưa chạy và rủi ro còn lại |

Không tuyên bố nhóm nào đã đạt chỉ từ nghiên cứu. Đây là nhóm mục tiêu để chi
tiết hóa thành test/acceptance checklist trong review và implementation.

## Trình tự làm việc tiếp theo

1. Codex review độc lập cf281bc (engine) và 42791f5 (GUI) do Antigravity viết.
2. Ghi finding có vị trí source, mức ảnh hưởng và bằng chứng; tách lời tác giả
   báo cáo với điều reviewer đã xác minh. Chưa xem “57 tests pass” là nghiệm thu.
3. Codex xử lý phần engine/checkpoint/lifecycle khó theo finding. Antigravity
   review code do Codex viết; Antigravity có thể nhận phần UI/i18n/theme/tray
   được phân phạm vi rõ sau khi bàn giao ownership. Chỉ một agent chỉnh source.
4. Dùng Qwen phản biện proposal cụ thể khi cần, chủ dự án chuyển tài liệu.
5. Tiếp tục local-first; không push nếu chưa có yêu cầu trực tiếp.

## Nguồn kiểm tra bổ sung

- RFC 9110 Content-Range §14.4:
  https://www.rfc-editor.org/rfc/rfc9110.html#section-14.4
- RFC 9110 Location §10.2.2:
  https://www.rfc-editor.org/rfc/rfc9110.html#section-10.2.2
- Microsoft counter CPU theo process (cộng thời gian processor):
  https://learn.microsoft.com/en-us/troubleshoot/sql/database-engine/performance/troubleshoot-high-cpu-usage-issues

Trạng thái repo quan sát trong lượt này: 42791f5, main ahead origin/main 2,
working tree sạch. Không sửa application code, không chạy test/benchmark,
không commit, không push trong lượt tiếp nhận nghiên cứu này.
