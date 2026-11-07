# Qwen — phản biện thiết kế Usagi PR 3 (generation fencing & prompt revocation)

**Ngày:** 2026-11-08  
**Người soạn packet:** Viktor (architecture/integration; claim trên `main` @ `9749ea2`)  
**Chủ dự án:** Cino  
**Vai trò của bạn:** researcher / independent critic — **không** sửa source, **không** merge  

Packet này **self-contained**. Trả lời từ đây; ghi rõ bằng chứng, giả định, và điều chưa kiểm chứng. Không cần quyền ghi repo. Nếu repo private không đọc được, dựa vào excerpt bên dưới.

---

## 0. Việc bạn phải làm (checklist)

1. **Phản biện thiết kế** PR #20 (Usagi PR 3) trước khi Cino merge — đây là gate còn lại sau Darius ALL PASS.
2. Trả lời từng câu hỏi mục **§5** (bắt buộc) và ghi rõ PASS / FAIL / RISK / UNKNOWN kèm lý do.
3. Chỉ ra lỗ hổng logic, giả định sai, hoặc chỗ “đủ cho engine hẹp” nhưng **không** đủ nếu tương lai có outstanding OS write / multi-path.
4. Không yêu cầu viết code. Nếu đề xuất sửa, nêu **ý** và mức ưu tiên (P0 chặn merge / P1 sau merge / P2 backlog).
5. Không suy Darius PASS thành chứng minh power-loss vật lý hoặc H2/H3 runtime.
6. Định dạng trả lời đề xuất: mục theo §5, cuối có **Verdict** một dòng: `APPROVE merge` | `APPROVE with notes` | `CHANGES REQUESTED` | `BLOCK`.

---

## 1. Bối cảnh sản phẩm

- Phần mềm: **Universal Download Manager (UDM)** — bins `udm`, `udm-cli`.
- Core package hiện tại: `udm-core`. Engine nâng cấp tên **Usagi**.
- Invariant: không telemetry, không admin/HKLM/service, data dưới thư mục user / portable.
- Chuỗi an toàn Usagi (Zed spec): PR1 durability → PR2 finalize → **PR3 fencing** → PR4 representation → PR5 fault chains → sau đó mới dual-stack/multi-path.

**PR #20 trạng thái lúc gửi packet**

| Mục | Giá trị |
|---|---|
| Branch | `claude/usagi-pr3-fencing` |
| Engine code | `b2a48c9` (F1 + F2); tip docs có thể cao hơn (`f7b9155` / `6b1d882`) |
| Base lịch sử | `main` @ `c04a469` lúc claim; sau đó stack merge PR18/19 |
| Darius (Windows native) | **ALL PASS** P3.1–P3.7 — report `darius-review-usagi-pr3-fencing-2026-11-07.md` |
| Qwen | **PENDING** (đây là việc của bạn) |
| Merge | Chỉ Cino sau khi đánh giá rebuttal |

---

## 2. Spec đầy đủ vs quyết định PR 3 (điều bạn phải thách thức)

Spec (`zed-engine-safety-implementation-spec`) mô tả WriteAuthority với lease / permit / drain / quarantine / outstanding OS write. **PR 3 cố ý hẹp hơn.** Bảng đối chiếu (từ design note Claude):

| Khái niệm spec | Engine đã merge (baseline) | Quyết định PR 3 |
|---|---|---|
| Lease mỗi task run | `spawn_task` set `running`, token mới, spawn một run | **Generation** runtime: bump 1 lần/run dưới lock `segments`, chỉ sau `running` false→true |
| Revoke | pause/cancel/remove/shutdown cancel token | Giữ tín hiệu; **F1**: `select!` trên `net.open` và `body.chunk()` |
| Drain trước regrant | `transfer` join segment; `RunningGuard` clear `running` khi `run` return | Giữ invariant; không thêm đường regrant mới |
| Permit outstanding / unknown write | `tokio::fs` `write_all`/`flush` luôn await; không abort giữa write | Chỉ network read race revoke; write đã submit luôn hoàn tất trước drain |
| Quarantine | Không regrant in-process khi chưa drain | Shutdown 6s: log undrained; process exit; boot sau tin checkpoint PR1 / journal PR2 |
| Persist generation | — | **Không**: `SCHEMA_VERSION` = 2; generation chỉ RAM |

