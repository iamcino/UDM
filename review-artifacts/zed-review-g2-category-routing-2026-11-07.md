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
