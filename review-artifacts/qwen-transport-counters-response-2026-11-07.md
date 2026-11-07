Đã chuyển sang packet **2026-11-07 — transport counters**. Phạm vi: research/rebuttal; không code, không patch, không QA, không đổi scope. Runtime: **NOT RUN**.

Trạng thái bằng chứng:

- **PROVIDED-EVIDENCE**: sự kiện code/lockfile do Zed/Codex cung cấp trong packet.
- **DOC-VERIFIED**: trích từ RFC/Microsoft có trong Knowledge Base lượt này.
- **INFERENCE**: suy luận thiết kế từ evidence đã cho.
- **UNKNOWN**: API/behavior exact của reqwest/hyper/hyper-util/quinn/h3/h3-quinn đúng version chưa được mở/đối chiếu trong lượt này.
- Không dùng số liệu suy đoán làm ngân sách. Không gọi response count là socket/connection.

---

## 1. Hợp đồng metric tối thiểu

### 1.1 Bảng định nghĩa và lifecycle

| Metric | Đơn vị | Tăng khi nào | Giảm khi nào | Không được nhầm là |
|---|---:|---|---|---|
| `planned_segments` | count | Planner tạo range cho task | Task cancel/remove hoặc planner rebuild có chủ đích | Số request đang chạy |
| `completed_segments` | count | Worker xác nhận dữ liệu/EOF hợp lệ đã được xử lý theo logic hiện có | Không giảm, trừ reset task có chủ đích | Durable/persisted checkpoint |
| `active_segment_responses` | count | `NetStack::open` trả response hợp lệ cho một segment request, trước khi đọc body | Body kết thúc, lỗi, cancel, abort, panic unwind qua Drop | Connection, socket, stream, disk write |
| `in_flight_segment_requests` | count | Request được gửi ra transport, chờ response headers/body | Response terminal/error/cancel | Chỉ khả dụng nếu có hook trước `open`; guard hiện tại chưa chứng minh |
| `http_streams_active` | count | H2/H3 request stream được tạo/chấp nhận và còn hoạt động | Stream finish/reset/stop/drop | H1.1 connection; segment count |
| `connections_active` | count | Connection đang phục vụ ít nhất một request/stream active | Request/stream cuối kết thúc hoặc connection đóng | Idle pool entry |
| `connections_idle` | count | Connection trong pool, không phục vụ request | Bị acquire hoặc đóng | `pool_max_idle_per_host` |
| `connections_connecting` | count | Handshake bắt đầu, chưa sẵn sàng | Handshake thành công hoặc fail | Active request |
| `connections_draining` | count | Connection nhận tín hiệu đóng graceful, không nhận request mới | Đóng hẳn hoặc abort | GOAWAY nghĩa là mất mọi stream |
| `network_paths_observed` | count | Actual local/remote endpoint + protocol thay đổi trong cửa sổ đo | Khi path không còn active | Connection identity; QUIC migration không tự tạo connection mới |
| `network_bytes_content` | bytes | Body chunk đã được transfer-decode, thuộc HTTP content | Cumulative | Wire bytes, disk bytes, persisted bytes |
| `disk_bytes_written` | bytes | Write thành công vào file handle | Cumulative | Flush/sync/durable |
| `disk_bytes_flushed` | bytes | `flush()` thành công xuống OS handle | Cumulative | Physical media |
| `disk_bytes_synced` | bytes | `sync_all()`/`FlushFileBuffers` thành công | Cumulative | Power-loss durable tuyệt đối trên mọi storage |

Nguồn DOC-VERIFIED liên quan:

- RFC 9110 §6.4.1: 200 OK cho GET là representation hiện tại của target resource; 206 Partial Content là một/phần nhiều parts của selected representation.  
  `https://www.rfc-editor.org/rfc/rfc9110.html#section-6.4.1`
