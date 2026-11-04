Dưới đây là bản nghiên cứu theo từng nhóm cho UDM — Windows 11 stable đầu tiên. Không code, không đổi repository, không mở rộng roadmap. Ngày kiểm tra nguồn: **2026-11-04**.

## Tóm tắt quyết định ngắn

- **Ưu tiên stable v1:** toàn vẹn dữ liệu và khả năng resume an toàn trước mọi yếu tố thẩm mỹ/tính năng nâng cao.
- **Khuyến nghị cốt lõi:** giữ kiến trúc đơn giản, đo được, có rào chắn crash-safe; hoãn adaptive scheduler, HTTP/3 đầy đủ, song song hash phức tạp, và các tích hợp shell có rủi ro cao.
- **Điều kiện chốt release:** phải có harness đo RAM/CPU/disk/I-O, ma trận benchmark lặp lại được, và các test kill/resume/checksum/lifecycle đạt tiêu chí đã định nghĩa.

---

# Trả lời theo nhóm

## 1. Định nghĩa stable và hệ thống đo

### Kết luận ngắn và phương án khuyến nghị cho v1

**Stable Windows 11 v1** nên được định nghĩa bằng bộ điều kiện tối thiểu:

1. **Không mất/hỏng dữ liệu im lặng**
   - File hoàn tất khớp nguồn hoặc khớp checksum đã công bố.
   - Resume không bỏ sót byte, không ghi đè sai offset, không ghép lẫn phiên bản tài nguyên.
2. **Không crash/hang ở luồng chính và luồng tải**
   - Panic/unhandled error trong worker phải được bắt và chuyển sang trạng thái lỗi rõ ràng.
   - UI không freeze kéo dài khi disk/network lỗi.
3. **Trạng thái nhất quán**
   - DB, file `.part`, file cuối, UI và tray phải đồng bộ.
   - Task đã remove không tái xuất hiện; task completed phải có file hợp lệ.
4. **Tuân thủ ràng buộc bảo mật/riêng tư**
   - Không telemetry, không admin, không services, không ghi registry ở runtime.
   - TLS verification mặc định bật.
5. **Dùng được ở cấu hình mặc định**
   - English/tiếng Việt, dark/light, tray, bảng download cơ bản hoạt động ở DPI phổ biến.

**Lỗi thẩm mỹ** chỉ là blocker nếu nó che giấu trạng thái quan trọng, gây hiểu nhầm về toàn vẹn/hoàn tất, hoặc làm UI không thao tác được ở DPI mặc định. Ngược lại, lỗi nhỏ về spacing/animation nên hoãn sau stable.

### Đo RAM/CPU thế nào để tránh nhầm working set, private bytes và cache OS

Dùng tổ hợp counter sau, theo process instance của UDM:

| Mục đích | Counter / nguồn | Ý nghĩa | Tránh nhầm |
|---|---|---|---|
| RAM private committed | `Process\Private Bytes` | Bộ nhớ private đã commit, tính cả paging file | Không phải resident |
| RAM resident private | `Process\Working Set - Private` | Trang resident không chia sẻ | Không dùng `Working Set` thô vì gồm shared |
| System cache | `Memory\Cache Bytes` | File cache của OS | Không tính là RAM process UDM |
| Handle | `Process\Handle Count` | Phát hiện leak handle/file/socket | Cần baseline |
| Thread | `Process\Thread Count` | Phát hiện thread leak | Nên ổn định khi idle |
| Disk I/O logic | `Process\IO Data Bytes/sec`, `IO Read/Write Operations/sec` | I/O do process phát ra | Có thể gồm cached I/O |
| CPU | `Process\% Processor Time` + `Processor(_Total)\% Processor Time` | CPU theo process và hệ thống | Phải ghi rõ số core |
| Wakeup/context | ETW thread activity hoặc `Process\Context Switches/sec` | Hoạt động scheduling | Counter chỉ là proxy, ETW chính xác hơn |

**Khuyến nghị đo:**
- Dùng **Windows Performance Recorder (WPR)** + **WPA** cho trace sâu.
- Dùng **PowerShell `Get-Counter`** cho smoke test lặp lại nhanh.
- Dùng **Sysinternals Process Explorer/VMMap** chỉ để đối chiếu, không làm nguồn số liệu chính trong CI/local matrix.

Cần ghi nhận thêm:
- Mức tăng RAM theo số task: đo delta `Private Bytes` và `Working Set - Private` sau khi thêm 1, 10, 100, 1000 task.
- Disk I/O theo phase: write `.part`, flush/sync, final read hash, rename.
- Wakeup khi idle tray: nếu có timer/animation, phải thấy bằng chứng giảm.

### Ma trận benchmark tối thiểu

| Kịch bản | Biến số cần cố định | Metric chính | Ghi chú |
|---|---|---|---|
| Idle cửa sổ mở, 0 task | cùng OS build, power plan, resolution | CPU median/p95, Private Bytes, thread/handle | Kiểm tra polling/render |
| Idle ở tray, 0 task | hide window, không animation | CPU, wakeup, RAM | Quan trọng cho companion |
| Tải 1 file nhỏ | local HTTP server, 10–100 MB | completion time, goodput, RAM delta | Cold/warm cache |
| Tải 1 file lớn | 1 GB+, SSD/HDD | throughput, tail latency, I/O | Không dùng máy khác để cam kết |
| Tải nhiều file | 5–20 file, mixed size | total wall time, per-origin concurrency | Kiểm tra queue/fairness |
| Resume sau kill | kill ở 25/50/75% | data loss = 0, resume correctness | Fault injection bắt buộc |
| Checksum | SHA-256/BLAKE3, file hỏng/khớp | verify time, CPU/IO, false pass = 0 | Không gộp digest segment tùy tiện |
| Lịch sử nhiều task | 1k/10k rows | UI CPU, RAM, scroll/respond | Kiểm tra model rebuild |

**Cold/warm cache:**
- Cold disk: reboot hoặc drop system cache trong môi trường test có đặc quyền; product runtime không cần admin.
- Warm disk: đọc file trước hoặc để cache OS nóng.
- Network: dùng local server để loại biến số WAN; nếu test WAN, phải ghi rõ ISP/RTT/server.

