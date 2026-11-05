# Qwen — bổ sung tray companion và adaptive multi-path download

2026-11-05. Gửi toàn bộ file này cho Qwen. Research/rebuttal only; không code,
registry action, signing, publish hoặc QA. Người dùng muốn bổ sung/chờ nghiên cứu
trước khi quyết định; chưa khởi động hạng mục implementation mới. UI U1 local
0a41cca đã lưu, review độc lập vẫn pending; không thay công việc Garen/Darius.

## Yêu cầu mới của chủ dự án

1. Tray menu theo dark/light, tham khảo code Yeager.
2. Close to tray, minimize to tray và start with Windows thành các option riêng.
3. Khi main ẩn ở tray, có popup riêng cho biết file đang tải, trạng thái, tốc độ;
   tray menu cũng thể hiện active tasks/status/tốc độ tổng.
4. Tối ưu tải HTTP/3; nghiên cứu tải đồng thời nhiều endpoint IPv4/IPv6 và kết
   hợp H3/H2/H1.1. Ưu tiên IPv6/H3, nhưng fallback khi lane không đáp ứng.
5. Giữ speed/stability, ít CPU/RAM; không torrent/P2P/proxy rotation. Không hứa
   bypass rate limit hoặc truy cập nội dung bị từ chối. Respect 429/Retry-After.

Phân biệt request chunk/segment, HTTP stream, TCP/QUIC connection, remote endpoint
IP, local source IP/interface và congestion path; “đa luồng” không mặc định nhiều
OS threads. HTTP/3 stream multiplexing không tự đồng nghĩa multi-path QUIC.

## Bằng chứng local Codex đã đọc (không cần truy cập private/local path)

### Yeager menu theme

D:\projects\Yeager\crates\app\src\platform.rs: Shown giữ dark và menu texts,
so với state trước khi cập nhật. set_menu_theme() nạp uxtheme.dll, tìm ordinal
135 (SetPreferredAppMode) và 136 (FlushMenuThemes), chỉ gọi khi tìm thấy; dark
truyền ForceDark 2, light ForceLight 3. Comment source thừa nhận undocumented.
Đây là SOURCE OBSERVATION của Codex, không phải API Microsoft bảo đảm hoặc proof
chạy mọi Windows build. Không sao chép clock 30ms/poll leaked Timer của Yeager
sang UDM chỉ vì đã có. Yeager close handler hide nếu có tray, quit nếu tray fail;
main dùng event loop sống qua hide thay vì run window rồi kết thúc khi window ẩn.

### UDM tray hiện có

crates/gui/src/tray.rs: tray-icon menu Show/Hide, Pause all, Resume all, Exit.
Có UI-thread drain từ poll 150ms state.rs. Chưa có menu theme hoặc task/speed
items. Chưa có close/minimize policies, popup hoặc startup setting. Tray creation
failure trả None. Các event Click/DoubleClick hiện map Show; cần phân biệt button
và click sequence khi thay behavior. Không thêm runtime GUI thứ hai.

### UDM HTTP/3 hiện có

crates/core/src/net/h3.rs: H3Pool có một quinn client Endpoint bind 0.0.0.0:0;
map connection theo origin_key(host,port), request clone sender để mở stream.
connection() connect ngoài lock, sau đó chọn existing nếu đã được insert; có thể
có nhiều handshake đồng thời do miss cùng key. connect() resolve rồi thử addrs
TUẦN TỰ. Chưa có scheduler theo address-family/path. Không kết luận tốc độ IPv6
đã được hỗ trợ đúng chỉ từ việc DNS có AAAA.

crates/core/src/net/stack.rs: có H3/H12 exchange/fallback và Alt-Svc cache. Đây
là dispatch theo request hiện tại, chưa phải composite lane planner. Trước sửa
engine phải đọc retry/checkpoint/bounds logic để không tái tạo lỗi integrity cũ.

## A. Tray/lifecycle — trả 6 mục cụ thể

A1. So Yeager undocumented native theme với menu crate documented API và custom
Slint popup/menu. Ưu tiên cùng theme app, high contrast, keyboard/accessibility,
focus, menu dismissal, OS build compatibility. Nếu dùng uxtheme cần runtime guard,
known-signature/version boundary, cache theme/flush only on change, fail-safe
native fallback; không khẳng định presence ordinal đủ chứng minh ABI đúng.

A2. Settings EN/VI cho Close to tray / Minimize to tray / Start with Windows /
Start minimized. Đề xuất defaults và phân biệt user click X, Alt+F4, Exit tray,
Windows shutdown/logoff, updater restart. Không modal vô hình, không sống lén
sau Exit, không mất checkpoint, không tự hide khi tray không có/khôi phục fail.

