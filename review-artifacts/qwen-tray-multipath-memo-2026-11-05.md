# Memo nghiên cứu — tray companion và adaptive multi-path

Ngày: **2026-11-05**.  
Phạm vi: research/rebuttal; không code, không patch, không registry action, không signing, không publish, không QA.  
Runtime: **NOT RUN**.  
Không lặp installer/category/updater chi tiết; chỉ xử lý tray/lifecycle và multi-path theo phiếu bổ sung.

## Trạng thái bằng chứng

- **PROVIDED-EVIDENCE**: nội dung/excerpt/URL do packet hoặc Knowledge Base cung cấp; tôi không tự mở lại.
- **SOURCE-VERIFIED**: chỉ dùng khi trích dẫn trực tiếp từ excerpt có trong packet/KB.
- **INFERENCE**: suy luận thiết kế từ evidence đã cho.
- **UNKNOWN**: cần xác minh source/version/API/runtime trước khi chốt đặc tả.
- **NOT RUN**: chưa build/chạy/benchmark.

## Nguồn chính dùng trong memo

| Nguồn | Mục dùng | Trạng thái |
|---|---|---|
| RFC 7838 §2.1, §2.3, §2.4, §9.2 — `https://www.rfc-editor.org/rfc/rfc7838.html` | Alt-Svc giữ origin identity, SNI/cert theo origin, proxy rule, fallback không downgrade | PROVIDED-EVIDENCE / SOURCE-VERIFIED từ KB excerpt |
| RFC 9110 §6.4.1 — `https://www.rfc-editor.org/rfc/rfc9110.html#section-6.4.1` | 200 là representation hiện tại; 206 là parts của selected representation | PROVIDED-EVIDENCE / SOURCE-VERIFIED từ KB excerpt |
| RFC 9114, RFC 9000, RFC 9002, RFC 8305 — URLs trong packet | HTTP/3 streams, QUIC migration, congestion control, Happy Eyeballs | PROVIDED-EVIDENCE; chưa tự mở |
| Microsoft `FlushFileBuffers` — `https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-flushfilebuffers` | flush buffer OS, caching/hiệu năng; không tự đồng nghĩa power-loss durable | PROVIDED-EVIDENCE / SOURCE-VERIFIED từ KB excerpt |
| Microsoft Run and RunOnce keys — `https://learn.microsoft.com/en-us/windows/win32/setupapi/run-and-runonce-registry-keys` | HKCU Run cho startup opt-in | PROVIDED-EVIDENCE |
| Slint 1.18.1 release/manifests trong packet | bối cảnh UI/tray upstream; không dùng để kết luận production-ready | PROVIDED-EVIDENCE |
| Codex local observations: Yeager `platform.rs`, UDM `tray.rs`, `net/h3.rs`, `net/stack.rs` | trạng thái hiện có, rủi ro timer/poll, H3Pool sequential/possible handshake race | PROVIDED-EVIDENCE; chưa independent source audit |

---

# A. Tray companion và lifecycle

## A1. Menu theme: native, undocumented uxtheme, hay custom Slint?

| Phương án | Ưu | Nhược/rủi ro | Khuyến nghị |
|---|---|---|---|
| Native OS menu qua tray hiện có | Keyboard/focus/dismissal/high contrast khả dĩ theo OS; ít code; không cần poll theme | Không đồng bộ accent/app theme; khả năng disabled header/rich text phụ thuộc crate/API — UNKNOWN | **Stable**: dùng native menu làm đường truy cập chính |
| Undocumented `uxtheme.dll` ordinal 135/136 như Yeager | Có thể làm dark native menu | Không phải API Microsoft bảo đảm; ordinal tồn tại không chứng minh ABI đúng mọi Windows build; dễ leak timer nếu copy pattern polling | **Chỉ optional post-stable**, có guard, fail-safe, no polling |
| Custom Slint popup/menu | Đồng bộ Theme/Lang/accent, kiểm soát layout EN/VI | Positioning theo tray icon/overflow/DPI đa màn hình chưa xác minh; focus/Escape/accessibility phải tự làm; không nên thay native tray menu | Dùng cho **popup chi tiết**, không thay menu tray gốc |