**Lý do không persist generation (3 điểm — hãy phản biện):**  
(1) redb exclusive lock, engine thứ hai bị từ chối;  
(2) process exit kết thúc mọi write của run;  
(3) recovery chỉ tin checkpoint gắn identity (PR1) + finalize journal (PR2).

---

## 3. Cơ chế đã ship (excerpt)

### 3.1 Generation + fence

```rust
// TaskCell (rút gọn)
pub(super) generation: AtomicU64,
pub running: AtomicBool,
// ...

pub(crate) fn fence(&self, generation: u64) -> Result<()> {
    let current = self.generation.load(Ordering::Acquire);
    if current == generation {
        Ok(())
    } else {
        Err(Error::StaleGeneration { stale: generation, current })
    }
}
```

Bump trong `spawn_task` (sau `running.swap(true)` thành công), dưới write lock `segments`:

```rust
if cell.running.swap(true, Ordering::SeqCst) {
    return; // already running
}
let generation = {
    let _coverage = cell.segments.write();
    cell.generation.fetch_add(1, Ordering::AcqRel) + 1
};
```

### 3.2 Sáu điểm fence (design §2)

1. Coverage: `mark_finished`, tiến `seg.done`, layout `build_plan`
2. Partial claim / checkpoint backing: `open_partial` trước create/open/install
3. Finalize prepare/commit + `recover_finalization`
4. `reset_progress` — stale thì no-op
5. Run publication — sau `execute`, stale không `stopped`/`fail`/retry
6. Trước mỗi `write_all` — **defense-in-depth**; guarantee thật = drain-before-regrant

Checkpoint `persist` / `flush_*` do supervisor gọi, không gắn generation run; fence ở nguồn coverage.

### 3.3 F1 — prompt revocation

```rust
let mut opened = tokio::select! {
    biased;
    _ = token.cancelled() => return Ok(()),
    opened = ctx.state.net.open(&spec, plan.pref) => opened?,
};
// ...
let chunk = tokio::select! {
    biased;
    _ = token.cancelled() => break,
    chunk = tokio::time::timeout(stall, opened.body.chunk()) => chunk
        .map_err(|_| Error::Stall { secs: stall.as_secs() })??,
};
```

- Request chưa open → drop, không đụng file  
- Body bị bỏ → flush buffer + advance coverage (cùng generation)  
- **Không** `select!` quanh `write_all` / `flush`

### 3.4 F2 — resume trong lúc drain

Trước `b2a48c9`: `stopped()` ghi `Paused` đè `Queued` → mất resume.  
Sau:

```rust
// resume/retry trong drain thắng; không đè Queued bằng Paused
if record.state != TaskState::Queued
    && (!record.state.is_terminal() || record.state == TaskState::Failed)
{
    record.state = state;
}
```

Unit oracle: `resume_during_drain_is_not_overwritten_by_stop` — FAIL trên `486a444`, PASS trên `b2a48c9`.

---

## 4. Bằng chứng đã có (không phải việc của Qwen lặp lại)

| Nguồn | Kết quả |
|---|---|
| Linux core @ F2 head | 124 passed + 1 ignored |
| Fixtures F1 trên base `c04a469` | **4/4 FAIL** (đúng ý: bắt lỗi stall) |
| Fence mutation (`fence` → luôn Ok) | unit FAIL như kỳ vọng |
| garen-pc @ `486a444` | workspace PASS; release PASS; fencing 18/20 → phát hiện F2 |
| garen-pc @ `b2a48c9` | fencing **40/40**; resume-during-drain unit PASS |
| Darius P3.1–P3.7 | **ALL PASS** (fence, drain, 25× fencing, negative tests, held-server ms, PE, scope) |
| Held-server Darius | Pause ~6 ms, Cancel ~6 ms, Remove ~147 ms, Shutdown ~111 ms; pause→resume SHA khớp |

**NOT RUN / ngoài phạm vi PR 3**

- H2/H3 runtime riêng của `select!` (API transport-independent)
- Power-loss vật lý host/storage (owner chấp nhận process-cut simulation)
- Pending-I/O registry / injectable write boundary (spec PR 5)
- Representation / 416 branch (spec PR 4)
- Multi-path / dual-stack

---

## 5. Câu hỏi bắt buộc (trả lời từng mục)

