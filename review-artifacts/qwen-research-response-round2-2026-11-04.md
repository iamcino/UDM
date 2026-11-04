Dưới đây là bản sửa vòng 2 theo 10 câu hỏi của Codex. Không code, không patch, không benchmark/test mới được chạy trong lượt này. Nếu mâu thuẫn với bản trước, bản này thay thế.

Ngày đối chiếu: **2026-11-04**. Version锁 định để tham chiếu API: **Tokio 1.54.1, reqwest 0.13.5, quinn 0.11.12, h3 0.0.8, redb 4.4.0, Slint 1.6.0**.

---

## 1. Checkpoint batch an toàn với N worker ghi chung file

### Các mức progress phải tách biệt

| Mức | Ý nghĩa | Được dùng để gì |
|---|---|---|
| **live** | Byte đã nhận từ network, có thể đã ghi vào buffer/user-space hoặc file nhưng chưa flush | Hiển thị tiến độ tạm, không dùng để resume tin cậy |
| **flushed** | Byte đã được `BufWriter::flush()` / Tokio `File::flush()` đẩy xuống OS handle | Ứng viên cho checkpoint, chưa durable |
| **durable** | Byte thuộc snapshot đã được `File::sync_all()` / `FlushFileBuffers` xác nhận thành công | Có thể tin sau app crash; chưa chắc sau power loss nếu storage không có bảo vệ |
| **persisted** | Range đã được commit thành công trong redb WriteTransaction với durability đã chọn | Đơn vị duy nhất được dùng để resume cross-process |

Bất biến an toàn:

```text
persisted ⊆ durable ⊆ flushed_at_snapshot_time
live có thể > flushed
DB không bao giờ chứa range chưa được sync thành công
```

### Ai chụp snapshot

**Coordinator/engine**, không phải từng worker. Worker chỉ báo `flushed_offset` theo epoch. Lý do: checkpoint phải là một lát cắt nhất quán của nhiều segment; nếu mỗi worker tự commit, DB có thể chứa tổ hợp range không cùng thời điểm.

### Giao thức checkpoint batch khả thi

1. Coordinator mở checkpoint epoch `E`.
2. Thu thập `flushed_offset` hiện tại của các worker/segment đang hoạt động.
3. Tạo snapshot chỉ chứa các range kết thúc `<= flushed_offset` đã thu.
4. **Không đọc offset mới sau khi bắt đầu sync** để đưa vào snapshot. Byte ghi thêm sau snapshot có thể được sync, nhưng không được commit vào checkpoint `E`.
5. Sync file:
   - Khuyến nghị v1: **một write handle duy nhất** cho `.part`; worker gửi byte qua channel. Điều này tránh mơ hồ semantics nhiều handle.
   - Nếu bắt buộc nhiều handle cùng file: phải sync tất cả handle đã ghi dirty, hoặc có test chứng minh `FlushFileBuffers` trên một handle flush buffer của các handle khác. Chưa xác minh điều này trong lượt này.
6. Nếu sync thành công, commit đúng snapshot `E` vào redb.
7. Nếu sync hoặc DB commit lỗi, không có persisted checkpoint mới. Byte extra trên file vẫn có thể tồn tại nhưng không được tin.

### Vì sao DB không thể đi trước dữ liệu được sync

Nếu DB commit trước sync, process kill có thể để lại trạng thái:

```text
DB nói range đã xong
file/OS cache chưa chắc đã đẩy xuống storage
```

Sau restart, UDM có thể bỏ qua range đó và tạo file thiếu byte. Thứ tự an toàn là:

```text
flush dữ liệu → sync dữ liệu → commit metadata của đúng dữ liệu đã sync
```

redb commit chỉ atomic trong DB; nó không atomic với file `.part`. File sync và DB commit là hai hàng rào khác nhau.

### Resume từ checkpoint