Khuyến nghị cụ thể:

- Stable: native tray menu giữ vai trò tối thiểu: Show/Hide, Add URL, Pause/Resume all, Exit, và mục mở popup “Active downloads”.
- Popup active downloads dùng Slint, theo app theme.
- Nếu muốn dark native tray menu: chỉ là experimental setting, tắt mặc định, runtime guard:
  - load `uxtheme.dll` động;
  - kiểm tra ordinal và call result;
  - chỉ áp khi theme thay đổi;
  - không dùng timer 30ms/poll như Yeager;
  - fallback về native default nếu fail.
- Trạng thái API `uxtheme` ordinals: **UNKNOWN/undocumented**, không DOC-VERIFIED.

---

## A2. Settings lifecycle: Close/Minimize/Start/Exit

Đây là **proposal**, chưa phải quyết định đã phê duyệt.

| Setting EN | Setting VI | Default đề xuất | Hành vi |
|---|---|---:|---|
| Close to tray | Đóng về khay hệ thống | Bật nếu tray tạo thành công | X/Alt+F4 ẩn window, engine tiếp tục, tray tooltip/menu cập nhật |
| Minimize to tray | Thu nhỏ về khay hệ thống | Tắt | Nếu bật, minimize ẩn vào tray; nếu tray fail, minimize thường |
| Start with Windows | Khởi động cùng Windows | Tắt | Chỉ opt-in, user-level, không service/scheduled task |
| Start minimized | Khởi động thu nhỏ/ẩn | Tắt | Nếu bật và tray OK, launch hidden; nếu tray fail, launch minimized hoặc visible an toàn |

### Phân biệt tác nhân

| Tác nhân | Hành vi đề xuất | Fallback an toàn |
|---|---|---|
| Click X | Áp Close-to-tray | Nếu tray không khả dụng: không ẩn vô hình; minimize hoặc tắt setting |
| Alt+F4 | Giống X | Giống X |
| Tray menu Exit | Graceful shutdown: checkpoint, flush/sync/commit theo contract hiện có, remove tray, terminate | Không sống lén sau Exit |
| Windows shutdown/logoff | Pause/checkpoint trong ngân sách ngắn; không block OS vô hạn | Nếu worker treo, báo lỗi local và để OS kết thúc theo chính sách hệ thống |
| Updater restart | Chỉ sau user consent và checkpoint; restart có intent riêng, không đồng nghĩa Exit người dùng | Không auto-install khi task đang ghi nếu chưa pause an toàn |
| Minimize button | Áp Minimize-to-tray nếu bật | Tray fail thì minimize thường |

Nguyên tắc:

- Không có trạng thái “app chạy nhưng không có đường truy cập”.
- Nếu tray creation fail, mọi policy hide phải tự hạ cấp về minimize/visible.
- Exit phải bảo toàn persisted checkpoint; không hứa thứ tự engine/DB trong memo này.

---

## A3. Start with Windows: HKCU Run hay Startup folder?

| Tiêu chí | HKCU Run | Startup folder shortcut |
|---|---|---|
| Cơ chế | Giá trị registry user-level trỏ tới exe | File `.lnk` trong thư mục Startup người dùng |
| Visibility | Ít trực quan hơn | Người dùng thấy file shortcut |
| Side effects | Registry exception đã được owner chấp nhận có disclosure | Tạo/xóa file shortcut, icon/path management |
| Uninstall/cleanup | Xóa đúng owned value | Xóa đúng owned shortcut |
| Portable moved/broken | Path cũ có thể fail; cần repair/disable | Shortcut có thể hỏng; cần repair/disable |
| User disabled via Task Manager | Không tự bật lại; không sửa `StartupApproved` | Có thể bị user disable; không tự sửa |
| Khuyến nghị | **Ưu tiên cho opt-in startup** | Fallback nếu owner muốn tránh registry, nhưng nhiều file side-effect hơn |

