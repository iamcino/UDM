# Phản biện Qwen — Usagi PR 4 (representation & encoding gates)

Ngày: **2026-11-08**.  
Vai trò: researcher / independent critic. Không sửa source, không merge, không chạy runtime.  
Trạng thái chung: **NOT RUN**. Darius ALL PASS là **PROVIDED-EVIDENCE** cho design gate, không tự nâng thành runtime proof.

Nguồn chính dùng trong lượt này:

- Packet PR 4: **PROVIDED-EVIDENCE**.
- RFC 9110 §6.4.1 từ Knowledge Base: **DOC-VERIFIED** — 200 OK cho GET là representation hiện tại của target resource; 206 Partial Content là một/phần nhiều parts của selected representation.  
  `https://www.rfc-editor.org/rfc/rfc9110.html#section-6.4.1`
- RFC 9110 §15.3.7.3 và các mục validator/range khác được packet/Codex nêu: **PROVIDED-EVIDENCE**; tôi không tự mở lại full text trong lượt này.
- Các quyết định của Cino ở §4: **PROVIDED-EVIDENCE**, không tranh luận lại, chỉ tấn công hệ quả chưa được spec xử lý.

---

## Tóm tắt verdict

**Verdict: CHANGES REQUESTED** cho slice 4b.

Slice 4a state matrix có thể tiếp tục chuẩn bị, nhưng 4b representation/encoding/416 chưa nên merge/claim cho tới khi đóng được ba điểm P0 dưới đây. Phần lớn thiết kế PR 4 đi đúng hướng an toàn: thà restart/fail còn hơn ghép bytes thuộc hai representation khác nhau. Tuy nhiên có vài hệ quả chưa được spec khóa chặt, đặc biệt:

1. unbound task vẫn có thể cho phép nhiều segment trong cùng run nếu planner không bị ràng buộc;
2. representation mismatch có thể tạo vòng lặp restart xuyên run nếu "một restart mỗi run" được reset bởi automatic restart;
3. supervisor persist stale snapshot có thể làm resurrect bound/progress cũ nếu chưa có fence/epoch cho persist path.

---

# A. Identity tuple

## A1. Strong ETag verbatim equality

**Status: PASS với RISK availability — P2.**

Strong ETag là validator đại diện cho selected representation. Việc so sánh verbatim, không chấp nhận weak `W/`, là an toàn. Nếu intermediary/CDN chuẩn hóa hoặc luân phiên hai dạng biểu diễn của cùng ETag, hệ quả là false mismatch → restart. Đây là lỗi availability, không phải lỗi integrity.

Điểm quan trọng:

- Verbatim equality không tự gây ghép bytes sai.
- Nếu hai ETag khác nhau chuỗi, client không có bằng chứng HTTP đáng tin rằng chúng là cùng representation.
- Nới lỏng bằng cách normalize value có thể tạo under-binding, ví dụ chấp nhận hai opaque tags khác nhau chỉ vì trông gần giống.

Khuyến nghị:

- Giữ verbatim cho 4b.
- Thêm diagnostic rõ khi mismatch chỉ do biểu diễn ETag khác nhau, để Codex/user biết nguyên nhân.
- Không tự động canonicalize ETag value. Nếu sau này muốn hỗ trợ CDN noncompliant, cần thiết kế riêng với allow-list hoặc explicit consent, không mặc định.

P2: tài liệu hóa giới hạn và thêm observability.

---

## A2. `total_size: None` là identity

**Status: FAIL — P1, có thể thành P0 nếu ảnh hưởng resume cốt lõi.**

Quy tắc hiện tại: `None` chỉ khớp `None`; length xuất hiện muộn hơn là representation khác. Điều này an toàn nhưng quá giòn với server thực tế.

Phản ví dụ hợp lý:

1. Probe/HEAD trả strong ETag nhưng không có `Content-Length` hoặc không có total đáng tin.
2. Range response đầu tiên trả `Content-Range: bytes 0-.../123456` hoặc `Content-Length` rõ ràng.
3. Theo luật hiện tại: `None → Some` là mismatch.
4. Task restart, xóa validator cũ.
5. Run sau probe lại không có length, range lại có length → lặp lại.

Kết quả: một download thực ra resumable có thể bị biến thành never-bind hoặc dead task.

RFC 9110 §6.4.1 cho phép 206 là parts của selected representation, nhưng việc probe không khai length không tự chứng minh representation khác. Nó chỉ chứng minh client chưa có đủ thông tin để bind.

Khuyến nghị sửa spec:

- Cho phép **initial bind upgrade** từ `None → Some(n)` khi chưa có byte nào được accepted/committed dưới bound `None`.
- Nếu đã có persisted/committed bytes dưới bound `None`, không được resume mù; phải discard hoặc restart từ 0.
- `Some(n) → None` vẫn nên là mismatch, vì client đã bind vào total cụ thể mà response mới không chứng minh được total đó.
- Nếu response có total nhưng không có strong ETag, vẫn không bind; quyết định của Cino về no strong ETag giữ nguyên.

Đây là P1 trước khi claim 4b vì nó ảnh hưởng trực tiếp tính năng resume. Nếu Codex chứng minh planner/probe thực tế luôn lấy total trước khi ghi byte, có thể hạ xuống P2, nhưng packet chưa có bằng chứng đó.

---

## A3. `final_url` trong identity

**Status: RISK — P1.**

`final_url` verbatim bảo vệ chống redirect sang resource khác, nhưng cũng giết resume với signed URL/token rotation.

Ca thực tế:

- User nhận link tải có query token: `https://cdn.example/file.bin?sig=AAA`.
- Lần chạy sau token đổi: `https://cdn.example/file.bin?sig=BBB`.
- Nội dung, strong ETag, total, encoding có thể y hệt.
- Nếu `final_url` là phần bắt buộc của identity, bound vô dụng: restart mọi run.

Câu hỏi spec có phân biệt redirect cố định với token phiên không: theo packet, chưa có cơ chế phân biệt rõ.

Khuyến nghị:

- Không nới mặc định thành "bỏ final_url hoàn toàn", vì query/path có thể chọn representation khác.
- Nên tách thành hai lớp:
  1. **resource identity**: origin authority + normalized path + strong ETag + total + encoding + header_scope;
  2. **request URL**: dùng để phát hiện redirect đáng ngờ, nhưng không nhất thiết phải bằng verbatim nếu các thành phần identity mạnh khác khớp.
- Nếu URL đổi chỉ ở query token và strong ETag/total/encoding/scope khớp, có thể cho phép bind lại mà không restart từ 0, nhưng phải có policy rõ và redact token trong log/UI.
- Nếu URL đổi ở path hoặc authority, vẫn nên mismatch/restart.
- Với signed path token, không có cách an toàn umum; nên chấp nhận restart hoặc yêu cầu user paste link mới.

Ít nhất 4b phải tài liệu hóa: signed URL rotation có thể làm resume thất bại. Nếu muốn ship resume cho CDN token, cần thêm P1 design "volatile query allowance" trước khi claim.

---

## A4. `header_scope`

**Status: FAIL nếu để mở — P1.**

Spec gọi `header_scope` là "non-secret scope id" nhưng chưa định nghĩa:

- ai tính;
- tính từ header nào;
- canonicalization ra sao;
- xử lý `Vary` chứa header bí mật thế nào;
- chống collision ra sao;
- hành vi khi scope thiếu/không ổn định.

Nếu để mở, 4b không thể coi là đã chốt identity tuple.

Rủi ro:

- Under-coverage: hai scope khác nhau va chạm cùng id → bytes của representation A được tính cho B.
- Over-coverage: scope quá rộng → false mismatch, restart vô ích.
- Secret leak: nếu scope hash包含 Cookie/Authorization, có thể tạo correlation hoặc lưu dấu vết nhạy cảm.

Khuyến nghị tối thiểu cho 4b:

- Nếu chưa định nghĩa đầy đủ, chỉ chấp nhận `header_scope = "none"` và không bind khi response có `Vary` chứa chiều biến đổi không tầm thường.
- Nếu muốn hỗ trợ scope, định nghĩa deterministic:
  - lấy các header phi bí mật ảnh hưởng representation, ví dụ `Vary` đã normalize, `Content-Language` nếu có, các dimension được allow-list;
  - loại trừ `Cookie`, `Authorization`, `Set-Cookie`, token, personalization secret;
  - hash bằng thuật toán collision-resistant, ví dụ SHA-256 trên canonical serialization;
  - lưu scope id không phải raw header bí mật.
- Phải có test: cùng headers → cùng scope; khác dimension đại diện → khác scope; secret headers không vào scope.

P1: chốt algorithm hoặc khóa 4b ở `none`.

---

## A5. Loại `Content-Type` khỏi identity tuple

**Status: PASS.**

`Content-Type` là representation metadata, không phải byte payload. Với download manager, mục tiêu là lưu đúng byte. Nếu strong ETag khớp, total khớp, encoding identity/absent, header_scope khớp, thì thay đổi `Content-Type` đơn thuần không đủ để chứng minh byte sequence khác.