**Số lần chạy và trình bày:**
- Smoke: 5 lần.
- Release gate: 10 lần nếu đủ thời gian.
- Trình bày: median, p95, min, max, hệ số biến thiên hoặc % chênh median–p95.
- Không so sánh cross-machine để rút kết luận hiệu năng UDM.

### So sánh throughput và tổng thời gian hoàn tất công bằng

Khi client dùng số connection/stream khác nhau:
- Báo cáo **wall-clock completion** cho cùng workload.
- Báo cáo **goodput** = payload bytes / wall time.
- Báo cáo **request/stream efficiency** = bytes / số request, bytes / connection-time.
- Báo cáo lỗi/retry/429/timeout.
- Không tuyên bố “nhanh hơn” nếu không cùng server, cùng file set, cùng concurrency budget.

**Thêm RAM/CPU là đánh đổi hợp lý khi:**
- Giảm rõ lỗi/tail latency hoặc tăng integrity trong ngân sách đã đo.
- Không làm idle tray regressed nghiêm trọng.
- Có bằng chứng trên workload cụ thể, ví dụ nhiều file nhỏ hoặc server chậm.

### Ngân sách tài nguyên giả thuyết cần đo

Đây là **giả thuyết ban đầu**, không phải quyết định:

| Trạng thái | Chỉ số khởi điểm để đo |
|---|---|
| Idle tray | `Private Bytes` ~60–120 MB; CPU median ≤1% một core; thread/handle ổn định |
| Active 1 task | thêm ≤10–50 MB private; CPU ≤1 core; không stall UI |
| Mỗi task bổ sung | thêm ~1–5 MB metadata/buffer, tùy segment size |
| Final hash | tăng I/O đọc lại; chấp nhận nếu không vượt quá ngân sách completion đã định |

### Phân loại

- **Cần trước stable:** tiêu chí stable, counter set, benchmark harness, ma trận tối thiểu, fault-injection cơ bản.
- **Tùy chọn nếu đủ bằng chứng:** ETW trace sâu, p99, profile per-file I/O.
- **Hoãn sau stable:** tối hóa cross-platform, benchmark WAN phức tạp, auto-tuning resource.

### Nguồn primary cho nhóm 1

- M1: Microsoft Learn — *Performance Counter Names and Explainers* — `https://learn.microsoft.com/en-us/windows/win32/perfctrs/performance-counter-names-and-explainers` — checked 2026-11-04 — Windows 11 docs.
- M2: Microsoft Learn — *Windows Performance Recorder* — `https://learn.microsoft.com/en-us/windows-hardware/test/wpt/windows-performance-recorder` — checked 2026-11-04.
- C7: Slint docs — `https://slint.dev/docs` hoặc `https://docs.rs/slint` — checked 2026-11-04 — version docs hiện hành.

---

## 2. Toàn vẹn file, resume và vòng đời task

### Kết luận ngắn và phương án khuyến nghị cho v1

Khuyến nghị core cho stable:

1. **Thứ tự durable an toàn:**
   - Nhận bytes → ghi vào `.part` tại offset đúng → `BufWriter::flush()` → `File::sync_all()` → commit metadata chunk hoàn tất vào redb.
   - Không commit “chunk done” trước khi file data đã được flush/sync ở mức OS.
2. **Hoàn tất file:**
   - Tất cả chunk committed → flush/sync → kiểm tra checksum nếu có → ghi trạng thái `Renaming` durable → rename/move sang target → ghi `Completed`.
   - Nếu checksum fail: không hoàn tất, giữ file hoặc cách ly theo chính sách, báo lỗi rõ.
3. **Resume cross-process chỉ an toàn khi có validator đáng tin hoặc checksum cuối.**
   - Mặc định v1: chặn automatic resume sau restart nếu không có strong ETag/Last-Modified đáng tin và/hoặc checksum; cho phép “continue anyway” chỉ khi người dùng hiểu rủi ro.
4. **Temp ownership theo task ID và same-volume staging.**
   - Temp nên nằm cùng volume với target để rename ít rủi ro hơn: `<target>.udm-<task-id>.part`.
   - Mở `.part` với share mode hạn chế ghi bởi tiến trình khác.

### Phân biệt write, flush BufWriter, flush file và sync xuống thiết bị

Theo tài liệu Rust/Windows:

- `BufWriter::flush()`: đẩy buffer người dùng xuống OS handle.
- `File::sync_all()`: trên Windows tương đương `FlushFileBuffers`, đẩy modified buffers của file xuống volume.
- `FlushFileBuffers` **không bảo đảm** dữ liệu/metadata đã nằm trên physical media nếu thiết bị có write cache và mất điện, trừ khi phần cứng/firmware/FS cung cấp bảo vệ phù hợp.
- redb commit: cần kiểm chứng cấu hình durability; nếu mặc định không fsync/atomic đủ mạnh, phải bật durability phù hợp hoặc thêm barrier.

**Giới hạn phải công bố thay vì hứa tuyệt đối:**
- Không chống được mất điện ở mức device cache không có power-loss protection.
- Không chống được lỗi FS/driver/storage hỏng.
- Không chống được tiến trình ngoài (AV, backup, indexer) can thiệp file sau khi UDM đã đóng handle.
- Không bảo đảm directory metadata durability tuyệt đối trên Windows sau rename; cần reconciliation lúc startup.

### Xử lý `.part` bất thường

| Trường hợp | Hành vi khuyến nghị |
|---|---|
| `.part` mất | Đánh dấu các chunk không còn hiệu lực; tạo temp mới hoặc fail nếu không thể ghi |
| `.part` bị truncate | Invalidate mọi chunk vượt EOF; nếu contiguous committed length > EOF, reset phần đó |
| `.part` bị thay nội dung cùng kích thước | Không thể phát hiện nếu không có hash/validator; bắt buộc final checksum hoặc strong validator; nếu không, cảnh báo “không bảo đảm” |
| Bị AV/ứng dụng khác khóa | Retry backoff, trạng thái `Blocked`; không xóa file; nếu persist, fail task với thông báo rõ |
| Disk full | Fail an toàn, giữ trạng thái có thể resume khi có dung lượng; không mark completed |
| Write error giữa chừng | Invalidate chunk đang ghi, retry hoặc fail; không commit DB cho chunk lỗi |

### Quy tắc HTTP validator cho resume

Cần phân biệt rõ:

- **200 OK:** server trả toàn bộ representation. Không được append vào partial cũ. Phải restart hoặc thay thế toàn bộ theo chính sách.
- **206 Partial Content:** chỉ chấp nhận nếu `Content-Range` khớp đơn vị `bytes`, khoảng request, total length kỳ vọng.
- **416 Range Not Satisfiable:**
  - Nếu start == total và mọi chunk đã committed, có thể finalize.
  - Ngược lại, lỗi resume; không đoán.
- **ETag mạnh:** ưu tiên số 1 cho `If-Range`.
- **Last-Modified:** chấp nhận được nhưng kém chính xác hơn; nên kết hợp checksum cuối.
- **ETag yếu (`W/`):** không đủ tin cậy để bảo đảm byte-identical; UDM nên coi như không có validator mạnh cho resume chéo phiên.
- **Không validator:** không tự động resume sau restart theo mặc định an toàn.

**Nếu không có validator đáng tin, mức bảo đảm nên cho phép:**
- Continue trong cùng process/session nếu chưa mất trạng thái bộ nhớ.
- Sau restart: chỉ best-effort với cảnh báo, hoặc block. Khuyến nghị v1: **block automatic cross-restart resume** trừ khi có checksum/validator.

### Ownership và tên file tạm

- Mỗi task có UUID.
- DB ràng buộc unique active destination path.
- Temp name chứa task ID để hai task trùng tên không ghi chung file.
- Ưu tiên temp cùng thư mục/volume với target.
- Nếu không thể cùng volume, dùng staging + copy/verify + rollback; chấp nhận chậm hơn nhưng an toàn.
- Lock file optional; cơ chế chính là DB unique + exclusive open trên `.part`.

### Thứ tự lifecycle

#### Complete/rename
1. All chunks committed.
2. Flush BufWriter + `sync_all`.
3. Verify checksum nếu có.
4. Commit DB state `Renaming` với target path.
5. Rename/move sang target.
6. Commit DB state `Completed`.
7. Nếu crash ở bước 4–5, startup reconciliation kiểm tra target/temp và hoàn tất hoặc rollback.

#### Overwrite/đổi thư mục
- Overwrite chỉ khi user xác nhận hoặc policy rõ ràng.
- Đổi thư mục đích phải cập nhật DB intent trước khi move file đang tồn tại.

#### Cancel/remove
1. Commit DB state `Removing`.
2. Stop workers, flush/close handles.
3. Delete temp/target nếu thuộc quyền task.
4. Commit DB state `Removed`.
5. Startup reconciliation dọn orphan theo state `Removing`.

#### Shutdown
- Signal pause toàn bộ.
- Chờ timeout ngắn.
- Flush/sync file và DB.
- Đóng handle.
- Nếu đang checksum, mark `VerifyInterrupted`, không mark completed.

### Ca kiểm chứng bắt buộc

| Ca | Kỳ vọng |
|---|---|
| Kill trước flush | chunk không được commit; resume re-download đúng range |
| Kill sau flush, trước DB commit | file có thể có data thừa nhưng DB không nhận; resume ghi đè an toàn |
| Kill sau DB commit | resume bỏ qua chunk đã commit |
| Mất điện mô phỏng | không completed file thiếu byte |
| `.part` mất/truncate/replace | phát hiện hoặc fail-safe; không im lặng hoàn tất |
| Pause/resume nhanh | không duplicate request gây hỏng offset |
| Hết dung lượng | lỗi rõ, không corrupt state |
| Shutdown khi checksum | không mark verified/completed |

### Phân loại

- **Cần trước stable:** durable write protocol, validator policy, temp ownership, lifecycle reconciliation, fault-injection tests.
- **Tùy chọn nếu đủ bằng chứng:** batch sync để tăng tốc, resumable hasher state.
- **Hoãn sau stable:** dedup/FastCDC, cross-volume atomicity nâng cao, signature chain.

### Nguồn primary cho nhóm 2

- M3: Microsoft Learn — *FlushFileBuffers* — `https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-flushfilebuffers` — checked 2026-11-04.
- M4: Microsoft Learn — *File Sharing Modes and the Share Access Parameter* — `https://learn.microsoft.com/en-us/windows/win32/fileio/file-sharing-modes-and-the-share-access-parameter` — checked 2026-11-04.
- M5: Microsoft Learn — *MoveFileExW* — `https://learn.microsoft.com/en-us/windows/win32/api/winbase/nf-winbase-movefileexw` — checked 2026-11-04.
- C1: Rust std — `File::sync_all` — `https://doc.rust-lang.org/std/fs/struct.File.html` — checked 2026-11-04.
- C2: Rust std — `BufWriter` — `https://doc.rust-lang.org/std/io/struct.BufWriter.html` — checked 2026-11-04.
- C3: redb docs — `https://docs.rs/redb` — checked 2026-11-04; cần xác nhận durability config theo version đang dùng.
- R1: RFC 9110 — HTTP Semantics, Range/Conditional requests — `https://www.rfc-editor.org/rfc/rfc9110` — checked 2026-11-04.

---

## 3. Điều phối tải và giao thức — chỉ phạm vi thiết yếu cho stable

### Kết luận ngắn và phương án khuyến nghị cho v1

- Giữ **scheduler đơn giản, cố định hoặc bán cố định** cho v1.
- Thêm **adaptive concurrency** chỉ khi có bằng chứng đo được rằng static gây tail latency/stall nghiêm trọng.
- Phạm vi stable thiết yếu:
  - giới hạn per-task/per-origin/global,
  - timeout và retry an toàn,
  - fallback H3 → H2/H1 khi UDP/proxy/handshake lỗi,
  - Alt-Svc cùng host/port hoặc cùng host khác port,
  - không giả định Happy Eyeballs/HTTP/3 đầy đủ đã có sẵn trong stack.

### Phân biệt khái niệm trong thiết kế

| Khái niệm | Định nghĩa khuyến nghị |
|---|---|
| Chunk/segment | vùng byte logic của file, đơn vị tiến độ và retry |
| Byte range request | giá trị `Range` gửi lên server |
| Worker | async task kéo một hoặc nhiều range |
| Stream | HTTP response body trên H1/H2 hoặc QUIC stream trên H3 |
| Connection | TCP/TLS hoặc QUIC connection; H2/H3 có thể multiplex nhiều stream |

