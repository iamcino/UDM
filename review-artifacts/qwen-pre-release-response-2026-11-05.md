## Phạm vi và trạng thái bằng chứng

Chỉ nghiên cứu/phản biện; không code, không patch, không tạo tài khoản/cert/registry, không publish, không chạy QA.  
Ngày xử lý packet: **2026-11-05**.

Trạng thái dùng trong trả lời:

- **PROVIDED-EVIDENCE**: tài liệu/excerpt/URL được Codex hoặc người dùng cung cấp trong packet; tôi không tự mở lại.
- **INFERENCE**: suy luận thiết kế từ evidence đã cho.
- **UNKNOWN**: cần xác minh exact version/source/API trước khi chốt đặc tả.
- **NOT RUN**: chưa build, chưa chạy Windows 11, chưa benchmark.

Nguồn chính được dùng: packet pre-release, Garen category contract, UDM installer/updater contract, app-release-installer skill snapshot, RFC 9110 §6.4, Microsoft `FlushFileBuffers`, Slint 1.18.1 manifests, và các link browser docs do packet cung cấp.

---

# 1. Decision matrix: Chrome MV3 và Firefox tự bắt download

| Hạng mục | Chrome/Chromium MV3 | Firefox WebExtensions | Trạng thái |
|---|---|---|---|
| Event phát hiện download thực | `downloads.onCreated` sau khi browser đã tạo download record | `downloads.onCreated` | PROVIDED-EVIDENCE: link trong packet; exact behavior theo version UNKNOWN |
| Hyperlink navigation thường | Không phải download cho tới khi browser phân loại là download; có thể là navigation/stream/render | Tương tự; không suy từ URL extension | INFERENCE |
| `webRequest` có đủ để chặn trước body? | Chrome MV3 `webRequest` chủ yếu observational; blocking/redirect thường cần `declarativeNetRequest`, không nên giả định thay thế được download handoff | Firefox có thể có capability khác Chrome; không áp máy móc | UNKNOWN, cần docs version cụ thể |
| Có thể pause trước khi body ghi? | Nếu API pause tồn tại và hoạt động, vẫn không bảo đảm 0 byte vì download đã được tạo | Tương tự; phải verify pause/resume/cancel trên từng browser/version | UNKNOWN / NOT RUN |
| Có thể cancel an toàn? | Có thể gọi cancel, nhưng timing và file đã ghi phụ thuộc browser | Tương tự | PROVIDED-EVIDENCE link; runtime UNKNOWN |
| Bảo đảm 0 byte? | **Không hứa** | **Không hứa** | INFERENCE |
| Quyền tối thiểu cho auto capture | `downloads`, `nativeMessaging`; không cần `<all_urls>` nếu chỉ xử lý download event | `downloads`, `nativeMessaging`; không xin history/cookies/browsing data | INFERENCE, cần verify permission mapping |
| Incognito | Nên mặc định không capture nếu event cung cấp cờ incognito | Cần verify Firefox exposure | UNKNOWN |
| POST/blob/data/DRM/session | Mặc định để browser xử lý | Mặc định để browser xử lý | INFERENCE |
| Private/loopback URL từ web | Mặc định chặn để giảm SSRF; chỉ opt-in rõ ràng | Tương tự | INFERENCE |

Kết luận: tự bắt download chỉ nên là **best-effort opt-in**. Nếu browser không chứng minh được pause/resume/cancel đáng tin trên version mục tiêu, fallback an toàn là manual “Send to UDM” qua context menu, không auto cancel.

---

# 2. Sequence handoff an toàn và fallback

## Flow khuyến nghị cho auto capture

1. Extension nhận `downloads.onCreated`.
2. Áp exclusion cục bộ: scheme, host, incognito, size hint, filename/extension, method nếu có.
3. Nếu không eligible: để browser tiếp tục.
4. Preflight native host/UDM:
   - UDM phải đang chạy;
   - capabilities tương thích;
   - idempotency key được sinh cho payload.
