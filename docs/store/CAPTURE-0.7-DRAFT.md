# 0.7.0 capture privacy delta - UNPUBLISHED

Separate draft, not the effective 0.6.2 policy. Owner ruling 2026-12-10: context default-on, wire v2 offer-verdict-release. Implementation and retention are UNVERIFIED here.

## English replacement draft

With download capture enabled, UDM can receive context needed for that download, including cookies, Authorization and other request headers, referring-page URL and download metadata. Context transfer defaults on with capture, subject to implemented controls and required consent. It goes through the local native host to UDM and may be used in requests to the selected destination. Cookies and Authorization may grant access to private files or accounts. No analytics or advertising use is intended. Before publication, specify the actual off switch, origin/redirect restrictions, redaction, storage lifetime, deletion and recovery behavior from verified implementation.

## Bản tiếng Việt dự thảo

Khi bật tiếp nhận tải xuống, UDM có thể nhận ngữ cảnh cần cho lượt tải, gồm cookie, tiêu đề Authorization và các tiêu đề yêu cầu khác, URL trang giới thiệu và thông tin lượt tải. Việc chuyển ngữ cảnh mặc định được bật cùng chức năng tiếp nhận, tùy theo điều khiển đã triển khai và yêu cầu đồng ý. Dữ liệu đi qua chương trình native trên cùng máy đến UDM và có thể được dùng trong yêu cầu đến máy chủ đích. Cookie và Authorization có thể cho phép truy cập tệp riêng tư hoặc tài khoản. Không dự kiến dùng cho phân tích hoặc quảng cáo. Trước khi công bố, phải bổ sung cách tắt, giới hạn nguồn/chuyển hướng, che thông tin nhạy cảm, thời gian lưu, cách xóa và phục hồi từ bản triển khai đã kiểm tra.

## Before capture submission

- Re-audit browser/host permissions and wire fields, including credentials and any request-body handling.
- Update public EN/VI policies, listings and store disclosures before submission. Add Authentication information, Website content and applicable browsing/activity categories. Edge's future-use answer must already acknowledge the plan.
- Firefox: classify cookies/headers/authentication under current taxonomy; implement required consent/refusal behavior. Default-on intent does not waive store consent requirements.
- Obtain independent QA for dangerous protocol/engine changes, credential scoping and redirects. Do not claim memory-only retention, encryption at rest or automatic deletion without evidence.
- Bind final artifact hashes to policy revision; never reuse the 0.6.2 no-cookie statement for capture.
