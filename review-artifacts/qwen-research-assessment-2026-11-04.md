# Codex đánh giá nghiên cứu Qwen — Windows 11 stable

Ngày: 2026-11-04. Đây là đánh giá nghiên cứu và phạm vi sản phẩm, không phải
chấp thuận triển khai toàn bộ đề xuất hoặc chứng nhận các commit đã đúng.

## Quyết định về phạm vi

Tiếp nhận hướng ưu tiên: toàn vẹn file, lifecycle/resume, giới hạn tài nguyên,
đo lường có thể lặp lại, English/Việt, dark/light/accent, tray và nhận diện mới.
Giữ HTTP/3 hiện có và sửa độ tin cậy/fallback; không diễn giải “hoãn H3 đầy đủ”
thành loại bỏ yêu cầu HTTP/3 của sản phẩm. HEv3 đầy đủ, adaptive nâng cao,
dedup/FastCDC và OS khác tiếp tục hoãn.

Các con số RAM/CPU, chunk size và concurrency trong nghiên cứu là giả thuyết.
Không đưa chúng thành acceptance budget hoặc setting mặc định trước baseline.
Close-to-tray mặc định, đổi ngôn ngữ có cần restart, và ngoại lệ registry cho
installer vẫn là đề xuất, chưa được chủ dự án chốt. Giữ quy tắc no-registry
hiện hành trong khi chưa có thay đổi yêu cầu.

## Các kết luận phải sửa trước khi dùng làm đặc tả

1. **Checkpoint có thể gom nhóm mà vẫn an toàn.** Không cần sync sau từng chunk.
   Mốc progress để resume phải được phân biệt với progress hiển thị và progress
   đã write/flush. Một giao thức khả thi cần chụp mốc của từng segment, đợi dữ
   liệu đến mốc đó được flush, sync file thành công, rồi commit đúng snapshot
   đó vào DB với durability phù hợp. Không đọc lại counter mới hơn sau sync để
   đưa vào checkpoint. Khi crash có thể tải lại phần sau checkpoint, không được
   bỏ qua byte chưa được bảo đảm. Phải kiểm tra trường hợp nhiều handle cùng file.
   Đây là hướng thiết kế cần review, chưa phải patch đã kiểm chứng.
2. **ETag không kiểm tra dữ liệu local.** Strong ETag phục vụ nhận diện phiên bản
   representation phía server. Nó không phát hiện .part bị thay nội dung cùng
   kích thước. Muốn phát hiện cần digest local đã lưu tại checkpoint hoặc digest
   tham chiếu đáng tin cho file/chunk. Checksum toàn file có thể phát hiện lỗi ở
   cuối nhưng không chỉ ra vùng hỏng. Không suy diễn “cùng session” là an toàn:
   server vẫn có thể đổi representation giữa hai request trong một process.
3. **If-Range có quy tắc chính xác.** Không gửi weak ETag trong If-Range.
   HTTP-date chỉ được dùng khi không có entity-tag và date đủ điều kiện strong
   validator; không coi mọi Last-Modified là đủ. Phân biệt đây là quy tắc HTTP
   với chính sách sản phẩm về best-effort resume/final checksum.
4. **Hash đọc lại không chứng minh dữ liệu đã durable trên thiết bị.** Có thể
   đọc dữ liệu từ OS cache. Nó kiểm tra nội dung quan sát được qua filesystem
   tại thời điểm hash; không thay thế sync và không tự chứng minh authenticity.
   Chỉ nói “do nhà phát hành cung cấp” khi thật sự biết nguồn tham chiếu.
5. **Concurrency cần có đơn vị.** Bảng per-task/per-origin/global hiện gom H1,
   H2 và H3 mà không rõ connection hay request/stream. Không thể áp cùng một
   ý nghĩa cho cả ba. Kích thước chunk, số request đồng thời và số socket phải
   tách riêng. Bảng BLAKE3 1/2–4/4–8 cũng thiếu đơn vị: hash job, CPU worker hay
   file read stream? CPU song song không mặc nhiên yêu cầu đọc file ngẫu nhiên.
6. **Alt-Svc giữ danh tính origin.** Cụm “SNI/cert khớp host gốc hoặc alternative”
   quá mơ hồ. Với TLS alternative service, SNI là origin host và endpoint phải
   chứng minh authority cho origin; không chấp nhận chỉ vì chứng chỉ khớp host
   alternative. Proxy áp dụng theo request, không tắt H3 chỉ vì một proxy tồn tại
   trong hệ thống nếu request thực tế được bypass; không đi trực tiếp né proxy.
7. **Phép đo cần sửa cách diễn giải.** Process IO counters không chỉ là physical
   disk I/O. Kiểm tra counter khả dụng trên máy; context switch thường theo Thread
   hoặc trace ETW, không mặc định có Process\Context Switches/sec. P95 của 5–10
   lần đo chỉ mang tính mô tả, độ tin cậy thấp; cần raw samples và định nghĩa rõ
   p95 theo thời gian hay giữa các lần chạy. Localhost không thay WAN impairment.
8. **Không cần thay task ID hiện có bằng UUID nếu chưa có lý do.** Quan trọng là
   ownership duy nhất trong phạm vi dữ liệu, temp được tạo atomic và chính sách
   chống xung đột target. Atomic rename không đồng nghĩa toàn bộ file+DB là một
   transaction. Trạng thái intent/reconciliation cần thiết kế migration cụ thể,
   không thêm máy móc mọi state Renaming/Removed/Blocked vào DB enum hiện có.

