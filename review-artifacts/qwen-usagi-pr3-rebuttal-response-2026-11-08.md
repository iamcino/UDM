# Phản biện Usagi PR 3 — generation fencing & prompt revocation

Ngày: **2026-11-08**.  
Vai trò: researcher / independent critic. Không sửa source, không merge, không chạy runtime.  
Bằng chứng chính: packet `qwen-usagi-pr3-rebuttal-packet-2026-11-08.md`, excerpt engine/tests, báo cáo Darius được cung cấp.  
Trạng thái runtime: **NOT RUN** bởi Qwen. Darius ALL PASS là PROVIDED-EVIDENCE, không tự suy thành power-loss vật lý hoặc H2/H3 runtime proof.

---

## Kết luận nhanh

**Verdict: APPROVE with notes.**

PR 3 hẹp nhưng đủ đóng hàng fencing cho engine hiện tại nếu giữ được các bất biến:

- một run/task tại một thời điểm;
- drain trước regrant;
- generation chỉ bump khi `running` chuyển `false → true`;
- mọi mutation ảnh hưởng checkpoint/finalize/coverage đi qua fence;
- recovery sau restart chỉ tin checkpoint PR 1 và journal PR 2.

Không tìm thấy P0 chặn merge từ packet. Tuy nhiên có several RISK/P1 cần ghi rõ trước khi sang PR 4 representation hoặc multi-path.

---

# A. Đủ hẹp hay thiếu so với spec?

## A1. Generation runtime-only có đóng đủ hàng PR 3?

**PASS, có điều kiện.**

Với engine hiện tại:

- `spawn_task` chỉ bump generation sau khi `running.swap(true)` thành công.
- Nếu task đang chạy, spawn mới return early, không bump.
- Run cũ phải trả qua `RunningGuard` trước khi run mới có thể bump generation.
- Do đó generation không đổi khi vẫn còn writer active của run cũ.
- Process exit kết thúc mọi write của run.
- redb exclusive lock giả định ngăn engine thứ hai ghi đồng thời.
- Recovery tin checkpoint PR 1 và finalize journal PR 2, không cần generation persisted.

Vì vậy generation runtime-only đủ cho PR 3 hẹp.

Thiếu/bắt buộc xác nhận trước merge, không nhất thiết sửa code nếu đã có bằng chứng:

1. Không có đường mutation coverage/state nào ngoài sáu điểm fence.
2. `remove`/delete file phải chờ drain hoặc không xóa path khi run cũ còn `write_all` pending.
3. Checkpoint không được advance trước khi `write_all` trả về thành công.
4. Supervisor persist phải snapshot state nhất quán, không commit state cũ sau khi generation mới đổi.

Nếu các mục này đã được review trong PR 1/2/3, A1 PASS. Nếu chưa có evidence, nâng thành RISK/P1.

---

## A2. Có kịch bản hợp lệ nào buộc persist generation hoặc bump schema?

**PASS cho phạm vi hiện tại; UNKNOWN/RISK cho tương lai đa process.**

Trong phạm vi PR 3, không cần persist generation vì:

- redb lock exclusive;
- process exit cắt writer cũ;
- checkpoint identity và finalize journal đủ để recovery.

Generation chỉ là RAM fence, không phải token persisted.

Các kịch bản sẽ khiến lập luận này yếu đi:

| Kịch bản | Hệ quả |
|---|---|
| Engine thứ hai vượt được redb lock, ví dụ lock stale/broken | Cần generation persisted hoặc lease bền vững |
| Native host/updater/helper có thể ghi vào cùng task state | Cần persisted fence hoặc single coordinator rõ |
| Checkpoint cần từ chối dữ liệu từ run cũ sau restart theo generation | Phải persist generation hoặc binding identity tương đương |
| Multi-process/multi-path cho phép nhiều writer cùng task | Generation per-run không đủ; cần per-assignment fence |
| Schema hiện tại không lưu đủ identity để phân biệt run cũ/mới | Có thể phải bump schema |

Với packet hiện tại, ba lý do của Claude hợp lệ. Không cần bump `SCHEMA_VERSION` chỉ để persist generation trong PR 3.

---

## A3. Quarantine chỉ log lúc shutdown có chấp nhận được khi 6s timeout cháy mà `write_all` vẫn treo?

**RISK.**

Shutdown timeout không đồng nghĩa drained. Nếu 6s cháy mà `write_all` còn pending trên blocking pool, process exit có thể để lại:

- byte partial trong file `.part`;
- write chưa hoàn tất ở mức OS;
- thread blocking bị terminate mà app không biết kết quả cuối.

