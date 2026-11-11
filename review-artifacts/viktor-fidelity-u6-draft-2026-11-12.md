# Viktor fidelity review — U6 publisher-tool draft (not issued)

| | |
|---|---|
| Verdict | **U6 REVISE. 9 drifts.** |
| Date | 2026-11-12 |
| Reviewer | Viktor (paper reviewer). Draft not edited. Nothing dispatched. |
| Draft | `C:\projects\u6-envelope-draft.md` (outside the repo; still a draft) |
| Authority | U2 design REV1 `review-artifacts/shen-u2-design-2026-11-09.md`, sections 2.1, 2.2, 2.5, 3, and 4. Chain record on private main `4a1f69c`: U1 pin module `crates/core/src/update_pin.rs`, U2 manifest model and verifier `crates/core/src/update_manifest.rs`, U3 fetch `crates/core/src/update_fetch.rs`, U4 held staging and the `sync_file` write-handle fix in `crates/core/src/update_apply.rs`, U5 branch `shen/u5-implementation` at `9658478`. |
| Landing | `shen/u6-publisher-tool` is not in this clone. This note is a docs-only commit on main. The draft says Garen pre-created that branch; that is a dispatch fact, and it is not a design drift. |

The comparison is rule by rule. A rule the design states has to appear with the same meaning. A rule the design does not state has to stay out, unless the chain record already shipped it and the tool's job is to produce bytes that record accepts. House milestones that add no design behavior are not drifts.

## Lines that hold

- The unit is the offline tool named in section 2.5: `cargo run -p udm-publisher-tool -- sign-manifest --manifest <path> --key <offline key>`. Package name `udm-publisher-tool` matches. Ed25519 via ring matches the verifier (`update_manifest.rs` uses `ring::signature`). No sockets, no HTTP, and no fetching matches the offline tool and the rule that TLS is transport protection only (sections 2.1 and 2.5).
- The pin definition in the invariants matches section 2.1: SHA-256 of the public key, lowercase hex, a fingerprint rather than the key, with the full public key embedded beside it. `udm-cli update pin` already prints that fingerprint (`crates/cli/src/main.rs`, `cmd_update_pin`). Drift 1 is the separate claim that this fingerprint is `key_id`.
- Setting `issued_at` to the signing time and `valid_until` to `issued_at` plus 14 days matches the section 2.5 sentence. The client bound is `14 * 86400` Unix seconds (`MAX_VALIDITY_SECS` in `update_manifest.rs`). Drift 8 is the extra refusal and the byte-identical test, not the 14-day set itself.
- Requiring a semantic `version` matches section 2.1. The verifier parses `MAJOR.MINOR.PATCH` with optional prerelease (`SemVer::parse`).
- "The publisher private key is offline-only and is never present on CI runners or in the repository" matches section 2.5 and the U1 custody note (`update_pin.rs`: private keys never in the repository, never on CI, never through the gateway). Putting CI execution of the signing step out of scope matches that sentence. The section 2.5 heading says "CI release manifest generation and signing step"; the body is the operator running the tool by hand, with the private key off CI. The draft keeps the hand-run command and does not move the private key onto a runner. That is not an omission.
- The recovery-key sentence matches section 2.1: the recovery key never signs regular manifests, and executing rotation or revocation is an owner decision. Drift 5 is the command that can still do the rotation-window signing inside U6.
- TEST keypairs for development, tests, and demonstration, with no checked-in key file, match section 4's "test keypair only, never the real publisher key." Drift 4 is the verify path that points at the compiled real pin.
- The tool does not touch held staging. The U4 `sync_file` fix stays where it is: `sync_file` opens the staged file read-write before `sync_all`, because a read-only handle makes Windows `FlushFileBuffers` return `ERROR_ACCESS_DENIED` (`update_apply.rs`). Nothing in this draft reopens that.
- Section 2.2 (checks off by default, no beacon) is client trigger semantics. An offline tool with no network code does not add a check. Section 3's non-goals (no auto-install, no release, no origin decision, installer stays a later package) are respected.
- Section 4's mock HTTP server, fault-injection cuts, dual-signature client acceptance, and the privacy/docs sentence are the client and journal harness. U3 already refuses a tampered member, an extra member, and a missing member. U4 owns the journal cuts. The privacy/docs change belongs to the slice that adds update network activity; this tool adds none. Those section 4 cases are not charged against this draft. The one section 4 obligation that does bind an implementation slice and is missing here is the Windows workspace run (drift 9).

## Drifts

### 1. `key_id` is fixed here, and section 2.1 leaves it unspecified

> `key_id` is the pin of the signing key (SHA-256 hex of its public key) — the pin IS the key identity (§2.1), so the client can match a signature to the pin it holds, including during a rotation window with two signatures.