## Đối chiếu local thực tế

- Working tree sạch tại 42791f5, main ahead origin/main 2 commit; chưa push.
- Antigravity ghi nhận engine cf281bc và GUI 42791f5 đã qua 57 tests và GUI checks.
  Đó là báo cáo của tác giả, chưa thay thế review độc lập của Codex.
- Lockfile: Tokio 1.54.1, reqwest 0.13.5, quinn 0.11.12, h3 0.0.8,
  redb 4.4.0, Slint 1.6.0. Cần dùng các phiên bản này khi đối chiếu khả năng API.
- Kiểm tra có giới hạn: task.rs hiện có BufWriter.flush và mốc tên synced,
  nhưng không có sync_all/sync_data. Chưa có căn cứ gọi mốc này là power-loss
  durable. Không kết luận test process-kill thất bại từ việc thiếu sync.
- redb 4.4.0 WriteTransaction mặc định Immediate; source local transactions.rs
  xác nhận. Không còn cần coi mặc định durability là hoàn toàn chưa biết.
  Tuy vậy durability DB không tự tạo transaction với file tải.
- Chưa chạy lại test hoặc review đầy đủ hai commit trong lượt đánh giá tài liệu.

## Nguồn đối chiếu có giới hạn

- Tokio File: https://docs.rs/tokio/1.54.1/tokio/fs/struct.File.html
  Phân biệt flush và sync. Đối chiếu thêm source package local đúng version.
- redb Durability: https://docs.rs/redb/4.4.0/redb/enum.Durability.html
  và WriteTransaction::set_durability/source local cho mặc định Immediate.
- Microsoft FlushFileBuffers:
  https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-flushfilebuffers
  Sync thường xuyên sau mỗi write có thể kém hiệu quả; không từ đó tự chọn
  unbuffered I/O cho UDM mà chưa đo và đánh giá độ phức tạp.
- RFC 9110, 8.8.2.2 và 13.1.5:
  https://www.rfc-editor.org/rfc/rfc9110.html#section-13.1.5
- RFC 7838, 2.1 và 2.3:
  https://www.rfc-editor.org/rfc/rfc7838.html#section-2.1

## Câu hỏi phản biện vòng 2 để chủ dự án chuyển cho Qwen

Vui lòng sửa các phần trên bằng câu trả lời ngắn, dẫn nguồn đúng mục/phiên bản.
Không cần viết lại toàn bộ nghiên cứu; không code và không mở rộng roadmap.

1. Với N worker ghi chung file qua nhiều handle, hãy mô tả snapshot/checkpoint
   an toàn có batch sync. Chỉ rõ progress nào live, flushed, durable, persisted;
   ai chụp snapshot và vì sao DB không thể đi trước dữ liệu được sync.
2. Phân biệt process kill, OS crash, mất điện và chỉnh sửa file từ process khác.
   Một test kill process chứng minh được gì, và không chứng minh được gì?
3. Sửa bảng .part bị thay cùng kích thước: chứng minh vì sao ETag không phát hiện
   local corruption. Đề xuất hai chính sách có/không có checksum tham chiếu,
   bao gồm cả trường hợp tài nguyên đổi trong cùng process.
4. Viết bảng If-Range với strong/weak ETag, Last-Modified đủ/không đủ điều kiện,
   validator biến mất và response 200/206/416. Trích điều khoản RFC cụ thể.
5. Tách ngân sách connection, in-flight request/stream và buffer cho H1/H2/H3.
   Bỏ số chưa có bằng chứng hoặc nêu phép đo sẽ quyết định chúng.
6. Sửa mô hình BLAKE3 song song: nêu rõ đơn vị concurrency, cách đọc file và
   trường hợp memory buffer hashing khác nhiều file đọc song song; không mặc định
   multi-core hash tạo random disk I/O.
7. Chốt authority/SNI/cert khi Alt-Svc khác port/host và proxy theo request.
   Phân biệt fallback HTTPS hợp lệ với bỏ qua xác minh TLS.
8. Sửa quy trình đo: counter path khả dụng, đơn vị CPU, logical vs physical I/O,
   raw samples, p95 và test RTT/loss/bandwidth có kiểm soát tối thiểu.
9. Với stack/version đã nêu, thay URL docs trang chủ bằng API/source đúng version
   cho tối đa 5 khuyến nghị quan trọng. Nêu rõ mục nào chưa thực sự xác minh.
10. Rút thành tối đa 5 release gates có bằng chứng cụ thể và tối đa 5 mục hoãn.
    Giữ tốc độ và stability là hai core priorities; không bỏ HTTP/3 hiện có,
    không tự chọn close-to-tray default, không tự cho ngoại lệ registry.

## Bước tiếp theo của Codex

Ưu tiên review độc lập hai commit Antigravity trước khi thêm tính năng khác.
Đánh giá buffered recovery, response bounds (đặc biệt truncation bị coi như
response hợp lệ), validator, lifecycle/remove, và GUI callbacks/context menu.
Sau đó mới lập các thay đổi nhỏ để triển khai và gửi tác giả còn lại review.