5. Nếu browser/API hỗ trợ pause đáng tin:
   - pause browser download;
   - gửi add request tới UDM qua Native Messaging;
   - UDM validate và persist task ở trạng thái **HandoffPending**;
   - UDM trả durable ACK sau commit;
   - extension cancel browser download;
   - extension gửi kết quả cancel;
   - UDM chuyển sang **Queued/Running** chỉ khi cancel được xác nhận hoặc policy cho phép.
6. Nếu không pause được:
   - không auto cancel trước ACK;
   - chỉ dùng manual send hoặc từ chối auto capture cho download đó.
7. Nếu ACK timeout:
   - retry cùng idempotency key;
   - nếu vẫn fail, resume browser download nếu API cho phép;
   - nếu không resume được, báo lỗi rõ và không để UDM bắt đầu song song.
8. Nếu download hoàn tất trước ACK:
   - không cancel;
   - để browser giữ file;
   - UDM hủy/orphan task pending.
9. Nếu cancel fail:
   - UDM không start task;
   - giữ trạng thái pending/failed rõ ràng;
   - tránh tải đồng thời.
10. Nếu native host/UDM tắt:
   - extension báo không khả dụng;
   - browser tiếp tục download;
   - không mất download.

Nguyên tắc bắt buộc: **không cancel browser trước khi UDM ACK bền vững**, và **không start UDM trước khi biết browser không còn tải** trừ khi có cơ chế loại trừ song song được chứng minh.

---

# 3. Native Messaging host: Chrome/Firefox, registry, framing, lifecycle

## 3.1 Registration và Registry disclosure

- Chrome/Chromium native host trên Windows thường đăng ký qua key mức người dùng, ví dụ `HKCU\Software\Google\Chrome\NativeMessagingHosts\<host_name>`.
- Firefox dùng cơ chế tương tự nhưng key/manifest khác, ví dụ `HKCU\Software\Mozilla\NativeMessagingHosts\<host_name>`.
- Edge/Chromium variants có thể cần path riêng; không suy từ Chrome.

Trạng thái: PROVIDED-EVIDENCE từ packet/user accepted exception; exact key/path/version: UNKNOWN, cần verify trước khi triển khai.

Quy ước đã được người dùng chấp nhận:

- chỉ HKCU user-level;
- opt-in browser setup;
- không admin;
- không service;
- không scheduled task;
- portable không tự ghi registry trừ khi user bật kết nối trình duyệt;
- installer/uninstaller có thể ghi HKCU uninstall info với disclosure.

Không gọi tray/window runtime registration là Registry. Đó là shell/API runtime, khác persistent Registry.

## 3.2 Manifest allow-list

- Chrome: `allowed_origins`.
- Firefox: `allowed_extensions`.
- Không dùng lẫn giả định.
- Cần phân biệt extension ID dev/unpacked và ID store.
- Nên có manifest riêng cho từng browser nếu cấu trúc allow-list không tương thích.

Trạng thái: PROVIDED-EVIDENCE; exact schema theo version: UNKNOWN.

## 3.3 Framing và kích thước

- Native Messaging dùng length-prefixed JSON trên stdin/stdout.
- stdout chỉ dành cho protocol; log phải đi stderr/file diagnostic local, không lẫn vào stdout.
- Payload UDM nên nhỏ, chỉ metadata: URL, suggested filename, size hint, idempotency key, schema version.
- Giới hạn message size phải verify theo browser/version; thiết kế nên giữ dưới ngưỡng an toàn nhỏ và không gửi body/cookie.

Trạng thái: INFERENCE/UNKNOWN cho exact limits.

## 3.4 Host lifecycle và MV3 worker suspension

- MV3 service worker có thể bị suspend; port native messaging có thể disconnect.
- Host phải exit sạch khi stdin đóng hoặc port disconnect.
- Host không được giữ background beacon.
- Retry sau worker restart phải dùng cùng idempotency key; UDM trả cùng task nếu payload trùng.

Trạng thái: PROVIDED-EVIDENCE về MV3 ephemeral; exact host behavior: UNKNOWN.

## 3.5 Host → GUI vs host tự mở DB

Khuyến nghị: **GUI/engine là coordinator duy nhất**.

- Native host chỉ là bridge mỏng.
- Host không tự mở redb nếu GUI đang giữ lock.
- Host gửi request tới GUI qua IPC local được bảo vệ.
- Nếu GUI không chạy, host trả unavailable; browser giữ download.
- Không để hai进程 cùng sở hữu engine/DB.