Phản ví dụ mạnh nhất có thể nghĩ tới:

- Server trả cùng ETag nhưng body khác vì `Content-Type` khác.

Nhưng nếu body khác, strong ETag lẽ ra phải khác. Đó là lỗi validator phía server, không phải lý do để client nới identity. Nếu client bắt đầu tin `Content-Type` như một phần identity byte-level, sẽ tạo false mismatch khi server chỉ sửa metadata.

Khuyến nghị:

- Giữ `Content-Type` ngoài identity tuple.
- Dùng `Content-Type` cho UI/category/heuristic, không dùng làm security verdict.
- Nếu muốn hỗ trợ multipart hoặc content-type đặc biệt ảnh hưởng cách parse body, đó là feature riêng, không thuộc PR 4 byte integrity.

P2: ghi rõ trong docs rằng `Content-Type` không xác minh toàn vẹn byte.

---

## A6. Encoding gate chỉ nhận absent/`identity`

**Status: RISK — P1.**

Nếu server luôn trả `Content-Encoding: gzip` cho range response dù client request identity, task sẽ không bao giờ tiến byte. Full restart không cứu được vì run sau vẫn gặp cùng encoding.

Đây là "unsupported content coding" chứ không chỉ representation mismatch thông thường.

Vấn đề:

- Range offset và checkpoint phải tương ứng byte representation trên disk.
- Transparent gzip decoding làm phức tạp identity: byte đã ghi là decoded hay encoded? Range tiếp theo request theo representation nào?
- Với download manager ổn định, từ chối encoding không rõ ràng là an toàn.

Nhưng spec phải gọi tên đúng:

- Không nên để nó thành vòng restart mơ hồ.
- Nên classify là **definitive unsupported encoding** hoặc ít nhất mismatch có thông báo rõ.
- Microcopy EN/VI nên nói: máy chủ nén nội dung khi tải phân đoạn; UDM hiện không hỗ trợ an toàn cho loại response này.

Khuyến nghị:

- 4b giữ gate absent/identity.
- Thêm terminal error rõ cho `Content-Encoding` không supported, không đốt retry budget vô ích.
- Hậu stable mới xét hỗ trợ gzip/br nếu có thiết kế decode + identity + range đúng chuẩn.

P1.

---

# B. Không bind ⇒ không resume, và legacy

## B1. Tỷ lệ server chỉ có weak ETag hoặc Last-Modified

**Status: UNKNOWN — P2 đo lường.**

Packet không cung cấp dataset. Tôi không có bằng chứng định lượng về tỷ lệ server thực tế chỉ gửi weak ETag hoặc chỉ Last-Modified.

Những gì có thể nói an toàn:

- Nhiều static server có ETag mạnh, nhưng không phải tất cả.
- CDN/proxy có thể cấu hình khác nhau.
- Một số endpoint động chỉ có Last-Modified hoặc không có validator mạnh.
- Quyết định "no strong ETag ⇒ no resume" là an toàn nhưng có thể làm resume trở thành ngoại lệ với một phần web thực tế.

Không nên đoán tỷ lệ thành PASS/FAIL. Cần corpus đo riêng, nhưng phải tuân thủ no telemetry và không gọi hàng loạt domain công cộng tùy tiện.

Khuyến nghị:

- Trước release, Codex có thể lập một small local/manual corpus các endpoint test quen thuộc, không phải telemetry.
- Nếu tỷ lệ no-strong-ETag cao, cân nhắc post-stable opt-in "best-effort resume" với cảnh báo rõ, không mặc định.

P2.

---

## B2. Đóng cửa qualified `Last-Modified`

**Status: PASS cho mặc định stable — P2 cho opt-in sau stable.**

Lập luận của Viktor hợp lệ:

- `Last-Modified` có độ phân giải thường 1 giây.
- File có thể bị thay cùng size trong cùng giây.
- Đồng hồ server/proxy có thể lệch.
- Intermediary có thể làm mất tính strong validator.
- Với download manager, ưu tiên integrity hơn availability.

Qualified policy kiểu exact `Last-Modified` + total + identity encoding có thể giảm restart, nhưng vẫn không tương đương strong ETag. Nó chỉ nên là chế độ rủi ro có chủ đích, không mặc định.

Khuyến nghị:

- Giữ đóng cửa cho stable.
- Post-stable có thể xét setting rõ: "Cho phép resume không strong ETag (rủi ro)", kèm warning và không báo Verified.
- Không tự động bật.

