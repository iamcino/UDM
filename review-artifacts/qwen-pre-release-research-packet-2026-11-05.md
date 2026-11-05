# Qwen — transferable pre-release research packet

User transfers this entire file. It includes the questions and referenced inputs so private GitHub/local paths are not required. No source edit, signing, registry action or publishing is authorized by this packet. Start with the questions; remaining sections are evidence/context supplied by Codex and the user.


---

# Qwen — nghiên cứu tính năng trước release, ngày 2026-11-05

Scope mới được người dùng yêu cầu: extension Chrome/Firefox tự bắt download,
category subfolders, updater giống Yeager, app-release-installer và so tính năng.
Không lặp các vòng popup/tray/Slint đã đóng. UDM hiện Slint 1.18.1 (đã merge),
Windows 11 x64 first; tray-icon đang dùng, không cần nghiên cứu lại nâng Slint.
Chỉ nghiên cứu/phản biện, không code hoặc thay repo; Garen/Darius có tasks riêng.

## Các quyết định đã chốt, không hỏi lại

Extension bật → tự capture, có domain/file exclusions. HTTP(S) URL giao engine;
H3/H2/H1 do engine chọn. Không torrent/magnet/P2P, không telemetry. Người dùng
chấp nhận Registry với giải thích: ngoại lệ HKCU installer/uninstaller/native
host, opt-in browser setup, runtime không admin/service. Không lén đăng ký portable.

## 10 câu hỏi trọng tâm

1. Chrome MV3 và Firefox hiện cho phép tự bắt ở event nào? Phân biệt download
   thực với hyperlink navigation và webRequest. Có thể pause trước khi body ghi
   bao nhiêu? Không hứa chặn tuyệt đối 0 byte. Trả sequence pause→validate→durable
   ACK→cancel, timeout/failed/retry/complete-before-ACK fallback. Tránh browser và
   UDM tải đồng thời hoặc mất download. Nêu capability theo browser/version.
2. Native Messaging host hai browser: HKCU keys, Chrome allowed_origins vs Firefox
   allowed_extensions, framing/size, stdout chỉ protocol, host lifecycle/MV3 worker
   suspension; IDs dev/store và signing/distribution. So host→GUI named pipe ACL
   theo user với host tự mở DB (GUI giữ lock): chỉ một coordinator sở hữu engine.
3. IPC contract: request/version/capabilities, opaque string u64 task ID, idempotency
   key atomically bound payload/task, durable ACK sau commit, same-key-different-
   payload reject, retry sau crash/ACK loss. URL scheme supported do engine công bố;
   không shell spawn URL/path. Giới hạn payload/rate/time, no cookie/auth capture.
4. Exclusion và privacy: domain matching, extensions/size/method/Content-Disposition,
   signed URL/query redaction, POST/blob/data/DRM/session/range-required/private URLs,
   danger verdict, incognito mặc định không capture. Trường hợp nào browser giữ?
   Không cần thu host_permissions toàn web nếu downloads events đủ; giải thích
   permission nào thực sự cần, không đoán Chrome/Firefox giống nhau.
5. Registry disclosure EN/VI: giải thích “kết nối trình duyệt”, quyền user-level,
   key do UDM sở hữu, enable/disable/uninstall và portable tự chọn. Không gọi
   runtime registration là Registry nếu API chỉ tạo window/message callback.
6. Category: phản biện contract Garen đính kèm, đặc biệt metadata filename đến muộn,
   explicit destination precedence, .part ownership/resume, longest suffix, root
   containment/reparse, language-stable folders, collisions. Không sửa engine
   transport/schema để thiết kế một hệ thống tags toàn diện.
7. Updater UX như Yeager nhưng trust mạnh hơn: HTTPS+SHA256 chưa xác thực publisher
   độc lập. Đối chiếu Authenticode/pin/TSA/key rotation/offline với signed manifest
   nếu là alternative; không tự chọn fallback unsigned hoặc cài root cert. Nêu
   yêu cầu khóa công khai/policy còn thiếu mà Codex phải chốt, không xin private key.