- Microsoft `FlushFileBuffers`: flush buffered information cho file specified; không tự đồng nghĩa physical media durable trong mọi cấu hình caching.  
  `https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-flushfilebuffers`

### 1.2 Tách rõ bốn tầng dễ nhầm

| Tầng | Ví dụ đúng | Sai nếu |
|---|---|---|
| Segment/range | “file này có 8 range” | Gọi là 8 socket |
| HTTP request/response | “8 response đang đọc” | Gọi là 8 connection khi H2/H3 multiplex |
| HTTP stream | H2/H3 request stream | Áp cho H1.1 như thể có stream multiplex |
| Transport connection | TCP/TLS hoặc QUIC connection | Đếm lại khi QUIC migration đổi remote address |
| Network path | local/remote endpoint thực tế | Đồng nhất với connection hoặc address family |

---

## 2. Đánh giá metric guard hiện tại của Zed

Sự kiện PROVIDED-EVIDENCE từ packet:

- Zed bổ sung `TaskSnapshot.active_requests` từ `AtomicU32`.
- Guard tăng sau `NetStack::open` trả response.
- Guard giảm khi body kết thúc/abort hoặc scope thoát do lỗi/cancel/panic.
- Metric chỉ đếm response lifetime của segment, không đếm probe/HEAD, connection attempts, idle pool entries, socket hay path.

### 2.1 Điểm hợp lý

- An toàn hơn nhãn `conn` cũ vì không suy từ segment count ra socket.
- RAII/Drop giúp cancel/panic/error không leak count, miễn là guard được sở hữu đúng scope.
- Không đếm probe/HEAD giúp tránh nhiễu metric tải dữ liệu.
- Fixture HTTP/1.1 loopback tái hiện 8 response đang truyền, 0/8 segment xong, rồi 8/8 xong và 0 request là chứng minh correctness cho H1.1, chưa phải H2/H3.

### 2.2 Nguy cơ cần làm rõ trước khi gọi là “request”

| Trường hợp | Vấn đề | Khuyến nghị hợp đồng |
|---|---|---|
| Body đã nhận hết vào buffer nhưng còn ghi disk | Guard giảm khi body terminal, không chờ disk | Đây là `active_segment_responses`, không phải `pending_disk_writes` |
| Response headers OK nhưng status/range/length sai | Nếu tăng trước validate, có thể đếm response lỗi | Nên tăng sau khi response được chấp nhận là segment response hợp lệ, hoặc có metric riêng `active_error_responses` |
| Early error trong `open` | Không có response body thật | Không tăng `active_segment_responses` |
| Cancel giữa body | Guard drop | Giảm đúng; segment không được mark completed |
| Panic unwind | Drop chạy | Giảm đúng; nếu process abort thì metric không còn ý nghĩa |
| Retry cùng segment | Mỗi attempt là một response lifetime | Không cộng dồn thành segment mới; `completed_segments` chỉ tăng khi segment thật sự done |
| Nhiều task dùng chung connection H2/H3 | Response count theo task có thể nhỏ hơn tổng request全局 | Không sum per-task connection; connection metric phải ở engine level |

Kết luận INFERENCE: guard hiện tại phù hợp cho nhãn **“đang nhận / receiving”** hoặc **“response đang đọc”**. Nếu giữ nhãn `req`, cần tooltip/contract rõ: `req = active segment responses`, không phải connection/socket/stream.

---

## 3. API theo exact crate/version và giới hạn

Packet lock: reqwest 0.13.5, hyper 1.12.0, hyper-util 0.1.21, quinn 0.11.12, h3 0.0.8, h3-quinn 0.0.10.  
Tôi chưa mở docs/source exact trong lượt này; các mục dưới đây là phân loại khả năng và nguồn cần xác minh.

### 3.1 HTTP/1.1 và HTTP/2 qua reqwest/hyper/hyper-util