P2.

---

## B3. Legacy `none` discard progress dù có strong ETag lưu sẵn

**Status: PASS cho pre-release/private — P2 nếu có public beta.**

Rủi ro của việc tin hồi tố là thật:

- Byte cũ có thể được chấp nhận trước khi có encoding gate.
- Có thể trộn 200/206 không cùng representation.
- Strong ETag lưu sẵn có thể đến từ logic cũ không verbatim, không phân biệt weak/strong, không bind total/encoding.
- Không có cách chắc chắn rằng partial file hiện tại thuộc đúng representation mới bind.

Với repo private/pre-1.0, buộc restart một lần là chấp nhận được. Với public user, đây là UX cost lớn.

Khuyến nghị:

- Nếu chỉ có binary nội bộ: PASS.
- Nếu đã có beta công khai: thêm migration note, có thể một lần cho user chọn "resume legacy (không bảo đảm)" nhưng không mặc định và không báo Verified.
- Không tự động trust hồi tố.

P2.

---

## B4. Cùng run chưa bind có thể finalize thành Completed với nhiều segment

**Status: RISK/UNKNOWN — P0 nếu planner không cưỡng chế single-range.**

Đây là điểm nguy hiểm nhất về integrity trong mục B.

Nếu task chưa bind mà engine vẫn cho phép nhiều segment/worker song song trong cùng run, thì các segment có thể thuộc hai representation khác nhau nếu origin deploy giữa run. Không có strong ETag/bind nghĩa là không có cơ chế HTTP đáng tin để phát hiện. Checksum user cấp thường không có.

RFC 9110 §6.4.1: 206 là parts của selected representation. Nếu không xác định được selected representation, không được splice parts.

Quyết định của Cino nói no strong ETag ⇒ restart offset 0, one segment. Nhưng packet chưa chứng minh planner/runner hiện tại cưỡng chế điều đó trong cùng run.

Khuyến nghị bắt buộc trước 4b:

- Spec phải nêu invariant rõ:
  - `representation_bound == none` ⇒ planner chỉ tạo **một range** cho toàn bộ file/remaining file;
  - không có concurrent segment workers;
  - không có early finish dựa trên nhiều segment;
  - nếu response là 200, chấp nhận toàn bộ; nếu 206, phải là whole remaining range và vẫn cần identity các trường hợp sau.
- Nếu code hiện tại đã đảm bảo, thêm test oracle chứng minh.
- Nếu chưa, đây là P0 vì có thể silently ghép hai representation.

P0 conditional: chưa merge 4b cho tới khi có proof/test invariant này.

---

# C. 416 classifier

## C1. Xóa success arm `done >= len → mark_finished`

**Status: PASS.**

Không thấy flow hợp lệ nào cần giữ success arm mù.

Ca server rút ngắn resource giữa hai run:

- Bound cũ có ETag/length cũ.
- Local done theo length cũ.
- Request range mới nhận 416 với `Content-Range: bytes */new_total`.
- Nếu total khác bound ⇒ representation mismatch ⇒ restart, không mark_finished.
- Nếu total khớp bound nhưng segment còn thiếu ⇒ RangeNotSatisfiable, không finish.
- Nếu segment đã complete và bound match plan ⇒ early return bypass network, không cần 416 success arm.

Điều quan trọng: early return chỉ hợp lệ khi bound match plan. Legacy unbound không được đi đường success đó.

Khuyến nghị:

- Giữ xóa success arm.
- Thêm fixture cho "resource shortened between runs" để chứng minh đi restart, không finalize oan.

P2 test bổ sung.

---

## C2. 416 không có total hoặc `*/*`

**Status: RISK — P2.**

RFC 9110 mong đợi 416 có `Content-Range` total, nhưng server có thể thiếu hoặc sai. Nếu không có total dùng được, spec hiện tại coi là `RangeNotSatisfiable`, không restart.

Điều này an toàn vì không đoán completion. Nhưng có thể gây Failed oan nếu nguyên nhân thật là representation changed mà server không chịu gửi total.

Khuyến nghị:

- Giữ "416 không bao giờ cộng coverage, không finish".
- Có thể cân nhắc one-shot restart cho 416 missing total nếu chưa có byte accepted, nhưng phải có budget chống loop.
- Ít nhất thông báo phải rõ: server báo range không thỏa mãn nhưng không cung cấp total; UDM không thể xác minh an toàn.

P2.

---

## C3. Regression fixture chỉ test classifier như hàm

**Status: FAIL — P1.**