### Hàng đợi nhiều vùng byte nhỏ vs segment lớn cố định

| Yếu tố | Nhiều range nhỏ | Segment lớn cố định |
|---|---|---|
| Tail stall | tốt hơn, retry mịn | xấu hơn, một segment chậm chặn phần lớn |
| Overhead request | cao hơn | thấp hơn |
| Server throttle | dễ bị 429/limit hơn | ít request hơn |
| HDD | xấu hơn nếu random write nhiều | tốt hơn nếu tuần tự |
| SSD/NVMe | chấp nhận được | tốt |
| H1 | chịu ảnh hưởng connection limit | ít connection hơn |
| H2 | nhiều stream, flow control/server limit | ít stream hơn |
| H3 | nhiều QUIC stream, MAX_STREAMS/loss | ít stream hơn |

**Khuyến nghị v1:** segment cỡ vừa, ví dụ 1–8 MiB làm điểm khởi đầu đo; không cố định tuyệt đối. Cần đo trên HDD/SSD/NVMe và local/remote server.

### Có nên giữ cơ chế hiện có hay thêm điều phối thích ứng?

- **Giữ cơ chế đơn giản cho stable** nếu nó đạt: không stall kéo dài, không over-request, không sai range.
- Nếu thêm adaptive, chỉ dùng tín hiệu tối thiểu:
  - throughput per worker,
  - error/timeout rate,
  - 429/Retry-After,
  - stream/connection availability,
  - bytes remaining ở tail.
- Hysteresis bắt buộc:
  - thay đổi sau N mẫu hoặc T giây,
  - bước ±1,
  - cooldown,
  - min/max rõ ràng,
  - không giảm xuống 0,
  - không tăng vượt per-origin/global cap.

### Bộ giới hạn tối thiểu

Khuyến nghị điểm bắt đầu để đo, không phải mặc định cứng:

| Phạm vi | H1/H2 khởi điểm | H3 khởi điểm | Ghi chú |
|---|---:|---:|---|
| Per task | 2–4 | 1–2 | phụ thuộc segment size |
| Per origin | 4–8 | 2–4 | tôn trọng server limit |
| Global engine | 16–32 | 8–16 | phải đo CPU/RAM/fd/handle |

Không dùng “số nhân CPU × hệ số” làm mặc định. Không mở 32–64 connection chỉ vì có thể.

### Happy Eyeballs và H1/H2/H3

- **Không giả định reqwest/quinn đã có Happy Eyeballs đầy đủ.** Cần kiểm tra source/docs version đang dùng.
- Nếu thiếu, UDM cần ở connect layer:
  - resolve A/AAAA,
  - ưu tiên family theo policy,
  - delay hợp lý cho family còn lại, theo RFC 8305 thường là ~250 ms làm điểm khởi đầu,
  - timeout kết nối rõ ràng,
  - fallback khi IPv6/IPv4 lỗi.
- Với H3:
  - UDP 443 có thể bị chặn,
  - handshake timeout phải ngắn và có fallback,
  - proxy HTTP/1/2 có thể không áp dụng cho QUIC; v1 nên tắt H3 sau proxy trừ khi có bằng chứng hỗ trợ,
  - không giữ cố gắng H3 vô hạn.

### Hạng mục sửa độ tin cậy hiện hữu vs hoãn HEv3 đầy đủ

**Cần trước stable:**
- connect timeout,
- first-byte timeout,
- inter-byte/stall timeout,
- retry có backoff,
- fallback H3 → H2/H1 khi UDP blocked/handshake fail,
- Alt-Svc cache cơ bản cùng origin.

**Hoãn sau stable:**
- Full Happy Eyeballs version nâng cao,
- multi-path/quic-aware scheduling,
- HEv3 đầy đủ với proxy, cross-host Alt-Svc, DNS HTTPS RR phức tạp.

### Alt-Svc với cổng/host khác origin

Chính sách an toàn cho v1:
- Chỉ xử lý Alt-Svc **cùng host**, khác port nếu cần.
- Cache theo origin, tôn trọng `ma`.
- Khi dùng alternative service:
  - giữ đúng URL/:authority gốc trong request,
  - SNI và certificate verification phải khớp host gốc hoặc host alternative theo quy tắc TLS/RFC,
  - không hạ mức xác minh chứng chỉ.
- Nếu Alt-Svc trỏ sang host khác: **hoãn hoặc ignore** trong v1 để tránh lỗi authority/SNI/cert.

### Test tối thiểu

| Test | Kỳ vọng |
|---|---|
| Server gửi Alt-Svc h3 same host/port | client cache và thử H3 |
| UDP blocked | fallback H2/H1 trong timeout |
| Cert invalid trên alternative | fail secure, không fallback insecure |
| Alt-Svc expired | không dùng |
| Cross-host Alt-Svc | ignore trong v1 |
| Proxy system bật | H3 tắt hoặc chỉ dùng nếu verified |
| Dual-stack IPv4/IPv6 | connect fallback đúng, không hang lâu |

### Phân loại

- **Cần trước stable:** limits cơ bản, timeouts, fallback H3, Alt-Svc same-origin, dual-stack connect tối thiểu.
- **Tùy chọn nếu đủ bằng chứng:** adaptive concurrency đơn giản.
- **Hoãn sau stable:** full HEv3, cross-host Alt-Svc, H3 proxy, advanced multipath.

### Nguồn primary cho nhóm 3

- R1: RFC 9110 — `https://www.rfc-editor.org/rfc/rfc9110` — checked 2026-11-04.
- R2: RFC 9114 — HTTP/3 — `https://www.rfc-editor.org/rfc/rfc9114` — checked 2026-11-04.
- R3: RFC 7838 — ALT-SVC — `https://www.rfc-editor.org/rfc/rfc7838` — checked 2026-11-04.
- R4: RFC 8305 — Happy Eyeballs Version 2 — `https://www.rfc-editor.org/rfc/rfc8305` — checked 2026-11-04.
- C4: reqwest docs — `https://docs.rs/reqwest` — checked 2026-11-04.
- C5: quinn docs — `https://docs.rs/quinn` — checked 2026-11-04.
- C6: h3 docs — `https://docs.rs/h3` — checked 2026-11-04.

---