| Nhu cầu đo | API/khả năng giả định | Trạng thái | Giới hạn |
|---|---|---|---|
| Transport kind per response | `Response::version()` hoặc tương đương; Zed đã dùng `response.version()` | PROVIDED-EVIDENCE | Chỉ cho biết protocol của response, không phải connection count |
| Số segment planned/done | UDM planner/worker snapshot | PROVIDED-EVIDENCE | Không phải socket |
| Active response bodies | Wrapper quanh body stream/RAII guard | INFERENCE | Phải tự instrument; reqwest không bảo đảm gauge public |
| New connection attempts | Custom connector/layer wrap connect future | UNKNOWN exact API ở reqwest 0.13.5 | Connector chỉ thấy khi pool cần connection mới; không thấy reuse/idle |
| Active/idle connections per host | hyper-util pool internals hoặc custom legacy client | UNKNOWN | `pool_max_idle_per_host(8)` là cap idle, không phải số socket đang truyền |
| H2 concurrent streams | hyper http2 connection/stream hooks hoặc đếm request lifetimes | UNKNOWN | Không thể suy chắc từ response count nếu có push/settings/flow control |
| Connection draining/GOAWAY H2 | hyper http2 error/goaway hooks | UNKNOWN | Cần source exact |

Nguồn cần mở để chốt:

- `reqwest 0.13.5`: `ClientBuilder`, `Response`, connector/custom service docs/source.
- `hyper 1.12.0`: http1/http2 client connection, pool, goaway, stream APIs.
- `hyper-util 0.1.21`: `client::legacy::pool`, connector, proxy, metrics nếu có.

### 3.2 HTTP/3 qua quinn/h3/h3-quinn

| Nhu cầu đo | API/khả năng giả định | Trạng thái | Giới hạn |
|---|---|---|---|
| Connection identity ổn định | Quinn `Connection` handle hoặc internal `ConnId` gán sau handshake | INFERENCE | Không dùng remote IP làm identity duy nhất vì QUIC migration |
| Actual remote/local endpoint | Quinn `Connection::remote_address()` / `local_address()` hoặc tương đương | UNKNOWN exact | Đổi address khi migration không có nghĩa connection mới |
| Cumulative stats | Quinn `Connection::stats()` hoặc tương đương | UNKNOWN exact | Là counter tích lũy, không phải concurrent gauge |
| Stream lifecycle | Wrap h3 request streams hoặc Quinn bi/uni stream create/finish/reset | UNKNOWN exact | Cần đảm bảo không đếm retry là connection mới |
| GOAWAY/draining | h3 connection close/drain signal | UNKNOWN exact | RFC 9114 §5.2: GOAWAY là graceful shutdown, không mặc định hủy mọi request đã accepted |
| Path migration | QUIC RFC 9000 cho phép migration; Quinn exposure UNKNOWN | UNKNOWN | Không suy “nhiều path” từ nhiều remote address nếu API không cung cấp |
| H3 là UDP/QUIC | Không gọi là TCP connection | INFERENCE/DOC context | Bảng metric phải tách protocol |

Nguồn cần mở:

- `quinn 0.11.12`: `Connection`, `SendStream`, `RecvStream`, stats, path/migration APIs.
- `h3 0.0.8`: client connection, request stream, GOAWAY/close, settings.
- `h3-quinn 0.0.10`: binding stream lifecycle và connection traits.

---

## 4. GUI nên hiển thị gì khi H2/H3 multiplex hoặc connection dùng chung

### 4.1 Nguyên tắc

- Task row hiển thị thứ mà task sở hữu: transport, segment progress, active segment responses.
- Connection/stream/path là engine-level hoặc shared-resource metrics; không gán độc quyền cho một task nếu nhiều task dùng chung.
- Không cộng connection count per-task thành global.
- Nếu fallback tạo nhiều loại response trong cùng task, hiển thị transport mix hoặc transport chủ đạo kèm chi tiết, không ghi đè một nhãn duy nhất.

### 4.2 Khuyến nghị hiển thị trước mắt

