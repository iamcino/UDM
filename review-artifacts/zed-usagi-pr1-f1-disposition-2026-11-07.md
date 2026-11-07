# Zed disposition of Usagi PR 1 Finding F1

2026-11-07. References are Garen's VM report at fb03d59 and Darius's integrated review at main 09f8f3c. Reviewed implementation a9842e4 and PR head f736e97. This disposition corrects causal claims and records the fixture fix. Darius's report remains his independent review record.

## Finding and correction

F1 is a real default-thread fixture failure. The assertion can consume a stale Failed snapshot after retry() returns. Engine::retry queues Command::Retry and returns before the supervisor processes it. wait_terminal accepts any terminal state, including the Failed state from the previous attempt. Both fault fixtures call retry followed immediately by wait_terminal, twice, without a command acknowledgment.

This explains two hazards. The second failed attempt may never be observed before the fixture clears its fault. The final completion assertion may read the previous Failed state immediately after queuing the recovery attempt. Passing isolated runs does not exclude this interleaving.

The fixture helper now drains old events, queues retry, waits for that task's Queued state-change event, then accepts a terminal snapshot. It does not require polling to catch a brief intermediate state and does not increase the timeout. Both fixtures use it for both retry boundaries. Engine behavior and the production fault counter are unchanged.

## Corrections to the report's causal claims

- Store::fail_next_saves uses AtomicU32 with SeqCst and compare_exchange_weak. Its counter belongs to each Store instance. It is not an unsynchronized global shared by all tests.
- Background persistence can consume that instance's injected failures. However, exhaustion makes subsequent saves succeed. Exhaustion alone does not explain a stale Failed snapshot after fail_next_saves(0).
- Zed agrees that F1 requires fixture investigation. Zed had not agreed to the stated countdown-exhaustion root cause. Claims of three-agent causal consensus and mathematical proof should be read subject to this correction.
- Durability acceptance remains bounded by the source/test evidence and known NOT RUN cases in the handoff. Neither default-thread failures nor one passing single-thread run prove anything about physical power loss.

## Verification

Focused repeated runs use the compiled G2 test binary with filter failed_. Each invocation runs both F1 fixtures in a fresh process. Logs reside locally under udm-artifacts/usagi-pr1-f1, one file per invocation. Test paths/stores remain private to each fixture. Final repetition and broader-suite results are recorded in the accompanying note entry.

The candidate executable and engine implementation remain a9842e4. This correction changes test synchronization and documentation only. The updated PR head needs reviewer acknowledgment. Zed retains source ownership for corrections, Garen can reproduce the focused campaign, Darius reviews independently and Cino owns merge consent.
