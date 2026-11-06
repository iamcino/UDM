# Hợp đồng kiến trúc G2 — phân loại thư mục tải

Zed, 2026-11-07. Trả lời yêu cầu Garen tại main 72a1454. PR #7 đã đóng G1. Giữ hành vi trong [brief G2](garen-category-subfolders-task-2026-11-05.md). Đây là hợp đồng để Garen claim và triển khai G2, với Darius review độc lập. Zed review phần route, đường dẫn và quyền sở hữu partial.

## 1. Engine sở hữu quyết định

Giữ `AddRequest.dest_dir: Option<PathBuf>` và `filename: Option<String>`. Adapter chuyển ý định và có thể hiển thị dự kiến bằng logic thuần dùng chung của core. Engine sở hữu quyết định cuối. Không thêm category override hoặc nhận đường dẫn đã tự tính category từ adapter trong G2.

`Engine::add` xác thực URL, chụp cấu hình có hiệu lực lúc enqueue và lưu task. Với auto đủ điều kiện, lưu trạng thái route pending cùng snapshot gồm root tuyệt đối và bộ mapping đã validate. Với auto tắt hoặc đích explicit, giữ đường đi hiện tại. Không chờ mạng trong `Engine::add`, kể cả khi thêm task ở chế độ paused.

Trong `task::execute`, chốt route sau probe thành công và trước `build_plan` lấy đường dẫn hoặc mở/preallocate partial. Tính và validate thư mục, xử lý collision ban đầu theo policy hiện có, rồi persist đồng bộ tên, đích và route đã khóa trong cùng một lần ghi record. Chỉ tiếp tục mở partial sau khi persist thành công. Nếu persist thất bại, task không được tiếp tục với route chỉ tồn tại trong RAM. Một task pending chưa có quyền sở hữu partial và không được dùng đường dẫn dự kiến để reset, xóa hoặc khôi phục partial.

## 2. Phân biệt đích explicit với default

| Nguồn | Giá trị truyền |
|---|---|
| GUI mặc định được hiển thị hoặc tự điền | `None` |
| GUI người dùng sửa hoặc Browse chọn thư mục | `Some(path)`, kể cả khi trùng đường dẫn mặc định |
| GUI người dùng xóa giá trị hoặc đặt lại mặc định | `None` |
| CLI | `Some(path)` chỉ khi có cờ chọn thư mục đích |
| Browser về sau | `None` theo mặc định. Chỉ desktop flow được phép xác nhận đích explicit |

GUI giữ ý định riêng với chuỗi hiển thị. Không suy ý định bằng cách so chuỗi với Settings. Preserve nhánh chọn đích explicit hiện có, kể cả đích người dùng tin cậy nằm ngoài root auto.

## 3. Tên file và thời điểm khóa

Thứ tự là tên explicit của người dùng, tên hợp lệ từ Content-Disposition của probe, basename của URL sau redirect, rồi tên dự phòng `download-<id>`. Dùng parser và sanitizer hiện có, bỏ qua hint rỗng hoặc không dùng được. URL ban đầu chỉ phục vụ dự kiến trước probe. Một hint do website hay extension cung cấp không được nâng thành tên explicit của người dùng.

Phân loại trên tên đã sanitize trước khi thêm suffix tránh trùng. Preview trước probe phải ghi rõ là dự kiến và không tạo thư mục. Từ lúc route được lưu, probe tiếp theo, pause/resume, mất partial, đổi rule hoặc protocol fallback không được tính lại category hay đổi thư mục. Collision khi hoàn tất tiếp tục theo policy engine trong chính thư mục đã khóa. Nếu cần đổi tên lúc hoàn tất, giữ quyền sở hữu partial đến khi rename và persist hoàn thành. Thao tác Move thủ công nằm ngoài G2.

## 4. Store và tương thích