| Vị trí | Dữ liệu chắc chắn hiện có | Nhãn đề xuất EN | Nhãn đề xuất VI |
|---|---|---|---|
| Row | transport + active segment responses | `HTTP/3 · 51% · 8 receiving` | `HTTP/3 · 51% · 8 đang nhận` |
| Row compact | chỉ count | `8 req` | `8 yêu cầu` |
| Detail | segments done/total + active responses | `Segments: 0/8 done · 8 receiving` | `Phân đoạn: 0/8 xong · 8 đang nhận` |
| Detail mixed transport | nếu có | `Transport: H3 5 · H2 3` | `Giao thức: H3 5 · H2 3` |
| Engine status tương lai | connection active/idle | `Connections: 2 active · 1 idle` | `Kết nối: 2 đang dùng · 1 chờ` |

Nếu thiếu dữ liệu:

- Hiển thị `—` hoặc ẩn metric.
- Không hiển thị `0` như một phép đo đã xác nhận, trừ khi guard đã được khởi tạo và endpoint báo terminal thật.

### 4.3 Snapshot transport hiện chỉ là worker vừa nhận response

Vấn đề PROVIDED-EVIDENCE: `task.transport` hiện bị cập nhật theo worker vừa nhận response.

Khuyến nghị hợp đồng:

- Task snapshot nên có `transport_counts` hoặc `active_transport_counts`:
  - H1.1 active responses
  - H2 active responses
  - H3 active responses
- Row có thể hiển thị:
  - một transport nếu tất cả active responses cùng loại;
  - `mixed` nếu nhiều loại;
  - transport của completed segments nếu không còn active.
- Detail nên giữ lịch sử phân bố transport cho completed/failed segments nếu cần chẩn đoán fallback.

---

## 5. Pool key và lane identity

### 5.1 Tách các lớp identity

| Lớp | Thuộc về | Có nên vào pool key mặc định? | Ghi chú |
|---|---|---:|---|
| Origin/authority | URL: scheme/host/port | Có | Giữ Host/SNI/cert theo origin |
| Dial endpoint | actual host/port, Alt-Svc endpoint | Có | Khác origin khi Alt-Svc đổi host/port |
| Protocol/ALPN | h3/h2/http/1.1 | Có | H3 là QUIC/UDP, không nhầm TCP |
| Proxy context | direct/proxy, proxy endpoint/auth | Có khi cần tách | Không bypass proxy theo request |
| Local source binding | interface/source IP nếu bind chủ ý | Có khi bật tính năng đó | Mặc định không bind |
| TLS session/trust partition | cert pinning, privacy partition | Tùy chính sách | Không mặc định nhân mọi ETag |
| Representation context | URL, Range, ETag, Last-Modified, Content-Encoding | Không mặc định | Thuộc task/request/assignment |
| Actual network path | local/remote address, RTT, loss | Không phải pool key cố định | Là metric/observation, dễ đổi do migration |

### 5.2 Khuyến nghị cho H3Pool hiện tại

Sự kiện PROVIDED-EVIDENCE: H3Pool key theo `origin_key(host,port)`, endpoint bind IPv4 `0.0.0.0:0`, connect resolve rồi thử addrs tuần tự, có thể có handshake đồng thời do miss cùng key.

Khuyến nghị INFERENCE:

- Pool key tối thiểu nên tách:
  - origin authority,
  - endpoint host/port,
  - protocol,
  - proxy context,
  - local bind policy nếu có.
- Single-flight per pool key để tránh duplicate handshake.
- Connection identity là internal ID của Quinn Connection sau handshake, không phải remote address.
- Validator/ETag không vào pool key mặc định; gắn vào range assignment.
- Alt-Svc phải giữ origin authority/SNI/cert theo RFC 7838 §2.1/§2.3; proxy theo request theo §2.4.  
  `https://www.rfc-editor.org/rfc/rfc7838.html#section-2.1`

---