Khuyến nghị:

- Dùng HKCU Run khi user chủ động bật “Start with Windows”.
- Giá trị do UDM sở hữu, tên ổn định, path được quote đúng, không qua shell interpolation.
- Tham số `--hidden` hoặc `--minimized` là **proposal**, chưa giả định UDM đã có.
- Không ghi registry trong lượt nghiên cứu này.
- Không tự re-enable nếu user đã disable qua mechanism của Windows.
- Disclosure EN/VI ngắn:

> EN: UDM can add a user-level startup entry under HKCU only when you enable “Start with Windows”. It does not require admin, install a service, or create a scheduled task. You can disable it in Settings or Windows Startup.  
> VI: UDM chỉ thêm mục khởi động ở mức người dùng trong HKCU khi bạn bật “Khởi động cùng Windows”. Không cần quyền quản trị, không cài dịch vụ, không tạo scheduled task. Bạn có thể tắt trong Settings hoặc Windows Startup.

---

## A4. Popup active downloads: một cửa sổ tái sử dụng

Khuyến nghị:

- Một popup/window tái sử dụng cho tất cả active tasks; không window riêng per task.
- Mở bằng user gesture: tray menu “Active downloads” hoặc click tray theo policy đã chốt.
- Không tự mở/không cướp focus khi task start/complete/fail.
- Đóng bằng Escape, nút close, click outside nếu API hỗ trợ; nếu click outside không chắc chắn, Escape/close là bắt buộc.
- Nội dung:
  - tổng tốc độ;
  - số active/queued;
  - tối đa N task đang hoạt động, N là điều kiện đo, chưa phải ngân sách;
  - mỗi task: tên rút gọn, trạng thái, progress, tốc độ;
  - hành động: Open main, Pause, Resume theo eligibility.
- Anchor:
  - nếu lấy được tray icon rect/DPI/work area: neo gần tray;
  - nếu không: fallback vào work area của monitor chứa cursor/monitor chính;
  - không hứa neo chính xác vào tray overflow khi chưa có API xác minh.
- Khi ẩn:
  - ngừng render/animation/history update;
  - không dừng engine;
  - không tạo timer mỗi task.
- State adapter dùng chung với tray menu; không hai nguồn truth.

Trạng thái chưa biết:

- Slint 1.18.0/1.18.1 window anchor theo tray icon: **UNKNOWN**.
- Click-outside dismiss cho window phụ: **UNKNOWN**.
- Accessibility/screen reader cho custom popup: **UNKNOWN**.

---

## A5. Native tray menu summary

Cấu trúc đề xuất:

| EN | VI | Kiểu |
|---|---|---|
| ↓ 12.4 MB/s · 3 active · 2 queued | ↓ 12,4 MB/s · 3 đang tải · 2 chờ | read-only summary, nếu native menu hỗ trợ disabled item |
| Active downloads… | Các tệp đang tải… | mở popup |
| Show UDM / Hide UDM | Hiện UDM / Ẩn UDM | toggle window |
| Add URL… | Thêm liên kết… | mở main/add flow |
| Pause all | Tạm dừng tất cả | enable khi có running |
| Resume all | Tiếp tục tất cả | enable khi có paused/queued held |
| Exit | Thoát | graceful shutdown |

Quy tắc cập nhật:

- Không rebuild toàn bộ menu/model mỗi 150ms.
- Cập nhật theo state change có throttle; nếu menu đang mở, defer update đến khi đóng hoặc theo cơ chế an toàn của tray crate — UNKNOWN.
- Hiển thị tối đa N task, tên dài elide; N cần đo, chưa đặt ngân sách.
- Dùng opaque task ID, không index dễ trôi khi sort/filter.
- Nếu native menu không hỗ trợ disabled header/summary, bỏ summary trong menu và dùng tooltip/popup; không giả mạo bằng item no-op.
- Tooltip chỉ là thụ động, không thay notification.