## 4. Hash và thông tin xác minh cho người dùng

### Kết luận ngắn và phương án khuyến nghị cho v1

Chính sách khuyến nghị:

| Nhà phát hành cung cấp | Xử lý v1 |
|---|---|
| SHA-256 / SHA-512 / BLAKE3 | xác minh cuối file, báo “đã xác minh toàn vẹn” theo algorithm |
| MD5 / SHA-1 | chỉ legacy; cảnh báo yếu, không coi là bảo mật |
| Không checksum | báo “chưa xác minh”; không tạo cảm giác an toàn |
| Chữ ký số/detached signature | phân biệt rõ với checksum; verification đầy đủ nên hoãn nếu chưa có library/UX an toàn |

**Quan trọng:** khớp checksum chỉ chứng minh file khớp giá trị được cung cấp. Nó **không** chứng minh giá trị đó là authentic trừ khi có chain tin cậy/chữ ký.

### Hash toàn file sau khi ghi vs hash khi tải

- **Hash sau khi ghi/đọc lại final file:** bảo đảm nội dung trên đĩa tại thời điểm verify khớp input hash. Đây là mặc định an toàn cho multi-segment.
- **Hash khi tải:** chỉ bảo đảm nếu bytes được feed vào hasher theo đúng thứ tự canonical. Với parallel range, cần reorder buffer hoặc persist hasher state; phức tạp và dễ sai.
- **Không ghép digest segment thành digest chuẩn toàn file** trừ khi dùng API được thư viện hỗ trợ đúng cho algorithm đó và điều kiện đầu vào phù hợp.

### Trường hợp bắt buộc đọc lại file

Nên đọc lại final file khi:
- có nhiều segment song song,
- không giữ hasher state liên tục,
- file đã bị truncate/replace nghi ngờ,
- cần verify nội dung cuối cùng trước khi báo completed,
- checksum là yêu cầu release gate.

### BLAKE3 song song

- BLAKE3 có thể song song hóa tốt trên workload CPU-bound và storage có I/O ngẫu nhiên ổn định (SSD/NVMe).
- Trên HDD, song song hash có thể tăng seek và cạnh tranh I/O, làm chậm tổng thể.
- Trong Rust, chỉ dùng API được hỗ trợ của `blake3` crate cho incremental/parallel; không tự combine chunk digest theo cách tùy tiện.
- Giới hạn concurrency nên绑 theo CPU và I/O queue, khởi điểm đo: 1 trên HDD, 2–4 trên SSD, 4–8 trên NVMe; đây là giả thuyết.

### Nhập checksum để không đoán nhầm SHA-256 và BLAKE3

Cả SHA-256 và BLAKE3 đều có thể biểu diễn 64 hex chars. Quy tắc:
- Bắt buộc nhãn algorithm khi nhập thủ công: `SHA-256`, `BLAKE3`, `SHA-512`, v.v.
- Nếu parse từ manifest/text, chấp nhận prefix rõ: `sha256-...`, `blake3-...`, `sha512-...`.
- Chuỗi 64 hex trần: **không tự đoán**; UI phải yêu cầu chọn algorithm.
- SHA-512 128 hex, MD5 32 hex, SHA-1 40 hex có thể gợi ý nhưng vẫn nên xác nhận.

### Trạng thái và thông báo cho người dùng

Khuyến nghị trạng thái:

| Trạng thái | Microcopy |
|---|---|
| Not verified | “Chưa kiểm tra toàn vẹn” |
| Verifying | “Đang kiểm tra SHA-256…” |
| Verified integrity | “Khớp checksum SHA-256 do nhà phát hành cung cấp” |
| Failed | “Không khớp checksum. File có thể hỏng.” |
| Weak algorithm | “MD5/SHA-1 là thuật toán yếu, chỉ dùng tương thích legacy.” |
| Read error | “Không thể đọc file để kiểm tra.” |
| Locked | “File đang bị ứng dụng khác khóa.” |

Cần giải thích ngắn: “Checksum bảo vệ khỏi hỏng dữ liệu ngẫu nhiên; không tự động chứng minh nguồn gốc an toàn.”

### Phân loại

- **Cần trước stable:** policy checksum cuối, phân biệt algorithm, UI states, không ghép digest tùy tiện.
- **Tùy chọn nếu đủ bằng chứng:** incremental hash cho single-stream, BLAKE3 parallel có kiểm soát.
- **Hoãn sau stable:** signature verification đầy đủ, trust store, certificate pinning.

### Nguồn primary cho nhóm 4

- N1: NIST FIPS 180-4 — Secure Hash Standard — `https://csrc.nist.gov/pubs/fips/180-4/final` — checked 2026-11-04.
- N2: BLAKE3 spec/reference — `https://github.com/BLAKE3-team/BLAKE3` — checked 2026-11-04.
- C8: blake3 crate docs — `https://docs.rs/blake3` — checked 2026-11-04.
- C9: sha2 crate docs — `https://docs.rs/sha2` — checked 2026-11-04.
- R1: RFC 9110 cho validator/representation, liên quan phân biệt integrity/authenticity ở tầng HTTP — checked 2026-11-04.

---

## 5. UI nhẹ, English/tiếng Việt, dark/light và accent

### Kết luận ngắn và phương án khuyến nghị cho v1

- Giảm polling và model rebuild là ưu tiên stable vì Slint software renderer có thể tốn CPU khi idle.
- Cập nhật progress nên **event-driven + coalesced**:
  - active: ~5–10 Hz tối đa,
  - idle/tray: ~0.2–1 Hz hoặc chỉ khi state change.
- Không rebuild toàn bộ table/model cho mỗi chunk; chỉ update property row liên quan.
- Localization EN/VI đầy đủ là blocker. Runtime language switch là nice-to-have, không bắt buộc nếu restart chấp nhận được.

### Cách giảm polling, model rebuild, layout, redraw, animation

| Vấn đề | Biện pháp khuyến nghị |
|---|---|
| Timer quá dày | dùng timer chung, coalesce update |
| Progress update mỗi byte | gộp theo interval hoặc state change |
| Model rebuild khi add/remove | chỉ rebuild khi structural change |
| Layout phức tạp | row height cố định, tránh nested layout động |
| Animation khi minimized/tray | tắt animation, ngừng render window |
| Nhiều task history | virtualize/paginate; không render 10k row cùng lúc |