## 6. Ma trận thực nghiệm H1.1/H2/H3

### 6.1 Điều kiện an toàn

- Dùng loopback/control server trong test process.
- H2/H3 cần TLS/ALPN; có thể dùng rustls test CA ephemeral trong harness.
- Không cài cert vào Windows trust store.
- Không tắt TLS verification của sản phẩm.
- Không gửi URL/file riêng từ ảnh ra dịch vụ ngoài.
- Log redact signed URL/token, remote identifiers nếu cần.

Trạng thái: INFERENCE; cần xác minh Windows firewall/loopback UDP behavior: UNKNOWN.

### 6.2 Ma trận ca

| # | Ca | Transport | Kỳ vọng ground truth | Metric client phải khớp |
|---:|---|---|---|---|
| 1 | Single segment active | H1.1 | 1 request/response, 1 connection có thể active | active_responses=1 |
| 2 | 8 segments sequential | H1.1 | tại mỗi thời điểm có thể 1 response, trừ khi engine song song | active_responses ≤ planned |
| 3 | 8 concurrent requests | H1.1 | server thấy 8 request; connection có thể 1 hoặc nhiều tùy keep-alive/pool | không suy 8 socket từ 8 response |
| 4 | 8 requests trên 1 H2 connection | H2 | server thấy 1 connection, 8 streams/requests | active_responses=8, connections_active=1 nếu đo được |
| 5 | Hai task dùng chung H2 connection | H2 | global connection=1; per-task request counts riêng | không sum per-task connection |
| 6 | 8 requests trên 1 H3 connection | H3 | server thấy 1 QUIC connection, 8 HTTP/3 streams | active_responses=8, streams_active=8 nếu đo được |
| 7 | Hai task dùng chung H3 connection | H3 | global connection=1 | per-task không độc quyền connection |
| 8 | H3 GOAWAY graceful | H3 | connection draining; accepted requests có thể hoàn tất | connections_draining=1, không reset mọi stream |
| 9 | Early 4xx/5xx | H1/H2/H3 | response terminal error | active_responses giảm, segment không done |
| 10 | Truncated body | H1/H2/H3 | error trước EOF | active_responses giảm, không completed |
| 11 | Cancel giữa body | H1/H2/H3 | request aborted | active_responses giảm, no duplicate count |
| 12 | Fallback H3 → H2/H1 | mixed | task có thể có transport mix | transport_counts đúng, không ghi đè single label |
| 13 | UDP blocked | H3 fail | fallback an toàn, full TLS | không plaintext downgrade |
| 14 | IPv6 unreachable | dual-stack | fallback IPv4 hoặc fail bounded | không chờ vô hạn |
| 15 | Final checksum | tất cả | file khớp/không khớp reference | completed ≠ verified nếu không checksum |

### 6.3 Công cụ/API cần thêm

- Test server H1/H2: hyper hoặc reqwest-compatible test harness.
- Test server H3: quinn + h3/h3-quinn server side.
- Cert harness: rustls + rcgen hoặc tương đương dev-only.
- Ground truth logging: server đếm accepted connections, active streams, completed requests.
- Client instrumentation: wrapper quanh `NetStack::open`, body stream, H3Pool Conn.
- Optional deep trace: ETW/WPR cho network/spin wakeup, nhưng không bắt buộc cho metric contract ban đầu.

Phần có thể làm với harness hiện hữu:

- HTTP/1.1 fixture đã có theo packet.
- H2/H3 cần thêm server/cert/ALPN setup: UNKNOWN nếu harness chưa có.

---

## 7. Phạm vi UI trước mắt và roadmap

### 7.1 Trước mắt, chỉ dùng dữ liệu đã chắc chắn

Hiển thị được ngay:

- transport kind từ response version;
- segments done/total;
- active segment responses sau guard Zed;
- speed/progress hiện có.

Chưa hiển thị như số đo thật:

- connections active/idle;
- streams active;
- network paths;
- socket count;
- per-task connection ownership.