Phương án named pipe GUI-held:

- pipe chỉ local, reject remote client;
- ACL mức current user;
- random pipe name hoặc token pairing;
- schema validation như IPC contract;
- host không được spawn shell URL/path.

Rủi ro còn mở: local malware cùng user có thể cố kết nối pipe nếu chỉ dựa ACL user. Threat model nên nói rõ: bảo vệ chống website/extension ngoài allow-list, không chống full local malware.

---

# 4. IPC contract tối thiểu

| Thành phần | Yêu cầu |
|---|---|
| Schema version | Bắt buộc; UDM công bố supported versions |
| Capabilities | `supported_schemes`: mặc định `http`, `https`; tính năng `auto_capture`, `manual_add`, limits |
| Task ID | Opaque string; có thể là u64 decimal nhưng extension không được đoán cấu trúc |
| Idempotency key | Bắt buộc cho add; bind nguyên tử với payload hash |
| Same key, same payload | Trả về task hiện có |
| Same key, different payload | Reject rõ, không ghi đè |
| Durable ACK | Chỉ sau khi task được commit bền vững |
| Retry sau crash/ACK loss | Cùng key phải trả cùng task/state |
| Payload | URL, suggested filename, size hint, source, browser download ID optional; không cookie/auth/referer mặc định |
| Rate/size/time | Giới hạn JSON size, rate, request timeout; không indefinite block |
| Security | Không shell spawn URL/path; không thực thi command từ extension |

---

# 5. Exclusion, privacy và các ca browser giữ download

## 5.1 Domain matching

- Normalize host lowercase, IDN/punycode cẩn thận.
- Mặc định exact host; subdomain match phải là tùy chọn rõ.
- Tránh suffix match naive vì `notexample.com` có thể khớp `example.com` nếu làm sai.
- Không cần `host_permissions` toàn web nếu chỉ dùng download events.

## 5.2 Filename/extension/size/method/Content-Disposition

- Extension chỉ dùng untuk tổ chức/chính sách, không phải security verdict.
- Size có thể unknown tại event; không chặn dựa trên size nếu chưa có.
- Method không phải GET/HEAD nên mặc định để browser.
- Content-Disposition có thể đến muộn; category/handoff phải xử lý provisional.

## 5.3 Signed URL và redaction

- UI/log phải redact query/token.
- DB có thể cần full URL để tải, nhưng không display full signed query.
- Không normalize signed URL quá mức làm mất hiệu lực.

## 5.4 Các ca mặc định browser giữ

- POST, blob, data URL.
- DRM/stream cần session.
- Download cần cookie/login/authorization.
- Private/loopback/link-local URL từ website, trừ khi user opt-in rõ.
- Incognito, mặc định.
- UDM/native host không khả dụng.
- Không pause/resume/cancel đáng tin.
- Download hoàn tất trước ACK.
- User cancel confirmation hoặc policy exclude.

---

# 6. Registry disclosure EN/VI

## English

**Browser connection**  
UDM can add a user-level native messaging entry under `HKCU` so Chrome/Firefox can securely hand download links to UDM. This is opt-in, does not require administrator rights, does not install a service, and can be disabled or removed when UDM is uninstalled. Portable mode does not write this entry unless you enable browser connection.

**Per-user installer**  
The installer writes user-level uninstall information under `HKCU` so Windows can list and uninstall UDM correctly. It does not write `HKLM` and does not require admin.

## Tiếng Việt

**Kết nối trình duyệt**  
UDM có thể thêm mục native messaging ở mức người dùng trong `HKCU` để Chrome/Firefox gửi liên kết tải về cho UDM một cách an toàn. Tùy chọn này chỉ bật khi người dùng đồng ý, không cần quyền quản trị, không cài dịch vụ, và có thể tắt hoặc gỡ khi gỡ UDM. Bản portable không ghi mục này trừ khi bạn bật kết nối trình duyệt.