### Cách đo chứng minh giảm CPU mà không làm progress trễ

- So sánh `Process\% Processor Time` và wakeup/context switches giữa:
  - update 60 Hz,
  - update 10 Hz,
  - update event-driven.
- Đo latency từ network event đến UI property change; mục tiêu khởi điểm: ≤1 s cho progress bình thường, tức thì cho state error/completed.
- Nếu giảm CPU làm progress stale >2 s hoặc missing state transition, thay đổi không đạt.

### Kiến trúc localization

Khuyến nghị:
- Một catalog key-value trung tâm cho EN/VI.
- Nếu Slint hiện tại có i18n phù hợp, dùng; nếu không, lớp mỏng tự chủ để tránh dependency nặng.
- Bao phủ: UI labels, errors, tooltips, tray menu, notifications, number/date formatting.
- Định dạng số: chọn quy ước locale nhất quán; tiếng Việt có thể dùng dấu phẩy thập phân, nhưng phải test kỹ với tốc tải/size.
- Chuỗi dài: dùng ellipsis + tooltip, không cắt mất nghĩa.
- Dấu tiếng Việt: test font Windows mặc định, scaling, tray menu, context menu.

**Chuyển ngôn ngữ lúc chạy:** không cần cho v1 nếu restart đơn giản. Nếu làm runtime switch, phải đảm bảo tray/menu/notification cũng cập nhật.

### Design token cho dark/light/accent

Tổ chức theo semantic token, không hardcode màu:

- `bg`, `surface`, `surface-alt`
- `text-primary`, `text-secondary`, `text-disabled`
- `border`, `focus-ring`
- `accent`, `accent-hover`, `accent-text`
- `success`, `warning`, `danger`
- `selection`, `hover`, `pressed`

Quy tắc:
- Accent chỉ ảnh hưởng highlight/selection/progress, không được ghi đè语义 warning/danger.
- Thông tin quan trọng không chỉ phân biệt bằng màu; thêm icon/text.
- Contrast text phải đủ đọc ở dark/light và accent tùy chọn.

### Bảng download tối thiểu

Cột đề xuất:
- Filename
- Status
- Progress
- Speed
- Size
- ETA optional

Tương tác:
- chọn nhiều dòng bằng Ctrl/Shift,
- bàn phím: arrows, Enter, Delete, context menu key,
- context menu tối thiểu: Pause/Resume, Cancel, Remove, Open folder, Copy URL, Verify.

Tiêu chí kiểm chứng:
- DPI 100/125/150/200%.
- Cửa sổ nhỏ, ví dụ 800×500 hoặc hẹp hơn.
- Tên file dài, error message dài.
- Tray menu và context menu không tràn/cắt nghĩa.
- Vietnamese diacritics không vỡ ô.

### Phân loại

- **Cần trước stable:** EN/VI đầy đủ, semantic theme tokens, table cơ bản, giảm polling idle, DPI test.
- **Tùy chọn nếu đủ bằng chứng:** runtime language switch, animation tinh tế.
- **Hoãn sau stable:** accessibility audit sâu, custom font pipeline, theme marketplace.

### Nguồn primary cho nhóm 5

- C7: Slint docs — `https://slint.dev/docs` / `https://docs.rs/slint` — checked 2026-11-04.
- M9: Microsoft Learn — DPI awareness / scaling contexts — `https://learn.microsoft.com/en-us/windows/win32/hidpi/dpi-awareness-context` — checked 2026-11-04.
- M1: Performance counters để đo CPU/idle regression — checked 2026-11-04.

---

## 6. Tray, icon và bản sắc companion

### Kết luận ngắn và phương án khuyến nghị cho v1

- Tray là bắt buộc cho companion “không làm phiền”.
- Khuyến nghị thử phương án dependency thấp trước; nếu event-loop bridge phức tạp, cân nhắc native wrapper tối giản.
- Close nên hide-to-tray mặc định; Exit phải graceful shutdown.
- Icon accent động chỉ nên áp dụng cho tray/window; pinned taskbar/Alt+Tab có thể không cập nhật ngay và không nên hứa.

### So sánh tối đa hai phương án tray trên Rust + Slint + Windows 11

| Phương án | Mô tả | Ưu | Nhược | Khuyến nghị |
|---|---|---|---|---|
| A. Crate tray hiện có, ví dụ `tray-icon` + menu crate | dùng wrapper Shell_NotifyIcon | nhanh, có maintenance, xử lý nhiều chi tiết shell | thêm dependency, cần bridge event loop, phải kiểm tra không admin/registry | Prototype đầu tiên |
| B. Native `windows-sys` + hidden window + `Shell_NotifyIconW` | tự làm tray/menu | ít dependency, kiểm soát event loop | nhiều code, dễ lỗi message loop/Explorer restart | Fallback nếu A xung đột Slint/Tokio |

Cần xác minh:
- không ghi registry,
- không admin,
- không kéo services,
- không làm lệch Slint event loop,
- xử lý Explorer restart.

### Close, minimize, hide-to-tray và Exit

Khuyến nghị mặc định:
- **Close button:** hide to tray, tiếp tục download.
- **Minimize:** có thể hide to tray nếu user bật; nếu không, minimize thường.
- **Hide-to-tray:** window ẩn, downloads chạy, tooltip/menu vẫn truy cập được.
- **Exit:** pause/flush/sync, commit DB, close handles, terminate.

Không nên có dialog nagging khi close nếu policy là companion im lặng. Có thể setting, nhưng mặc định nên ít phiền.

### Explorer restart

- Đăng ký listener message `TaskbarCreated` qua `RegisterWindowMessageW`.
- Khi nhận, re-add tray icon và menu.
- Không để app chạy mà mất điểm truy cập.
- Nếu crate A đã xử lý, vẫn cần test kill Explorer.

### Tooltip và thông báo

- Tooltip cập nhật tối đa ~1 Hz hoặc khi state change.
- Nội dung ngắn: `Đang tải 45% • 2 file`, `Đã tạm dừng`, `Lỗi: thiếu dung lượng`.
- Không spam toast cho mỗi retry nhẹ.
- Notification chỉ cho lỗi cần hành động hoặc hoàn tất nếu user cho phép.

### Icon đổi theo accent

