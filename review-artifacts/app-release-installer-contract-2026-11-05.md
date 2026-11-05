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