- Chỉ dùng `persisted` ranges.
- Byte ngoài persisted bị coi là untrusted; phải re-request hoặc overwrite theo range.
- Nếu `.part` ngắn hơn persisted range, invalidate phần vượt EOF.
- Nếu `.part` cùng kích thước nhưng nội dung bị thay, checkpoint crash-safe không phát hiện được; cần local digest hoặc final checksum, xem câu 3.

### Batch sync có được không

Có. Không cần sync sau từng chunk. Có thể gom nhiều segment/chunk vào một checkpoint. Tradeoff:

- Checkpoint thưa: ít sync hơn, nhanh hơn, nhưng sau crash phải tải lại nhiều hơn.
- Checkpoint chặt: an toàn tiến độ hơn, nhưng tăng I/O và độ phức tạp.

Chi phí thực tế của `sync_all` theo chunk size và frequency phải đo trên HDD/SSD/NVMe; chưa có con số mặc định.

Nguồn:
- Tokio 1.54.1 `File::flush` / `File::sync_all`: `https://docs.rs/tokio/1.54.1/tokio/fs/struct.File.html`
- redb 4.4.0 `Durability` / `WriteTransaction`: `https://docs.rs/redb/4.4.0/redb/enum.Durability.html`, `https://docs.rs/redb/4.4.0/redb/struct.WriteTransaction.html`
- Microsoft `FlushFileBuffers`: `https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-flushfilebuffers`

---

## 2. Process kill, OS crash, mất điện, chỉnh sửa file từ process khác

### Phân biệt

| Sự kiện | Cái gì còn/mất | UDM test được gì | Không chứng minh được gì |
|---|---|---|---|
| **Process kill** / panic / `TerminateProcess` | OS còn sống; kernel/file cache có thể còn | App không phụ thuộc in-memory state; DB/file reconciliation; resume không dùng live/flushed chưa persisted | Power loss, BSOD, device cache, external file modification |
| **OS crash / BSOD** | Volatile OS cache mất | Chỉ dữ liệu đã sync và storage bền còn lại; cần startup reconciliation | Không test được bằng process kill thông thường |
| **Mất điện** | Thêm rủi ro device write cache không có power-loss protection | `FlushFileBuffers` không tự bảo đảm physical media trong mọi phần cứng | Không thể hứa “zero data loss” tuyệt đối nếu storage không có bảo vệ |
| **Process khác sửa/xóa/khóa file** | Xảy ra lúc UDM đang chạy hoặc sau khi đóng handle | Share mode, retry, error state, final checksum có thể phát hiện một phần | Process kill không mô phỏng được AV/indexer/backup can thiệp |

### Test kill bắt buộc

Kill tại các mốc:

1. Trước `flush`.
2. Sau `flush`, trước `sync_all`.
3. Sau `sync_all`, trước DB commit.
4. Sau DB commit.
5. Trong lúc rename.
6. Trong lúc checksum/verify.
7. Khi nhiều segment song song đang ghi.

Kỳ vọng:

- Không file nào được mark `Completed` nếu thiếu persisted range.
- Range chưa persisted phải được tải lại hoặc ghi đè an toàn.
- DB không được chứa range chưa sync.
- Startup reconciliation phải dọn orphan temp/state mà không làm task đã remove tái xuất hiện.

### Giới hạn phải công bố

Không nên hứa tuyệt đối:

- chống mất điện ở mọi thiết bị;
- chống file bị process ngoài sửa sau khi UDM đã đóng handle;
- chống lỗi FS/driver/storage;
- chống thay đổi nội dung `.part` cùng kích thước nếu không có local digest/checksum.

Nguồn:
- Microsoft `FlushFileBuffers`: remarks về buffering, persistent media, unbuffered I/O.
- redb 4.4.0 docs: durability là của DB transaction, không bao gồm file tải bên ngoài.

---

## 3. `.part` bị thay cùng kích thước: ETag không phát hiện local corruption

### Vì sao ETag không đủ

Strong ETag là định danh representation phía server. Nó trả lời câu hỏi:

```text
Server có còn đang phục vụ cùng một representation không?
```

Nó không trả lời:

```text
File .part trên đĩa local có còn đúng byte mà UDM đã ghi không?
```

Nếu một process khác thay nội dung `.part` nhưng giữ nguyên kích thước, ETag phía server không đổi. UDM có thể tiếp tục resume và ghép byte local đã hỏng với byte mới, nếu không có digest local hoặc checksum tham chiếu.

### Hai chính sách

#### A. Có checksum tham chiếu đáng tin

- Final checksum là bắt buộc để báo “khớp toàn vẹn”.
- Muốn phát hiện hỏng sớm, checkpoint nên lưu digest per-segment hoặc per-range đã persisted.
- Trước khi reuse persisted range sau restart, có thể verify digest đó; nếu mismatch, invalidate range và tải lại.
- Nếu chỉ có final checksum, lỗi local corruption chỉ được phát hiện ở cuối; không chỉ ra vùng hỏng.
- “Do nhà phát hành cung cấp” chỉ được nói khi thật sự có nguồn tham chiếu đáng tin.

#### B. Không có checksum tham chiếu

- Không thể bảo đảm toàn vẹn local `.part`.
- Khuyến nghị an toàn cho v1:
  - chặn automatic cross-restart resume, hoặc
  - discard `.part` và tải lại, hoặc
  - cho best-effort resume nhưng cảnh báo rõ: “không bảo đảm toàn vẹn; chỉ tiếp tục nếu bạn chấp nhận rủi ro”.
- Không hiển thị trạng thái “verified” khi không có checksum.

### Tài nguyên đổi trong cùng process

Không được suy diễn “cùng session là an toàn”. Server có thể đổi representation giữa hai request trong cùng process UDM. Do đó:

- Mỗi response 206 phải khớp validator/Content-Range kỳ vọng.
- Nếu server trả 200 cho request Range, phải coi là full representation mới; không append.
- Nếu không có strong validator, không thể biết liệu bytes cũ và bytes mới thuộc cùng một representation.

Nguồn:
- RFC 9110 §13.1.5 If-Range, §15.3.7 206 Partial Content, §10.2.2 Content-Range.
- RFC 9110 §8.8.2.2 validators.

---

## 4. Bảng If-Range, 200/206/416, strong/weak ETag, Last-Modified

| Tình huống | Có được gửi `If-Range` không | Response kỳ vọng | Hành động UDM | Nguồn |
|---|---:|---|---|---|
| Có strong ETag, client/server có thể xác nhận là strong validator | Có, dùng entity-tag | `206` nếu representation không đổi | Kiểm tra `Content-Range`: unit `bytes`, first/last pos khớp request, instance-length khớp total kỳ vọng; chấp nhận range | RFC 9110 §13.1.5, §15.3.7, §10.2.2 |
| Có strong ETag nhưng server trả `200` | Đã gửi điều kiện | `200` nghĩa là representation đã đổi hoặc server không hỗ trợ conditional range | Không append vào `.part` cũ; restart/replace theo chính sách | RFC 9110 §13.1.5, §6.4.1 |
| Chỉ có weak ETag (`W/...`) | **Không** | Không có cơ sở an toàn để conditional resume | Coi như không có validator mạnh; restart hoặc block automatic resume | RFC 9110 §13.1.5: không dùng If-Range với entity-tag không thể xác nhận strong |
| Không có ETag, có Last-Modified đủ điều kiện strong validator | Có, dùng HTTP-date | `206` nếu date khớp; `200` nếu đổi | Xử lý như strong ETag; vẫn phải kiểm tra `Content-Range` | RFC 9110 §13.1.5, §8.8.2.2 |
| Last-Modified không đủ điều kiện strong validator | Không nên dùng làm If-Range an toàn | Không có bảo đảm representation không đổi | Restart hoặc block automatic resume | RFC 9110 §8.8.2.2 |
| Validator từng có nhưng nay biến mất/không lưu được | Không | Không thể xác nhận cùng representation | Không append mù; restart hoặc cảnh báo risk | RFC 9110 §13.1.5 |
| Response `206` nhưng `Content-Range` sai unit/sai khoảng/sai total | Đã request range | Invalid partial response | Fail range, không ghi vào persisted checkpoint; retry hoặc restart | RFC 9110 §10.2.2, §15.3.7 |
| Response bị truncate, thiếu byte so với `Content-Range`/`Content-Length` | Đã request range | Invalid response | Không coi là hoàn tất chunk; invalidate buffer/range đang ghi | RFC 9110 §6.4, §15.3.7 |
| Response `416 Range Not Satisfiable` | Có thể đã request range vượt total | `416` | Nếu start == total已知 và mọi persisted range đã覆盖 file, có thể finalize. Ngược lại, lỗi resume; không đoán total mới | RFC 9110 §15.5.17 |