Thực tế Windows:
- Tray icon có thể cập nhật runtime bằng `Shell_NotifyIconW` modify.
- Window icon/Alt+Tab có thể cập nhật nếu set window icon.
- Taskbar/pinned icon phụ thuộc shortcut và icon cache; có thể không cập nhật ngay.
- AppUserModelID nên ổn định, đặt sớm, ví dụ namespace rõ ràng; không đổi tùy tiện vì ảnh hưởng grouping/pin.

Ảnh hưởng:
- Thay AppUserModelID có thể làm mất quan hệ shortcut/pin.
- Sửa shortcut người dùng để cập nhật icon có thể vi phạm nguyên tắc không đụng user space.
- Refresh icon cache thường cần tác động shell/registry; không phù hợp ràng buộc v1.

Fallback:
- Dùng logo tĩnh trung tính cho taskbar/pinned.
- Accent động chỉ cho tray/window nếu an toàn.
- Tài liệu hóa: “icon đã pin có thể giữ màu cũ cho tới khi Windows cập nhật cache hoặc user re-pin”.

### Brief logo nguyên bản

Yêu cầu tinh thần: nhanh, tinh nghịch, bền bỉ, đáng tin, không làm phiền. Không mô phỏng nhân vật có bản quyền; chỉ lấy cảm giác companion.

Định hướng silhouette:
- Dáng thỏ/hare tối giản, tai tạo thành mũi tên xuống hoặc vòng progress.
- Hình khối đặc, đọc được ở 16 px.
- Không chi tiết mảnh, không gradient phụ thuộc nền.

Kích thước/định dạng:
- SVG source.
- PNG: 16, 20, 24, 32, 40, 48, 64, 128, 256.
- ICO nhiều size cho Windows.
- Biến thể: light, dark, monochrome, accent-filled, accent-outline.
- Tray 16–24 px phải tương phản tốt trên dark/light taskbar.

### Biểu đạt companion không gây phiền nhiễu

Nguyên tắc microcopy:
- Factual: “Đang tải”, “Đã kiểm tra SHA-256”, “Không khớp checksum”.
- Tránh nhân hóa gây hiểu nhầm bảo đảm: không dùng “Usagi đã bảo vệ file” nếu chỉ khớp checksum.
- Animation nhỏ, ngắn, chỉ khi active; tắt khi minimized/tray/reduced motion.
- Progress có thể dùng vòng/cột đơn giản; không face biểu cảm cho lỗi nghiêm trọng.

### Phân loại

- **Cần trước stable:** tray cơ bản, menu, close/exit, Explorer restart handling, logo tĩnh, tooltip throttle.
- **Tùy chọn nếu đủ bằng chứng:** accent động cho tray/window.
- **Hoãn sau stable:** cập nhật pinned taskbar icon live, animated companion phức tạp, notification rich.

### Nguồn primary cho nhóm 6

- M6: Microsoft Learn — *Shell_NotifyIconW* — `https://learn.microsoft.com/en-us/windows/win32/api/shellapi/nf-shellapi-shell_notifyiconw` — checked 2026-11-04.
- M7: Microsoft Learn — *SetCurrentProcessExplicitAppUserModelID* — `https://learn.microsoft.com/en-us/windows/win32/api/shobjidl_core/nf-shobjidl_core-setcurrentprocessexplicitappusermodelid` — checked 2026-11-04.
- M8: Microsoft Learn — *RegisterWindowMessageW* — `https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-registerwindowmessagew` — checked 2026-11-04.
- C7: Slint docs — window/icon/event loop — checked 2026-11-04.
- Crate tray ứng viên: docs.rs theo version hiện hành — checked 2026-11-04; cần xác nhận dependency/runtime behavior.

---

## 7. Kết luận để Codex quyết định

### Tối đa 10 khuyến nghị cần cho Windows 11 stable, xếp theo rủi ro và phụ thuộc

| # | Khuyến nghị | Kết quả mong muốn | Bằng chứng còn thiếu | Test nhận bàn giao |
|---:|---|---|---|---|
| 1 | Durable resume protocol: file sync trước DB commit | Không mất byte khi kill/mất điện | redb durability config, FlushFileBuffers behavior trên test rig | Kill ở trước/sau flush, trước/sau DB commit; resume không thiếu data |
| 2 | Validator/range safety cho resume | Không ghép lẫn phiên bản tài nguyên | ma trận server ETag/Last-Modified/206/416 | Change resource giữa resume; weak/no validator bị chặn hoặc cảnh báo |
| 3 | Lifecycle/state machine + reconciliation | Không ghost task, không completed thiếu file | hành vi rename/crash/remove | Kill during rename/remove/shutdown; startup dọn đúng state |
| 4 | Final checksum policy và algorithm disambiguation | Người dùng không hiểu nhầm mức xác minh | UX cho bare 64-hex, BLAKE3/SHA-256 | Nhập SHA-256/BLAKE3 trần; corrupt file phải fail |
| 5 | Stable criteria + measurement harness | Release dựa trên số liệu, không cảm tính | baseline CPU/RAM/I-O trên Win11 máy chuẩn | Chạy ma trận benchmark, xuất median/p95/variance |
| 6 | Concurrency limits + timeouts/fallback H1/H2/H3 | Không stall/throttle quá mức | behavior server thực tế, UDP blocked, proxy | Local server slow/429; UDP block fallback; proxy disables H3 if unverified |
| 7 | Temp ownership same-volume, unique task ID | Hai task trùng tên không ghi chung file | permission/cross-volume cases | Tạo 2 task cùng target; chỉ một owner, temp không đụng nhau |
| 8 | Tray + hide/exit + Explorer restart | App luôn có điểm truy cập, không thoát nhầm | crate tray vs native event loop | Kill Explorer, close/minimize/exit; icon/menu khôi phục đúng |
| 9 | Localization EN/VI + DPI/theme tokens | UI dùng được cho người Việt, không vỡ layout | font/scaling/long string inventory | Test 100/125/150/200%, tên file/error dài, tray menu VI |
| 10 | Idle CPU/RAM control trong Slint | Companion không làm phiền hệ thống | polling/render cost hiện tại | Idle tray CPU không regressed; progress latency ≤ ngưỡng đã đo |

### Những đề xuất hấp dẫn nên chủ động hoãn

