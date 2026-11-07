Chấp nhận ba định hướng của Cino. Tôi điều chỉnh hợp đồng nghiên cứu thành hướng sau, vẫn giữ ràng buộc: không code, không QA PASS giả, không đặt ngân sách chưa đo.

## 1. Nguyên tắc hiển thị đã chốt

- Người dùng thấy **kết nối thật**, không thấy chi tiết kỹ thuật như HTTP stream, QUIC stream, socket, thread.
- Một kết nối HTTP/2 hoặc HTTP/3/QUIC có thể mang nhiều segment/request đồng thời: **vẫn tính là 1 kết nối**.
- Metric chính nên ở cấp **toàn engine**, không gán khống một connection cho từng task nếu nhiều task dùng chung.
- Nhãn “luồng” dễ nhầm với stream/thread. Khuyến nghị dùng:
  - **kết nối** = connection
  - **đang nhận** = active segment responses
  - **phân đoạn** = segments

## 2. Hợp đồng metric revised

| Metric | Đơn vị | Ý nghĩa người dùng | Khi nào tăng | Khi nào giảm | Không được nhầm |
|---|---:|---|---|---|---|
| `active_connections` | count | Số kết nối đang thực sự được dùng | Connection có ít nhất một request/response đang hoạt động | Request/response cuối kết thúc, error, cancel, connection đóng | Không phải segment, stream, socket idle |
| `max_connections` | count | Trần kết nối engine cho phép | Do policy/engine công bố | Khi policy thay đổi | Không lấy `pool_max_idle_per_host(8)` làm trần active connection |
| `idle_connections` | count | Kết nối giữ sẵn, chưa truyền | Connection vào pool/idle | Bị acquire hoặc đóng | Không tính vào `active_connections` |
| `connecting_connections` | count | Đang handshake, chưa dùng | Bắt đầu connect | Handshake xong hoặc fail | Không phải active |
| `draining_connections` | count | Đang đóng graceful, không nhận request mới | Nhận GOAWAY/close signal | Đóng hẳn | GOAWAY không mặc định hủy mọi stream đang accepted |
| `active_segment_responses` | count | Số phân đoạn đang nhận dữ liệu | Response segment hợp lệ bắt đầu đọc body | Body xong, lỗi, cancel, drop | Không phải connection |
| `completed_segments` | count | Số phân đoạn đã xong | Worker xác nhận dữ liệu/EOF hợp lệ | Không giảm trừ reset task | Không phải durable checkpoint |
| `planned_segments` | count | Tổng phân đoạn kế hoạch | Planner tạo range | Task cancel/rebuild | Không phải request đồng thời |

### Ràng buộc quan trọng

- `pool_max_idle_per_host(8)` trong reqwest chỉ là giới hạn idle pool, **không phải số socket đang truyền**, cũng không tự động là `max_connections`.  
  Trạng thái: PROVIDED-EVIDENCE từ packet.
- Nếu engine chưa có policy `max_connections` rõ ràng, UI không nên hiển thị `/8` giả định. Có thể hiển thị:
  - `Kết nối: 3` khi chưa có trần, hoặc
  - `Kết nối: 3/—` nếu muốn giữ dạng ratio, nhưng không được suy từ idle pool.
- Khi có `max_connections` do engine công bố, mới hiển thị `active/max`.

## 3. Tiêu chí theo từng transport

| Transport | Cách tính `active_connections` | Ghi chú |
|---|---|---|
| HTTP/1.1 | Một TCP/TLS connection đang phục vụ ít nhất một request/response đang hoạt động | Nhiều segment tuần tự có thể dùng lại 1 connection; không suy 8 segment = 8 connection |
| HTTP/2 | Một TCP/TLS connection multiplex nhiều stream/request | 8 segment trên 1 connection = 1 active connection |
| HTTP/3/QUIC | Một QUIC connection | Nhiều HTTP/3 streams/segments = 1 connection; QUIC path migration không được tính là connection mới |
| Mixed fallback | Đếm theo protocol thật của connection | Không gộp H1/H2/H3 thành một nhãn mơ hồ; có thể hiển thị breakdown |

### Connection identity

- H1/H2: identity nên là connection object/pool entry, không phải remote IP đơn thuần.
- H3: identity là Quinn `Connection` internal ID hoặc handle ổn định, không phải remote address, vì QUIC có thể migration.
- Retry cùng segment không được tạo connection count mới nếu dùng lại connection.
- Connection dùng chung nhiều task chỉ được tính một lần ở cấp global.

## 4. UI nên hiển thị gì

### Mức khuyến nghị cho stable

#### Status bar / sidebar toàn engine

EN:

```text
Connections: 3/8
H3 2 · H2 1 · H1 0
```

VI:

```text
Kết nối: 3/8
H3 2 · H2 1 · H1 0
```

Nếu chưa có `max_connections`:

```text
Kết nối: 3
```

Hoặc:

```text
Kết nối: 3/—
```

Không hiển thị:

```text
Kết nối: 0/8
```

trừ khi metric connection thật đã được bật và endpoint báo zero đáng tin.

#### Hàng tải

Không nên hiển thị connection per-task nếu task có thể dùng chung connection. Hàng tải nên giữ:

```text
HTTP/3 · 51% · 85,9 MB/s
```

hoặc nếu muốn hiển thị activity kỹ thuật nhẹ:

```text
HTTP/3 · 51% · 8 đang nhận
```

VI:

```text
HTTP/3 · 51% · 8 đang nhận
```

Không dùng:

```text
0/8 conn
8/9 conn
```

vì nhãn `conn` cũ đang nhầm segment/response thành connection.

#### Task detail

Có thể hiển thị chi tiết hơn:

```text
Phân đoạn: 0/8 xong · 8 đang nhận
Giao thức: HTTP/3
Kết nối dùng chung: có thể — nếu chưa đo
```

Nếu sau này có per-task connection ownership rõ:

```text
Kết nối task này: 1/2
```

Nhưng chỉ khi engine chứng minh task đó sở hữu connection, không suy từ segment count.

## 5. Test H2/H3 bằng rustls/test CA

Chấp nhận hướng: dùng **rustls + test CA in-process** cho H2/H3 loopback.

Điều kiện an toàn:

- CA chỉ sống trong test process.
- Không cài cert vào Windows trust store.
- Không tắt TLS verification của sản phẩm.
- Test client/server có thể dùng rustls config riêng trust test CA.
- Production client vẫn dùng hệ thống trust bình thường.
- Không gửi URL/tên file thật từ ảnh ra dịch vụ ngoài.
- Log redact signed URL/token nếu có.

### Ma trận test tối thiểu

| Ca | Ground truth server | Kỳ vọng client metric |
|---|---|---|
| 8 segment H1.1 tuần tự, keep-alive reuse | 1 connection, nhiều request nối tiếp | `active_connections` có thể 1; `active_segment_responses` ≤ 1 nếu tuần tự |
| 8 segment H1.1 đồng thời | server thấy nhiều connection/request | không suy 8 connection nếu pool/reuse khác; phải đối chiếu server log |
| 8 segment H2 trên 1 connection | 1 TCP/TLS connection, 8 streams | `active_connections=1`, `active_segment_responses=8` |
| 8 segment H3 trên 1 QUIC connection | 1 QUIC connection, 8 HTTP/3 streams | `active_connections=1`, `active_segment_responses=8` |
| Hai task dùng chung H2/H3 connection | global connection=1 | không cộng connection per-task thành 2 |
| H3 GOAWAY graceful | connection draining, accepted requests có thể xong | `draining_connections=1`, không reset mọi stream |
| Cancel giữa body | request aborted | active response/connection giảm đúng, không leak count |
| Truncated body | error trước EOF | segment không completed, metric terminal giảm |
| Fallback H3 → H2/H1 | transport mix | global breakdown đúng, không ghi đè single label |
| QUIC path migration, nếu harness làm được | cùng connection, remote/local address đổi | `active_connections` không tăng giả |

### Evidence cần thu

- Server log: accepted connections, active streams, completed requests, GOAWAY/close.
- Client metric snapshot: active/idle/connecting/draining connections, active responses, completed segments.
- Raw samples, không chỉ median.
- Không gọi fixture H1.1 là proof cho H2/H3.
- Runtime: NOT RUN cho đến khi Zed/Codex chạy harness.

## 6. Điểm còn UNKNOWN trước khi code

Cần Zed/Codex xác minh exact API ở version lock:

- reqwest 0.13.5: cách expose hoặc hook connection active/idle; custom connector có đủ không.
- hyper 1.12.0 / hyper-util 0.1.21: pool metrics, connector instrumentation, GOAWAY/draining signals.
- quinn 0.11.12: connection identity, stats, path migration exposure, stream lifecycle.
- h3 0.0.8 / h3-quinn 0.0.10: request stream lifecycle, connection close/GOAWAY, settings/max streams.

Trạng thái: UNKNOWN. Không dùng docs latest để chứng minh behavior của version đã pin.

## 7. Khuyến nghị triển khai theo thứ tự

1. Giữ `active_segment_responses` của Zed làm metric kỹ thuật “đang nhận”.
2. Sửa nhãn UI cũ: bỏ `conn` cho segment count.
3. Thêm `active_connections` toàn engine ở nơi đo được chắc chắn:
   - H3Pool có thể đếm Conn đang có in-flight request.
   - H1/H2 chỉ sau khi có connector/pool instrumentation xác minh.
4. Thêm `max_connections` chỉ khi engine có policy rõ; không lấy idle pool cap làm trần.
5. Dựng H2/H3 loopback harness với rustls/test CA in-process.
6. Chỉ hiển thị connection ratio khi cả numerator và denominator đều có nguồn thật.

## 8. Ba quyết định còn cần Codex/Zed chốt

1. **Mẫu số `max_connections` lấy từ đâu?**  
   Thêm engine connection budget rõ ràng, hay tạm thời chỉ hiển thị active connections không có `/max`?

2. **Per-task connection có được hiển thị không?**  
   Khuyến nghị: chỉ global, trừ khi engine chứng minh task sở hữu connection riêng.

3. **Test harness rustls có được feature-gate tách khỏi production không?**  
   Khuyến nghị: có, để không nới trust/TLS của binary thật.