8. Cập nhật khi downloads đang chạy: user consent/defer, checkpoint before restart,
   bare EXE vs installed bundle có CLI/native host/schema version, same-volume stage,
   file identity/TOCTOU, restart readiness/rollback/backup cleanup sau success. Không
   xóa backup chỉ vì CreateProcess thành công. Repo private không nhúng token client.
9. app-release-installer: đánh giá UDM từ NSIS sang Inno Setup, AppId cố định, HKCU,
   upgrade/uninstall từ bản NSIS, data retention, one Cargo version, VERSIONINFO,
   tag consistency, EN/VI changelogs, bare EXE/ZIP/installer/SHA256SUMS/notices,
   sign-first-hash-last. Dry-run không publish, không admin, không change security.
10. So IDM/FDM/Neat và tối đa một app phù hợp khác qua primary sources hiện hành:
    category+capture+scheduler+rate-limit+expired-link recovery+batch. Chọn tối đa
    3 feature bổ sung ưu tiên theo speed/stability/privacy/RAM, tradeoff và khả
    năng dùng engine hiện có. Không đưa torrent/video DRM/cloud sync vào scope.

## Input/source access

User có thể gửi 3 file: phiếu này, garen-category-subfolders-task và
app-release-installer-contract-2026-11-05.md. Skill snapshot ở cùng review-artifacts.
Nếu không truy cập private repo, ghi UNAVAILABLE, yêu cầu excerpt cụ thể, không
lại viết báo cáo dài toàn UNKNOWN. Nguồn official browser/Microsoft/Slint đúng
phiên bản; phân biệt DIRECT VERIFIED / PROVIDED EVIDENCE / INFERENCE / NOT RUN.
Mỗi claim quan trọng có deep-link và ngày thật sự mở nguồn.

## Output

Decision matrix Chrome/Firefox; sequence handoff/fallback; minimal permissions;
category risk deltas; updater trust/transaction gates; skill gap table; tối đa
3 feature recommendations + 3 câu cần owner chốt. Không code. Không tự chạy QA
thay Darius, không publish/store submission, không tạo tài khoản/cert/registry.


---

# Garen — Category và lưu tự động vào subfolder

Yêu cầu mới 2026-11-05; xem pre-release-expansion-plan cùng thư mục.
Chưa claim source trong lúc Codex đang làm U1. Sau handoff, tạo branch riêng từ
baseline đã tích hợp, ghi ownership trong notes. Darius review, Codex rà logic
path/rename/checkpoint. Không triển khai extension/updater trong commit này.

## Hành vi

- Một option phân loại tự động, mặc định tắt cho config hiện có. Bật từ Settings;
  root là thư mục tải mặc định. Add preview thể hiện đúng đường dẫn có category.
- Category khởi đầu: Documents, Music, Videos, Images, Archives, Programs, Disk
  images, Other. UI EN/VI; folder IDs/tên vật lý ổn định qua đổi language.
- Rule theo extension không phân biệt hoa/thường, hỗ trợ longest suffix .tar.gz,
  .tar.xz trước .gz; URL query/fragment không tham gia phân loại; không đuôi/không
  biết → Other. User sửa mapping/folder trong phạm vi base được validate, không
  lấy category bằng cách chạy file hay tải MIME để sniff.
- Tên sau sanitize được dùng để chọn category. Đối chiếu probe Content-Disposition
  với filename request/URL; phải chốt route trước khi claim .part/preallocate.
  Nếu metadata chưa có, ghi rõ policy provisional và thời điểm chốt; không đổi
  dest sau khi đã ghi byte. Không tự move task cũ/completed.
- Explicit dest_dir của GUI/CLI/browser thắng rule tự động. Không biến thư mục
  mặc định được UI tự điền thành explicit override khiến category luôn bị bỏ qua;
  phân biệt ý định user và default tại AddRequest adapter.
- Tạo folder khi cần; task lưu dest cuối đã chốt. Resume/restart/settings đổi không
  reroute .part. Collision theo policy engine hiện tại, không overwrite im lặng.
- Path traversal/absolute/UNC/ADS/device names/trailing dots, symlink/reparse escape
  phải validate theo policy; custom mapping không được tạo path ngoài root bằng
  dữ liệu website/extension. No broad permissions/admin changes.