### 7.2 Roadmap instrumentation

| Giai đoạn | Metric | Điều kiện go |
|---|---|---|
| R0 | active_segment_responses | Guard RAII đã review, fixture H1.1 pass |
| R1 | transport_counts per task | Fallback/mixed response được ghi rõ |
| R2 | H3 connections active/idle/connecting/draining | H3Pool có connection refcount/single-flight |
| R3 | H2/H1 connection approx | Custom connector đếm new connections; rõ là approximate |
| R4 | H2/H1 active/idle chính xác | hyper-util pool/legacy client instrumentation được xác minh |
| R5 | HTTP streams active | h3/quinn/hyper stream lifecycle hooks được xác minh |
| R6 | network paths | Quinn path/migration API đủ rõ; không đếm lại connection |

### 7.3 Mock text EN/VI

Row:

```text
EN: HTTP/3 · 51% · 8 receiving
VI: HTTP/3 · 51% · 8 đang nhận
```

Compact:

```text
EN: 8 req
VI: 8 yêu cầu
```

Tooltip nên nói rõ:

```text
EN: Active segment responses. Not sockets or connections.
VI: Số phản hồi phân đoạn đang đọc. Không phải socket hoặc kết nối.
```

Detail:

```text
EN: Segments: 0/8 done · 8 receiving
VI: Phân đoạn: 0/8 xong · 8 đang nhận
```

Mixed transport:

```text
EN: Transport: H3 5 · H2 3
VI: Giao thức: H3 5 · H2 3
```

Thiếu dữ liệu:

```text
EN: Connections: —
VI: Kết nối: —
```

Không dùng:

```text
EN: 0 connections
VI: 0 kết nối
```

trừ khi connection metric thật đã được bật và endpoint báo zero đáng tin.

---

## 8. Nguồn/excerpt còn thiếu để chốt API

Không cần toàn bộ repo. Cần exact excerpt/docs cho:

1. `reqwest 0.13.5`
   - `Response::version()`
   - `ClientBuilder::pool_max_idle_per_host`
   - custom connector/layer API nếu dùng
   - body stream drop/cancel semantics

2. `hyper 1.12.0`
   - http1/http2 client connection lifecycle
   - GOAWAY/close/draining signals
   - stream/request concurrency nếu expose

3. `hyper-util 0.1.21`
   - legacy pool public API hoặc lack thereof
   - connector/proxy interfaces
   - cách instrument active/idle connections nếu có

4. `quinn 0.11.12`
   - `Connection` identity/clone semantics
   - `remote_address()` / `local_address()`
   - stats cumulative vs gauge
   - stream open/accept/finish/reset APIs
   - path migration exposure

5. `h3 0.0.8` và `h3-quinn 0.0.10`
   - request stream lifecycle
   - connection close/GOAWAY/drain
   - settings/max streams nếu expose

6. UDM code excerpt
   - `NetStack::open`
   - body chunk loop
   - H3Pool `Conn`/sender lifecycle
   - task snapshot mapping sang GUI

---

## 9. Tối đa 3 quyết định cần Cino/Zed chốt

1. **Nhãn UI hiện tại**: chấp nhận hiển thị `8 receiving / 8 đang nhận` cho `active_segment_responses`, hay giữ `8 req / 8 yêu cầu` kèm tooltip định nghĩa rõ không phải socket/connection?

2. **Phạm vi connection metric cho stable**: chỉ đo H3 connections trong `H3Pool` nội bộ, hay đầu tư custom connector/hyper-util instrumentation cho H1/H2? Nếu chưa có bằng chứng API, nên hoãn nhãn connection trên UI.

3. **Test harness H2/H3 loopback**: phê duyệt dùng rustls/test CA trong process cho H2/H3, không cài cert Windows và không tắt TLS verification sản phẩm; hay chỉ giữ fixture H1.1 vàdefer H2/H3 metrics sang sau stable?