Giữ `TaskRecord.dest_dir` và `filename` làm nguồn chuẩn cho file và partial. Thêm metadata route có serde default để phân biệt rõ legacy/bypass, pending và locked. Pending lưu snapshot tối thiểu của root và mapping. Locked giữ category ID ổn định và root cần cho kiểm tra containment. Có thể bỏ snapshot mapping sau lock. Không cần phiên bản rule riêng cho G2 vì snapshot đã đóng băng chính sách pending. Nếu cần version cho định dạng, dùng version của cấu trúc, không dùng để tính lại route.

Config cũ mặc định auto tắt. Record cũ thiếu metadata được đọc như legacy, kể cả chưa resolve tên hoặc đã có partial. Không backfill bằng cách áp quy tắc hiện tại. Kiểm tra load từ JSON cũ và resume task thật sau restart. Với task pending chưa probe, thay Settings sau enqueue cũng không đổi snapshot. Tránh dùng một chuỗi category rỗng để phân biệt pending với legacy.

## 5. Quy tắc phân loại

Match suffix có dấu chấm trên basename đã sanitize, không phân biệt hoa thường. Suffix dài nhất thắng, ví dụ `.tar.gz` trước `.gz`. Reject rule trùng sau normalize. Dotfile chỉ có dấu chấm đầu hoặc tên thiếu đuôi hợp lệ vào Other. Không đưa query, fragment, MIME hay chuỗi đường dẫn vào classifier. Category ID và tên thư mục vật lý giữ ổn định khi đổi EN/VI.

## 6. Đường dẫn và lỗi

G2 cho mapping chọn đúng **một tên thư mục con trực tiếp**. Validate khi lưu cấu hình và khi sử dụng. Reject rỗng, dấu phân cách, `.`, `..`, absolute, drive-relative, UNC/device namespace, colon/ADS, ký tự điều khiển, tên thiết bị Windows kể cả có đuôi, và dấu chấm/khoảng trắng cuối. Reject mapping lỗi thay vì sanitize thành một đích khác. Dữ liệu mạng không được cung cấp root hay tên folder mapping.

Chỉ áp auto trên root thư mục cục bộ đã thiết lập. Resolve root thật, xác minh đích theo từng thành phần đường dẫn và từ chối symlink/junction/reparse point trong phần đường dẫn auto hoặc tại file partial/final. Kiểm tra trước khi tạo thư mục và xác nhận lại thư mục thật sau tạo, trước lần mở/ghi và trước rename. Dùng đường dẫn đã xác minh cho thao tác file. Kiểm tra theo thành phần, không so prefix chuỗi. Khi cấp quyền ghi một file đã có hoặc mở lại partial, phải giữ kiểm tra ownership hiện có. Không mở/truncate một link để rồi mới kiểm tra đích. Nếu chỉ dùng kiểm tra theo tên đường dẫn, ghi rõ giới hạn trước một tiến trình cục bộ đồng thời đổi junction. Không tuyên bố đã chống race đó nếu chưa có mở an toàn theo handle.

Nếu root auto không dùng được, phát hiện reparse, không tạo được folder hoặc không persist được route, hiển thị lỗi rõ trong task. Không âm thầm tải vào root hay Other. Other chỉ dành cho phân loại tên không khớp rule. Giữ partial cũ và không mở đích mới khi xác minh thất bại. Khi auto tắt, tiếp tục hỗ trợ các đích thủ công theo hành vi hiện có.

## Nghiệm thu

Chạy các ca trong brief, thêm ca enqueue paused rồi đổi root/rule và restart trước probe, đích explicit trùng default, fail persist trước claim và junction trỏ ra ngoài root. Fixture loopback phải chứng minh Content-Disposition thắng URL, đường dẫn thực tế và SHA-256 đúng. Kiểm tra partial không đổi đường dẫn khi retry/restart và task legacy không bị di chuyển. Garen ghi claim, base SHA và phạm vi trước khi sửa. Darius kiểm chứng Windows và Zed review thứ tự persist/claim cùng các nhánh lỗi.