Unit test classifier là cần nhưng chưa đủ. Arm bị xóa nằm trong tương tác với:

- early return khi segment đã complete;
- bound match/mismatch;
- legacy unbound progress;
- 416 path trong `run_segment`;
- checkpoint/coverage không đổi.

Nếu chỉ test hàm classifier, dễ bỏ sót lỗi: early return vẫn mark finished cho unbound `done >= len`, hoặc 416 total mismatch vẫn đi vào finish path cũ.

Khuyến nghị:

- Thêm ít nhất một fixture end-to-end qua `run_segment`:
  1. unbound, local done >= old len, server 416 total mới ⇒ không finished, không coverage increase;
  2. bound match, segment complete ⇒ early return không network, vẫn an toàn;
  3. bound mismatch + 416 total khác ⇒ restart path;
  4. 416 no total ⇒ RangeNotSatisfiable, không finish.

P1 trước khi claim 4b.

---

# D. State matrix

## D1. `fail()` giữ `Queued`

**Status: RISK — P1.**

Giữ `Queued` là đúng hướng: resume/retry trong drain không bị stale fail ghi đè. Nhưng có hai hệ quả cần khóa:

1. **Mất error string của run thua cuộc**  
   Có thể chấp nhận vì run mới sẽ tạo error mới. Nhưng nên log stale error ở diagnostic local để không mất dấu vết.

2. **Task treo ở `Queued` vĩnh viễn**  
   Nếu command set `Queued` nhưng không spawn run tiếp, hoặc supervisor không schedule Queued, task sẽ chết lâm sàng.

Khuyến nghị:

- Invariant: mọi transition sang `Queued` phải đi kèm schedule spawn hoặc được supervisor watchdog pickup.
- Test: resume/retry trong drain → old run fail keeps Queued → new run được spawn → không treo.
- Stale run không được publish error, nhưng có thể ghi log internal.

P1.

---

## D2. Representation mismatch có thể thoáng qua

**Status: RISK — P1.**

CDN eventually consistent có thể khiến các edge trả ETag khác nhau trong thời gian deploy. Một restart mỗi run có thể không đủ nếu:

- run mới lại hit edge khác;
- mismatch đầu tiên触发 restart;
- restart tạo run mới;
- run mới lại mismatch đầu tiên;
- lặp vĩnh viễn.

Nếu "một restart mỗi run" reset theo run mới, đây là loop xuyên run.

Khuyến nghị:

- Representation mismatch phải có **task-level budget**, không chỉ run-level.
- Ví dụ: tối đa 1–2 restart do mismatch trong cửa sổ thời gian/cooldown, sau đó Failed definitive.
- Automatic restart phải consume budget.
- Không cho phép vô hạn restart chỉ vì mỗi run chỉ thấy một mismatch.

P1, liên quan chặt E2.

---

## D3. Retryable error đọc state trước khi sleep

**Status: FAIL — P1.**

Spec nói retryable error đọc lại state trước khi sleep, nhưng giữa read và sleep state có thể đổi. Run ngủ dậy có thể thử retry trên task đã `Canceled`.

Không được trả lời chung chung "PR 3 lo". Cần chỉ rõ cơ chế:

Khuyến nghị bắt buộc:

- Backoff sleep phải cancellable bằng cancel token, ví dụ select giữa sleep và token cancelled.
- Sau khi sleep/wake, trước bất kỳ network/write/publication nào:
  - recheck cancel token;
  - recheck state ownership theo matrix;
  - fence generation trước write;
  - publication chỉ qua matrix.
- Nếu state không còn thuộc run hiện tại, dừng loop, không gọi `fail()`, không write.

P1.

---

## D4. Sửa event `Command::Pause` emit state thật

**Status: UNKNOWN — P1.**

Packet không cung cấp danh sách consumer. Cần kiểm tra:

- GUI row state;
- CLI `watch`;
- tray menu;
- popup active downloads;
- logs/diagnostics.

Nếu có consumer tin event `Paused` vô điều kiện, sửa matrix có thể làm lộ hành vi cũ.

Khuyến nghị:

- Grep/audit event subscribers.
- Thêm test: pause trên terminal state emit state thật đang lưu, không emit `Paused` giả.

P1.

---

## D5. `Command::Cancel` ghi `Canceled` đè `Completed` để ngoài phạm vi

**Status: RISK — P2, nhưng cần guard tối thiểu.**

Về kỷ luật phạm vi, đóng băng là chấp nhận được cho 4b. Nhưng một state matrix "settled" mà còn một writer ghi đè terminal state thì chưa thật sự đầy đủ.