---

## A6. Acceptance tray/lifecycle tương lai — NOT RUN

Chỉ liệt kê, không chạy, không PASS:

1. Dark/light × EN/VI × high contrast cho native menu và popup.
2. Explorer restart: icon/menu khôi phục; không crash.
3. Tray creation fail: Close/Minimize/Start fallback không làm mất đường truy cập.
4. X, Alt+F4, Exit, Windows shutdown, updater restart tách biệt đúng.
5. 0/1/n active tasks; tên file dài; số tốc độ lớn.
6. DPI 100/125/150/200%, multi-monitor, tray overflow.
7. Keyboard: mở/đóng popup, Escape, focus return.
8. Idle CPU/private bytes/working set/wakeups khi main hidden và popup closed.
9. Không timer per task; không render khi ẩn.
10. Nếu dùng uxtheme guard: fail-safe về native default, không polling.

---

# B. Adaptive multi-path download

## B1. Tách bốn cấp “đa luồng”

| Cấp | Nghĩa | Không đồng nghĩa với |
|---|---|---|
| H3 streams trên một QUIC connection | Nhiều HTTP/3 requests/stream chung connection | Multi-path QUIC |
| Nhiều H3 connections tới cùng endpoint | Nhiều connection TCP/UDP tới cùng host/port/protocol | Hai route độc lập; có thể chung bottleneck |
| IPv4/IPv6 endpoint pool | Thử/fallback/racing theo address family | Multipath đồng thời; Happy Eyeballs thường chọn một đường |
| App-level mix H3/H2/H1.1 theo byte ranges | Phân range qua transport khác nhau | Splice an toàn nếu không có validator/representation context |

Phân biệt protocol:

- HTTP/3 stream multiplexing: RFC 9114 — PROVIDED-EVIDENCE.
- QUIC connection migration: RFC 9000 — cho phép đổi path, không tự bảo đảm simultaneous multipath — INFERENCE từ RFC scope.
- Multipath QUIC: draft/implementation-specific; quinn support ở version lock hiện tại — UNKNOWN.
- Happy Eyeballs v2: RFC 8305 — connection racing/fallback, không phải lane aggregation — PROVIDED-EVIDENCE.

Local observation UDM hiện tại:

- `H3Pool` có một quinn Endpoint bind `0.0.0.0:0`; resolve theo thứ tự; có thể có handshake đồng thời do miss cùng key — PROVIDED-EVIDENCE.
- Không kết luận IPv6 đã được hỗ trợ đúng chỉ vì DNS có AAAA — INFERENCE.
- Stack hiện có fallback request-level, chưa phải composite lane planner — PROVIDED-EVIDENCE.

---

## B2. Giả thuyết throughput và topology cần kiểm chứng

Không được mặc định:

```text
IPv4 + IPv6 = hai route độc lập = tăng tốc
H3 + H2 + H1 = tổng băng thông cộng dồn
nhiều connection = nhiều throughput
```

Các topology cần đo:

| Topology | Kỳ vọng kiểm chứng |
|---|---|
| Same CDN/shared bottleneck | Tổng goodput không vượt bottleneck; thêm lane có thể chỉ tăng overhead |
| Different routes thật sự | Có thể cải thiện, nhưng phải đo per-lane goodput và final integrity |
| Per-connection cap | Nhiều connection có thể giúp, nhưng server/firewall có thể chặn |
| Per-family cap | IPv4/IPv6 có thể bị giới hạn khác nhau |
| IPv6 blackhole | Phải fallback nhanh, không hang |
| UDP blocked | H3 fail, fallback H2/H1 an toàn |
| Stream cap | H3 nhiều stream có thể chạm MAX_STREAMS/flow control |
| Network change mid-segment | Lane cũ phải bị fence, không ghi trùng/lệch offset |

Metrics tối thiểu:

- wall-clock completion;
- effective goodput;
- bytes persisted/committed;
- duplicate/overlap/holes = 0;
- per-lane RTT/loss/retransmit nếu API暴露; UNKNOWN exact quinn/h3 stats;
- error/timeout/429/GOAWAY;
- CPU/private bytes/handles/threads;
- final checksum khi có reference.

Không dùng localhost để suy WAN gain. Localhost chỉ chứng minh correctness.

---

## B3. Identity invariants bắt buộc

| Bất biến | Nguồn/lý do |
|---|---|
| Origin authority/Host/:authority vẫn là host gốc dù dial IP hoặc alternative service | RFC 7838 §2, §5 — PROVIDED-EVIDENCE |
| TLS SNI và certificate validation phải theo origin host, không phải alternative host tuỳ tiện | RFC 7838 §2.1, §2.3 |
| Nếu request được cấu hình đi qua proxy, không trực tiếp bypass proxy để tới Alt-Svc | RFC 7838 §2.4 |
| Fallback không được downgrade HTTPS sang plaintext hoặc nới TLS verification | RFC 7838 §9.3 + security principle — INFERENCE |
| 200 OK cho GET là representation hiện tại của target resource | RFC 9110 §6.4.1 |
| 206 Partial Content là một/phần nhiều parts của selected representation | RFC 9110 §6.4.1 |
| Chỉ splice range khi cùng selected representation: strong validator, total length, Content-Range, encoding context khớp | RFC 9110 §13.1.5/§15.3.7 — PROVIDED-EVIDENCE URL; chi tiết cần đối chiếu bản đầy đủ |
| Weak ETag hoặc same-size không đủ chứng minh same object | PRIOR RESEARCH + INFERENCE |
| Signed URL/source-IP-bound/CDN geo có thể trả representation khác khi lane khác nhau | INFERENCE; phải fail-closed nếu validator mismatch |
| Không trộn offset đã decode trong suốt với raw Range offsets nếu Content-Encoding liên quan | INFERENCE; cần verify reqwest/h3 behavior — UNKNOWN |

Nếu thiếu validator đáng tin hoặc Range capability, fallback an toàn là **single lane**, không hứa seamless splice.

---

## B4. Kiến trúc scheduler tối thiểu

Nguyên tắc:

- Một coordinator sở hữu lane assignment và checkpoint ownership.
- Tách:
  - connection budget;
  - stream budget;
  - in-flight range budget;
  - buffer budget.
- Pool key nên gồm ít nhất:
  - origin/scheme/host/port;
  - protocol H3/H2/H1;
  - address family nếu chọn lane theo family;
  - proxy context;
  - trust/representation context khi cần.
- Single-flight handshake per pool key để tránh duplicate connection race.
- Work stealing chỉ cho uncommitted ranges; committed/persisted ranges có generation/fence.
- Adaptive scoring:
  - goodput EWMA;
  - timeout/stall rate;
  - 429/Retry-After;
  - RTT/loss nếu có;
  - error class;
  - bytes remaining.
- Hysteresis/cooldown bắt buộc; không probe storm.
- Không bypass 403/429; tôn trọng Retry-After.

Budgets cần đo, chưa đặt số:

| Budget | Ý nghĩa |
|---|---|
| global connections | tổng socket/QUIC connections |
| per-origin connections | connections tới cùng origin |
| per-task connections | connections cho một download |
| streams per connection | H2/H3 concurrent streams |
| in-flight ranges | number of active byte-range requests |
| buffer bytes | network + disk + hash buffers |
| probe concurrency | số lane thăm dò đồng thời |
| cooldown | thời gian sau lỗi/throttle |

Trạng thái: các con số cụ thể là **UNKNOWN** cho tới baseline.

---

## B5. Seamless fallback và failure matrix

Mỗi range assignment cần có generation/epoch. Writer chỉ chấp nhận callback thuộc generation hiện tại; callback cũ bị discard. Checkpoint chỉ commit sau khi dữ liệu của snapshot được flush/sync theo protocol đã review trước đó.

