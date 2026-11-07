# Qwen — nghiên cứu metric connection/request/path cho UDM

Ngày 2026-11-07. Chủ dự án Cino muốn GUI đồng bộ với core engine Usagi, hiển thị đúng hoạt động HTTP/1.1, HTTP/2 và HTTP/3. Bạn phụ trách nghiên cứu và phản biện kỹ thuật. Zed giữ quyền sửa source. Trả lời từ packet này, ghi rõ bằng chứng nguồn và các điều chưa kiểm chứng. Packet không yêu cầu quyền truy cập repo private.

## Vấn đề quan sát được

Hai ảnh của Cino chụp bản GUI hiện có trước sửa đổi.

| Ảnh | Transport hiển thị | Tiến độ | Nhãn hiện tại |
|---|---|---|---|
| A | HTTP/2 | 51%, 85.9 MiB/s | 0/8 conn, detail Segments 0/8 |
| B | HTTP/1.1 | 95%, 19.6 MiB/s | 8/9 conn |

Đây là hai file/lượt tải khác nhau, chưa có capture ở cùng tiến độ, chưa có trace socket/stream. Không suy ra HTTP/2 mất kết nối hoặc HTTP/1.1 có đúng 8 socket từ ảnh. HTTP/3 chưa có ảnh thực nghiệm tương ứng. Không gửi URL/tên file riêng từ ảnh ra dịch vụ bên ngoài.

## Những gì Zed đã xác minh từ code

Baseline main b88b247, Slint runtime/compiler 1.18.1. Lockfile dùng reqwest 0.13.5, hyper 1.12.0, hyper-util 0.1.21, quinn 0.11.12, h3 0.0.8, h3-quinn 0.0.10. Rust 1.99.1, Windows 11/NTFS.

Snapshot cũ trong core có ý nghĩa sau.

```rust
let segments_done = segments.iter().filter(|s| s.is_done()).count() as u32;
let segments_total = segments.len().max(1) as u32;
```

Worker chỉ đánh dấu hoàn tất khi dữ liệu/EOF hợp lệ đã được xử lý. GUI hàng tải dùng cùng dữ liệu cho mọi transport.

```rust
format!("{}/{} {}", s.segments_done, s.segments_total,
    if vietnamese { "kết nối" } else { "conn" })
```

Detail dùng `segments_done/segments_total` dưới nhãn Segments. Không có nhánh HTTP/1.1 so với HTTP/2 ở đoạn mapping này. Đây là lỗi gắn nhãn completed segments thành connection.

Một vấn đề độc lập trong planner cũ có thể tạo N+1 segment do chia floor rồi dùng while đến cuối file. Ví dụ plan_segments(65, 8, 1) sinh 9 range. Chưa biết yêu cầu segment thực tế của lượt B. Zed đang sửa remainder vào range cuối, thêm test giới hạn count, giữ signature planner. Không lấy mẫu số 9 làm bằng chứng về số socket hoặc tự quy cho protocol.

## Transport stack hiện hữu

Mỗi segment gọi cùng API rồi đọc body qua abstraction sau.

```rust
let mut opened = ctx.state.net.open(&spec, plan.pref).await?;
// validate status, range and response length
let chunk = opened.body.chunk().await?;
```

```rust
enum Body {
    Empty,
    H12(BoxStream<'static, Result<Bytes, reqwest::Error>>),
    H3(H3Response),
}
struct Opened {
    status: u16,
    headers: HeaderMap,
    transport: TransportKind,
    final_url: String,
    body: Body,
}
```

HTTP/1.1 và HTTP/2 dùng cùng reqwest Client. Client dùng rustls, ALPN, system proxy tùy setting, pool_max_idle_per_host(8), connect/read timeout. Giá trị pool_max_idle_per_host là giới hạn idle, không phải số socket đang truyền. Transport thực nhận lấy từ response.version(). Snapshot task.transport hiện bị cập nhật theo worker vừa nhận response, chưa có bảng metric theo từng protocol.

HTTP/3 có H3Pool riêng.

```rust
struct Conn {
    sender: H3Sender,
    quinn: quinn::Connection,
}
struct H3Pool {
    endpoint: quinn::Endpoint,
    conns: Arc<AsyncMutex<HashMap<String, Conn>>>,
    connect_timeout: Duration,
    request_timeout: Duration,
    user_agent: String,
}
```