Giá của phía để ngoài:

- CLI/GUI/user có thể cancel task đã Completed, làm mất trạng thái hoàn tất.
- Nếu Cancel kèm xóa file hoặc thay đổi destination, có thể nguy hiểm.

Khuyến nghị tối thiểu:

- 4b có thể không giải quyết toàn diện, nhưng command handler nên reject/no-op Cancel trên `Completed`, hoặc ít nhất không ghi đè terminal state trong PR này.
- Nếu giữ nguyên hành vi cũ, phải ghi rõ là known gap và có test không cho phép Cancel đè Completed trong flow mới.

P2 nếu có guard; P1 nếu không có guard.

---

## D6. Hệ quả Failed-sticky ở startup kế tiếp

**Status: RISK — P1.**

Cino đã chốt Failed sticky. Vậy các flow tự động không được biến Failed thành Paused hoặc tự resume.

Cần kiểm tra:

- CLI `watch` có resume cả `failed` không;
- GUI resume-all có bao gồm Failed không;
- startup reconciliation có auto-retry Failed không;
- tray Resume all có ảnh hưởng Failed không.

Khuyến nghị:

- Resume-all/Resume all chỉ áp dụng cho Queued/Paused/Downloading/Retrying tùy policy, không gồm Failed.
- CLI watch nếu muốn resume Failed phải là explicit flag, không mặc định.
- Startup giữ Failed nguyên trạng, chờ Retry tay.

P1.

---

# E. Xuyên suốt

## E1. Chỗ nào lén dựa vào generation cho representation safety?

**Status: PASS, với lưu ý đọc nhầm.**

PR 4 không được dùng generation-per-run như fence representation. Representation safety phải đến từ:

- strong ETag verbatim;
- total size;
- final/authority context;
- encoding gate;
- header_scope;
- bound match trước khi write/finish.

Generation fence của PR 3 chỉ bảo vệ stale run không mutate state. Nó không chứng minh bytes thuộc cùng representation.

Chỗ dễ bị đọc nhầm nhất:

- `seg.done` chỉ tiến dưới generation fence; nếu ai đó nghĩ generation fence đủ để mark finished, sẽ bỏ qua bound match.
- Early return "segment complete" phải kiểm bound match, không chỉ done flag.

Khuyến nghị:

- Spec nên có một dòng invariant: "Generation fences state mutation; representation bound fences byte identity. Cả hai phải cùng đúng trước khi mark_finished."

P2 tài liệu hóa.

---

## E2. Fallback H3→H2/H1 và vòng lặp xuyên run

**Status: FAIL — P1.**

Nếu mỗi run thử H3, fallback H2/H1, và edge khác trả ETag khác do deploy skew, thì:

- run hiện tại mismatch lần 1 → restart;
- restart có thể tạo run mới;
- run mới lại mismatch lần 1 → restart;
- nếu counter reset theo run, loop vĩnh viễn.

Luật "một restart mỗi run" không chặn được nếu automatic restart được tính là run mới.

Khuyến nghị:

- Representation mismatch restart phải có task-level counter/cooldown, không reset bởi automatic restart.
- Fallback transport không được tự động reset mismatch budget.
- Nếu mismatch lặp lại do transport/edge skew, task nên Failed definitive sau budget nhỏ, kèm thông báo rõ.

P1, nên đóng trước 4b vì ảnh hưởng availability và có thể đốt bandwidth.

---

## E3. Lỗ hổng schema-2 và downgrade

**Status: RISK — P2.**

Repo private/pre-1.0 nên số binary tiền-PR4 tồn tại ngoài repo này có thể rất ít. Nếu chỉ có binary do đội tự build, rủi ro thực hành thấp.

Chiều nguy hiểm hơn:

- Binary mới ghi row có `representation_bound`.
- Binary cũ đọc row, bỏ qua field mới.
- Binary cũ resume kiểu cũ và finalize.
- Không có checksum user cấp ⇒ journal PR 2 không chặn được bytes sai về mặt representation.

Khuyến nghị:

- Tài liệu hóa: không hỗ trợ downgrade sau PR 4.
- Nếu có beta public, cân nhắc xóa/migrate DB hoặc yêu cầu restart từ 0 khi phát hiện binary cũ đọc DB mới.
- Lâu dài, schema version hoặc compatibility marker có thể cần, nhưng Cino đã chốt giữ schema 2 cho PR này; chỉ ghi nhận giới hạn.

P2.

---

## E4. Phụ thuộc vào hai oracle còn mở

**Status: FAIL/P1 cho stale-snapshot persist; RISK/P1 cho partial-cancel coverage.**