| Sự kiện | Hành vi an toàn |
|---|---|
| H3 handshake timeout / UDP blocked | Fallback H2/H1 tới cùng origin, full TLS verification |
| IPv6 unreachable | Thử IPv4; không chờ vô hạn |
| QUIC GOAWAY | Drain connection hiện tại, reassign uncommitted ranges |
| Server trả 200 cho Range request | Coi là full representation mới; không append vào partial cũ |
| 206 nhưng Content-Range sai unit/khoảng/total | Fail range, không commit |
| Response truncate thiếu byte | Không coi là completed chunk |
| 416 Range Not Satisfiable | Chỉ finalize nếu persisted coverage khớp total đã biết; ngược lại lỗi resume |
| Validator thay đổi | Invalidate uncommitted; nếu đã persisted mà không có checksum/strong proof, không báo verified |
| Size unknown | Không dùng 416 để đoán finalize; chờ EOF/validator hoặc fail-safe |
| 429/Retry-After | Backoff theo server, không tăng lane để “lách” |
| Network change mid-segment | Fence lane cũ, giữ committed nếu identity vẫn khớp; nếu nghi ngờ representation, restart/fail |
| Disk full/AV lock | Fail task rõ, không mark completed, giữ state có thể recover |

Không được:

- đổi HTTPS thành HTTP để fallback “thành công”;
- bỏ qua certificate error;
- dùng weak ETag làm bằng chứng same object;
- để hai lane cùng ghi một offset không có owner generation.

---

## B6. Source IP/family selection và API gaps

| Vấn đề | Trạng thái |
|---|---|
| Quinn Endpoint bind `0.0.0.0:0` có đủ IPv6/dual-stack trên Windows 11 không | UNKNOWN; cần source/test |
| Cần separate IPv4/IPv6 endpoints hay dual-stack endpoint | UNKNOWN |
| reqwest custom resolver/connector giữ đúng SNI/cert khi dial IP | UNKNOWN exact API ở version lock |
| Pool separation theo family/protocol/proxy trong reqwest/quinn/h3 | UNKNOWN |
| Remote A/AAAA có đồng nghĩa nhiều local interface | Không — INFERENCE |
| Binding source IP cụ thể | Chỉ khi có nhu cầu và API xác minh; không giả định |
| Fake Host/SNI | Cấm |
| Đổi OS routing/adapter | Không thuộc phạm vi UDM |

Abstraction tối thiểu cần nghiên cứu thêm:

```text
TransportLane = origin + protocol + family + endpoint/pool context + proxy context + trust context
RangeAssignment = segment + lane + generation + validator snapshot
```

Đây là mô tả khái niệm, không phải patch.

---

## B7. Ma trận đo baseline trước khi tối ưu

Điều kiện:

- controlled local server hoặc test lab;
- không gọi hàng loạt domain công cộng;
- không đổi mạng máy người dùng;
- log redact signed URL/token;
- không telemetry.

| Kịch bản | Mục đích |
|---|---|
| Single lane H3 | baseline |
| Single lane H2/H1 | fallback correctness |
| Dual-stack selection, không range mixing | đo failover/latency |
| Dual-family range lanes, strong validator | đo lợi ích thật |
| Mixed H3/H2/H1 ranges | chỉ khi identity an toàn và benefit rõ |
| Shared bottleneck | chứng minh không cộng dồn ảo |
| Per-connection cap | đo lợi ích nhiều connection |
| UDP blocked | H3 fallback |
| IPv6 blackhole | dual-stack timeout |
| Stream cap | H3 multiplex limit |
| Validator mismatch | chống splice sai |
| Mid-download network change | generation/fence |
| Final checksum pass/fail | integrity gate |

Evidence cần thu:

- raw samples, không chỉ median;
- per-run config: OS build, power plan, NIC, server, RTT/loss/bandwidth cap nếu có;
- CPU/private bytes/working set/handles/threads;
- logical I/O, không nhầm physical disk;
- duplicate/overlap/holes = 0;
- completed file hash khớp khi có reference.