Điều này chỉ chấp nhận được nếu:

1. Coverage/checkpoint không advance cho phần chưa `write_all` trả thành công.
2. Không có finalize/DB commit mới sau timeout.
3. Restart recovery coi mọi byte ngoài checkpoint là uncommitted và ghi đè/re-download.
4. Process exit là crash-cut có chủ đích, không phải “quarantine mềm”.
5. Log nêu rõ state undrained để không gây hiểu nhầm đã drain.

Không nên hứa “drained ⇒ không unknown write” cho đường shutdown timeout. Nên sửa ngữ nghĩa thành:

> Shutdown timeout là process-cut recovery boundary, không phải drain guarantee.

Rủi ro còn lại:

- Tokio runtime shutdown có thể chờ blocking task nếu không hard exit đúng cách.
- Disk hang có thể khiến write không bao giờ trả về; timeout là bắt buộc.
- Power-loss vật lý vẫn ngoài phạm vi PR 3.

Khuyến nghị: P1, không chặn merge nếu PR 1/2 recovery đã chứng minh checkpoint identity an toàn.

---

# B. Fence placement

## B1. Sáu điểm fence có đủ không?

**PASS với RISK nhỏ.**

Sáu điểm fence bao phủ các nhóm mutation quan trọng:

- coverage: `mark_finished`, `seg.done`, `build_plan`;
- partial/checkpoint backing: `open_partial`;
- finalize: prepare/commit/recover;
- reset progress;
- run publication: stopped/fail/retry;
- trước `write_all`.

Nếu tất cả state ảnh hưởng durability đều đi qua các điểm này, stale generation không ghi được.

Lỗ hổng cần xác nhận:

| Vùng | Rủi ro |
|---|---|
| `remove` xóa file/thư mục trong khi run cũ còn write | Phải chờ drain hoặc fence destructive action |
| Supervisor persist/flush snapshot | Có thể commit state cũ nếu snapshot không atomic |
| UI/telemetry state | Không ảnh hưởng data integrity, nhưng không được nhầm là coverage |
| Future lane/multi-path writer | Generation per-run không đủ |
| External process/helper | Phụ thuộc redb lock và single coordinator |

Kết luận: đủ cho PR 3 hẹp, chưa đủ nếu mở rộng multi-path mà không thêm lane fencing.

---

## B2. Fence trước `write_all` là check-then-act; có race thực tế không?

**PASS, không có race trong invariant hiện tại.**

Race lý thuyết:

```text
fence(gen N) -> Ok
generation bump sang N+1
write_all(gen N) vẫn chạy
```

Nhưng với thiết kế hiện tại:

- generation chỉ bump khi `running` từ `false → true`;
- run cũ còn `write_all` pending thì `running` vẫn `true`;
- run mới không thể bump;
- do đó `write_all` vẫn thuộc generation hiện tại, không stale.

Vì vậy check-then-act không gây hole trong phạm vi PR 3.

Nên giữ fence trước `write_all` làm defense-in-depth. Nó rẻ và bảo vệ nếu sau này invariant drain-before-regrant bị thay đổi. Tuy nhiên, với multi-path, check-then-act sẽ không đủ; cần permit/ownership per range assignment.

---

## B3. Supervisor `persist`/`flush_*` không fence theo generation có vững không?

**RISK/UNKNOWN.**

Lập luận “fence ở nguồn coverage là đủ” chỉ vững nếu supervisor persist:

1. đọc state dưới cùng lock/atomic snapshot với coverage;
2. không giữ snapshot cũ qua thời điểm generation đổi;
3. không commit checkpoint cho range đã bị reset/invalidate;
4. flush file buffer của run cũ là an toàn vì byte đó vẫn thuộc dữ liệu chưa bị phủ định;
5. DB commit chỉ chứa persisted ranges hợp lệ tại thời điểm commit.

Vấn đề còn mở:

- Nếu supervisor lấy snapshot gen N, rồi gen N+1 reset/cancel một phần, sau đó persist snapshot N, có thể resurrect state cũ.
- Nếu `flush_*` chỉ flush file OS buffer thì thường an toàn, nhưng cần tách khỏi DB checkpoint.
- Nếu pause/cancel/flush chồng resume, drain-before-regrant ngăn resume mới trước khi run cũ return, nhưng supervisor async vẫn có thể giữ stale snapshot.

Khuyến nghị P1:

- thêm bằng chứng/test rằng persist path không thể commit state stale;
- hoặc fence persist bằng generation/epoch tại thời điểm snapshot và reject nếu generation đổi trước commit;
- hoặc chứng minh checkpoint merge là monotonic và không bao giờ regress completed/persisted ranges.