- Adaptive concurrency đầy đủ.
- Full Happy Eyeballs/HEv3.
- HTTP/3 qua proxy.
- Cross-host Alt-Svc.
- Parallel BLAKE3/incremental hasher state phức tạp.
- Signature verification chain đầy đủ.
- Runtime language switch.
- Dynamic accent cho pinned taskbar icon.
- FastCDC/dedup.
- Updater.
- Non-Windows platforms.
- Thay stack.

### Mâu thuẫn cần chủ dự án/Codex quyết định

| Mâu thuẫn | Mô tả | Lựa chọn cần quyết |
|---|---|---|
| No registry vs installer | Quy ước workspace nói không registry, nhưng installer Windows thường cần registry cho uninstall/file association | Giữ runtime no-registry; installer exception cần phê duyệt riêng hoặc chọn per-user/no-registry installer |
| No admin vs measurement | Đo cache drop/ETW sâu có thể cần admin | Product runtime non-admin; test harness có thể elevated, tách rõ |
| Speed vs durability | Sync per chunk an toàn nhưng chậm | Default stable an toàn; optional fast mode phải cảnh báo và không mark verified |
| H3 speed vs reliability | UDP blocked/proxy phức tạp | v1 fallback an toàn hoặc tắt H3 sau proxy |
| Slint software renderer vs idle CPU | Đơn giản nhưng có thể tốn polling | Bắt buộc idle budget và update coalescing |
| Accent identity vs shell limitations | Không registry/sửa shortcut thì pinned icon khó động | Accept static pinned icon, dynamic only tray/window |
| Resume expectation vs unsafe no-validator | User muốn resume, nhưng không validator có thể ghép sai version | Block automatic cross-restart resume hoặc opt-in risk |
| Checksum convenience vs ambiguity | 64-hex có thể SHA-256 hoặc BLAKE3 | Bắt buộc chọn algorithm, không đoán |

---

# Danh sách nguồn primary

Ngày kiểm tra chung: **2026-11-04**. Phiên bản liên quan: Windows 11 docs hiện hành; RFCs theo năm công bố; Rust/crate docs hiện hành trên docs.rs/doc.rust-lang.org.

## Microsoft / Windows

- M1 — Performance Counter Names and Explainers
  `https://learn.microsoft.com/en-us/windows/win32/perfctrs/performance-counter-names-and-explainers`

- M2 — Windows Performance Recorder
  `https://learn.microsoft.com/en-us/windows-hardware/test/wpt/windows-performance-recorder`

- M3 — FlushFileBuffers
  `https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-flushfilebuffers`

- M4 — File Sharing Modes and the Share Access Parameter
  `https://learn.microsoft.com/en-us/windows/win32/fileio/file-sharing-modes-and-the-share-access-parameter`

- M5 — MoveFileExW
  `https://learn.microsoft.com/en-us/windows/win32/api/winbase/nf-winbase-movefileexw`

- M6 — Shell_NotifyIconW
  `https://learn.microsoft.com/en-us/windows/win32/api/shellapi/nf-shellapi-shell_notifyiconw`

- M7 — SetCurrentProcessExplicitAppUserModelID
  `https://learn.microsoft.com/en-us/windows/win32/api/shobjidl_core/nf-shobjidl_core-setcurrentprocessexplicitappusermodelid`

- M8 — RegisterWindowMessageW
  `https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-registerwindowmessagew`

- M9 — DPI Awareness Context
  `https://learn.microsoft.com/en-us/windows/win32/hidpi/dpi-awareness-context`

## RFC / standards

- R1 — RFC 9110: HTTP Semantics
  `https://www.rfc-editor.org/rfc/rfc9110`

- R2 — RFC 9114: HTTP/3
  `https://www.rfc-editor.org/rfc/rfc9114`

- R3 — RFC 7838: ALT-SVC
  `https://www.rfc-editor.org/rfc/rfc7838`

- R4 — RFC 8305: Happy Eyeballs Version 2
  `https://www.rfc-editor.org/rfc/rfc8305`

- N1 — NIST FIPS 180-4: Secure Hash Standard
  `https://csrc.nist.gov/pubs/fips/180-4/final`

- N2 — BLAKE3 reference/spec
  `https://github.com/BLAKE3-team/BLAKE3`

## Rust / crates / UI

- C1 — Rust std `fs::File`
  `https://doc.rust-lang.org/std/fs/struct.File.html`

- C2 — Rust std `io::BufWriter`
  `https://doc.rust-lang.org/std/io/struct.BufWriter.html`

- C3 — redb docs
  `https://docs.rs/redb`

- C4 — reqwest docs
  `https://docs.rs/reqwest`

- C5 — quinn docs
  `https://docs.rs/quinn`

- C6 — h3 docs
  `https://docs.rs/h3`

- C7 — Slint docs
  `https://slint.dev/docs` / `https://docs.rs/slint`

- C8 — blake3 crate docs
  `https://docs.rs/blake3`

- C9 — sha2 crate docs
  `https://docs.rs/sha2`

---

# Điều chưa biết / cần đo thêm

1. Version cụ thể của reqwest/quinn/h3/redb/slint đang dùng và feature bật/tắt thực tế.
2. reqwest hoặc hyper-util có Happy Eyeballs đầy đủ ở mức nào trong version hiện tại.
3. redb durability mặc định trên Windows và chi phí commit theo tần suất chunk.
4. Chi phí thực tế của `File::sync_all` per chunk trên HDD/SSD/NVMe với workload UDM.
5. Behavior của AV/Windows Defender realtime với file `.part` đang ghi liên tục.
6. Mức CPU/idle thực tế của Slint software renderer khi có tray nhưng window hidden.
7. Tray crate ứng viên có gây dependency/admin/registry/service ngoài dự kiến hay không.
8. Windows 11 build cụ thể sẽ là target release và khác biệt shell icon cache giữa builds.
9. Ngân sách RAM/CPU chấp nhận được sau khi có baseline; các con số hiện tại chỉ là giả thuyết đo.
10. Chính sách cuối cùng cho resume không validator: block cứng hay opt-in risk.
11. Có cần hỗ trợ checksum song song BLAKE3 trong v1 hay chỉ final re-read.
12. Installer có được phép ngoại lệ registry hay phải tìm phương án per-user/no-registry.