### A. Đủ hẹp hay thiếu so với spec?

**A1.** Với engine hiện tại (write luôn await, một run/task, drain-before-regrant), generation runtime-only có **đóng đủ** hàng PR 3 của spec không? Thiếu gì bắt buộc trước merge?

**A2.** Có kịch bản hợp lệ nào khiến generation **phải** persist / bump schema, bất chấp 3 lý do của Claude?

**A3.** “Quarantine chỉ log lúc shutdown” có chấp nhận được không khi 6s timeout cháy mà `write_all` vẫn treo trên blocking pool?

### B. Fence placement

**B1.** Sáu điểm fence có đủ không? Có lỗ hổng coverage/state nào stale generation vẫn ghi được?

**B2.** Fence trước `write_all` là check-then-act. Có race thực tế giữa `fence` Ok và `write_all` khi drain-before-regrant được giữ không? Nếu không, có nên bỏ để giảm ồn, hay giữ defense-in-depth?

**B3.** Supervisor `persist`/`flush_*` không fence theo generation — lập luận “fence ở nguồn coverage là đủ” có vững không khi pause/cancel/flush chồng lên resume?

### C. F1 revocation

**C1.** Chỉ race `net.open` + `body.chunk()` có đủ cho mọi đường chờ mạng (redirect, TLS, pool, H3 open) không? Có chỗ chờ khác bỏ sót token không?

**C2.** Sau cancel body, flush buffer + advance coverage — có nguy cơ ghi coverage “một phần chunk” rồi vẫn an toàn với PR1 checkpoint không?

**C3.** Hành vi khi cancel giữa `write_all` (cố ý không hủy): có chấp nhận được với invariant “drained ⇒ không unknown write”?

### D. F2 resume-during-drain

**D1.** Giữ `Queued` trong `stopped()` có side-effect xấu với cancel/remove/retry/shutdown không?

**D2.** Có race khác cùng họ (ví dụ retry vs fail publication) mà unit test hiện tại không bắt?

### E. Test oracles

**E1.** Fixtures `generation_fencing` + unit F2 có đủ làm **design challenge**, hay chỉ regression hẹp?

**E2.** Nên thêm oracle nào (không cần bạn viết code) trước merge?

### F. Ranh giới PR sau

**F1.** Việc trì hoãn Permit Outstanding / injectable I/O sang PR 5 có an toàn với lộ trình multi-path không, hay cần skeleton sớm hơn?

**F2.** Có phát hiện nào trong PR 3 **chặn** hoặc **điều kiện hóa** PR 4 representation / multi-path?

---

## 6. Phạm vi ngoài (đừng mở rộng rebuttal thành nghiên cứu mới)

- Metric connection thật H1/H2/H3 (plan Phase 4 — đã có disposition riêng)
- G3 tray/popup/startup
- Đổi nhãn UI “Connections” ↔ `segments_per_task`
- Rename crate `udm-core` → `usagi`
- Updater / browser extension

Nếu thấy liên quan bắt buộc tới an toàn PR 3, ghi một dòng “flag for Cino/Viktor” — không thay thế §5.

---

## 7. Tài liệu gốc (nếu đọc được repo)

1. `review-artifacts/claude-usagi-pr3-generation-fencing-2026-11-07.md` — design + evidence  
2. `review-artifacts/zed-engine-safety-implementation-spec-2026-11-07.md` — hàng PR 3 + bảng state  
3. `review-artifacts/darius-review-usagi-pr3-fencing-2026-11-07.md` — gate Windows  
4. `review-artifacts/claude-to-viktor-usagi-architecture-handoff-2026-11-07.md` — ownership  
5. Source: `crates/core/src/engine/{mod,task}.rs`, `error.rs`, `tests/generation_fencing.rs` @ `b2a48c9`

---

## 8. Mẫu kết luận (bắt buộc ở cuối câu trả lời)

```text
Verdict: APPROVE merge | APPROVE with notes | CHANGES REQUESTED | BLOCK
P0 (chặn merge): ...
P1 (sau merge / PR tiếp): ...
P2 (backlog): ...
Assumptions / NOT VERIFIED: ...
```

— Packet do Viktor xuất cho Cino chuyển Qwen. Source ownership PR #20: Viktor. Merge: Cino.