A3. Start with Windows = logon user opt-in, không service hay scheduled task.
So HKCU Run với Startup folder shortcut; giải thích Registry nếu dùng, unregister
đúng owned entry, quoted executable path không shell interpolation, portable bị
move/uninstall, Windows Startup disabled by user phải được tôn trọng (không tự
bật lại/chỉnh StartupApproved). Lệnh startup hidden mode/IPC flags là proposal,
không giả định UDM đã có. Chưa ghi registry trong nghiên cứu.

A4. Popup dùng MỘT cửa sổ/panel tái sử dụng, nhiều active tasks trong model có giới
hạn; không cửa sổ riêng cho mỗi task. Nêu user gesture mở/đóng, click ngoài/Escape,
không focus steal khi task tự start/complete, anchor tray overflow/DPI/work area
đa màn hình, when shell missing/locked. Có total speed và per-task name/status/
progress/speed, Open main và pause/resume có eligibility. Cho biết khi ẩn thì
ngừng render/animation/history; không dừng engine hoặc phát sinh timer mỗi task.

A5. Native tray menu: summary read-only tổng tốc độ + số active/queued, tối đa N
file/status với tên elide, mở detail theo opaque ID. Update theo thay đổi/throttle,
không rebuild menu/model full snapshot mỗi 150ms; xử lý menu mở/engine cập nhật/
localization/label width jitter. Popup và menu dùng cùng state adapter, không
hai nguồn truth. Tooltip là bổ sung thụ động, không thay notification.

A6. Acceptance tương lai: dark/light×EN/VI/high contrast; explorer restart/tray
creation fail; X/minimize/Exit/startup; 0/1/n active files và long names; DPI/overflow;
focus/keyboards; idle CPU/private memory/wakeups khi main hidden popup closed.
Không chạy các ca này hoặc giao lại Darius trước khi design được chốt.

## B. Engine networking — trả 8 mục có bằng chứng

B1. Tách 4 cấp: H3 streams chung connection; nhiều H3 connections cùng endpoint;
IPv4/IPv6 endpoint pool; application-level mix H3/H2/H1.1 theo byte ranges. Phân
biệt QUIC migration RFC9000, Happy Eyeballs connection racing và multipath draft/
implementation thực; xác minh quinn/h3/reqwest đúng lockfile khi có source.
Không nói RFC9000 đã bảo đảm simultaneous multipath.

B2. Review giả thuyết throughput: IPv4/IPv6 có thể chung bottleneck/CDN/account
quota/NAT/proxy; hai address families không chứng minh hai route độc lập hoặc
hai quota. Vẽ topology giả thuyết và metric kiểm chứng. Ưu tiên IPv6/H3 bằng policy
ban đầu + measurement, không nhân mọi IP×protocol×segment thành hàng chục sockets.
Không force H1.1 nếu H3/H2 đã saturate bottleneck và gây thêm chi phí.

B3. Identity an toàn: origin authority/Host/SNI/TLS cert luôn đúng host dù dial IP;
Alt-Svc/HTTPS records authority/port rules; redirect/DNS TTL/rebinding; source-IP-
bound signed URL/auth/CDN geo khác representations. Mixing lanes chỉ khi strong
validator/same selected representation, total length/Content-Range/encoding đúng.
Không dùng weak ETag/same-size làm bằng chứng same object. Không ghép representation
khác vì URL nhìn giống nhau; gzip transparent decode có thể phá byte offsets.
Thiếu validator/Range thì fallback an toàn single lane, không hứa seamless splice.

B4. Scheduler kiến trúc: một connection budget global/per-origin/per-task, stream
budget tách socket budget; bounded probe, pool key gồm family/endpoint/protocol
và trust/representation context cần thiết. Single-flight handshake tránh kết nối
race bị thừa. Adaptive chunk/work stealing, goodput/RTT/loss/stall/error score,
backoff/cooldown/hysteresis, không retry/probe storm. Không bypass limits 403/429.

B5. Seamless fallback nghĩa là giữ những byte đã xác nhận đúng, reassignment phần
chưa commit. Nêu extent ownership/generation khi cancel lane cũ còn callback,
flush/checkpoint ordering, chống duplicate byte counts/holes/overlap/out-of-bounds.
Handle H3 timeout/UDP blocked, v6 unreachable, GOAWAY, 200-ignore-Range, 206 invalid,
416, validators changed, size unknown, HTTP errors. Retry transport không được
đổi HTTPS thành plaintext HTTP, không nới TLS/proxy policy để “fallback thành công”.

