# UDM / Usagi — kế hoạch triển khai và kiểm chứng tích hợp

Ngày: 2026-11-07. **Trạng thái: CINO ĐÃ DUYỆT; ĐANG TRIỂN KHAI.**

Owner override cùng ngày: chỉ có VM Garen-PC đang dùng. Cino chấp nhận kiểm
thử giả lập thay forced VM-off. Phạm vi nghiệm thu power failure hiện hành là
fault injection / abrupt process exit / kill actor, không tắt Garen-PC. Các
đoạn VM/hardware bên dưới mô tả cấp bằng chứng có thể mở rộng trong tương lai,
không còn là gate bắt buộc của đợt này. Không suy PASS giả lập thành chứng minh
mất điện host/storage thật. Toàn mục đóng khi các gate trong phạm vi đã sửa
đạt và review độc lập hoàn tất; không chỉ khi một test đơn lẻ PASS.

Phần mềm: Universal Download Manager (UDM), ứng dụng `udm`, `udm-cli`;
core engine: Usagi. Tài liệu này gộp chỉ số transport và chiến dịch kiểm thử
power failure / Windows namespace durability / hash latency. Chưa triển khai
multi-path hay cắt điện máy thật; merge vẫn cần quyết định của Cino.

## 1. Baseline và phạm vi

| Hạng mục | Baseline / tình trạng |
|---|---|
| Main sau Usagi PR 2 | `b88b247d1a6fb0fe9ec9c5015db8348c4ecdc42c` tại thời điểm lập kế hoạch; fetch và ghi lại SHA thực tế khi bắt đầu |
| Sửa nhãn segment/connection | Nhánh `codex/gui-transfer-counters`, source `13b4a9b`, tài liệu tiếp nhận Qwen `16e2e90`; chưa merge |
| Bằng chứng bản sửa hiện có | Workspace 121/121 PASS, release MSVC, CLI checksum, GUI EN/H1; không suy thành PASS cho H2/H3 |
| Còn thiếu | Đếm connection thật H1/H2/H3, QA H2/H3 và VI, VM-loss/namespace durability, đo hash file lớn |
| Ngoài phạm vi | Scheduler multi-path, thay đổi proxy/DNS/interface, nâng dependency diện rộng, đổi package core, release công khai |

Kế hoạch cụ thể hóa [follow-up PR 2](usagi-pr2-powerloss-latency-test-plan-2026-11-07.md)
và [tiếp nhận nghiên cứu Qwen](zed-transport-counters-disposition-2026-11-07.md).
Giữ nguyên các invariant engine đã thống nhất. Permit/generation skeleton và
representation gates của Usagi PR 3/4 vẫn là các gói riêng; kế hoạch này không
thay thế chúng và không đủ để cho phép tải đa đường.

## 2. Phân công và quy tắc thực hiện

| Người | Trách nhiệm |
|---|---|
| Zed | Claim từng gói source trước khi sửa; thiết kế contract, instrumentation, harness; build/candidate/handoff; sửa các finding |
| Garen | Kiểm kê VM/host control và dung lượng; chạy candidate, thu log server/client, latency và forced VM-off trên clone dùng thử; không sửa source khi Zed giữ quyền |
| Darius | Review độc lập code, trust isolation, oracle, kết quả recovery và GUI; tái hiện các ca rủi ro |
| Qwen | Nghiên cứu một câu hỏi API cụ thể nếu còn thiếu bằng chứng; không thay runtime QA |
| Cino | Duyệt kế hoạch/phạm vi, quyết định trade-off transport, performance budget sau pilot và merge từng PR |

Một người viết source tại một thời điểm. Garen/Darius có thể chạy candidate
bất biến trong lúc Zed chuẩn bị gói kế tiếp; mỗi báo cáo phải ghi đúng SHA.
Nếu review đòi sửa, ưu tiên đóng finding trước khi tích hợp gói phụ thuộc.
Không gọi draft PR hoặc test PASS là quyền merge.

## 3. Thứ tự phase và gate