### Điểm sửa so với bản trước

- Weak ETag không được dùng trong `If-Range`.
- Không phải mọi `Last-Modified` đều đủ; chỉ khi nó thỏa điều kiện strong validator.
- `200` trả về cho request range là tín hiệu phải restart/replace, không phải append.
- `416` chỉ được dùng để finalize khi đã có bằng chứng persisted coverage, không suy luận từ lỗi.

---

## 5. Tách ngân sách connection, in-flight request/stream, buffer cho H1/H2/H3

Không thể dùng một con số “per-origin” chung cho H1/H2/H3 vì đơn vị khác nhau.

| Protocol | Connection | In-flight request | Stream | Buffer |
|---|---|---|---|---|
| H1 | TCP/TLS socket | Thường 1 request/connection nếu tắt pipelining | Không có stream multiplex như H2/H3 | read buffer per connection + request body buffer |
| H2 | TCP/TLS connection | Nhiều request có thể multiplex |受 giới hạn bởi `SETTINGS_MAX_CONCURRENT_STREAMS` của server và client | per-stream buffer + connection flow-control window |
| H3 | QUIC connection | Nhiều request có thể multiplex |受 giới hạn bởi MAX_STREAMS/flow control của QUIC và server | per-stream buffer + QUIC connection flow-control |

### Ngân sách phải tách thành 4 lớp

1. **Connection budget**: số socket/QUIC connection per origin/global.
2. **Request budget**: số byte-range request đang in-flight per task/origin/global.
3. **Stream budget**: với H2/H3, số concurrent streams per connection; không mặc định bằng connection budget.
4. **Buffer budget**:
   ```text
   connections × read_buffer
   + streams × chunk_buffer
   + BufWriter disk buffer
   + hash buffer
   + UI/model overhead
   ```

### Không đặt số mặc định chưa đo

Bỏ các con số kiểu 2–4, 4–8, 16–32 làm mặc định. Thay bằng phép đo:

- Server local kiểm soát được.
- Thang concurrency: 1, 2, 4, 8 request/origin; có thể thêm 16 nếu cần.
- Thang chunk size: ví dụ 256 KiB, 1 MiB, 4 MiB, 8 MiB; chỉ作为 điều kiện đo, không phải mặc định.
- Đo:
  - goodput,
  - tail latency,
  - error/timeout/429,
  - CPU normalized,
  - Private Bytes,
  - handle/thread count,
  - logical I/O bytes/sec,
  - UI responsiveness.

Chọn cap tại điểm:

```text
lợi ích biên giảm rõ
hoặc lỗi/tail stall tăng
hoặc RAM/CPU vượt ngân sách chấp nhận được sau baseline
```

Nguồn version-specific chưa kiểm chứng trong lượt này: behavior thực tế của reqwest 0.13.5, quinn 0.11.12, h3 0.0.8 về pool, stream limit, proxy, timeout. Cần đọc source/docs đúng version trước khi chốt.

---

## 6. Mô hình BLAKE3 song song: đơn vị concurrency và cách đọc file

