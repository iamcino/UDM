# Qwen — phản biện thiết kế Usagi PR 4 (representation & encoding gates)

**Ngày:** 2026-11-08  
**Người soạn packet:** Garen (điều phối), thay mặt Viktor (architecture/integration owner; spec tại `main` @ `1a729f5`)  
**Chủ dự án:** Cino  
**Vai trò của bạn:** researcher / independent critic — **không** sửa source, **không** merge

Packet này **self-contained**. Trả lời từ đây; ghi rõ bằng chứng, giả định, và điều chưa kiểm chứng. Không cần quyền ghi repo. Nếu repo private không đọc được, dựa vào excerpt ở §3.

---

## 0. Việc bạn phải làm (checklist)

1. **Phản biện spec PR 4** (`review-artifacts/viktor-usagi-pr4-representation-spec-2026-11-08.md`) — đây là gate còn lại cho slice 4b sau Darius ALL PASS. Slice 4a (state matrix) **không** chờ bạn; chỉ **merge của 4b** mới chờ rebuttal này được archive.
2. Trả lời từng câu hỏi mục **§5** (bắt buộc) và ghi rõ PASS / FAIL / RISK / UNKNOWN kèm lý do.
3. Chỉ ra lỗ hổng logic, giả định sai, phản ví dụ (counterexample) cụ thể — đặc biệt các trường hợp "đủ cho single-path hẹp" nhưng vỡ khi server thực tế không lý tưởng.
4. Không yêu cầu viết code. Nếu đề xuất sửa spec, nêu **ý** và mức ưu tiên (P0 chặn merge 4b / P1 sửa trước khi claim 4b / P2 backlog).
5. Không suy Darius PASS thành chứng minh runtime; review của Darius là design gate, runtime NOT RUN.
6. Các quyết định của Cino ở **§4 đã chốt** — không tranh luận lại việc đã quyết; hãy tấn công **hệ quả** của chúng nếu hệ quả đó chưa được spec xử lý.
7. Định dạng trả lời đề xuất: mục theo §5, cuối có **Verdict** một dòng: `APPROVE spec` | `APPROVE with notes` | `CHANGES REQUESTED` | `BLOCK`.

---

## 1. Bối cảnh sản phẩm

