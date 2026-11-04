# Phân công tiếp theo — UDM Windows 11

Người dùng cho phép push các commit hiện tại và đề nghị thử giao phần triển khai
của Codex cho Garen. Đây là phiếu để người dùng chuyển cho từng agent; chưa có
tin nhắn tự động nào được gửi cho agent bên ngoài.

Baseline:74b4ebd, gồm cino-ui/theme/accent/EN-VI đã được Darius chấp nhận vòng5.
Codex đã push13 commit từ2b4f9f0 đến74b4ebd lên origin/main ngày2026-11-04.
Không có tag/release hay ZIP được publish. Theo yêu cầu mới, phiếu và nhật ký được đưa lên repo private; phải gỡ trước khi public theo PRIVATE_DOCS_REMOVE_BEFORE_PUBLIC.md.

## Quy tắc chung

- Đọc note_for_agents.md trước; kiểm tra git status và commit hiện tại.
- Một agent ghi source tại một thời điểm. Garen là người được giao quyền tiếp
  theo; phải claim trong note trước khi sửa. Darius/Qwen không sửa đồng thời.
- Các commit tiếp theo chỉ local. Lần cho phép push này áp dụng cho baseline đã
  nêu, không tự mở rộng thành quyền publish release hay push mọi thay đổi sau.
- Garen code → Darius review độc lập → Codex kiểm tra tích hợp/điều phối.
  Nếu đổi người code, ghi rõ người sở hữu source và người review trong Markdown.
- Dùng cino-ui đã tích hợp. Không tự sửa thư viện gốc hoặc đổi Slint/runtime,
  framework hay quy tắc no-telemetry/no-admin/no-registry/services.

## Garen — triển khai thử selection và Task Detail

Đọc phiếu riêng garen-selection-detail-task-2026-11-04.md. Chia hai commit:
selection/bulk trước, detail sau. Tận dụng snapshot hiện có, không thiết kế lại
engine, scheduler, transport hoặc schema để thêm priority/referer/biểu đồ.
Nếu vướng giới hạn API cần thay engine, ghi proposal trước và tiếp tục phần GUI
độc lập có thể hoàn tất. Không giả lập chức năng bằng dữ liệu mẫu trong sản phẩm.

## Darius — QA native và review Garen

1. Kết quả vòng5 được ghi nhận cho tests/checks/hash và kiểm tra code/CLI đã nêu.
   Hoàn tất QA GUI release74b4ebd còn dang dở khi người dùng dừng Computer Use:
   Dark/Light × EN/VI, các accent, TextField, menus, resize/maximize, restart và
   rapid preference change → Save. Dùng DB thử riêng, không tác động download thật.
2. Kiểm tra lại provenance: manifest khớp nguồn gốc không có nghĩa mọi file vendor
   vẫn byte-identical. appearance.slint và widgets.slint có các delta được ghi
   trong UDM-INTEGRATION.md; không ghi chúng là bản sao nguyên vẹn100%.
3.8MiB stack/manifest là marker đã kiểm tra, không chứng minh loại bỏ mọi stack
   overflow hay mọi renderer panic. Tách code inspection, log của tác giả và ca
   native reviewer thực sự chạy. Đính kèm kết quả/screenshot nếu có.
4. Sau khi Garen hoàn tất, review theo phiếu riêng: ID chính xác, selection khi
   filter/reorder/remove, eligibility của bulk, safety của remove, checksum UI,
   focus/keyboard, layout và chi phí refresh. Không vừa review vừa sửa checkout
   của Garen; claim ownership riêng nếu chuyển sang sửa.
5. Lưu report mới ngoài repo, liệt kê PASS/FAIL/NOT RUN và finding có cách tái hiện.
   Không nghiệm thu toàn bộ Windows stable chỉ từ tests compile/hash.

## Qwen — nghiên cứu và phản biện

Dùng phiếu qwen-popup-tray-extension-research-2026-11-04.md. Chỉ nghiên cứu, không
code/patch. Ưu tiên popup nhận link và tray cho stable; extension là quyết định
phạm vi cần phân tích, chưa được tự mặc định triển khai trước stable.
Đặc biệt đối chiếu cino-ui, Slint1.6/1.18, Native Messaging/no-registry, quyền
extension, bảo vệ cookie/token, IPC và độ nhẹ. Nguồn chính thức, ngày kiểm tra,
phân biệt điều đã xác minh với giả thuyết, tối đa5 quyết định cần người dùng chốt.

## Codex — trách nhiệm giữ lại

Chịu trách nhiệm chính về kiến trúc, tính toàn vẹn dữ liệu, xử lý mâu thuẫn yêu
cầu, đánh giá kết quả nghiên cứu, kiểm tra tích hợp và quyết định phạm vi sửa.
Không làm source song song với Garen. Sau review của Darius, đối chiếu commit
và bằng chứng rồi chuẩn bị candidate; chỉ push/publish tiếp khi được yêu cầu.

## Đầu ra chung

Mỗi agent báo: commit/baseline, file đã đổi, bằng chứng tự chạy, việc chưa test,
finding/open questions và trạng thái ownership. Không đưa note_for_agents.md,
dev-log.md, báo cáo riêng hoặc dữ liệu thử vào Git. Không gửi báo cáo với các tuyên
bố tuyệt đối như “không thể crash” khi chỉ có compile hoặc một lần chạy thành công.

## Access clarification — 2026-11-04
Garen reports GitHub-only access with no local checkout or Windows runtime. Garen remains the designated implementation writer; local git checks, tests, Slint regeneration, native builds, screenshots and package QA must be performed and recorded by a capable local agent. Darius owns independent QA/review. Garen must mark unavailable checks NOT RUN. Private review reports are tracked temporarily under review-artifacts/ and listed in the cleanup manifest.