### Đơn vị phải rõ

| Đơn vị | Nghĩa |
|---|---|
| **hash_job** | Một lần tính digest cho một file hoặc một segment |
| **cpu_worker** | Thread thực hiện update/finalize hash |
| **read_stream** | Handle đọc byte từ file/storage |
| **memory_buffer** | Dữ liệu đã nằm trong RAM, không còn disk I/O |

### Các trường hợp khác nhau

#### A. Final re-read sequential

- Một `read_stream`, một hoặc một vài thread prefetch, nhưng hasher phải nhận byte theo đúng thứ tự canonical.
- Dễ chứng minh nhất cho v1.
- Trên HDD gần như tuần tự; trên SSD/NVMe cũng ổn.

#### B. Parallel hash trên memory buffer

- Nhiều `cpu_worker` hash các chunk của cùng một buffer đã nằm trong RAM.
- Không tạo disk I/O.
- Chỉ có lợi khi CPU là bottleneck và input đã có sẵn trong bộ nhớ.
- Phải dùng API BLAKE3 hỗ trợ tree/parallel đúng chuẩn; không tự combine digest segment tùy tiện.

#### C. Nhiều file hash song song

- Nhiều `hash_job`/`read_stream` song song.
- Có thể tăng CPU utilization, nhưng cũng tăng I/O queue.
- Trên HDD: nhiều file đọc song song có thể gây seek contention, chậm hơn sequential.
- Trên SSD/NVMe: có thể tốt hơn nếu I/O random không bão hòa.

#### D. Đọc segment song song và hash độc lập

- Không mặc định tạo ra whole-file digest chuẩn.
- BLAKE3 là tree hash; chỉ an toàn khi dùng API chính thức với chunk boundaries và combine đúng ngữ nghĩa.
- Tránh đề xuất “ghép digest segment thành digest toàn file” nếu không xác minh API version đang dùng.

### Khuyến nghị v1

- Mặc định: final re-read sequential hoặc hash từ buffer đã có.
- Bật parallel chỉ sau khi đo:
  - CPU saving,
  - I/O contention,
  - RAM overhead,
  - correctness của API BLAKE3 version đang dùng.
- Không mặc định multi-core hash = random disk I/O.

Chưa xác minh: version `blake3` đang dùng có API parallel/tree phù hợp hay không; không giả định.

---

## 7. Alt-Svc: authority, SNI, certificate, proxy và fallback

### Cùng host, khác port

Ví dụ:

```text
origin: https://www.example.com:443
alt:    h3=":8443"
```

Quy tắc:

- Connect tới `www.example.com:8443`.
- SNI phải là origin host: `www.example.com`.
- Certificate phải validate cho origin host, không phải chỉ vì nó validate cho alternative host.
- `Host` / HTTP `:authority` vẫn là origin.
- Có thể gửi `Alt-Used` theo RFC 7838 §5, nhưng không thay đổi origin semantics.

### Khác host

Ví dụ:

```text
origin: https://www.example.com
alt:    h3="alt.example.net:443"
```

Quy tắc:

- Client phải có “reasonable assurances” rằng alternative service thuộc kiểm soát của origin, theo RFC 7838 §2.1.
- Với TLS, certificate phải chứng minh authority cho origin host; không chấp nhận chỉ vì cert khớp `alt.example.net`.
- SNI vẫn là origin host, theo RFC 7838 §2.3.
- Nếu protocol không có cơ chế bảo đảm, ví dụ h2c cho origin https, không dùng alternative đó.

### Proxy theo request

RFC 7838 §2.4:

```text
A client configured to use a proxy for a given request SHOULD NOT
directly connect to an alternative service for this request, but
instead route it through that proxy.
```

Nghĩa là:

- Proxy được đánh giá theo request, không phải theo sự tồn tại chung của system proxy.
- Không bypass proxy để đi trực tiếp tới Alt-Svc.
- Nếu request không qua proxy, có thể dùng Alt-Svc nếu thỏa TLS/authority rules.
- Nếu request qua proxy, v1 nên thận trọng: chỉ dùng Alt-Svc khi proxy path được xác minh hỗ trợ; nếu không, bỏ qua Alt-Svc cho request đó.

### Fallback hợp lệ vs bỏ qua xác minh TLS

Fallback hợp lệ:

- H3 handshake fail → thử H2/H1 tới origin hoặc alternative khác.
- Vẫn full TLS verification.
- Vẫn kiểm tra certificate cho origin.
- Vẫn giữ đúng scheme `https`.
- Không dùng weak validator để giả vờ an toàn.

Fallback không hợp lệ:

- Bỏ qua certificate error.
- Downgrade `https` sang `http`.
- Accept cert chỉ khớp alternative host mà không khớp origin.
- Đi trực tiếp né proxy khi request được cấu hình proxy.
- Giữ cố gắng H3 vô hạn khi UDP blocked/proxy không hỗ trợ.

Nguồn: RFC 7838 §2.1, §2.3, §2.4, §5, §9.2, §9.3.

---

## 8. Sửa quy trình đo: counter, đơn vị, raw samples, p95, WAN impairment

### Counter path cần kiểm tra trên máy đích

| Mục | Counter gợi ý | Interpretation | Caveat |
|---|---|---|---|
| RAM private | `Process\Private Bytes` | Bộ nhớ private committed | Không phải resident |
| RAM resident private | `Process\Working Set - Private` | Trang resident private | Tránh `Working Set` thô vì gồm shared |
| Handle | `Process\Handle Count` | Leak handle/file/socket | Cần baseline |
| Thread | `Process\Thread Count` | Thread leak | Nên ổn định khi idle |
| CPU process | `Process\% Processor Time` | Thời gian thread process chạy | Phải ghi rõ % của tổng CPU hay chuẩn hóa theo logical core |
| Logical I/O | `Process\IO Data Bytes/sec`, `Process\IO Read/Write Operations/sec` | I/O do process phát ra | Có thể hit cache; không phải physical disk |
| Physical disk | `PhysicalDisk\Disk Bytes/sec`, `Avg. Disk Queue Length`, `Split I/O/sec` | I/O vật lý hệ thống | Khó gắn trực tiếp với một process; cần ETW để attribute |
| Context switch | `Thread\Context Switches/sec` aggregate hoặc ETW | Activity scheduling | Không giả định `Process\Context Switches/sec` luôn khả dụng |
| Wakeup | ETW Thread Provider / ReadyThread hoặc proxy bằng context switch | Polling/animation cost | Counter chỉ là proxy |

### Đơn vị CPU

- Nếu dùng `Process\% Processor Time`, báo cáo cả:
  - raw %,
  - normalized % theo một logical CPU, ví dụ `raw / logical_processors`,
  - số logical CPU của máy test.
- Không so cross-machine để kết luận UDM nhanh/chậm.

### Logical vs physical I/O

- `Process\IO Data Bytes/sec` là logical I/O do process issue.
- Nó không chứng minh byte đã xuống physical media.
- Physical I/O phải dùng `PhysicalDisk` counters hoặc ETW FileIo.
- Để chứng minh durability, vẫn cần `sync_all`/`FlushFileBuffers` và test crash/power-loss rig riêng.

### Raw samples và p95

- Lưu toàn bộ sample, ví dụ 1 giây/lần, thành CSV/JSON.
- Không chỉ báo median/p95 rút gọn.
- Định nghĩa rõ:
  - p95 trong một run: percentile của các sample trong run đó;
  - p95 across runs: có thể là median của per-run p95, nhưng phải ghi rõ.
- 5–10 lần chạy chỉ mang tính mô tả; độ tin cậy thống kê thấp.
- Muốn kết luận tail latency, cần nhiều sample hơn hoặc ETW trace.

### Localhost không thay WAN

Test tối thiểu phải tách:

- LAN/localhost: loại biến số network, đo server/client behavior.
- WAN impairment có kiểm soát: RTT, loss, bandwidth cap, MTU/MSS nếu cần.
- Nếu chưa có network emulator, phải ghi rõ kết quả chỉ áp dụng cho LAN, không cam kết WAN.

Điều kiện đo WAN gợi ý, chỉ作为 test matrix:

```text
RTT thấp/trung bình/cao
loss 0%, 0.1%, 1%
bandwidth cap
UDP blocked
proxy bật/tắt
```

Không biến các con số này thành mặc định sản phẩm.

---

## 9. Versioned source cho tối đa 5 khuyến nghị quan trọng

### 1. Checkpoint: phân biệt flush và sync

- Tokio 1.54.1 `File::flush`:
  `https://docs.rs/tokio/1.54.1/tokio/fs/struct.File.html#method.flush`
- Tokio 1.54.1 `File::sync_all`:
  `https://docs.rs/tokio/1.54.1/tokio/fs/struct.File.html#method.sync_all`

Chưa xác minh: semantics nhiều handle cùng file trên Windows 11; cần test hoặc thiết kế single-writer.

### 2. DB durability: redb commit không atomic với file tải

- redb 4.4.0 `Durability`:
  `https://docs.rs/redb/4.4.0/redb/enum.Durability.html`
- redb 4.4.0 `WriteTransaction::set_durability`:
  `https://docs.rs/redb/4.4.0/redb/struct.WriteTransaction.html#method.set_durability`

Đã ghi nhận từ Codex: WriteTransaction mặc định Immediate theo source local 4.4.0. Chưa đo chi phí commit theo tần suất checkpoint.

### 3. HTTP resume safety: If-Range, 206, 416, Content-Range, validators

- RFC 9110 §13.1.5 If-Range:
  `https://www.rfc-editor.org/rfc/rfc9110.html#section-13.1.5`
- RFC 9110 §15.3.7 206 Partial Content:
  `https://www.rfc-editor.org/rfc/rfc9110.html#section-15.3.7`
- RFC 9110 §15.5.17 416 Range Not Satisfiable:
  `https://www.rfc-editor.org/rfc/rfc9110.html#section-15.5.17`
- RFC 9110 §10.2.2 Content-Range:
  `https://www.rfc-editor.org/rfc/rfc9110.html#section-10.2.2`
- RFC 9110 §8.8.2.2 Validators:
  `https://www.rfc-editor.org/rfc/rfc9110.html#section-8.8.2.2`

### 4. Alt-Svc authority/SNI/proxy

- RFC 7838 §2.1 Host Authentication:
  `https://www.rfc-editor.org/rfc/rfc7838.html#section-2.1`
- RFC 7838 §2.3 Requiring SNI:
  `https://www.rfc-editor.org/rfc/rfc7838.html#section-2.3`
- RFC 7838 §2.4 Using Alternative Services, proxy rule:
  `https://www.rfc-editor.org/rfc/rfc7838.html#section-2.4`
- RFC 7838 §9.2/§9.3 security considerations:
  `https://www.rfc-editor.org/rfc/rfc7838.html#section-9.2`

### 5. Windows file flush semantics

- Microsoft `FlushFileBuffers`:
  `https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-flushfilebuffers`

Chưa xác minh: không chọn unbuffered I/O cho UDM chỉ vì doc nhắc tới; phải đo và đánh giá độ phức tạp.

### Mục chưa thực sự xác minh trong lượt này

- reqwest 0.13.5 / quinn 0.11.12 / h3 0.0.8: Happy Eyeballs mức nào, proxy behavior, Alt-Svc handling, timeout thực tế.
- redb 4.4.0: chi phí `Durability::Immediate` theo workload checkpoint.
- BLAKE3 version đang dùng: API parallel/tree có phù hợp không.
- Slint 1.6.0 + tray crate ứng viên: event loop bridge, idle CPU, Explorer restart.
- Nhiều handle cùng file + `FlushFileBuffers`: cần test Windows 11 cụ thể.