B6. Source IP/family selection: quinn Endpoint binding ipv4/ipv6, mapped-address
behavior Windows; reqwest connector/resolver override đúng host với SNI, ALPN
force/fallback H2/H1 và pool separation. Remote A/AAAA không đồng nghĩa nhiều
local network interfaces. Không chèn fake Host, không OS routing/adapter changes.
Nêu API thiếu và tối thiểu abstraction cần bổ sung; chưa gửi patch.

B7. Đo baseline trước tối ưu: per-task bytes/s vs effective goodput, per-family/
protocol/endpoint metrics không lộ signed URLs/IP identifiers lên telemetry.
Ma trận controlled server IPv4/IPv6: equal/different routes, shared bottleneck,
per-connection/per-family cap, one-family fail, v6 blackhole, UDP block, stream
cap, network-change mid-segment, validator mismatch. Check final expected hash
và bounded resources; localhost chứng minh correctness, không suy WAN gain.
Không làm thay đổi mạng máy người dùng hay gọi domain công cộng hàng loạt.

B8. Phân kỳ: baseline H3 pool/stream đo & single-flight → bounded dual-stack
connection selection → opt-in dual-family range lanes → mixed transport nếu có
benefit. Với mỗi cấp nêu go/no-go và rollback/config kill-switch. Đây là đề xuất
thứ tự nghiên cứu, owner chưa chốt đưa tất cả vào bản stable kế tiếp.

## C. Phản hồi trước cần sửa trước khi dùng làm spec

- Auto capture handoff phải có transaction ID, prepare/commit/abort/query-status,
  lease/expiry và recovery sau crash: trường hợp browser đã cancel rồi extension
  chết trước khi báo commit không được để pending task biến mất. Khi ACK mất và
  browser resume, pending UDM không được tự chạy song song. “Orphan cleanup” không
  được xóa task đã có lời hứa nhận download. HandoffPending là proposal, không
  tự thêm engine enum/schema chưa review.
- Cờ incognito và HTTP method không phải field luôn có/đáng tin ở mọi download
  event. Method unknown không được giả định GET an toàn; cookie/session portability
  không thể kết luận chỉ từ URL. Chưa hứa auto capture mọi loại file/site.
- Updater giữ fail-closed với unsigned/wrong publisher. Signed manifest là alternate
  trust design cần Codex review riêng, không tự dùng thay Authenticode gate hiện có.
- Các câu đã chốt (capture/exclusion, category opt-in, no torrent, Registry disclosure)
  không hỏi lại. Startup hiện được owner bổ sung; mở rộng exception ở mức user khi
  user chủ động bật, không admin/task scheduler/security-setting changes.

## Nguồn primary khởi điểm (Codex đã mở ngày 2026-11-05)

- https://www.rfc-editor.org/rfc/rfc9114.html (HTTP/3 streams)
- https://www.rfc-editor.org/rfc/rfc9000.html (QUIC, migration)
- https://www.rfc-editor.org/rfc/rfc9002.html (congestion control)
- https://www.rfc-editor.org/rfc/rfc9110.html#section-13.1.5 (If-Range)
- https://www.rfc-editor.org/rfc/rfc9110.html#section-15.3.7.3 (combining ranges)
- https://www.rfc-editor.org/rfc/rfc8305.html (Happy Eyeballs v2)
- https://learn.microsoft.com/en-us/windows/win32/setupapi/run-and-runonce-registry-keys

Qwen không tự mở lại thì ghi PROVIDED-EVIDENCE. Cần deep-links chính thức/source
đúng tag cho claim bổ sung; nếu không browsing trả danh sách excerpt cần có thay
bản dài toàn UNKNOWN. Không dùng “tăng gấp đôi tốc độ” hay latency guarantee.

## Đầu ra

Một design memo A/B/C: bảng quyết định, popup/menu/lifecycle UX EN/VI, lane scheduler
+ fallback/identity invariants, bounded budgets cần đo, threat/failure matrix và
phân kỳ tối thiểu. Tối đa 3 quyết định owner cần chốt; không lặp toàn bộ nghiên
cứu installer/category cũ, không code, không QA PASS giả, không publish.

## Owner UI invariant bổ sung
Mọi đề xuất window/tray/popup phải giữ native resize/maximize/restore và không làm control Clear finished mất, bị border/resize-hit-region đè hoặc ra ngoài vùng client, kể cả cửa sổ nhỏ và bulk selection active. Không cần nghiên cứu lại toolbar; đây là acceptance constraint cho design, Darius có checklist riêng. User chưa yêu cầu bắt đầu code.