Hai oracle còn mở từ PR 3:

1. partial-cancel coverage;
2. stale-snapshot persist.

4b có phụ thuộc ngầm không?

### Partial-cancel coverage

PR 4 dùng coverage/segment done để quyết định early return và resume. Nếu partial-cancel coverage advance sai, 4b có thể tin nhầm rằng segment đã complete hoặc offset đã bind.

Tuy nhiên nếu PR 1 checkpoint identity đã đủ chứng minh, có thể tạm chấp nhận. Nhưng packet chưa đóng oracle này.

Khuyến nghị:

- Thêm fixture: cancel giữa body sau N bytes → coverage = N, segment not done, resume từ N, final hash khớp.
- Nếu chưa có, 4b không nên claim early-return an toàn tuyệt đối.

P1.

### Stale-snapshot persist

Đây là phụ thuộc nguy hiểm hơn.

PR 4 lưu `representation_bound` trong TaskRecord và dựa vào restart/mismatch để xóa validator cũ. Nếu supervisor persist có thể commit snapshot stale sau khi state/bound đã đổi, thì:

- bound cũ có thể resurrect;
- progress cũ có thể quay lại;
- mismatch/restart bị vô hiệu hóa một phần.

Lập luận "fence ở nguồn coverage" của PR 3 chưa đủ cho 4b vì bound là metadata representation, không chỉ coverage counter.

Khuyến nghị bắt buộc:

- Hoặc đóng stale-snapshot persist oracle bằng test/fence;
- Hoặc thêm persist epoch/generation-like token cho snapshot, reject commit nếu snapshot không còn current;
- Hoặc chứng minh persist path luôn đọc current state dưới lock atomic và không thể commit stale bound.

Nếu không có một trong ba điều trên, đây có thể là P0 vì làm hỏng toàn bộ representation gate.

---

# P0 / P1 / P2 tổng hợp

## P0 — chặn merge 4b

1. **Chứng minh hoặc cưỡng chế invariant unbound single-range**  
   `representation_bound == none` không được cho phép nhiều segment/worker splice trong cùng run. Nếu chưa có proof/test, 4b có thể silently ghép hai representation.

2. **Đóng stale-snapshot persist dependency**  
   PR 4 bound/progress không được resurrect bởi supervisor persist stale. Cần persist fence/epoch hoặc test chứng minh atomic current-state snapshot.

3. **Chặn vòng lặp representation mismatch xuyên run**  
   "Một restart mỗi run" phải đi kèm task-level budget/cooldown. Automatic restart không được reset counter vô hạn.

Nếu Codex chứng minh 1 và 3 đã được xử lý trong 4a/implementation hiện có, có thể hạ xuống P1. Riêng 2 nên có evidence trước khi claim 4b.

---

## P1 — sửa trước khi claim 4b là complete

1. A2: cho phép `total_size None → Some` initial bind khi chưa có accepted bytes; không dead-task hóa server omit length ở probe.
2. A4: định nghĩa `header_scope` hoặc khóa 4b ở `none`.
3. A6: gọi tên unsupported content coding là definitive error rõ, không restart mơ hồ.
4. C3: thêm end-to-end fixture cho 416 × early return × unbound/bound.
5. D1: bảo đảm `Queued` luôn được schedule/watchdog pickup.
6. D3: backoff sleep cancellable + post-sleep state/generation/token recheck trước write/publish.
7. D4: audit event consumers cho Pause state thật.
8. D6: align resume-all/CLI watch/tray không auto-resume Failed.
9. E4 partial-cancel coverage: thêm oracle hoặc dẫn chứng PR 1 đã đóng đủ.

---

## P2 — backlog / tài liệu hóa

1. A1: diagnostic cho ETag syntax skew.
2. A3: policy signed URL/token rotation, có thể post-stable.
3. B1: đo corpus server weak/no ETag, không telemetry.
4. B2: qualified Last-Modified opt-in sau stable với warning.
5. B3: migration note cho public beta nếu có.
6. C2: xử lý mềm hơn cho 416 missing total.
7. D5: guard Cancel trên Completed.
8. E1: tài liệu invariant generation vs representation bound.
9. E3: no-downgrade policy cho schema-2 hole.

---

# Câu trả lời ngắn cho từng mục theo yêu cầu