Section 2.1 defines the pin as the SHA-256 fingerprint of the publisher Ed25519 public key, lowercase hex, and says the pin is a fingerprint, not the key. The full public key is embedded beside it. The same section names `signatures` as an array of `{key_id, signature}` and later says a revocation record names the compromised `key_id`. It never says what `key_id` contains. The phrase "The public key (pin)" in the embedding bullet equates two things the previous bullet separates. It still does not define `key_id`.

The U2 verifier already made a choice the design did not. `update_manifest.rs` documents `key_id` as the signer's pin and accepts a signature only when `key_id` equals `trust.pin`. A manifest this tool emits has to use that encoding or the round-trip the draft requires will fail. That is a chain fact. It is not section 2.1.

Risk of fixing it in this envelope: U5's rotation and revocation records use the same field name (`key_id` in the revocation sentence of section 2.1; `update_pin.rs` assigns those records to U5). `shen/u5-implementation` at `9658478` is an ancestor of main `4a1f69c` and contains no rotation record. Writing "the pin IS the key identity" into the U6 dispatch, and citing section 2.1 for it, closes a design gap the design left open and freezes the identifier before U5's records exist. If U5 uses another encoding under the same field name, the two units fork.

Corrected wording:

> `signatures` is an array of `{key_id, signature}`. Section 2.1 does not define `key_id`. The pin is the SHA-256 fingerprint of the public key, lowercase hex, and section 2.1 says that fingerprint is not the key. The U2 verifier matches `key_id` to the pin (`crates/core/src/update_manifest.rs`). A manifest this tool signs for that verifier uses the pin as `key_id` because the verifier already does, and this envelope does not cite section 2.1 as the decision. This envelope does not define `key_id` for U5 rotation or revocation records.

### 2. Epoch defaults to 1 whenever `--previous-manifest` is omitted

> Sets `manifest_epoch`: from `--previous-manifest` if given, previous epoch + 1; if absent, 1.

Section 2.5 is narrower. The tool "reads the previous published manifest to set `manifest_epoch` to previous + 1." The previous manifest is an input of that step, not an optional flag whose absence means epoch 1. Section 2.1 says the field starts at 1 for the first published manifest and then increases by 1, independent of the semantic version. That is the value of the first publication. It is not a default for every later run that omits the file. A later sign that silently writes epoch 1 publishes a replay epoch. The verifier refuses `manifest_epoch == 0` or any epoch that does not strictly exceed `last_seen_epoch`.

Corrected wording:

> `sign-manifest` reads the previous published manifest and sets `manifest_epoch` to that epoch plus 1 (section 2.5). Epoch 1 is only the first published manifest, the one case with no previous published manifest (section 2.1). If a later sign has no previous published manifest, the tool refuses and writes nothing. Omitting the previous file does not mean epoch 1.

### 3. Payload hashing is optional, and the files set counts zip members