**Cài đặt cho người dùng hiện tại**  
Trình cài đặt ghi thông tin gỡ cài đặt ở mức người dùng trong `HKCU` để Windows liệt kê và gỡ UDM đúng cách. Trình cài đặt không ghi `HKLM` và không yêu cầu quyền quản trị.

---

# 7. Phản biện category subfolders theo contract Garen

## 7.1 Rủi ro chính và delta cần chốt

| Hạng mục | Rủi ro | Khuyến nghị thiết kế | Trạng thái |
|---|---|---|---|
| Metadata filename đến muộn | URL filename khác Content-Disposition; phân loại sớm có thể sai | Không đổi destination sau khi đã ghi byte. Dùng staging path theo task ID hoặc chỉ chốt final path khi filename đã biết | INFERENCE |
| Explicit destination precedence | GUI prefill default có thể bị hiểu nhầm là explicit | Adapter AddRequest phải phân biệt: user-chosen/CLI explicit vs default/auto-filled | PROVIDED-EVIDENCE từ contract |
| `.part` ownership/resume | Đổi category/settings làm `.part` bị reroute | `.part` phải thuộc task ID ổn định; resume không reroute. Final rename chỉ lúc complete | PROVIDED-EVIDENCE |
| Longest suffix | `.tar.gz` bị phân loại thành `.gz` | Sắp xếp suffix theo độ dài giảm dần; hỗ trợ `.tar.gz`, `.tar.xz`, `.tar.bz2`; query/fragment không tham gia | PROVIDED-EVIDENCE |
| Root containment/reparse | Symlink/junction/ADS/UNC/device path thoát root | Validate canonical path, reject escape, kiểm tra reparse point; custom mapping không được nhận path từ website/extension | INFERENCE, cần test NOT RUN |
| Language-stable folders | Đổi EN/VI làm rename folder vật lý, gãy resume | Folder ID vật lý ổn định; tên hiển thị localized. Không rename thư mục đang có task | PROVIDED-EVIDENCE |
| Collisions | Overwrite im lặng hoặc task cũ/completed bị move | Dùng policy engine hiện có; không tự move task cũ/completed; collision phải rõ ràng | PROVIDED-EVIDENCE |
| Security misunderstanding | Extension bị dùng làm verdict an toàn | Extension chỉ tổ chức file; không sniff MIME, không execute file, không quyết định malware | PROVIDED-EVIDENCE |

## 7.2 Điểm Garen contract cần Codex chốt

1. **Staging path có được tách khỏi final category path không?**  
   Nếu không, category tự động chỉ nên áp khi filename đã chắc chắn trước khi ghi byte.

2. **Explicit destination được đánh dấu ở đâu?**  
   GUI default prefill không được trở thành explicit override.

3. **Physical folder name là stable English/ID hay localized?**  
   Khuyến nghị: physical stable, display localized.

4. **Path validation dùng API nào trên Windows 11?**  
   Cần xác minh containment/reparse trước khi code.

Không cần mở rộng thành tag system toàn diện; chỉ cần category mapping tối thiểu và path safety.

---

# 8. Updater: trust gates và transaction gates

## 8.1 Trust gates

| Gate | Yêu cầu | Blocker nếu thiếu |
|---|---|---|
| Root of trust | Publisher pin nhúng trong app hoặc signed manifest với public key tin cậy; không tải pin cạnh payload | Có |
| Authenticode | Verify signature trước khi execute; checksum-only không đủ cho auto-install production | Có, hiện baseline NotSigned |
| SHA-256 | Bắt buộc cho integrity, nhưng không chứng minh publisher | Không đủ một mình |
| Timestamp/TSA | Policy rõ cho cert hết hạn; cần quyết định online/offline | Có nếu dùng cert có hạn |
| Revocation | OCSP/CRL hoặc policy offline rõ; không fail-open im lặng | Cần chốt |
| Key rotation | Signed update manifest hoặc quy trình out-of-band; không tự trust key mới | Có |
| Transport | HTTPS, redirect policy, no downgrade, size/schema validation | Có |
| Privacy | No telemetry; check frequency và network explanation | Có |

Khuyến nghị: nếu chưa có Authenticode/publisher pin/signed manifest đáng tin, updater chỉ nên ở chế độ **check-only/manual download**, không auto-install.

## 8.2 Transaction gates