## Files để điều tra (không xem danh sách là patch bắt buộc)

crates/core/src/config.rs; engine/mod.rs Engine::add và AddRequest;
engine/task.rs (probe/final filename/.part ownership); store records/settings
serde defaults/migration; GUI Add/Settings/state; CLI settings adapter.
Giữ URL/hash/Range correctness, không dùng file extension làm security verdict.

## Kiểm chứng meaningful

Cases: bật/tắt + legacy config; upper/multi-suffix/unknown/signed URL; explicit
folder; Content-Disposition khác URL; collision; create folder denied; resume sau
settings/rule/language đổi; reboot từ .part; path escape/reparse. Loopback download
với expected SHA-256 chứng minh bytes và final path. CLI/GUI cùng policy.
Native screenshot preview/Add/Settings EN/VI × dark/light; core/GUI tests + dual
Slint build/regeneration + native Windows candidate. Garen không có cargo/Windows
phải ghi NOT RUN, giao một checklist Darius, không claim PASS.

Bàn giao commit list, schema/config compatibility, test results/limits, hash/path
fixture, docs report mới vào cleanup manifest. Không release/tag/public.


---

# UDM — app-release-installer và updater contract

2026-11-05. User supplied D:\projects\skills\app-release-installer.zip và yêu cầu
đáp ứng skill, cộng tự update như Yeager. Skill đã được đọc; không chạy release.
Mục tiêu triển khai R1 sau U1/C1/B1/U2; Garen code packaging, Darius native QA,
Codex integration và updater trust. Không clone nguyên template thành chính sách.

## Gaps hiện tại / mục tiêu

| Hạng mục | Hiện tại | Yêu cầu |
|---|---|---|
| Installer | NSIS per-user, unsigned QA PASS baseline | Inno Setup theo skill; lowest privileges, localappdata, stable AppId, migration từ NSIS được test |
| Version | Cargo workspace 0.1.0; crate versions còn lặp | Một nguồn Cargo; crate version.workspace; VERSIONINFO/installer/tag derive và validate |
| Release notes | Chưa có hai changelog theo skill | CHANGELOG.md + CHANGELOG.vi.md, headings parity, Unreleased và EN rồi VI release body |
| Artifacts | GUI+CLI+installer+portable QA baseline | Bare udm.exe, installer, portable ZIP, SHA256SUMS.txt, LICENSE, THIRD-PARTY-NOTICES và font/cino/Slint notices |
| Updater | Chưa có, privacy còn hứa không updater | Worker check/download + consent/defer + authenticated stage + readiness/rollback; update tất cả shipped coupled binaries/host hoặc đảm bảo compatibility |
| Publish | Repo private, chưa tag | publish=false dry-run, owner mới authorizes tag/release/latest/visibility; không token nhúng client |

User cho Registry giới hạn với disclosure: Inno uninstall info và native messaging
HKCU user-level. Template setup.iss defaults admin/Program Files/HKLM KHÔNG phù
hợp UDM: thay PrivilegesRequired=lowest, per-user localappdata, HKCU only. Chưa tạo
Registry ở lượt chuẩn bị. Browser integration checkbox giải thích và opt-in;
uninstall gỡ đúng owned keys, không động credential/browser profile/downloads.
NSIS→Inno không được để hai app entries hoặc xóa Downloads/DB khi upgrade.

## Trải nghiệm update và phần chưa thể chốt từ “giống Yeager”

Đã đọc local D:\projects\Yeager\crates\app\src\updater.rs. Phần đã xem dùng
releases/latest, parse stable semver, tải SHA256SUMS và bare EXE, rename-swap.
Đó là tham chiếu UX, KHÔNG bằng chứng independent publisher authentication.
Không sao chép URL, EXE name, AppId, key hoặc certificate của Yeager.

Updater kiểm tra thủ công + tự kiểm tra khi user bật, có tần suất và network
explanation. Download worker có giới hạn/timeouts/HTTPS redirects. Validate version
và platform/size, hash final signed bytes. Authenticode integrity + publisher pin
nhúng trusted app (không tải pin cạnh payload) + timestamp/revocation policy rõ.
Không downgrade fail-open, không cài root, không tự tạo/import/sign bằng private key.
Hiện các artifact baseline NotSigned: thiếu signing/publisher policy là blocker
cho auto-install production, không được gọi checksum-only là an toàn tương đương.