> Hashes the payload: opens `--payload` ... and fills `files[]` with one entry per archive member — path, SHA-256, size. The entry set must match the archive exactly (both directions refuse, same rule as U3's extraction check). If `--payload` is absent, the input manifest's `files[]` is used as-is (the operator hashes elsewhere); the tool still canonicalizes and signs.

Section 2.5 says the tool hashes the payload archive files. It does not offer a path that signs a `files[]` hashed somewhere else. The archive is a zip containing `udm.exe`, `udm-cli.exe`, and `assets/`. The manifest lists every file in the archive with its SHA-256 and size. A file missing from the manifest, or a manifest file missing from the archive, is a refusal.

U3's extraction rule is the same set check, with three conditions the draft drops. `read_zip` skips names that end in `/`, so a directory entry such as `assets/` is not a file and is not a manifest entry. `place_members` then requires the remaining names to match `files[]` in both directions, refuses duplicates, and checks SHA-256 and size. `safe_relative` refuses an empty path, an absolute path, a backslash, or any component that is not a normal relative segment (`..` included). "One entry per archive member" would hash the directory entries U3 skips, and U3 would then refuse the manifest path that has no file member.

Corrected wording:

> `--payload` is required. The tool hashes the payload archive itself (section 2.5). There is no mode that signs an input `files[]` hashed elsewhere. Directory entries (zip names ending in `/`) are not files and are not listed, matching U3 `read_zip`. `files[]` has one entry per remaining file: `path`, `sha256` (lowercase hex of the file bytes), and `size`. The two sets must be equal: a file missing from the manifest, or a manifest path missing from the archive, is a refusal (section 2.5 and U3 `place_members`). Duplicate names are a refusal. Each path is relative UTF-8 with forward slashes only; an empty path, an absolute path, a backslash, or a `..` component is a refusal (U3 `safe_relative`). The archive contains `udm.exe`, `udm-cli.exe`, and the files under `assets/` (section 2.5). An archive that cannot be opened, or whose file set cannot be hashed, is a refusal and writes nothing.

### 4. `verify-manifest` is a new surface, and its default pin is the real publisher pin

> `verify-manifest --manifest <path> [--pubkey <pubfile>]` ... against the given public key (or, when `--pubkey` is absent, against the compiled-in publisher pin — the same constant the client uses) ... This mirrors the client's §2.1 refusal rules except the durable epoch state.

Section 2.5 names one command: `sign-manifest`. `verify-manifest` is not in sections 2.1, 2.2, 2.5, 3, or 4. This is scope creep, not harmless tooling. It builds a second verifier beside `Manifest::verify`. The draft already shows the drift: it drops durable epoch state, and it never mentions `min_version`, installed-version monotonicity, or the canonical bytes the signature actually covers. Two verifiers will diverge.

The default path also breaks the TEST-keys rule. With `--pubkey` omitted, the command uses the compiled publisher pin. That constant is the real publisher public key Cino generated offline (`update_pin.rs`, `PUBLISHER_PUBLIC_KEY` / `PUBLISHER_PIN_SHA256`). The draft's own hard rule says every key used in this unit is a freshly generated TEST keypair, and that the real publisher key is never referenced here. Section 4 says the harness uses a test keypair only, never the real publisher key. A default that loads the compiled pin references the real pin.

`keygen` is also absent from section 2.5. It is local TEST-key tooling, and it does not by itself violate offline custody, provided it is not how the real publisher or recovery key is created. Those keys already exist and stay owner-custody. Keep `keygen` off the design command list.

Corrected wording:

> The design command is `sign-manifest` only (section 2.5). There is no `verify-manifest` command. Acceptance is a crate test that calls the client's `Manifest::verify` with a freshly generated TEST trust root, and asserts refusal when the pin is a different TEST key. The test does not load `update_pin::publisher_pin`. `keygen`, if the crate has it, is local TEST-key tooling only. It is not a section 2.5 command, and it is not the generator for the real publisher key or the real recovery key.

### 5. `--key` twice produces the rotation-window signature inside U6

> `--key` may be given twice: one signature per key, in the order given, for the rotation-window dual-signature case (§2.1). ... The dual-signature support above is format support only.

Section 2.1 describes the rotation window: during the transition, manifests carry two signatures, old key and new key. A client pinned to the old key verifies the old signature and records the announced new pin. That paragraph is the rotation playbook. Section 2.1 also says executing a rotation is an owner decision at the time, and that the recovery key never signs regular manifests. Section 2.5's tool takes one `--key` and "signs the canonical manifest bytes with the offline publisher key."

The chain assigns the playbook to U5. `update_pin.rs` says the recovery key signs rotation and revocation records, "REV1 sec. 2.1, U5." The U2 verifier does not implement the window: `Manifest::verify` takes one trust root and accepts the single entry whose `key_id` equals that pin. It does not record a new pin. Test 6 ("passes when either key's public key is supplied") describes the new `verify-manifest` command, not the client.

Calling two signatures "format support only" still has U6 emit the rotation-window manifest. That is U5 territory. A key-agnostic second `--key` can also put the recovery key on a regular manifest, which section 2.1 forbids.

Corrected wording:

> `sign-manifest` takes one `--key`, the offline publisher key, and writes one signature (section 2.5). It does not accept `--key` twice. Two signatures on a manifest during a rotation window, the rotation record, and the revocation record are U5 (section 2.1). The recovery key never signs a regular manifest (section 2.1).

### 6. The bytes that must verify are under-specified, and `urls` omit the U3 archive hash

The draft says the tool canonicalizes "JSON, sorted keys, no whitespace (§2.1)" and that the result must verify under `update_manifest.rs`. Section 2.1 says that much and no more. The verifier's canonical form is stricter, and a generic sorted-keys dump of the signed document will not match it.

`canonical_bytes` covers every field except `signatures`. The `signatures` key is absent, not an empty array. Sorted, that is `files`, `issued_at`, `manifest_epoch`, `min_version`, `urls`, `valid_until`, `version`. Inside each file object the keys are `path`, `sha256`, `size`. `issued_at` and `valid_until` are Unix seconds (`i64`), not date strings. `sha256` is 64 lowercase hex characters. `signature` is the 64-byte Ed25519 signature as 128 lowercase hex characters. Unknown fields are refused. `min_version` and `urls` are normative section 2.1 fields and are required by `Manifest::from_json`. The draft never names them.

U3 then requires something the design text does not: every payload URL carries a `sha256` query parameter equal to the SHA-256 of the whole zip, the parameter is inside the signed `urls`, and the URLs must agree (`archive_targets` in `update_fetch.rs`). A manifest that verifies under `Manifest::verify` and lacks that parameter is refused at fetch with `ArchiveHashMissing` before extraction. The draft never mentions `urls`.

Corrected wording:

> The signed bytes are the section 2.1 canonical form as the U2 verifier builds it: JSON, sorted keys, no whitespace, over every manifest field except `signatures`. The `signatures` key is omitted from those bytes. `issued_at` and `valid_until` are Unix seconds. Each file entry is `path`, `sha256` (64 lowercase hex characters), and `size`. Each signature is `{key_id, signature}` with `signature` the 64-byte Ed25519 signature as 128 lowercase hex characters. The tool preserves `version`, `min_version`, and `urls` from the input. `version` and `min_version` must parse as the verifier's semver. When the payload is hashed, every `urls` entry is HTTPS and carries a `sha256` query parameter equal to the SHA-256 of the whole zip, and those parameters agree (U3 `archive_targets`). Output `signatures` are exactly the one signature from this invocation.

### 7. First-trust release notes are omitted

Section 2.1 and section 2.5: the release notes for each release publish the pin fingerprint, and the user compares it with `udm-cli update pin`. The CLI half is already on main (`cmd_update_pin`). The draft's `keygen` prints a pin for out-of-band comparison and never says the release notes publish the fingerprint. Section 2.5 lists that procedure in the same publisher/release contract as the signing step.

Corrected wording:

> First-trust (sections 2.1 and 2.5): the release notes for each release publish the pin fingerprint. The user compares it with `udm-cli update pin`, which already prints the compiled fingerprint. This unit does not reimplement that command. It does not put a private key on a machine in order to publish the fingerprint.

### 8. Input `valid_until` refusals and the byte-identical test fight "set the clock"

> Sets `issued_at` to now (UTC) and `valid_until` to `issued_at` + 14 days. Never beyond +14 days: if the input already carries a `valid_until` later than that, refuse. ... a `valid_until` already in the past [is refused].
>
> Canonical bytes are byte-stable: signing the same input twice with the same key produces identical manifest bytes (Ed25519 is deterministic).

Section 2.5 says the tool sets `issued_at` to now and `valid_until` to `issued_at` plus 14 days. The input's previous window is replaced by that set. Refusing because the input `valid_until` is later than now-plus-14-days, or already in the past, blocks a re-sign the design performs by writing the new window. The client still refuses an expired manifest and a window longer than 14 days at verify time. The tool's job is to set a window the client will accept: `valid_until = issued_at + 14 * 86400`, with `valid_until` in the future because `issued_at` is now.

Ed25519 is deterministic over the bytes it is given. Two live runs set two different `issued_at` values, so the manifest bytes differ. Test 3 requires them to be identical. That test contradicts section 2.5.

Corrected wording:

> The tool sets `issued_at` to the current Unix time and `valid_until` to `issued_at` plus `14 * 86400` seconds (section 2.5 and `MAX_VALIDITY_SECS`). It does not refuse because of the input manifest's old `valid_until`; it overwrites that field. A test for determinism signs the same canonical bytes twice, with `issued_at`, `valid_until`, epoch, and `files` held fixed, and expects the same signature. Two runs that each sample "now" are not required to match.

### 9. Section 4's Windows workspace run is omitted

Section 4, last bullet: "Windows run of the full workspace, as for other slices." The draft's gates require fmt, clippy, build, and a green workspace suite, and they do not say that run is on Windows. The mock-server and fault-injection cases in the same section stay with the client units, as noted above. This bullet is the one that binds the slice.

Corrected wording:

> Gates: fmt clean, clippy with 0 errors, build 0, and the full workspace test suite green on a Windows run (section 4). The tool's tests generate a fresh TEST keypair per test. No checked-in key file. Darius gates the branch tip.

## Checked, and not a drift

- Offline custody of the private key. The draft keeps the private key off CI, out of the repo, out of stdout, and out of logs, and it creates the key file owner-only where the platform supports it. That matches section 2.5. `keygen` writing a TEST private key on the operator's machine is the offline tool doing the only thing it is allowed to do with a private key. The contradiction with the TEST-keys rule is drift 4 (the compiled real pin), not this custody sentence.
- The U5 branch was read at `9658478`. It does not contain a rotation implementation. Absence of that code does not move the section 2.1 window into U6. Drift 5 stands on the design and on the pin module's assignment of those records to U5.
- Base `4a1f69c` is private main, and it is the merge of U4 (`5975371`, Darius PASS `5de354c`). The draft's base line holds.