| Phase | Công việc / đầu ra | Điều kiện qua phase |
|---|---|---|
| 0 — Chốt baseline và contract | Inventory nguồn metric, request/connection lifetime, sync/commit/rename hooks, baseline môi trường; bảng API đúng version; đề xuất UI | Không còn đồng nhất segment/request/connection; liệt kê rõ khả dụng/unknown; xác nhận clone và host-control khả dụng |
| 1 — Đóng bản sửa GUI hiện tại | Review `13b4a9b`, sửa tên metric/nhãn theo lifecycle thực tế; regression planner; EN/VI QA | Segment tiến độ riêng; không gọi response count là connection/thuần network receiving; terminal/cancel/error trả gauge đúng; Darius/Garen kiểm chứng candidate |
| 2 — Harness dùng chung và pilot | Loopback TLS H2/H3 + ground truth; test-only cut hooks PR 2; manifest dữ liệu; pilot hash 1 GiB | Test CA tách production; cut xác định, không sleep race; log ngoài guest; có raw pilot và baseline throughput |
| 3 — Kiểm chứng durability giả lập | Fault injection, process cuts và held-boundary process kill; replay recovery hai lần không mạng | Mỗi cut được chấm riêng safety/recoverability/idempotence; không có false Completed; không gán bảo đảm VM/hardware power-loss cho giả lập |
| 4 — Instrument connection thật | Registry/identity, request association, lifecycle/use axes cho H1/H2/H3; snapshot coverage và completeness; PR nhỏ theo transport | Ground truth server khớp; shared connection đếm một lần; không biến missing/lock contention thành zero; không đổi trust/behavior ngoài phạm vi |
| 5 — GUI chính thức và đo file lớn | Global connection metric, per-task segment detail; mixed protocols; latency 4/16 GiB khi đủ chỗ; cancellation/recovery UX | EN/VI min/normal/max fit; không mẫu số giả; đúng Completed/Verifying/Recovering; budget có dữ liệu và được Cino duyệt trước khi chấm performance PASS |
| 6 — Review tổng hợp / nghiệm thu | Darius kiểm chứng độc lập, Garen hậu merge từng gói; báo cáo giới hạn còn lại và gate kế tiếp | Cino duyệt kết quả/merge; mọi NOT RUN hiện rõ; không công bố multi-path-ready từ các test này |

Ưu tiên: đóng lỗi hiển thị đã biết, sau đó harness và durability trước khi mở
rộng instrumentation. Kiểm kê VM có thể làm ngay sau duyệt; chạy mất điện VM
chỉ khi có clone, dữ liệu thử và host control đã xác minh. Nếu VM chưa sẵn,
tiếp tục phần API/harness/pilot, giữ gate durability mở, không ghi PASS thay thế.

## 4. Contract metric phải chốt ở Phase 0

- `completed_segments/planned_segments`: tiến độ phân đoạn; không phải durability
  hoặc connection. Không dùng số segment làm ngân sách kết nối.
- Gauge hiện tại bắt đầu sau `NetStack::open`, trước validate, và bao trùm local
  write/tail flush. Hoặc đặt tên chính xác là response đang xử lý, hoặc đổi
  instrumentation boundary trước khi dùng nhãn “đang nhận”.
- Connection registry dùng identity của connection object và lifetime token;
  không dùng remote IP hoặc ETag làm identity. QUIC migration không tăng count.
- Tách lifecycle `connecting/ready/draining/closed` khỏi use count. Ready/draining
  có request đang dùng đều có thể active; không cộng các nhóm chồng lấn.
- Snapshot có availability, covered protocols, generation/sequence và thời điểm
  lấy mẫu. Chỉ công bố tổng toàn engine nếu đủ coverage H1/H2/H3; số đo riêng
  một protocol phải được ghi rõ. Lock bận/không có hook không phải zero.
- Giữ response/request associations đến terminal thực theo transport; drop worker
  guard không tự chứng minh physical connection đóng hoặc idle.
- Không hiển thị `/max` cho tới khi có budget connection thật được enforce.
  Việc thêm budget/policy mới cần phạm vi riêng; bản này mặc định chỉ count.

H1/H2: chứng minh connector/pool hooks cung cấp được cả reuse, close và request
association. `connector_layer` tồn tại không đủ chứng minh trọn lifecycle.
Nếu reqwest không expose đủ, Zed đưa ADR về wrapper/custom connector hoặc thay
client trước khi làm refactor lớn; Cino duyệt trade-off. Không fallback sang số
ước lượng mà vẫn gọi là connection thật. H3: dùng identity ổn định trong lifetime,
single-flight khi pool miss và accounting không mất connection còn request sau
khi map entry bị thay; review thay đổi semantics trong PR riêng nếu cần.

## 5. Harness và ma trận transport

