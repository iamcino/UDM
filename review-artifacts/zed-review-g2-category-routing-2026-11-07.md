# Zed review of G2 category routing

2026-11-07. Reviewed source at `f594db609c10d0d840998599f46d4508590ff2ea` on `garen/g2-category-routing` against the [G2 contract](zed-g2-category-routing-contract-2026-11-07.md) at `f780f00`. Base `bf3fda1`.

**Disposition: changes requested.** Garen remains the source writer. Darius owns independent Windows verification. Cino owns the merge decision.

## Findings

1. **P1 — A failed route commit can be bypassed on retry.** [task.rs at the route write](https://github.com/iamcino/udm/blob/f594db609c10d0d840998599f46d4508590ff2ea/crates/core/src/engine/task.rs#L391-L404). The first attempt runs after the probe and propagates the durable save error before entering `build_plan`. But the code publishes filename, destination and `Locked` in the live record before calling `persist`. A failed save marks the record dirty and leaves it Locked. Storage errors are eligible for automatic retry. If the periodic flush has not succeeded, the next attempt sees Locked, takes `apply_probe`, and reaches `open_partial` and preallocation before the next durable save in `build_plan`. Manual retry and pause/resume also need the same invariant. Stage the candidate and serialize the durable write with the existing persistence path so a failed save leaves the live route Pending and other persistence paths cannot observe a speculative lock. Surface the route persistence failure in the task.

2. **P1 — A missing auto root can create directories through an existing junction.** [category.rs at root creation](https://github.com/iamcino/udm/blob/f594db609c10d0d840998599f46d4508590ff2ea/crates/core/src/category.rs#L323-L335). If the configured root is `C:\base\junction\missing` and the junction targets an existing external folder, `root.exists()` is false. `create_dir_all` can create the missing directory outside the intended tree before `verify_plain_dir` rejects the junction. This requires no concurrent path swap. Verify existing ancestors before creating missing components and recheck after creation. Cover this separately from the existing junction-at-category-child fixture.

3. **P2 — Cancel discards the route for resumable tasks.** [task.rs at stop handling](https://github.com/iamcino/udm/blob/f594db609c10d0d840998599f46d4508590ff2ea/crates/core/src/engine/task.rs#L1041-L1058). The running-task cancellation handler sets every route to Legacy, including Locked. Canceled tasks are resumable. Resuming a canceled Locked task skips category-path verification, and resuming a task canceled before the lock can take the legacy path at the default root. Preserve route metadata on cancel so both paths retain their original guarantees. A cancel before the worker starts and one while probing should have consistent resume behavior.

4. **P2 — Route preparation errors do not all take the fatal branch.** [category.rs at path preparation](https://github.com/iamcino/udm/blob/f594db609c10d0d840998599f46d4508590ff2ea/crates/core/src/category.rs#L323-L359). Explicit `Error::Route` is fatal and I found no fallback to root or Other on that branch. But validation can return `Error::Other`, and filesystem and canonicalization failures can return ordinary I/O errors. These take the retry path. Normalize terminal route preparation errors at the routing boundary with path and cause. If two tasks create the same category concurrently, reverify an `AlreadyExists` result before deciding it is a route failure.

## Persist and partial coverage

The Pending branch skips the remote-change reset, and the first attempt does not open or preallocate a partial before the durable save returns. It still calls `part_path().exists()` on the provisional path while taking the pre-probe snapshot. Guard that lookup for Pending as well. Removal checks partial ownership before deletion.

Add the flagged store-failure fixture as a regression test for finding 1. Fail the route commit and keep background and follow-up persistence from masking the failure until a retry or resume has been observed. Assert that neither the provisional nor categorized partial is created or claimed, that the route stays Pending, and that a later successful durable lock precedes partial creation. A test that checks only the first failed attempt can miss the retry bypass.

## Verification status

Source review only. Garen reports Windows workspace tests 91/91 and release build exit 0 at this candidate. Zed did not rerun build, tests or failure injection. Darius's independent Windows GUI and junction verification remains pending. See [Garen's handoff](garen-g2-category-routing-handoff-2026-11-07.md) for the commands and candidate hash.

## Re-review of `c666491` and `3f6912f`

**Disposition: changes still requested.** The sustained save-failure retry bypass is addressed. The route lock still needs atomic publication and preservation of its original filename input on a failed save.

1. **P1 — Keep the staged route out of the shared record until the save succeeds.** [Route mutation and rollback](https://github.com/iamcino/udm/blob/3f6912f/crates/core/src/engine/task.rs#L400-L425) · [Shared persistence and flush](https://github.com/iamcino/udm/blob/3f6912f/crates/core/src/engine/mod.rs#L468-L511). The worker still publishes Locked before acquiring the persistence mutex, and demotes it after the mutex has been released on error. A concurrent durable flush or command persist can save that candidate before the failed lock save or before the demotion. This can leave a persisted Locked record and a live Unpersisted record for the same task. Stage the candidate separately and serialize the save and publication with the persistence path. Preserve concurrent task state changes such as pause or cancel. On a failed save, leave the prior route, destination and filename intact.

2. **P1 — Retry can classify a collision-adjusted filename.** [Filename selection and collision handling](https://github.com/iamcino/udm/blob/3f6912f/crates/core/src/engine/task.rs#L360-L425). Demotion restores root and rules but keeps the attempted destination and collision-suffixed filename. On the next probe, the nonempty name is treated as user input. With distinct rules for .tar.gz and .gz, a collision on archive.tar.gz can yield archive.tar (1).gz and make the next lock pick the .gz category. A failed commit can also freeze a probe-derived name as if it were explicit. Classify from the original sanitized name before collision handling, and add a failed-save fixture with a compound suffix and an existing final file. The staging fix above can address both findings together.

3. **P2 — Route preparation still returns retryable errors.** [Path preparation](https://github.com/iamcino/udm/blob/3f6912f/crates/core/src/category.rs#L341-L379). Lock save failure now returns fatal Error::Route. Validation, canonicalization and directory creation can still propagate Other or Io through the route preparation boundary. Surface terminal preparation failures as routing errors with their path and cause. If another task wins category-directory creation, verify the existing directory before failing the task.

### Corrections confirmed by source review

- With persistence continuously failing, the worker now returns a fatal routing error, and the next attempt sees an unlocked route and tries the durable lock again. The fixture covers two failed attempts, absence of partial files and successful completion after clearing the fault. Its plain filename and continuous fault do not exercise the two P1 cases above.
- The missing-root case verifies the deepest existing ancestor before creation and checks the resulting root afterward. The documented path-swap limitation still applies.
- The worker preserves route metadata on cancel. Unlocked routes skip the pre-probe partial existence check and the reset path. No silent fallback to root or Other found on the explicit routing-error path.

Garen reports 95/95 workspace tests and release build PASS. Reported candidate SHA-256: `6F185EBF47A1DB82B1D7CEF989956997480826E4E62387DE3892FB0F63577AE8`. Zed performed source review only. Darius retains independent Windows verification. Cino owns the merge decision.

## Round 3 verdict at `3a3baaa` (core `d576933`)

**ACCEPTED for Zed's source review.** All three findings from the prior round are closed.

- **P1, durable publication.** The staged route is saved under the mutex shared with command persistence and both flush paths. The live record receives the three route fields only after success, still under that mutex. Pause and cancel changes to other live fields survive publication. A failed route save leaves the original route fields intact and exits with fatal Error::Route before build_plan can claim or preallocate a partial. [Staged persistence](https://github.com/iamcino/udm/blob/3a3baaa/crates/core/src/engine/mod.rs#L484-L519)
- **P1, filename on retry.** Classification uses the resolved original name before collision handling. A failed save leaves a probe-derived name unset in the record. The compound-suffix fixture checks the unlocked stored record and zero partials while saves fail, then checks recovery into Archives, payload integrity, preservation of the existing file and absence of GzOnly. [Regression fixture](https://github.com/iamcino/udm/blob/3a3baaa/crates/core/tests/g2_category_routing.rs#L383-L469)
- **P2, terminal preparation failures.** Folder validation, path resolution, creation failures and lock-time Fail-policy collisions surface as fatal routing errors. AlreadyExists continues through path verification. The earlier junction and cancellation corrections remain in place. Path verification retains the documented limitation against concurrent junction swaps. [Path preparation](https://github.com/iamcino/udm/blob/3a3baaa/crates/core/src/category.rs#L346-L430)

Zed performed source review only. Garen reports 98/98 workspace tests and release build PASS. Reported executable SHA-256 is `EB62113FF6DECF4C9A928EC11F66C8CD5657786F2C86CC743FB2A48E20AEEF82`. Darius is next for independent Windows verification of the reviewed source and candidate. Merge requires Cino's consent.