Không cần P0 nếu code review cho thấy persist snapshot atomic và chỉ đọc current state.

---

# C. F1 revocation

## C1. Chỉ select quanh `net.open` và `body.chunk()` có đủ cho mọi đường chờ mạng?

**RISK/UNKNOWN.**

Nếu `NetStack::open` bao trọn:

- DNS/connect;
- TLS handshake;
- ALPN;
- pool acquire;
- HTTP/1.1/2 request send;
- HTTP/3 stream open;
- redirect handling cho tới khi có response headers hợp lệ;

thì select quanh `net.open` đủ để hủy request trước khi có body.

Cần xác minh exact API/behavior:

| Đường chờ | Câu hỏi |
|---|---|
| Redirect | Có nằm trong `net.open` hay xử lý sau response? |
| TLS/ALPN fail | Có bị hang ngoài timeout không? |
| Pool acquire | Cancel có trả connection về pool an toàn? |
| H3 open | Drop stream/connection có gửi RESET/close hay chờ timeout? |
| Proxy | Có nằm trong open? |
| Stall timeout | Đã có quanh `body.chunk()`, tốt. |

Về data integrity, rủi ro thấp vì chưa có file write trước `open`. Rủi ro chính là resource leak/connection leak nếu transport không dọn khi future bị drop.

Khuyến nghị P1: thêm harness H2/H3 cancel test, không suy từ fixture H1.1.

---

## C2. Sau cancel body, flush buffer + advance coverage có an toàn với PR 1 checkpoint?

**PASS có điều kiện; RISK nếu ngữ nghĩa “coverage” bị hiểu nhầm.**

An toàn nếu:

- “advance coverage” chỉ cập nhật byte offset đã ghi thành công;
- không mark segment `done` khi mới partial;
- checkpoint PR 1 lưu per-segment offset/identity, không chỉ boolean;
- resume re-request từ offset đã checkpoint;
- byte ngoài checkpoint được coi là uncommitted và có thể ghi đè.

Nguy cơ:

- Nếu coverage advance cho bytes chưa `write_all` trả thành công, sai.
- Nếu partial chunk được tính là completed segment, sai.
- Nếu checkpoint không gắn identity/length, có thể ghép sai sau representation change.

Từ wording packet, có vẻ coverage là byte progress, không phải segment done. Vì vậy conditional PASS.

Khuyến nghị test P1:

```text
Cancel giữa body sau N bytes
→ flush N bytes
→ coverage = N
→ segment not done
→ restart/resume
→ re-request từ N
→ final SHA-256 khớp
```

---

## C3. Cố ý không hủy giữa `write_all` có chấp nhận được?

**PASS, với tradeoff latency.**

Không select quanh `write_all` giúp giữ bất biến:

- một khi write đã submit, run chờ nó hoàn tất;
- không có unknown write từ góc nhìn application;
- coverage chỉ advance sau write thành công;
- drain trước regrant được bảo toàn.

Tradeoff:

- pause/cancel có thể chậm bằng thời gian ghi buffer/chunk xuống OS;
- nếu disk hang, cancel có thể treo tới shutdown timeout;
- cần đảm bảo kích thước `write_all` không quá lớn để giữ UX responsive.

Darius reported pause/cancel ~6 ms, remove ~147 ms, shutdown ~111 ms trên held-server, nhưng đó là evidence có điều kiện, không phải proof mọi workload/disk.

Kết luận: chấp nhận được cho PR 3. Không nên hủy `write_all` giữa chừng trừ khi có outstanding-write permit rõ ràng, thuộc PR 5.

---

# D. F2 resume-during-drain

## D1. Giữ `Queued` trong `stopped()` có side-effect xấu?

**RISK.**

Fix chính là đúng: resume/retry đặt `Queued` trong lúc drain không bị `stopped()` ghi đè thành `Paused`.

Nhưng điều kiện hiện tại:

```rust
record.state != TaskState::Queued
&& (!record.state.is_terminal() || record.state == TaskState::Failed)
```

có hệ quả:

- `Failed` là terminal nhưng vẫn bị overwrite.
- Nếu shutdown/stopped đặt `Paused`, task `Failed` có thể biến thành `Paused`.
- Điều này có thể mask lỗi, tạo retry loop, hoặc làm người dùng hiểu sai trạng thái cuối.

Các terminal khác như `Completed`, `Removed` được bảo vệ, nhưng `Failed` thì không.

Cần chốt policy:

| Policy | Ý nghĩa |
|---|---|
| Failed không bị stopped overwrite | Bảo toàn lỗi, an toàn hơn |
| Failed được phép thành Paused khi shutdown | Có thể chủ ý để retry sau restart, nhưng phải tài liệu hóa |
| Failed chỉ bị overwrite bởi retry rõ ràng | Tách user action khỏi shutdown state |

Khuyến nghị: nếu không có lý do mạnh, không nên cho `stopped()` overwrite `Failed`. Đây là P1, không nhất thiết P0 nếu behavior đã được chủ ý và test.

---

## D2. Có race khác cùng họ mà unit test hiện tại không bắt?

**RISK.**

Unit `resume_during_drain_is_not_overwritten_by_stop` bắt đúng bug F2, nhưng còn các race state machine khác:

| Race | Rủi ro |
|---|---|
| retry vs fail publication | Retry đặt `Queued`, fail cũ đặt `Failed`, mất retry hoặc mask fail |
| remove vs fail publication | Remove đặt `Removed`, fail ghi đè terminal |
| shutdown vs retry | Shutdown đặt `Paused`, retry đặt `Queued`, thứ tự cuối không rõ |
| resume vs remove | Remove muốn xóa, resume muốn queue |
| cancel vs completed publication | Completed bị cancel late overwrite? |
| Failed exemption vs shutdown | Như D1 |

Cần một state-transition matrix tối thiểu cho các cặp:

```text
current state × incoming event × generation stale/current
```

Không cần viết code trong rebuttal này, nhưng nên có test oracle trước hoặc ngay sau merge.

---

# E. Test oracles

## E1. Fixtures hiện tại đủ làm design challenge hay chỉ regression hẹp?

**RISK: đủ regression hẹp, chưa đủ design challenge toàn diện.**

Những gì đã tốt:

- F1 fixtures fail trên base và pass sau fix, chứng minh bắt được stall/cancel lỗi.
- Fence mutation `fence → luôn Ok` làm unit fail, chứng minh test có răng.
- garen-pc fencing 40/40 và Darius P3.1–P3.7 ALL PASS là bằng chứng mạnh cho phạm vi Windows native hiện có.
- F2 unit test bắt đúng resume-during-drain.

Chưa đủ:

- H2/H3 runtime cancel qua `select!` chưa được chứng minh riêng.
- Power-loss vật lý không được chứng minh.
- Partial coverage sau cancel body chưa thấy oracle rõ.
- Supervisor persist stale snapshot chưa thấy oracle.
- Remove/delete ordering với pending `write_all` chưa rõ.
- State matrix retry/fail/remove/shutdown chưa đầy đủ.
- `Failed` overwrite policy chưa rõ.

Vì vậy PR 3 có thể merge nếu các lỗ hổng trên được ghi nhận là P1/roadmap, không bị âm thầm bỏ qua.

---

## E2. Nên thêm oracle nào trước merge?

Ưu tiên các oracle rẻ, unit/integration, không cần power-loss rig:

1. **Partial-cancel coverage oracle**  
   Cancel sau N bytes, assert coverage offset = N, segment not done, resume re-fetch từ N, final hash khớp.
2. **Remove-during-write oracle**  
   Trigger remove khi `write_all` pending; assert deletion waits drain hoặc không ghi vào path đã bị xóa một cách không kiểm soát; state cuối nhất quán.
3. **Supervisor persist race oracle**  
   Snapshot checkpoint, thay đổi/reset state, gọi persist; assert không commit stale state hoặc không regress persisted ranges.
4. **State matrix oracle**  
   Test các cặp: retry vs fail, remove vs fail, shutdown vs retry, resume vs remove, Failed vs stopped. Assert only allowed transitions.
5. **Stale publication oracle**  
   Mock hoặc force stale generation tại boundary an toàn; assert stale run không thể set `Completed`, `Failed`, `Stopped`, `Retrying`, hoặc advance coverage.

Nếu Darius/Garen đã có fixture tương đương, ghi rõ link/report. Nếu chưa, có thể chấp nhận P1 sau merge cho 3–5, nhưng 1 và 4 nên có trước hoặc ngay sau PR 3 vì liên quan trực tiếp durability/state machine.

---

# F. Ranh giới PR sau

## F1. Trì hoãn Permit Outstanding / injectable I/O sang PR 5 có an toàn với multi-path?

**RISK cho multi-path; PASS cho single-path hiện tại.**

PR 3 hiện tại an toàn vì:

- một run/task;
- write luôn await;
- không abort giữa `write_all`;
- drain-before-regrant.

Nhưng multi-path sẽ phá dần các giả định này:

- nhiều lane/worker có thể cùng thuộc một run;
- một lane có thể bị revoke trong khi run vẫn sống;
- outstanding OS write có thể tồn tại sau khi lane bị fence;
- generation per-run không đủ để fence từng range assignment.