Transaction: stage exclusive same volume, giữ file identity verified tới promote,
checkpoint active downloads, single-instance/process handshake, backup checked,
startup readiness thật, rollback kiểm kết quả, cleanup chỉ sau readiness và release
old image, bounded retry, giữ recoverable copy. App/CLI/native host/schema phải
có compatibility contract; bare GUI update không mặc định update mọi component.
Không long wait trên Slint thread. Không tự install khi task đang chạy.

## Release workflow requirements

CI-equivalent workspace checks + core/GUI tests + dual Slint compile/regenerate;
release-mode native UI and upgrade smoke. User requested no release now overrides
skill's ship checklist until owner explicitly says release. Skill's master maps
to UDM main. Public backup/history cleanup is a separate future operation.

Stable tags strictly version-consistent; prerelease not Latest. Build/sign first,
package/sign installer, hash ALL final artifacts LAST in UTF-8/LF two-space format.
Windows VERSIONINFO prerelease numeric part safe. Publish permissions least privilege,
protected/manual release approval, dry-run artifacts independent of GitHub Release.
Do not auto-fallback to workflow publish=true to bypass user approval or protections.

Default GUI-only consumer install proposed; UDM CLI already ships baseline, so do
not silently remove or ship it by template. Explicitly record final CLI/host asset
contract before update implementation. Keep needed licenses; don't invent signing.

## Darius future tests (once implementation exists)

Old NSIS install→new Inno upgrade, clean user/no admin, portable independent;
EN/VI changelog/version checks, complete assets/SHA256; correct publisher fixture,
wrong pin/unsigned/tamper/truncation/timestamp fail; disk full/lock/rename failure,
spawn fail/readiness timeout/rollback/backup cleanup; active-download defer/resume;
GUI/CLI/host interoperability; registry disclosure/revoke/uninstall; no data loss.
No PASS on mock tests alone. No new code or signing operation claimed by this doc.


---

# Feature comparison — UDM trước release

Ngày kiểm tra nguồn: 2026-11-05. So theo tài liệu hãng, không phải benchmark độc
lập hay kết luận về mức an toàn/privacy của sản phẩm khác.

| App | Tính năng xác nhận ở nguồn chính thức | Áp dụng cho UDM |
|---|---|---|
| IDM | Browser capture theo danh sách file type, category gợi ý save folder, context menu/manual fallback | Capture + exclusions và category cùng một engine policy |
| FDM hiện hành | Organize theo type/predefined folder, scheduler start/pause, traffic modes | Rule/subfolder; có thể cân nhắc lịch và giới hạn tốc độ |
| Neat Download Manager | Browser extension, pause/resume, bandwidth limit đang tải, renew expired downloads | Browser handoff có fallback; bandwidth và refresh link là ứng viên |