| Mục | Status | Kết luận rút gọn |
|---|---|---|
| A1 | PASS/RISK | Verbatim ETag an toàn; giá là availability, không nới mặc định. |
| A2 | FAIL/P1 | `None → Some` không nên là mismatch vĩnh viễn khi chưa có byte accepted. |
| A3 | RISK/P1 | `final_url` verbatim giết signed URL resume; cần policy hoặc tài liệu rõ. |
| A4 | FAIL/P1 | `header_scope` chưa định nghĩa thì 4b chưa chốt identity. |
| A5 | PASS | Content-Type không nên vào byte identity khi strong ETag đã bind. |
| A6 | RISK/P1 | Server always gzip range phải là unsupported coding terminal, không loop. |
| B1 | UNKNOWN | Chưa có dataset tỷ lệ server weak/no ETag. |
| B2 | PASS | Đóng qualified Last-Modified là đúng cho stable. |
| B3 | PASS/P2 | Discard legacy an toàn; chỉ cần migration note nếu có public beta. |
| B4 | RISK/P0 | Unbound multi-segment là hole nếu planner không cưỡng chế single-range. |
| C1 | PASS | Xóa 416 success arm đúng; early return bound match đủ. |
| C2 | RISK/P2 | 416 no total an toàn nhưng có thể Failed oan. |
| C3 | FAIL/P1 | Classifier unit chưa đủ; cần end-to-end run_segment fixture. |
| D1 | RISK/P1 | Queued phải được schedule, không treo. |
| D2 | RISK/P1 | Mismatch thoáng qua cần task-level budget. |
| D3 | FAIL/P1 | Phải có cancellable sleep và post-sleep recheck rõ. |
| D4 | UNKNOWN/P1 | Cần audit consumer event Pause. |
| D5 | RISK/P2 | Freeze scope được, nhưng nên guard Cancel trên Completed. |
| D6 | RISK/P1 | Failed sticky phải được mọi resume flow tôn trọng. |
| E1 | PASS | Generation không phải representation fence; chỉ dễ đọc nhầm. |
| E2 | FAIL/P1 | One restart per run có thể loop xuyên run nếu reset counter. |
| E3 | RISK/P2 | Schema-2 downgrade chủ yếu lý thuyết nếu private, nhưng cần no-downgrade policy. |
| E4 | FAIL/P1/P0 | 4b phụ thuộc stale-snapshot persist; phải đóng hoặc fence. |

---

# Yêu cầu tối thiểu để chuyển thành APPROVE with notes

Codex/Viktor có thể archive rebuttal và tiếp tục 4b nếu bổ sung được:

1. Test/invariant: unbound task chỉ một range, không splice.
2. Test/fence: supervisor persist không commit stale bound/progress.
3. Spec: representation mismatch có task-level budget/cooldown, không reset vô hạn.
4. Spec: `total_size None → Some` initial bind an toàn hoặc bằng chứng không xảy ra thực tế.
5. Spec: `header_scope` định nghĩa rõ hoặc khóa `none`.
6. Fixture: 416 end-to-end qua `run_segment`.
7. Mechanism: retry sleep cancellable + post-sleep recheck.
8. Audit: Pause event consumers và resume flows không vi phạm Failed sticky.

Nếu chỉ có design note mà chưa có evidence cho 1–3, tôi giữ **CHANGES REQUESTED**.

---

# Verdict

**CHANGES REQUESTED** cho slice 4b.

Slice 4a state matrix có thể tiếp tục chuẩn bị, nhưng 4b representation/encoding/416 chưa nên merge/claim cho tới khi đóng được ba điểm P0:

1. Invariant unbound single-range.
2. Stale-snapshot persist fence.
3. Task-level mismatch budget chống loop xuyên run.

P0 (chặn merge 4b): ba mục trên.  
P1 (sửa trước khi claim 4b): chín mục trong bảng tổng hợp.  
P2 (backlog): chín mục trong bảng tổng hợp.

Assumptions / NOT VERIFIED:

- Không đọc repo private ngoài packet.
- Không chạy cargo test, không chạy Windows runtime, không benchmark.
- Không xác minh độc lập supervisor persist code path; chỉ dựa vào mô tả packet.
- Không xác minh planner hiện tại có cưỡng chế single-range cho unbound task hay không.
- Không xác minh event consumer list cho `Command::Pause`.
- Không xác minh CLI `watch` / GUI resume-all / tray Resume all có auto-resume Failed hay không.
- Darius ALL PASS được dùng sebagai PROVIDED-EVIDENCE cho design gate, không tự nâng thành runtime proof hoặc power-loss proof.

— Qwen, researcher / independent critic.  
Packet do Garen xuất thay mặt Viktor & Cino. Source ownership PR 4: Viktor. Merge: Cino.