---

## 10. Tối đa 5 release gates và tối đa 5 mục hoãn

### 5 release gates có bằng chứng cụ thể

| Gate | Bằng chứng cần có | Tiêu chí đạt |
|---|---|---|
| **1. Crash-safe checkpoint/resume** | Test kill trước/sau flush, trước/sau sync, trước/sau DB commit; log DB/file; nhiều segment song song | Không persisted range nào chưa sync; không completed file thiếu byte; uncommitted bytes được re-download/overwrite an toàn |
| **2. HTTP validator/range safety** | Recorded HTTP transactions cho 200/206/416, strong/weak ETag, Last-Modified, resource change mid-process | Không append sau 200; không dùng weak ETag cho If-Range; 206 phải khớp Content-Range; no/weak validator block automatic cross-restart resume hoặc cảnh báo rõ |
| **3. Integrity disclosure** | Test checksum khớp/không khớp, bare 64-hex, SHA-256/BLAKE3/SHA-512/MD5/SHA-1 | Không báo verified khi không có reference; algorithm được chọn rõ; read-back hash chỉ được mô tả là kiểm tra nội dung quan sát qua filesystem, không phải power-loss/authenticity |
| **4. Measurement baseline** | Harness lặp lại trên Windows 11 target build; raw samples CPU/RAM/logical I/O/handles/threads idle window/tray/active | Không có idle regression không giải thích được; ngân sách tài nguyên được chốt từ baseline, không từ giả thuyết |
| **5. H1/H2/H3 reliability/fallback** | Test UDP blocked, ALPN fail, cert invalid, proxy per request, Alt-Svc same-host/different-host | Giữ HTTP/3 hiện có khi an toàn; fallback không bỏ qua TLS verification; không bypass proxy; không downgrade https sang http |

### 5 mục hoãn sau stable

1. Full Happy Eyeballs v2 và xử lý Alt-Svc cross-host nâng cao.
2. Adaptive concurrency/auto-tuning.
3. Parallel BLAKE3/tree/incremental phức tạp cho nhiều segment.
4. Dynamic accent cho pinned taskbar icon, icon cache live update, rich notification.
5. Signature trust chain đầy đủ, updater, non-Windows, FastCDC/dedup.

### Các quyết định chưa được chốt

- Close-to-tray mặc định: chưa chốt.
- Đổi ngôn ngữ có cần restart: chưa chốt.
- Ngoại lệ registry cho installer: chưa được phép; giữ quy ước no-registry hiện hành cho tới khi chủ dự án/Codex quyết định.
- HTTP/3 không bị loại bỏ; chỉ hoãn phần HEv3 đầy đủ và các behavior chưa có bằng chứng.

---

## Tóm tắt sửa nhanh

- Checkpoint có thể batch, nhưng snapshot phải chụp trước sync và commit sau sync thành công.
- DB không được đi trước dữ liệu đã sync; redb durability không atomic với file `.part`.
- Process kill không chứng minh power-loss safety.
- ETag không phát hiện local corruption cùng kích thước.
- Weak ETag không được dùng trong `If-Range`; Last-Modified chỉ đủ khi là strong validator.
- Connection/request/stream/buffer phải tách đơn vị theo H1/H2/H3.
- BLAKE3 parallel phải rõ là CPU worker, read stream, memory buffer hay multi-file; không tự combine segment digest.
- Alt-Svc phải giữ origin identity: SNI/cert/authority theo origin; proxy theo request; fallback không được bỏ qua TLS verification.
- Đo lường phải dùng raw samples, counter khả dụng, phân biệt logical/physical I/O, và không suy WAN từ localhost.
- Release gate ưu tiên toàn vẹn/resume/validator/integrity/measurement/fallback; hoãn adaptive, HEv3 đầy đủ, parallel hash phức tạp, shell icon động, signature chain, updater, OS khác.