---

## B8. Phân kỳ tối thiểu

| Pha | Nội dung | Go/no-go | Rollback/kill switch |
|---:|---|---|---|
| 0 | Đo baseline H3/H2/H1, single lane | Correctness, no integrity regression | Không đổi hành vi |
| 1 | Single-flight handshake, pool key rõ, tránh connection race | Giảm duplicate connection, không regress | Tắt pool optimization |
| 2 | Bounded dual-stack connection selection/fallback | IPv6 fail không hang; IPv4 hoạt động | Về sequential current |
| 3 | Opt-in dual-family range lanes với strong validator | Benefit đo được, zero splice error | Default off |
| 4 | Mixed H3/H2/H1 range lanes | Chỉ nếu benefit rõ và identity invariant đủ | Default off, per-origin kill switch |

Không đưa tất cả vào stable kế tiếp nếu owner chưa chốt. Ưu tiên speed/stability; không hứa “gấp đôi tốc độ”.

---

# C. Phản biện trước khi dùng làm spec

## C1. Auto capture handoff phải là transaction, không chỉ ACK

Contract tối thiểu:

| Thành phần | Yêu cầu |
|---|---|
| Transaction ID | Duy nhất cho một lần handoff |
| Payload hash | Bind idempotency key với nội dung request |
| Prepare | UDM persist intent, chưa start download |
| Durable ACK | Chỉ sau khi persist thành công |
| Cancel browser | Extension chỉ cancel sau ACK |
| Commit | Extension xác nhận browser đã cancel/handoff xong |
| Abort | Extension báo không cancel được/hủy |
| Query-status | Extension restart có thể hỏi trạng thái theo transaction ID |
| Lease/expiry | Pending có thời hạn; hết hạn thành Blocked/Expired, không tự start |
| Recovery | Browser đã cancel nhưng extension chết trước commit: UDM giữ pending/expired, không orphan-delete, không chạy song song |

Nguyên tắc:

- Không start UDM trước khi commit hoặc có bằng chứng browser không còn tải.
- Nếu ACK mất và browser resume, UDM pending không được tự chạy.
- Orphan cleanup không được xóa task đang có lời hứa nhận download.
- `HandoffPending` là proposal state, chưa được thêm vào engine/schema khi chưa review.

## C2. Incognito và HTTP method không phải tín hiệu đáng tin tuyệt đối

- Cờ incognito có thể không có/không đáng tin ở mọi browser/event — UNKNOWN.
- HTTP method có thể không exposed; method unknown không được giả định GET an toàn.
- Cookie/session portability không thể suy chỉ từ URL.
- Policy bảo thủ:
  - unknown method → không auto capture;
  - incognito unknown → không auto capture mặc định;
  - POST/blob/data/DRM/session → browser giữ;
  - private/loopback từ web → chặn mặc định.

## C3. Updater trust gate không bị nới bằng signed manifest

- Unsigned/wrong publisher phải fail-closed.
- Signed manifest là alternate trust design, cần Codex review riêng.
- Không dùng signed manifest để thay Authenticode gate hiện có nếu chưa chốt root of trust.
- Không tải public key/pin cạnh payload như nguồn tin cậy duy nhất.
- Không cài root cert, không tự import/sign bằng private key.

---

# Bảng quyết định rút gọn