Pool hiện key theo origin, endpoint bind IPv4 0.0.0.0:0. HTTP/3 thất bại có thể fallback về HTTP/2 hoặc HTTP/1.1 khi policy cho phép. Dual-stack pool và mixed-path scheduler mới vẫn thuộc roadmap, chưa được bật. Không suy ra mỗi entry pool đang có request hoặc mỗi task sở hữu một connection độc lập.

## Sửa lỗi tối thiểu đang làm

Zed bổ sung `TaskSnapshot.active_requests` từ AtomicU32 runtime. Guard tăng sau NetStack::open trả response, giảm khi body được kết thúc/abort hoặc scope thoát do lỗi/cancel/panic. Metric chỉ đếm response lifetime của segment, không đếm probe/HEAD, connection attempts, idle pool entries, socket hay path.

GUI dự kiến dùng `8 req` / `8 yêu cầu` trên hàng tải, và `0/8 done · 8 req` / `0/8 xong · 8 yêu cầu` trong detail. Snapshot Completed giữ đúng tổng segment sau khi engine đã xóa segment layout. Một fixture HTTP/1.1 loopback đã tái hiện 8 response đang truyền, 0/8 segment xong, rồi 8/8 xong và 0 request. Kiểm chứng HTTP/2/HTTP/3 thực tế còn cần bổ sung; không tuyên bố ba giao thức đều runtime PASS từ fixture HTTP/1.1.

## Câu hỏi cần Qwen trả lời

1. Đề xuất hợp đồng metric tách rõ active segment response, in-flight request, HTTP stream, connection active/idle/connecting/draining và network path. Đơn vị và thời điểm tăng/giảm của mỗi metric phải cụ thể. Đánh giá metric guard hiện tại, gồm body đã nhận hết vào buffer nhưng còn ghi disk, early error và cancel.
2. Với đúng versions nêu trên, reqwest/hyper/hyper-util cung cấp API hoặc connector hook nào để đo connection thực? Phân biệt API public, instrumentation cần custom connector, và số liệu không thể lấy chính xác. pool_max_idle_per_host hoặc số segment không được dùng để ước lượng thành số socket.
3. Với quinn/h3/h3-quinn, API nào cho stable connection identity, stream lifecycle, close/GOAWAY và path migration? Tránh đếm lại connection khi QUIC migration, hoặc coi request retry là connection mới. Phân biệt stats tích lũy với concurrent gauge.
4. Khi H2/H3 multiplex hoặc connection được nhiều task dùng chung, GUI task nên thể hiện gì? Đề xuất cách gán shared connection và số request theo protocol mà không cộng trùng. Xử lý snapshot transport hiện chỉ là worker vừa nhận response, nhất là khi fallback tạo nhiều loại response cùng lúc.
5. Đề xuất cách mở rộng pool key cho origin/authority, endpoint, proxy và source binding, với TLS/SNI đúng và privacy partition phù hợp. Phân biệt identity connection, request representation và actual path. Không đưa toàn bộ validator vào pool key một cách mặc định.
6. Đề xuất ma trận thực nghiệm riêng H1.1/H2/H3 ở cùng payload/progress, gồm active, idle, kết thúc, lỗi response, cancel và fallback. Có cách dựng H2/H3 loopback với trust roots chỉ trong test process, không cài cert vào Windows hoặc tắt TLS verification của sản phẩm không? Nêu công cụ/API cần thêm và phần nào có thể làm với harness hiện hữu.
7. Chốt phạm vi UI trước mắt và roadmap: nhãn nào phản ánh đúng dữ liệu hiện có, nhãn nào phải chờ instrumentation? Đưa mock text EN/VI ngắn cho row/detail. Nếu thiếu dữ liệu, hiển thị unknown hoặc không có metric, không hiển thị zero như một phép đo đã xác nhận.

## Đầu ra

- Một bảng định nghĩa metric và lifecycle.
- Một bảng API theo exact crate/version, kèm link primary source/tag và giới hạn.
- Đánh giá bản sửa tối thiểu, chỉ rõ nguy cơ sai đếm nếu có.
- Test matrix H1/H2/H3 và tiêu chí đối chiếu với ground truth từ server/transport.
- Tối đa ba quyết định cần Cino/Zed chốt. Không tự đổi scope, gọi count response là socket, chọn số mặc định chưa đo, hoặc nhận nghiên cứu thành kết quả runtime.

Giữ zero telemetry, local diagnostics có redact, không sửa Windows network/security/privacy settings. Socket/path metrics là đề xuất cần evidence và handoff riêng. Ownership, durability và integrity invariants của Usagi vẫn áp dụng.