Trước khi bật multi-path, cần ít nhất skeleton thiết kế:

```text
RangeAssignment = segment + lane + generation/epoch + validator snapshot
WriterPermit = chỉ holder của epoch hiện tại được write/flush/checkpoint
LaneRevocation = fence lane mà không cần kill toàn run
OutstandingRegistry = theo dõi write đã submit nhưng chưa complete
```

Không cần code trong PR 3, nhưng phải ghi rõ PR 5/multi-path không thể dựa solely vào generation per-run.

---

## F2. Phát hiện nào trong PR 3 chặn hoặc điều kiện hóa PR 4 representation / multi-path?

Không chặn merge PR 3, nhưng điều kiện hóa PR tiếp:

| Phát hiện | Ảnh hưởng PR 4/multi-path |
|---|---|
| F1 chỉ cancel network read | Multi-path cần cancel per-lane, không chỉ per-run |
| Coverage advance partial phải an toàn | PR 4 phải bind offset/coverage vào representation identity |
| Supervisor persist không fence generation | Cần epoch/persist snapshot trước khi multi-writer |
| `Failed` có thể bị stopped overwrite | PR 4 error/retry policy phải rõ để không mask representation mismatch |
| Generation không persisted | OK cho single process; multi-process/updater cần lease/persist identity |
| Remove ordering chưa rõ | Multi-path/destructive action cần drain hoặc tombstone |
| H2/H3 cancel chưa runtime proof | Phải có harness trước khi tin fallback/multi-path |

PR 4 representation không nên chỉ dựa vào strong ETag; cần kết hợp checkpoint identity, Content-Range, total length, encoding context và fencing. PR 3 là nền, nhưng chưa đủ.

---

# Verdict

**APPROVE with notes.**

## P0 — chặn merge

Không có P0 xác định từ packet, với điều kiện các assumption sau đúng:

- redb exclusive lock thực sự ngăn engine thứ hai;
- PR 1 checkpoint không advance trước `write_all` thành công;
- PR 2 finalize journal đủ recovery cho rename/finalize;
- coverage partial không mark segment done;
- remove/delete không ghi đè lên run đang drain một cách không kiểm soát.

Nếu bất kỳ assumption nào chưa có evidence trong code/test hiện có, Codex/Viktor nên xác nhận trước merge; nếu không xác nhận được, chuyển thành P0.

## P1 — sau merge / trước PR 4 hoặc multi-path

1. Thêm hoặc dẫn chứng oracle partial-cancel coverage: offset đúng, segment not done, resume an toàn, final hash khớp.
2. Làm rõ supervisor persist/flush không commit stale snapshot; nếu cần, fence bằng generation/epoch tại snapshot time.
3. Chốt policy `Failed` có được phép bị `stopped()` overwrite hay không.
4. Bổ sung state-transition matrix: retry/fail/remove/shutdown/resume/cancel.
5. Xác minh H2/H3 cancel qua `net.open`/`body.chunk()` không leak stream/connection; không suy từ H1.1 fixture.
6. Ghi rõ shutdown timeout là process-cut recovery, không phải drain guarantee hay power-loss proof.
7. Trước multi-path, thiết kế per-assignment/lane fence và outstanding-write permit; generation per-run không đủ.

## P2 — backlog

1. Cân nhắc persist generation chỉ khi xuất hiện multi-process/helper/updater overlap hoặc checkpoint cần reject old generation across restart.
2. Injective I/O boundary / pending-write registry đầy đủ thuộc PR 5.
3. Fence trước `write_all` nên giữ làm defense-in-depth; nếu sau này có permit system, có thể thay bằng permit check.
4. Tài liệu hóa giới hạn: Darius PASS không đồng nghĩa power-loss vật lý hoặc H2/H3 runtime proof.

## Assumptions / NOT VERIFIED

- Không đọc repo private ngoài packet.
- Không chạy cargo test, không chạy Windows runtime, không benchmark.
- Không xác minh độc lập redb lock behavior trên mọi crash/restart scenario.
- Không xác minh exact `NetStack::open` có bao trọn DNS/TLS/pool/redirect/H3 stream open hay không.
- Không xác minh tokio blocking pool shutdown behavior trên Windows 11 cụ thể.
- Không xác minh PR 1/PR 2 source đầy đủ; chỉ dựa vào mô tả packet.
- Darius ALL PASS được dùng làm PROVIDED-EVIDENCE, không tự nâng thành proof cho power-loss vật lý, H2/H3 runtime, multi-path, hoặc updater concurrency.