- Phần mềm: **Universal Download Manager (UDM)** — bins `udm`, `udm-cli`. Core package: `udm-core`; engine nâng cấp tên **Usagi**.
- Invariant: không telemetry, không admin/HKLM/service, data dưới thư mục user / portable.
- Chuỗi an toàn Usagi (Zed spec): PR1 durability → PR2 finalize → PR3 fencing (đã merge, PR #20) → **PR4 representation** → PR5 fault chains → sau đó mới dual-stack/multi-path. PR 4 là **single-path**; multi-path vẫn bị cấm.
- Trạng thái gate của spec PR 4 lúc gửi packet:

| Mục | Giá trị |
|---|---|
| Spec | `1a729f5` trên `main` (Viktor), 262 dòng |
| Darius design review | **ALL PASS**, 0 FAIL (`0d35062`) |
| Cino | Đã phán quyết 4 điểm §9 của spec (xem §4 dưới) |
| Qwen | **PENDING** (đây là việc của bạn) |
| Implementation | 4a = state matrix + oracle; 4b = representation/encoding/416. 4b chỉ merge sau rebuttal này |

Nhiệm vụ spec giao riêng cho bạn (§9 của spec): phản biện **identity tuple**, quyết định **Last-Modified và weak ETag không bind**, **quy tắc legacy `none`**, **416 classifier**, và **state matrix** gồm khuyến nghị Failed. Generation-per-run **không** được chào như một multi-path fence — đừng để spec lén dựa vào nó.

---

## 2. Năm quyết định bạn phải thách thức

1. **Identity tuple** = `final_url` + strong ETag (verbatim) + `total_size` (None là một identity, không phải wildcard) + `header_scope` + encoding identity. `Content-Type`, `Last-Modified`, weak ETag, transport, generation, checksum cuối **không** thuộc identity.
2. **Không bind thì không resume**: thiếu strong ETag ⇒ coverage không bind được ⇒ lần chạy sau (kể cả pause/resume và crash recovery) **bỏ partial, restart offset 0, một segment**. Spec chủ động **không** dùng "qualified Last-Modified policy" mà safety spec của Zed để mở.
3. **Legacy `none`**: mọi row schema-2 có sẵn progress nhưng `representation_bound: none` bị discard progress và restart một lần ở lần chạy mới đầu tiên. Strong ETag đã lưu sẵn trên row **không** được coi là bound hồi tố.
4. **416 classifier**: xóa hẳn arm `done >= len` → `mark_finished` (hiện unreachable); 416 không bao giờ cộng coverage, không bao giờ gọi `finish`.
5. **State matrix + Failed sticky**: publication một lần theo thứ tự cố định; `fail()` không còn ghi đè `Queued`/`Completed`/`Canceled`; và theo phán quyết của Cino (§4), `stopped()` không ghi đè `Failed`.

---

## 3. Cơ chế spec đề xuất (excerpt rút gọn, trung thực)

### 3.1 The bound

Field mới trên `TaskRecord`, `#[serde(default)]`, ngang hàng `progress_checkpoint`; `SCHEMA_VERSION` giữ 2 (phán quyết §4):

```text
RepresentationBound {
  final_url: String,          // effective target the bytes were written for
  strong_etag: String,        // verbatim, no W/ prefix
  total_size: Option<u64>,    // None is an identity, not a wildcard
  header_scope: String,       // "none", or a non-secret scope id
}
```

Match rules (tất cả cùng đúng): method `GET`; `final_url` bằng; validator là **một strong ETag verbatim bằng** (weak `W/"…"` không bind); length `Some(n)` chỉ khớp `Some(n)`, `None` chỉ khớp `None` — length xuất hiện muộn hơn là representation khác; `Content-Encoding` vắng mặt hoặc `identity`; `header_scope` bằng. `If-Range` chỉ gửi strong ETag hoặc không gửi gì — `ProbeInfo::validator` hiện tại trả ETag hoặc `Last-Modified` và `Plan.validator` đang được gửi làm `If-Range`; PR 4 cắt đường `Last-Modified` đó.

`seg.done` chỉ tiến cho bytes từ response **đã match bound**, sau write/flush rules của PR 1, dưới generation fence của PR 3. Mismatch ⇒ cộng 0 bytes, không gọi `finish`.

### 3.2 Mismatch và one restart

Các trường hợp sau đi đường restart sẵn có (`RemoteChanged`/`RangeIgnored`, **một lần mỗi run**, không ăn retry budget, xóa validator cũ, không append): strong ETag đổi; `final_url` đổi; length đổi (kể cả unknown → known); `Content-Encoding` khác absent/identity; header scope đổi; HTTP 200 ở offset ≠ 0; 416 mà `Content-Range` total mâu thuẫn bound. **Mismatch thứ hai trong cùng run** thì publish qua matrix (→ `Failed`), không restart vòng lặp.

Encoding gate nằm ở **từng segment response**, không chỉ probe: probe nói identity không bào chữa cho range response nói `gzip`. Status phải là 200/206 với các check range sẵn có, cộng encoding absent/identity; ngoài ra ⇒ viết 0 bytes, body bị drop.

### 3.3 416 classifier (một hàm, unit-test độc lập với early return)

| 416 quan sát được | Kết quả |
|---|---|
| `Content-Range` total có mặt và khác bound length | Representation mismatch → restart §3.2. Không `mark_finished`, không finalize |
| Local `done >= len` nhưng bound không match plan | Không finished → restart §3.2. Early return cũng không được `mark_finished` |
| Segment còn thiếu, total vẫn match bound (hoặc resource không có total dùng được) | `Error::RangeNotSatisfiable`. Coverage không đổi, segment không finished, **không** thuộc one-shot restart, nằm ngoài fallback set `RemoteChanged`/`RangeIgnored` |
| Mọi 416 | Không cộng coverage. Không gọi `finish` |

Early return ở đầu `run_segment` vẫn được bỏ qua network khi segment đã complete **và chỉ khi** bound match plan; legacy progress chưa bound không đi đường success đó. Regression fixture: feed 416 vào classifier với `done >= len`, assert không `mark_finished`, `done`/`finished` không đổi.

### 3.4 State matrix (slice 4a land trước 4b)

Run đang drain chỉ publish vào state nó còn sở hữu: `Probing`, `Downloading`, `Verifying`. Không sở hữu `Queued` (resume/retry thắng trong lúc drain — PR 3 F2; hôm nay `stopped()` tôn trọng nhưng `fail()` thì ghi đè vô điều kiện), `Completed`, `Canceled`, và `Failed` (sticky theo §4).

Thứ tự publish một lần, dưới record lock: (1) stale generation ⇒ về tay không; (2) state là `Queued`/`Completed`/`Canceled` ⇒ giữ nguyên; (3) state là `Failed` ⇒ giữ nguyên; (4) stop reason `CANCEL`/`REMOVE` ⇒ `Canceled`; (5) lỗi **definitive** ⇒ `Failed` + giữ `record.error` — definitive = representation/encoding mismatch, 416, lỗi đã classified fatal, hoặc retryable error đã hết attempt budget; (6) `PAUSE`/`SHUTDOWN` hoặc clean stop ⇒ `Paused`; (7) success qua `completed()` (đã tự chặn stale generation).

Lỗi retryable sắp sleep-thử-lại **không** publish; trước khi sleep nó **đọc lại state**, nếu state không còn thuộc nó sở hữu thì dừng loop, không gọi `fail()`. Kèm sửa event: `Command::Pause` trên task terminal hiện vẫn emit `TaskState::Paused` dù record không đổi — matrix bắt emit **state thật đang lưu**. `Command::Cancel` ghi `Canceled` kể cả trên `Completed` — spec tuyên bố **ngoài phạm vi** PR này, không mở lại.

### 3.5 Ngoài phạm vi (§8 của spec)

Multi-path/per-assignment fence; PR 5 write permits; persist generation; N2/N3, IPC freeze, updater, rename crate `usagi`; **partial-cancel coverage oracle** và **stale-snapshot persist oracle** từ backlog PR 3 (vẫn mở, 4a không nhận là đã đóng); cancel trên task đã `Completed`.

---

## 4. Phán quyết của Cino (đã chốt sáng 2026-11-08 — tấn công hệ quả, không lật quyết định)

1. **Thiết kế instrumentation H1/H2/H3 được chấp nhận** (việc khác, chỉ để bạn biết bối cảnh; không thuộc packet này).
2. **`stopped()` KHÔNG được ghi đè `Failed`** — khuyến nghị §6 của Viktor thành luật: Failed sticky, Retry là lối ra duy nhất, step 3 của matrix đứng nguyên.
3. **Chi phí resume được xác nhận**: không strong ETag ⇒ bỏ partial, restart offset 0.
4. **Schema giữ 2** — chấp nhận "lỗ hổng binary cũ" (binary schema-2 tiền-PR4 bỏ qua field mới và có thể resume kiểu cũ), không bump lên 3.

---

## 5. Câu hỏi bắt buộc

### A. Identity tuple

- **A1.** Strong ETag **verbatim** equality: intermediary (CDN, proxy) có thể chuẩn hóa header (dấu quote, thứ tự, case của tên header — không phải value). Verbatim có quá giòn không? Nếu một origin hợp lệ luân phiên hai dạng biểu diễn của cùng một ETag giữa các edge, hệ quả là restart-mỗi-run vĩnh viễn — spec có cơ chế thoát nào không, hay đó là giá chấp nhận được?
- **A2.** `total_size: None` là identity: server không khai length ở probe nhưng khai ở range response (hoặc ngược lại) ⇒ mismatch vĩnh viễn theo luật "unknown → known là representation khác". Đây có phải hành vi gặp thật trên server phổ biến không? Nếu có, PR 4 biến một download resumable thành không bao giờ bind được — chấp nhận hay cần sửa?
- **A3.** `final_url` trong identity: signed URL / CDN token / hostname luân phiên theo phiên khiến `final_url` **mỗi phiên một khác** dù nội dung y hệt. Khi đó bound vô dụng (restart mọi run) — nhưng có **hại** hơn hiện trạng không? Spec có phân biệt "URL đổi vì redirect cố định" với "URL đổi vì token phiên" không? Nên có không?
- **A4.** `header_scope` là "non-secret scope id" — ai tính nó, từ những header nào, và rủi ro hai scope khác nhau va chạm cùng một id (under-coverage: bytes của scope A được tính cho scope B) lớn đến đâu? Spec để mở điểm này đến mức nào là an toàn cho 4b?
- **A5.** Spec **chủ động loại `Content-Type`** khỏi tuple (lý do: type-only change không nên hủy strong-ETag match). Đưa phản ví dụ mạnh nhất của bạn: trường hợp content-type đổi mà bytes **không** còn cùng representation. Nếu không có phản ví dụ thuyết phục, ghi PASS kèm lý do.
- **A6.** Encoding gate chỉ chấp nhận absent/`identity`: server **luôn** gzip cả range response (bất chấp `Accept-Encoding: identity` client gửi) thì task đó không bao giờ tiến bytes. Full-restart có cứu được không (restart rồi vẫn gzip)? Nếu không, đây là lỗi chết (dead task) mà spec chưa gọi tên — đúng hay sai?

### B. Không bind ⇒ không resume, và legacy

- **B1.** Tỉ lệ server thực tế chỉ gửi weak ETag hoặc chỉ `Last-Modified` (static file server mặc định, S3-compatible, CDN cấu hình sẵn) có lớn không? Nếu lớn, quyết định §4.3 biến resume — tính năng cốt lõi của download manager — thành ngoại lệ thay vì mặc định. Bằng chứng/thư mục số liệu bạn dựa vào là gì; phần nào là UNKNOWN?
- **B2.** Safety spec của Zed để mở "qualified `Last-Modified` policy" (exact `Last-Modified` + length + identity encoding). Viktor đóng cửa này. Lập luận hai phía: rủi ro bytes-sai khi tin `Last-Modified` (độ phân giải 1 giây, file bị thay cùng size cùng giây, đồng hồ server lệch) so với chi phí restart của §4.3. Kết luận của bạn: đóng cửa là đúng, hay nên mở có điều kiện?
- **B3.** Legacy `none`: row đã tải 99% trước PR 4, có strong ETag lưu sẵn, vẫn bị discard toàn bộ vì "bytes đó được chấp nhận trước khi check encoding". Phản biện lý do này: rủi ro thật của việc tin hồi tố là gì, và nó có tương xứng với việc bắt mọi user hiện hữu tải lại từ 0 trong lần chạy đầu sau nâng cấp không?
- **B4.** Trong **cùng một run chưa bind**, workers được chạy tới hết và run đó **có thể finalize thành `Completed`** — trong khi §1 của spec tuyên bố "acknowledged coverage belongs to one representation". Nếu origin đổi nội dung **giữa run** (deploy mới, không ETag), các segment của cùng một run có thể thuộc hai representation khác nhau mà không cơ chế nào phát hiện, trừ checksum do user cấp (thường không có). Đây có phải lỗ hổng trong chính luật của PR 4 không? Nếu có, mức ưu tiên nào, và spec nên nói gì?

### C. 416 classifier

- **C1.** Xóa success arm: có flow hợp lệ nào từng phụ thuộc nó không (kể cả qua early return)? Xét riêng trường hợp server **rút ngắn** resource giữa hai run: bound match (ETag cũ chưa kịp đổi ở edge), local `done` theo length cũ, 416 với total mới nhỏ hơn ⇒ classifier đi đường nào, task có thoát được không, hay kẹt `RangeNotSatisfiable` đốt retry budget rồi `Failed` oan?
- **C2.** 416 theo RFC mang `Content-Range: bytes */total`; server không gửi, hoặc gửi `*/*`, thì rơi vào nhánh "không có total dùng được" ⇒ `RangeNotSatisfiable`. Nếu nguyên nhân thật là representation đã đổi, task sẽ **không** được restart mà đốt budget — spec chấp nhận đánh đổi này ở đâu, và có nên phân biệt "416 không total" với "416 total khớp" chặt hơn không?
- **C3.** Regression fixture chỉ test classifier như một hàm. Đủ chưa, hay cần ít nhất một fixture end-to-end qua `run_segment` (vì arm bị xóa nằm trong tương tác early-return × 416-path, đúng chỗ unit test hàm rời dễ bỏ sót)?

### D. State matrix

- **D1.** `fail()` giữ `Queued`: run thua cuộc bị discard cả error string lẫn coverage update. Khi run mới (resume/retry) bắt đầu, nó có cần biết run cũ đã chết vì lỗi gì không — hay mất thông tin đó là đúng thiết kế? Có trường hợp nào state `Queued` bị giữ nhưng **không ai** spawn run tiếp (task treo ở Queued vĩnh viễn) không?
- **D2.** "Definitive" gồm representation mismatch: nhưng mismatch có thể **thoáng qua** (CDN đang propagate bản mới, các edge chưa đồng bộ). Spec cho đúng **một** restart mỗi run; mismatch thứ hai ⇒ `Failed`. Một restart có đủ cho origin eventually-consistent không? Nếu không, cơ chế đúng là gì (đếm theo thời gian? theo số run?) mà vẫn không phá luật chống vòng lặp?
- **D3.** Luật "retryable error đọc lại state trước khi sleep": giữa lúc đọc và lúc sleep, state có thể đổi (cancel tới ngay sau read). Run ngủ dậy rồi thử lại trên task đã `Canceled` — fence nào chặn nó publish/write bytes? Trả lời phải chỉ rõ cơ chế (generation? token? state re-check ở đầu loop?) chứ không nói "PR 3 lo".
- **D4.** Sửa event của `Command::Pause` (emit state thật): có consumer nào (GUI row state, CLI `watch`, tray) đang **dựa vào** event `Paused` vô điều kiện cũ không? Nếu chưa kiểm chứng được, ghi UNKNOWN và nói cần kiểm gì.
- **D5.** Matrix "settle" nhưng cố ý để ngoài: `Command::Cancel` ghi `Canceled` đè cả `Completed`. Một state matrix để sót một writer ghi đè terminal state thì còn gọi là settled được không? Hay việc đóng băng nó là kỷ luật phạm vi đúng? Nêu rõ phía bạn chọn và cái giá của phía còn lại.
- **D6.** Hệ quả của Failed-sticky (đã chốt §4.2) ở **startup kế tiếp**: CLI `watch` resume cả `failed`; GUI resume-all thì sao? Có flow nào từng trông cậy shutdown biến `Failed` thành `Paused` để sáng hôm sau task tự chạy lại êm hơn không? Nếu Failed-sticky làm một task lỗi vĩnh viễn nằm trong filter Failed chờ Retry tay — đó có đúng ý đồ sản phẩm mà spec mô tả không?

### E. Xuyên suốt

- **E1.** Chỉ một chỗ trong thiết kế 4b mà theo bạn **lén dựa vào generation** để an toàn representation (spec cấm điều đó ở §1). Nếu không có, ghi PASS và chỉ ra chỗ dễ bị đọc nhầm nhất.
- **E2.** Fallback H3→H2/H1 "cùng bound, cùng plan": response fallback đến từ edge/transport khác; nếu ETag ở đó khác (deploy lệch), mismatch ⇒ restart — và run sau lại thử H3 trước, lại fallback, lại mismatch: có vòng lặp xuyên run nào mà luật "một restart mỗi run" không chặn được không?
- **E3.** Lỗ hổng schema-2 (đã chấp nhận §4.4): định lượng nó. Binary tiền-PR4 nào đang tồn tại ngoài repo này (pre-1.0, repo còn private)? Nếu thực tế chỉ có binary do đội tự build, rủi ro là lý thuyết hay thực hành? Và chiều ngược lại: row do binary **mới** ghi (có bound) bị binary **cũ** đọc và resume kiểu cũ rồi finalize — journal PR 2 có chặn được bytes sai khi **không** có checksum user cấp không?
- **E4.** §3.5 liệt kê hai oracle còn mở (partial-cancel coverage, stale-snapshot persist). Lập luận hoàn chỉnh của 4b có **dựa ngầm** vào một trong hai không? Nếu có, 4b không nên merge trước khi oracle đó đóng — nêu rõ đường phụ thuộc.

---

## 6. Định dạng trả lời

- Trả lời theo đúng thứ tự §5 (A1…E4); mỗi câu: **PASS / FAIL / RISK / UNKNOWN** + lý do + bằng chứng hoặc phản ví dụ. Không có bằng chứng thì ghi UNKNOWN, đừng đoán thành PASS.
- Mọi đề xuất sửa spec: gắn **P0** (chặn merge 4b) / **P1** (sửa trước khi claim 4b) / **P2** (backlog).
- Dòng cuối: **Verdict:** `APPROVE spec` | `APPROVE with notes` | `CHANGES REQUESTED` | `BLOCK`.
- Trả lời của bạn đi qua Cino về Garen; Viktor (chủ spec) sẽ viết disposition và archive cả packet + rebuttal + disposition vào repo trước khi 4b được merge.

— Garen (soạn thay mặt Viktor & Cino)