Test server/client trust CA riêng trong process; không cài vào Windows trust
store, không tắt certificate verification, không nới production builder. Dùng
dev dependencies hoặc target harness riêng; audit đường build production.
Server phát barrier/event và đếm connection được accept, request, stream và
terminal. Lấy snapshot tại barrier thay vì polling theo sleep tùy ý.

| Ca | Kỳ vọng |
|---|---|
| H1 sequential reuse và concurrent non-pipelined | Tách hai kịch bản; count khớp accepted connection thực, không suy từ planned ranges |
| 8 response H2 trên 1 connection | 8 response active, 1 connection; fixture đảm bảo đã reuse đúng connection |
| 8 response H3 trên 1 QUIC connection | 8 response active, 1 connection; cold pool race được test riêng |
| Hai task dùng chung H2/H3 | Global count một; cancel task A không làm connection/task B biến mất sai |
| Error/truncated/cancel/retry | Không leak/double-count; terminal segment không bị đánh xong sai |
| GOAWAY | Draining có thể vẫn active; chỉ retry request theo semantics accepted/rejected |
| Mixed fallback H3/H2/H1 | Breakdown theo actual protocol; không last-worker-wins cho nhãn mixed |
| Migration nếu harness hỗ trợ | Giữ identity/count connection; nếu chưa dựng được ghi NOT RUN |
| Lock contention và thiếu instrumentation | Unavailable/partial coverage rõ; không zero giả |

UI ưu tiên chỉ số dễ hiểu: global “Kết nối: N” khi đủ nguồn; hàng tải progress,
speed, transport hoặc mixed; detail phân đoạn. Không đưa socket/HTTP stream/
thread ra làm metric chính cho người dùng.

## 6. Phase power failure / Windows namespace durability

Ba mức bằng chứng độc lập:

1. Abrupt process exit: bỏ destructor; không chứng minh mất RAM guest/host.
2. Forced power-off từ hypervisor: mất RAM guest trên **clone bỏ được**; host
   cache vẫn còn điện. Đây là phase được đề xuất trong kế hoạch này.
3. Power-cut host/storage vật lý: cần máy/disk chuyên dụng và phương án cụ thể
   để Cino duyệt riêng. Không nằm trong lệnh triển khai mặc định của kế hoạch.

Ghi Windows/NTFS, hypervisor, virtual disk/controller, host storage/cache config
quan sát được, commit và binary/harness hashes. Không đổi Windows security/cache
policy để làm test pass. Không hard-reset VM làm việc chứa credentials.

Harness phát tín hiệu cut qua kênh host đã mở rồi giữ boundary. Không ghi/fsync
marker guest để báo cut vì có thể thay đổi ordering đang đo. Ghi host timestamp,
signal receipt và lệnh forced-off. Missed/late cut là INVALID, không PASS.
Cut giữa commit cần fault hook hoặc bằng chứng thực sự trúng khoảng commit;
signal trước commit rồi chặn chỉ chứng minh before-commit, không được gọi “during”.

| Cut | Oracle chính |
|---|---|
| Sau write, trước data sync | Không tin coverage chưa checkpoint; đích cũ nguyên vẹn |
| Sau sync, trước durable Prepared | Không suy finalize intent từ tên file |
| Prepared durable, trước rename | Khôi phục đúng source/context; đích cũ giữ tới publication |
| Rename applied, trước namespace sync | Reconcile identity/hash thực; không adopt file lạ |
| Namespace sync trả về, trước completion | Ghi nhận namespace nào được xác nhận nhưng không sống sót; không che bằng safe Failed |
| Trong completion commit, nếu trúng cut | Prepared hoặc Committed hợp lệ; không state trung gian tưởng tượng |
| Completion durable, trước event/UI | Chỉ Completed khi final khớp; missing/replaced phải lộ rõ |

Windows có thể không có primitive namespace-sync tương đương POSIX trên đường
code đang dùng. Phase 0/2 phải ghi rõ operation nào thật sự được gọi, kết quả
và bảo đảm của nó; không tạo checkpoint “namespace durable” chỉ từ rename success.
Cut không có hook/primitive tương ứng ghi NOT RUN hoặc NOT APPLICABLE kèm lý do.