| Hạng mục | Khuyến nghị | Lý do |
|---|---|---|
| Native tray menu | Giữ cho stable | Accessibility/focus/dismissal an toàn hơn |
| Undocumented uxtheme dark menu | Optional experimental, guard, no polling | Rủi ro ABI/OS build |
| Custom Slint popup | Dùng cho active downloads detail | Đồng bộ app theme, tránh window per task |
| Close-to-tray default | Bật nếu tray OK; fallback nếu tray fail | Companion tiếp tục tải, không mất truy cập |
| Minimize-to-tray default | Tắt | Tránh hành vi bất ngờ |
| Start with Windows | HKCU Run opt-in, disclosure | Đơn giản, user-level, không service |
| Multi-path range lanes | Chỉ sau baseline, opt-in | Rủi ro identity/integrity cao |
| Dual-stack fallback | Ưu tiên nghiên cứu sớm hơn range mixing | Cải thiện reliability, ít splice risk |
| Auto capture handoff | Transaction + lease + query-status | Chống mất download/pending orphan |
| Updater | Fail-closed, không signed-manifest fallback chưa duyệt | Trust gate |

---

# UX EN/VI tối thiểu cho tray/popup/lifecycle

| EN | VI | Dùng cho |
|---|---|---|
| Active downloads | Các tệp đang tải | popup/menu |
| Total speed | Tổng tốc độ | popup/menu |
| Open main window | Mở cửa sổ chính | popup |
| Pause | Tạm dừng | task action |
| Resume | Tiếp tục | task action |
| Show UDM | Hiện UDM | tray |
| Hide UDM | Ẩn UDM | tray |
| Add URL… | Thêm liên kết… | tray |
| Pause all | Tạm dừng tất cả | tray |
| Resume all | Tiếp tục tất cả | tray |
| Exit | Thoát | tray |
| Close to tray | Đóng về khay hệ thống | settings |
| Minimize to tray | Thu nhỏ về khay hệ thống | settings |
| Start with Windows | Khởi động cùng Windows | settings |
| Start minimized | Khởi động thu nhỏ | settings |
| System tray is unavailable. Closing will minimize instead of hiding. | Không tạo được khay hệ thống. Đóng cửa sổ sẽ thu nhỏ thay vì ẩn. | fallback |
| Waiting for browser handoff to finish. | Đang chờ hoàn tất chuyển từ trình duyệt. | pending transaction |
| Download not verified. | Chưa xác minh tệp tải. | integrity |

---

# Threat/failure matrix rút gọn

| Threat/failure | Mitigation | Evidence cần thu |
|---|---|---|
| Website/extension giả mạo gửi handoff | allow-list, token/schema, transaction ID, no shell spawn | reject logs, DB count |
| Browser cancel rồi extension chết trước commit | pending lease, query-status, không orphan-delete, không auto start | crash/restart test |
| ACK mất, browser resume | UDM pending không chạy song song | network partition test |
| IPv6 blackhole | bounded timeout, fallback IPv4 | packet capture/log |
| UDP blocked | H3 fail, H2/H1 fallback, full TLS | firewall test |
| Shared bottleneck | không hứa cộng throughput; đo goodput | netem/limit test |
| Validator mismatch | không splice; restart/fail | recorded HTTP |
| 200 trả cho Range | không append | HTTP fixture |
| 206 invalid Content-Range | fail range | HTTP fixture |
| Disk full/AV lock | blocked state, không completed | file lock test |
| Explorer restart | tray reconcile | kill Explorer test |
| Tray theme undocumented fail | fallback native default | guard log |
| Startup path moved/broken | repair/disable prompt, không tự bật lại | portable move test |
| Updater unsigned/wrong publisher | fail-closed | fixture sign/verify |

---

# Tối đa 3 quyết định owner/Codex cần chốt

1. **Tray menu theme**: chấp nhận stable chỉ dùng native OS menu + custom Slint popup, hoãn undocumented uxtheme; hay cho phép experimental dark native menu có guard và kill switch?

2. **Lifecycle defaults**: phê duyệt proposal Close-to-tray ON khi tray OK, Minimize-to-tray OFF, Start with Windows OFF, Start minimized OFF; hay owner muốn default khác cho companion?

3. **Multi-path scope**: cho phép đi từ baseline → single-flight → dual-stack fallback trước; chỉ xét dual-family/mixed range lanes sau khi có bằng chứng integrity và benefit đo được; hay giữ nguyên H3Pool hiện tại cho tới sau stable kế tiếp?