Nguồn primary đã mở:
- [IDM starting downloads](https://www.internetdownloadmanager.com/support/using_idm/starting.html)
- [FDM features](https://www.freedownloadmanager.org/features.htm) — dùng mục current, không gán feature legacy 3.9 cho bản mới.
- [Neat official](https://www.neatdownloadmanager.com/index.php/en/) — không dùng các domain tương tự tên app làm primary.

## Ba feature bổ sung đề xuất, chưa được tính là đã duyệt triển khai

1. **Giới hạn tốc độ tổng + nhanh chuyển unlimited/limited.** Giúp download nhanh
   mà không chiếm hết đường truyền. Dùng budget/token bucket ở engine, không mỗi
   segment một timer mới. Đo throughput/CPU/jitter, không throttling bằng sleep UI.
2. **Lịch chạy/tạm dừng hàng đợi khi UDM đang mở.** Hữu ích khi muốn tải ngoài giờ.
   Không Windows scheduled task/service, không tự wake máy; lưu time zone/DST và
   nói rõ không chạy khi app tắt. Không thêm auto power-off hoặc chạy command.
3. **Thay link hết hạn mà vẫn giữ phần tải hợp lệ.** Chỉ resume nếu validator/size
   và object identity tương thích; nếu không phải báo restart. Không ghép hai file
   khác nhau vì trùng tên/đuôi. User tự lấy link mới, không scrape login/cookies.

Đây là đề xuất Codex sau đối chiếu; Qwen phản biện ưu tiên/chi phí trong phiếu mới.
Không thêm torrent/magnet, cloud sync, remote control, DRM capture hoặc clipboard
monitoring nền. Không hứa các feature khác đã có hoặc đẩy vào release gate cũ.

## Browser engineering sources đã mở

- [Chrome downloads API](https://developer.chrome.com/docs/extensions/reference/api/downloads)
- [Firefox downloads.onCreated](https://developer.mozilla.org/en-US/docs/Mozilla/Add-ons/WebExtensions/API/downloads/onCreated)
- [Firefox Native Messaging](https://developer.mozilla.org/en-US/docs/Mozilla/Add-ons/WebExtensions/Native_messaging)

Event download được tạo không chứng minh 0 byte đã ghi; phải xác minh từng browser
và fallback trước khi hứa auto capture. Không suy H3 từ tên file/URL extension.


---

# User-provided skill snapshot

Private source snapshot from app-release-installer.zip. User requested new work before release; ship steps do not authorize release now. See UDM contract for main/no-admin/Registry/trust adaptations.

---
name: app-release-installer
description: Release a Windows desktop app (Rust) on GitHub with an Inno Setup installer, portable zip, bare exe and SHA256SUMS, bilingual EN+VI changelog/release notes, optional Authenticode signing and an in-app updater that reads releases/latest (distilled from Yeager). Use when setting up or running a release.
---

# Release a Windows app with an installer (Yeager style)

Distilled from Yeager (Rust workspace, Inno Setup, GitHub Actions on
`windows-2022`, softprops/action-gh-release). The procedure ports to any
Windows app; the templates in `references/` assume Rust + Cargo.

## The idea in one paragraph

The version lives in exactly one place, `Cargo.toml`. The exe's VERSIONINFO,
the installer, the tag and the release name are all derived from it, and CI
refuses a tag that disagrees. The release notes are not written separately:
they are this version's section of `CHANGELOG.md` and `CHANGELOG.vi.md`,
copied verbatim by CI (English, then `## Tiếng Việt`). CI builds, signs,
packs the installer and the portable zip, hashes everything LAST into
`SHA256SUMS.txt`, and publishes. The app updates itself by following the
`releases/latest` redirect, downloading the bare `app.exe` and checking it
against `SHA256SUMS.txt`, so every release must carry those two files and
must be marked Latest.

## "Release" means all of this (do it without being reminded)

1. **Check first.** Everything for the release is merged to `master`. Fetch,
   look at open PRs/branches so you don't collide with other work.
2. **Pick the version** (SemVer: fix = patch, feature = minor, breaking =
   major). Branch `release-<version>` from `origin/master`.
3. **Bump everywhere**: `Cargo.toml` version, `Cargo.lock` (via `cargo check`),
   `installer/setup.iss` default `AppVersion`, any other hardcoded copy
   (`git grep <old>`).
4. **Changelogs = release notes.** Move `[Unreleased]` into
   `## [<version>] - <YYYY-MM-DD>` in BOTH `CHANGELOG.md` and
   `CHANGELOG.vi.md`, leave an empty `[Unreleased]`, add the tag link at the
   bottom of both. Written for end users. See `references/changelog-templates.md`.
5. **CI-equivalent tests**: run the exact Test command from the workflow
   (`cargo test --locked --workspace ...`) plus `cargo check --workspace`.
   Any failure blocks the release unless it is a known local-only one.
6. **Ship**: commit `Release <version>`, fast-forward `master` (through a PR
   if master is protected), tag `v<version>` (annotated) on that commit and
   push it. If tag pushes are refused, run the Release workflow on master
   with `publish=true`, which creates the tag itself.
7. **Verify**: the run is green; the release lists installer, portable zip,
   `app.exe`, `SHA256SUMS.txt`, LICENSE, THIRD-PARTY-NOTICES (and signature
   files if signing); it is marked Latest; the body has both languages;
   `sha256sum -c` passes; an older copy updates in-app.
8. **Report and log**: send the release link, and record what shipped
   (commit, tag, run link) in the project's hand-off notes/memory.

Full tick-list and the pitfalls Yeager hit: `references/checklist.md`.

## Files in this skill

| File | What it is |
|---|---|
| `references/release.yml` | GitHub Actions workflow: version check, test, build, sign, installer, portable zip, SHA256SUMS, bilingual notes, publish |
| `references/setup.iss` | Inno Setup script: version from CI, fixed AppId, MinVersion, uninstall cleanup, updater leftovers |
| `references/build.ps1` | Builds the release exe into `dist\` (only what ships) |
| `references/build.rs` | Embeds icon, manifest and VERSIONINFO from the Cargo version (pre-release safe) |
| `references/updater.rs` | In-app updater: `releases/latest` redirect, SHA-256 check, rename-swap of the running exe, registry DisplayVersion |
| `references/signing/*.ps1` | Authenticode with a pinned self-signed cert: `new-cert`, `sign`, `verify`, `ci-secrets`, `trust-dev` |
| `references/changelog-templates.md` | EN + VI changelog skeletons, section names, writing rules, parity check |
| `references/checklist.md` | Release tick-list + pitfalls table |

## Setting it up in a new project

1. **Names.** Pick the display name (`APP`), exe name (`app.exe`) and
   `OWNER/REPO`, and replace them in every template.
2. **Version source.** Use `[workspace.package] version` and
   `version.workspace = true` in each crate. Copy `build.rs` into the app
   crate (`embed-resource` in build-dependencies) so the exe shows the version.
3. **Installer.** Copy `setup.iss` to `installer/`. Generate ONE GUID for
   `AppId` and never change it. Set `MinVersion` to the real minimum of the
   APIs you call. If the app changes Windows settings, give it a `--cleanup`
   flag that undoes them and keep the `[UninstallRun]` lines; otherwise drop them.
4. **Build + workflow.** Copy `build.ps1` to the repo root and `release.yml`
   to `.github/workflows/`. Exclude non-shipped crates from Test and keep
   their binaries out of `dist\` (Yeager ships only the GUI exe).
5. **Changelogs.** Create `CHANGELOG.md` and `CHANGELOG.vi.md` from the
   templates. The CI section extractor matches `## [<version>]`.
6. **Updater (optional but recommended).** Port `updater.rs`: set the three
   URLs, `EXE_NAME`, and the uninstall registry key (`{AppId}_is1`). On start,
   call `finish_previous_update(updated)`; after the user agrees, call
   `download_and_install(version)` off the UI thread, undo system changes,
   then `restart(path, ...)` and exit. Requirements it puts on every release:
   bare `app.exe` + `SHA256SUMS.txt` in the assets, release marked Latest,
   repository public, tags `vX.Y.Z` with no suffix for stable releases.
7. **Signing (optional).** Copy `references/signing/` to `tools/signing/`.
   On Windows: `new-cert.ps1 -ProjectName APP` (commits only the public
   `docs/signing/APP-codesign.cer`; `.signing/` must be in `.gitignore`), then
   `ci-secrets.ps1` to paste `CODESIGN_PFX_BASE64`, `CODESIGN_PFX_PASSWORD`
   (secrets) and `CODESIGN_EXPECTED_THUMBPRINT` (variable) into the repo.
   A self-signed cert proves "same publisher as last time" and integrity; it
   does not remove SmartScreen warnings. Say so in the README.
8. **Dry run.** Run the workflow by hand with publish=false and install the
   artifact on a clean Windows (Sandbox/VM) before the first real tag.

## Rules that keep it trustworthy

- One version source; CI checks the tag against it.
- Sign first, hash last; LF line endings, `<hash>  <name>` format.
- Ship only what end users need. Internal or advanced CLI tools are not
  released unless decided explicitly; keep them out of `dist\`, the
  installer and the checksums.
- Pre-releases (`1.2.0-rc1`) are never Latest, so the updater skips them.
- Release only when the owner asks ("release" is the go-ahead for the whole
  procedure). Never on your own initiative: people download it immediately.
- User-facing wording in changelogs follows the project's wording rules.
