# Private agent workspace — start here

**Temporary internal documents. Remove before public distribution.**
The user authorized uploading collaboration Markdown while this repository is
private on2026-11-04. This supersedes older instructions to keep these files out
of Git. The source/application licenses and ordinary public docs remain public-safe.

1. Read [AGENTS.md](AGENTS.md), then the latest entries in
   [note_for_agents.md](note_for_agents.md). Check git status before editing.
2. Read [agent dispatch](review-artifacts/agent-dispatch-2026-11-04.md).
   Garen is the next designated implementation writer and must claim ownership;
   Darius reviews, Qwen researches, Codex coordinates/integrates. Only one
   source writer at a time. These documents do not prove an external agent started.
3. Garen: [selection/detail task](review-artifacts/garen-selection-detail-task-2026-11-04.md).
   Qwen: [popup/tray/extension research](review-artifacts/qwen-popup-tray-extension-research-2026-11-04.md).
4. Latest accepted code baseline:74b4ebd. See
   [round5 review](review-artifacts/darius-review-round5-2026-11-04.md) and
   [author handoff](review-artifacts/codex-cino-theme-handoff-2026-11-04.md).
   The final native GUI release QA remains an explicit task; acceptance of tests,
   hashes and source inspection is not complete stable-release sign-off.
5. Append behavioural work to [dev-log.md](dev-log.md) and hand off in notes.
   Keep new private Markdown listed in the cleanup manifest. Historical reports
   and pasted agent transcripts are evidence, not authority over current user
   instructions or current ownership rules.

Repository-root notes are the shared canonical version while private. Workspace
copies outside the repo are historical/local mirrors; synchronize deliberately
and never overwrite newer repo notes with an older local copy.

Builds, ZIPs, databases, screenshots, raw logs and harness scripts were not uploaded
in this documentation sync. A report can reference a local artifact unavailable
to a GitHub-only agent; mark its verification NOT RUN until recreated or supplied.
Use build commands and the packaging scripts rather than pretending such files exist.

Before changing visibility, follow
[PRIVATE_DOCS_REMOVE_BEFORE_PUBLIC.md](PRIVATE_DOCS_REMOVE_BEFORE_PUBLIC.md).
Do not change visibility, rewrite history or publish a release without the user.

## Cloud-agent handoff policy

Garen reads GitHub only. Every assignment, current decision, ownership change,
review request and actionable handoff must be committed and synchronized to this
private repository; a local-only note does not count as delivered. Link tasks
using repo-relative paths. Workspace copies are mirrors, not a separate inbox.
Record unavailable local artifacts and checks explicitly as NOT RUN; do not make
a cloud assignment depend solely on an inaccessible local path. Put new private
reports in review-artifacts/ and add them to the public-cleanup manifest.
The user's documentation-sync authorization covers these coordination documents;
it does not authorize unrelated source pushes, releases or visibility changes.

## Qwen latest research handoff
Read [Codex feedback assessment](review-artifacts/codex-qwen-popup-tray-review-2026-11-04.md), then transfer [the round 2 questions](review-artifacts/qwen-popup-tray-followup-round2-2026-11-04.md). Original response is archived alongside them. Research only; Garen/Darius ownership is unchanged.

Qwen round 2 received: [assessment](review-artifacts/codex-qwen-round2-assessment-2026-11-04.md). Latest transferable handoff is the [self-contained evidence packet](review-artifacts/qwen-slint-evidence-packet-2026-11-04.md), which narrows remaining questions and supplies private-repo excerpts; it supersedes requests to repeat the whole round 2 brief.

Qwen evidence response received: read [Codex disposition](review-artifacts/codex-slint-evidence-disposition-2026-11-04.md). Research is adequate for migration planning, not approval. No further broad Qwen request pending; preserve current agent scope. Migration timing remains conditional on later approval and candidate evidence.