| Gate | Yêu cầu |
|---|---|
| Consent/defer | User phải đồng ý hoặc defer; auto-check chỉ khi user bật |
| Active downloads | Checkpoint trước restart; không install khi task đang ghi nếu chưa pause an toàn |
| Single instance | Handshake để tránh hai updater chạy đồng thời |
| Same-volume stage | Stage trên cùng volume với target để reduce rename/copy rủi ro |
| File identity | Verify staged file sau hash/signature; tránh TOCTOU bằng quy trình stage/verify/promote rõ |
| Backup | Giữ backup old image; không xóa chỉ vì `CreateProcess` thành công |
| Readiness | Process mới phải báo version/health thật trước khi coi là success |
| Rollback | Nếu readiness fail, khôi phục backup và báo lỗi |
| Cleanup | Chỉ sau success, release old image và xóa backup có kiểm soát |
| Coupled components | GUI, CLI, native host, schema phải có compatibility contract; bare EXE update không mặc định update mọi component |
| No token | Repo private không nhúng client token; publish/owner approval tách biệt |

Microsoft `FlushFileBuffers` được cung cấp nhắc rằng flush OS buffers không tự bảo đảm physical media trong mọi phần cứng. Với updater/checkpoint, cần phân biệt: flush/sync ứng dụng, durability DB, và giới hạn storage.

---

# 9. app-release-installer: đánh giá NSIS → Inno Setup và skill gaps

## 9.1 Khuyến nghị packaging

- Chuyển từ NSIS sang Inno Setup theo skill, nhưng adapt:
  - `PrivilegesRequired=lowest`;
  - per-user `%LOCALAPPDATA%`;
  - HKCU only cho uninstall info/native host opt-in;
  - AppId GUID cố định, không đổi;
  - không dùng defaults admin/Program Files/HKLM của template.
- Upgrade từ NSIS cũ:
  - phải có migration plan rõ;
  - không để hai app entries;
  - không xóa Downloads/DB/config;
  - nếu chạy old uninstaller, phải chứng minh data retention;
  - cần test clean user/no admin.
- Data retention:
  - user data không nằm trong thư mục cài đặt có thể bị uninstall xóa;
  - uninstall chỉ xóa app-owned files, không động credential/browser profile/downloads trừ khi user chọn.

## 9.2 Version/artifact/changelog

| Hạng mục | Yêu cầu | Gap hiện tại theo packet |
|---|---|---|
| Version source | Một nguồn Cargo workspace; crate `version.workspace = true` | Cần rà các bản lặp |
| VERSIONINFO | Derive từ Cargo version, prerelease numeric safe | Cần build.rs/packaging validate |
| Tag consistency | CI refuses tag lệch version | Chưa có trong baseline |
| Changelogs | `CHANGELOG.md` + `CHANGELOG.vi.md`, EN rồi VI trong release body | Chưa có theo skill |
| Artifacts | bare `udm.exe`, installer, portable ZIP, `SHA256SUMS.txt`, LICENSE, THIRD-PARTY-NOTICES, font/cino/Slint notices | Cần đóng gói đầy đủ |
| Signing | Sign first, hash last; current NotSigned là blocker cho auto-install production | Chưa có |
| SHA256SUMS | UTF-8/LF, format hash + two-space + name, hash cuối cùng | Cần quy trình CI |
| Publish | Dry-run, owner authorization, không auto `publish=true` bypass | Chưa publish |

## 9.3 License/notices

- Slint 1.18.1 manifest ghi SPDX: `GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-3.0`.
- UDM workspace ghi `MIT OR Apache-2.0`.
- cino-ui snapshot ghi MIT; Be Vietnam Pro ghi OFL.
- Packaging phải giữ notice/licence tương ứng. Đây là yêu cầu phân phối, không phải kết luận pháp lý cuối cùng; Codex/chủ dự án cần rà license được chọn.

## 9.4 Skill gap table

