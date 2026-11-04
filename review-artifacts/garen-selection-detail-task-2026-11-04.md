# Garen — selection/bulk và Task Detail, lượt triển khai thử

Bạn là tác giả code lượt này; Antigravity review độc lập, Codex chịu trách nhiệm
kiến trúc/tích hợp. User chuyển phiếu thủ công. Làm local từ74b4ebd, Windows11.
Đọc note_for_agents.md trước và claim quyền source; không sửa khi tree thuộc người
khác. Không tự push. Không thay thư viện gốc D:\projects\slint-ui.

## Commit1: selection và bulk

- Checkbox từng hàng và header; selected IDs thuộc GUI session, không ghi vào
  engine/redb. Hàng có trạng thái selected/hover/focus rõ ở dark/light và EN/VI.
- Dùng ID chính xác. TaskRow.id hiện làfloat: không lấy float/index làm khóa
  selection mới. Có thể bổ sung task-key dạng chuỗi từu64 và parse có kiểm soát
  trong callback; bulk/detail dùngu64 thực từ khóa đó. Không âm thầm refactor toàn
  bộ callback engine nếu vượt scope; ghi rõ phần tương thích còn lại để review.
- Ctrl+click toggle, Shift+click theo thứ tự đang hiển thị, Ctrl+A chọn tất cả
  kết quả filter, Esc bỏ chọn. Không chiếm Ctrl+A của ô URL/TextField đang nhập.
- Giữ selection theo ID khi refresh/reorder. Khi filter đổi, bỏ các ID không còn
  hiển thị để bulk không âm thầm tác động hàng bị ẩn; khi remove, dọn ID đã mất.
  Tách focused detail task khỏi tập selection và làm rõ số task đang chọn.
- Bulk Pause/Resume chỉ gọi cho task đủ điều kiện; phản hồi số được xử lý/bỏ qua.
  Không coi Retry/Resume là giống nhau nếu làm reset retry budget.
- Bulk Remove có xác nhận và số lượng rõ ràng. Không thêm Bulk Delete File trong
  lượt này. Kiểm tra delete_part_on_remove: remove(id,false) có thể vẫn dọn .part
  theo settings, nên không hứa “chỉ xóa khỏi danh sách, giữ mọi dữ liệu” nếu sai.
  Tái dùng API safety/ownership hiện tại, không trực tiếp unlink file từ GUI.

## Commit2: bottom Task Detail

- Panel đóng/mở được theo task focus, không tự đổi focus khi model refresh.
  Dùng cino-ui token/components, EN/VI, dark/light và accent hiện có.
- Ưu tiên metadata TaskSnapshot/TaskRecord đã có: tên, trạng thái, tiến độ, kích
  thước, tốc độ/ETA, URL, destination/final path, thời gian, lỗi, checksum và số
  segment. Không thêm priority/referer nếu engine chưa hỗ trợ và không có dữ liệu.
- Không giả lập segment speed/history. Nếu Progress tab cần dữ liệu mới, trước
  mắt hiển thị progress/count thực có sẵn và ghi proposal riêng cho snapshot API.
- Completed không đồng nghĩa checksum Verified. Chỉ báo xác minh khi engine đã
  hoàn tất đối chiếu expected hash; nếu không có expected hash thì nói rõ. Không
  suy ra xác minh từ việc so sánh hai prefix checksum hiển thị rút gọn.
- Chuỗi dài có wrap/elide/copy phù hợp; đừng gắn nhãn “checksum đầy đủ” cho digest
  preview. Tệp đã bị xóa phải có phản hồi rõ khi Open/Open Folder.
- Khi panel đóng hoặc task đổi, không giữ subscription/history không giới hạn.
  Tận dụng nhịp refresh hiện có; không clone toàn bộ segment của mọi task mỗi tick.
- Đóng panel phải trả lại diện tích cho bảng. Giữ footer/toast và native window
  bounds; không tái tạo lỗi renderer/window shrink ở lượt trước. Không đổi cino
  chrome/no-frame hoặc bật Windows/registry helpers.

## Kiểm chứng và bàn giao

- Ca meaningful cho ID lớn hơn2^24, filter/reorder, remove task đang được chọn,
  mixed completed/paused/failed, focus input so với list, selected0/1/n task.
- Test bulk trên fixture riêng; không xóa file/download của người dùng. Không
  dùng task giả hoặc biểu đồ giả trong code sản phẩm để làm screenshot.
- cargo test -p udm-core (baseline74) và GUI tests (baseline2); thêm test chỉ khi
  bảo vệ logic selection/identity quan trọng, tránh test sao chép implementation.
- Mọi.slint đổi phải regenerate bằng packaging/regenerate-slint.ps1 với strict
  UTF-8/asset includes portable. Kiểm tra cả slint-compile và no-default-features.
- Native Windows release build và GUI screenshot thực sự xem; kiểm tra minimum
  size, maximize/restore, EN/VI, dark/light, header drag/fit và scroll sau thêm cột.
  Ghi rõ DPI/large-list/performance nào chưa test; không bịa PASS.
- Commit nhỏ có scope, working tree sạch hoặc nêu rõ lý do dirty. Candidate mới
  bằng package-review.ps1, tên theo commit, hash/BUILD.txt/licenses đúng; không
  ghi đè ZIP cũ. Không tag, publish release hay push.
- Append dev-log.md và note_for_agents.md; viết report garen-selection-detail-
  handoff-YYYY-MM-DD.md có commit, thay đổi, validation/limits và checklist review.
  Release ownership cho Antigravity sau khi xong. Codex sẽ kiểm tra tích hợp.