Mỗi trial dùng dữ liệu cũ O và mới N khác hash, manifest độc lập, DB/download
directory riêng. Chạy no-target, Overwrite, UniqueSuffix, Fail bằng process cuts
trước. VM pilot: 4 boundary finalize đã có × 5 trial Overwrite = 20 trial hợp lệ;
thêm boundary còn lại và policy khác theo khả năng harness, ghi coverage cụ thể.
Số 20 là mẫu pilot, không phải độ tin cậy thống kê. Restore clone giữa trial;
giữ nguyên failed disk/log trước khi restore. Không chạy recovery trên bản duy
nhất trước khi chụp bằng chứng phục hồi được.

Chấm mỗi trial ba cột độc lập: **Safety**, **Durability/Recoverability**,
**Idempotence**. Chạy recovery hai lần không mạng. Safe Failed không phải PASS
durability nếu acknowledged data/namespace bị mất. Nếu mất đích cũ do replace
failure, false Completed, adopt sai hash/context hoặc xóa file không liên quan:
dừng mở rộng campaign, giữ artifact, Zed claim fix nhỏ và chạy lại ca liên quan.

## 7. Hash latency và responsiveness

Pilot 1 GiB ở Phase 2, mở rộng 4 và 16 GiB ở Phase 5 nếu đủ dung lượng gồm O,
N, backup/artifacts và DB. Server local có kiểm soát; expected hashes độc lập.
Mỗi scenario/size ít nhất 5 lần; giữ raw samples, first/repeated run, median,
min/max, CPU, memory, disk-read bytes và giả định cache. Không gọi first run là
cold device cache và không suy p95/p99 từ 5 mẫu.

Các scenario: không checksum (BLAKE3 evidence), SHA256, BLAKE3, Prepared sau
rename chưa completion, Committed history, cancel giữa hash. Timeline: transfer
end → data sync → verify → Prepared → rename → completion → UI/event; recovery
thêm process start và time-to-state. Đo user-visible delay riêng hash throughput;
kiểm tra không redownload và không hash toàn bộ Committed history vô cớ.

Sau pilot, Zed đề xuất budget dựa trên baseline storage; Cino duyệt trước khi
gán performance PASS/FAIL. Không dựng ngưỡng tùy ý. Hang, sai hash, false Complete
hoặc unexpected network không chờ budget để coi là lỗi correctness.

## 8. Các gói PR dự kiến

1. Hoàn tất bản sửa counter/segment hiện có, phản ánh đúng lifecycle và QA EN/VI.
2. Harness transport TLS + finalize cuts + timestamp/manifest; không thêm test
   CA hay crash control vào binary phát hành. Có thể chia thành hai PR nhỏ.
3. Fix durability phát hiện từ Phase 3 nếu có; chọn atomic primitive/backup
   journal theo evidence, không mặc định refactor trước khi biết finding.
4. Connection registry contract + H3 implementation; sau đó H1/H2 instrumentation
   riêng. Chưa có coverage toàn bộ thì chưa xuất tổng engine.
5. GUI global metrics/mixed transport và tài liệu theo contract đã kiểm chứng.
6. Báo cáo campaign/latency, hậu merge và disposition mọi open item.

Mỗi PR có claim branch/base/file scope, test/exit code, candidate hashes, rủi ro,
NOT RUN, người tiếp theo. Source thay đổi thì build/test lại trên SHA mới; không
gắn PASS của candidate cũ cho binary mới. Các gói có thể gộp tài liệu, không
gộp source rộng chỉ để giảm số PR.

## 9. Quyết định duyệt và điều chỉnh phạm vi

- Duyệt phạm vi và thứ tự Phase 0–6; Zed viết source/harness, Garen VM QA,
  Darius review độc lập; chưa bắt đầu Usagi PR 3 hoặc bật multi-path.
- Duyệt test CA tách production. Theo override mới nhất, dùng test giả lập;
  không forced-off Garen-PC, không cần clone/hypervisor để chạy phase hiện hành.
- Duyệt UI mục tiêu: connection thật global, chưa có `/max`, unknown hiện rõ;
  budget performance quyết sau pilot; refactor client lớn và physical power-cut
  đưa thành quyết định cụ thể riêng.

Duyệt kế hoạch cho phép claim/triển khai từng gói trong phạm vi này. Merge vẫn
do Cino quyết định sau review. Báo cáo cuối phải liệt kê PASS/FAIL/INVALID/
NOT RUN theo đúng môi trường; không tuyên bố Usagi đã đáp ứng toàn bộ baseline
chỉ vì workspace test hoặc VM-loss campaign chạy xanh.