| Area | Current | Target | Blocker |
|---|---|---|---|
| Installer | NSIS per-user unsigned baseline | Inno lowest/HKCU, stable AppId, migration tested | Có |
| Version | Cargo workspace 0.1.0, copies có thể lặp | One source, VERSIONINFO, CI tag check | Có |
| Changelog | Chưa có EN/VI theo skill | CHANGELOG.md + CHANGELOG.vi.md | Có |
| Artifacts | GUI/CLI/installer/portable QA baseline | bare exe, installer, ZIP, SHA256SUMS, notices | Có |
| Signing | NotSigned | Authenticode/publisher pin hoặc signed manifest | Blocker updater auto-install |
| Updater | Chưa có | check/download/consent/stage/readiness/rollback | Blocker production |
| Component contract | CLI đã ship baseline | GUI/CLI/native host/schema compatibility rõ | Cần chốt |
| Publish | Private repo, chưa tag | dry-run, owner approval, protected release | Cần quy trình |
| Toolchain | Slint 1.18.1 cần Rust 1.92 | CI/dev toolchain >=1.92 | Cần xác minh máy build |

---

# 10. So tính năng và tối đa 3 khuyến nghị bổ sung

Dựa trên packet so IDM/FDM/Neat; không benchmark độc lập, không kết luận privacy/an toàn của app khác.

| Tính năng tham chiếu | Giá trị cho UDM | Đánh đổi | Ưu tiên |
|---|---|---|---:|
| Bandwidth limit toàn cục + quick toggle | Giúp tải nền không nghẽn mạng; phù hợp companion | Cần token bucket, đo CPU/jitter; không throttle bằng UI sleep | Cao |
| Expired-link recovery / refresh link | Giảm fail do signed URL/token hết hạn; dùng Range/validator hiện có | Phải phân biệt 200/206, object identity; không ghép hai representation khác nhau | Cao |
| Queue scheduler start/pause | Hữu ích cho tải ngoài giờ; không cần service nếu app đang mở | Phụ thuộc app chạy, timezone/DST; không wake máy | Trung bình |

Không đưa vào scope: torrent/magnet, cloud sync, remote control, DRM capture, clipboard monitoring nền, auto power-off, chạy command.

RFC 9110 §6.4 được packet cung cấp hỗ trợ phân biệt content semantics: 200 OK là representation hiện tại của target resource, 206 Partial Content là một/phần nhiều parts của representation. Expired-link recovery phải dùng quy tắc này để từ chối ghép byte không tương thích.

---

# 11. Danh sách nguồn/excerpt còn thiếu để chốt đặc tả

Không cần toàn bộ repo; chỉ cần:

1. Chrome MV3 current docs:
   - `downloads.onCreated`, `downloads.cancel`, pause/resume nếu có;
   - permission mapping cho `downloads`;
   - native messaging Windows registry path và message size limits.
2. Firefox current docs:
   - `downloads.onCreated`, cancel/pause/resume;
   - native messaging HKCU path, `allowed_extensions`, message limits.
3. Edge/Chromium variant nếu UDM hỗ trợ Edge:
   - native messaging registration path riêng.
4. UDM current code excerpt:
   - `Engine::add`, `AddRequest`, task state enum, store schema cho category/staging/explicit dest;
   - GUI settings adapter để phân biệt default vs explicit destination.
5. Installer current:
   - NSIS script cũ, data paths, uninstall behavior;
   - Inno candidate script sau khi Codex soạn, để review migration.
6. Updater policy:
   - publisher cert/public key dự kiến pin;
   - signed manifest format nếu không dùng Authenticode;
   - component list: GUI, CLI, native host, schema versions.

---

# 12. Tối đa 3 quyết định cần owner/Codex chốt

1. **Auto capture risk tolerance**  
   Chỉ ship auto capture khi pause/resume/cancel được xác minh trên Chrome/Firefox version mục tiêu; hay chấp nhận best-effort cancel-after-ACK với rủi ro browser đã ghi một phần byte?

2. **Updater root of trust**  
   Chọn Authenticode + publisher pin + TSA/revocation policy, hay signed manifest với public key nhúng? Nếu chưa có cả hai, updater chỉ check-only/manual, không auto-install.

3. **Installer/component migration contract**  
   Chốt đường upgrade NSIS → Inno giữ nguyên data, và danh sách coupled artifacts cần update cùng nhau: GUI exe, CLI exe, native host, DB/schema version.