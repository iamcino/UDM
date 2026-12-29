# Nhật ký thay đổi

Các thay đổi đáng chú ý của UDM. Tiếng Anh: [CHANGELOG.md](CHANGELOG.md).

## 0.17.0

### Thay đổi

- Theme mới **Classic**, có bản sáng và bản tối: loại tệp bên trái, danh sách ở giữa, tệp đang chọn bên phải. Chọn trong Cài đặt, mục Giao diện.
- Khi tải lỗi, UDM nói rõ lý do bằng lời dễ hiểu và cách xử lý.

### Sửa lỗi

- Tải tiếp được với nhiều máy chủ hơn. Trước đây, với một số máy chủ, tạm dừng rồi tải tiếp thì phải tải lại từ đầu.
- Máy chủ chỉ cho một kết nối không còn làm lượt tải báo lỗi.
- Lượt tải dừng vì đầy ổ đĩa sẽ tự tải tiếp khi có đủ chỗ trống.
- Mất kết nối giữa chừng không còn làm hỏng lượt tải, UDM đợi có mạng rồi tải tiếp.

## 0.16.1

### Sửa lỗi

- Tải lại được file từ những máy chủ chỉ gửi cả file một lần, như bộ cài Cloudflare WARP. Trước đây lượt tải báo lỗi "server ignored the Range request".
- Khi kết nối tới máy chủ loại này bị đứt, UDM tự tải lại từ đầu thay vì bỏ cuộc.

## 0.16.0

### Thay đổi

- Khi có bản mới, cửa sổ chính hiện nút **Cập nhật**.
- Tải xong, bên cạnh nút **Mở tệp** có thêm nút **Mở thư mục**, và phần chi tiết cho biết dung lượng cùng thời gian tải.
- Icon ở khay hệ thống theo theme bạn chọn. Icon của chương trình nay là chú thỏ Than.
- Theme Tết bản tối bớt bụi vàng sau chữ.

### Sửa lỗi

- Sau một lần ổ đĩa đầy, UDM lưu tiếp ngay khi có chỗ trống, không cần mở lại. Thông báo cũng nói rõ là ổ đĩa đã đầy.
- Khi trang web đòi đăng nhập lại giữa chừng, UDM giữ phần đã tải. Trước đây trang đăng nhập có thể bị lưu thành file tải xong.
- Khi địa chỉ của file tải từ trình duyệt hết hạn, UDM lấy địa chỉ mới từ đường dẫn bạn đã bấm rồi tải tiếp.

## 0.15.1

### Thay đổi

- Mục **Tiết kiệm bộ nhớ** trong Cài đặt cho UDM vẽ không cần card đồ họa, tốn ít bộ nhớ hơn và kém mượt hơn một chút. Mục này tắt sẵn và chỉ hiện trên máy có card đồ họa.
- Khi cập nhật lỗi, UDM nói rõ lý do và có nút mở trang tải.

### Sửa lỗi

- UDM chỉ báo bản mới khi đã tải được bản đó.
- Cập nhật không còn dừng giữa chừng vì trình duyệt đang dùng một file của UDM.
- Nếu một trang tải gặp sự cố hoặc gửi file hỏng, UDM lấy bản cập nhật từ trang còn lại.
- Nếu phần mềm diệt virus lấy mất bản mới, UDM trở lại bản bạn đang dùng.

## 0.15.0

### Thay đổi

- Khi mất mạng, UDM giữ các lượt tải chờ tối đa 12 giờ và tự tải tiếp khi có mạng lại.
- Nếu sự cố, tắt máy hoặc mất điện làm dở lượt tải, lần mở sau UDM sẽ hỏi bạn có muốn tải tiếp không.
- Cài đặt, cập nhật và gỡ có cửa sổ mới chỉ với một nút bấm. Chú thỏ thành hình dần trên bàn trong lúc chép file.
- UDM vẽ giao diện bằng Direct3D 12, máy nào card đồ họa không chạy được thì vẽ bằng bộ xử lý.
- Thêm theme Tết bằng sơn mài đỏ: mỗi file tải xong là một chiếc bánh chưng, cành mai nở dần theo tiến độ tải.
- Theme Kính bẻ cong ánh sáng như thấu kính thật, còn Than dịu hơn: than ấm đều dưới con trỏ.

### Sửa lỗi

- Cửa sổ không còn trống trơn trên máy dùng đồ họa Radeon 780M.
- Cập nhật ngay trong UDM nay chạy được cả khi UDM được cài cho mọi người dùng máy. Windows sẽ hỏi quyền quản trị trước.

## 0.14.0

### Thay đổi

- Cửa sổ chính hoàn toàn mới. Tốc độ của một phút gần nhất là một phong cảnh, mỗi file đang tải là một dải, và ba trang ở phía trên thay cho thanh bên.
- Sáu theme, đều có sáng và tối: Than, Sứ, Kính, Giấy, Mực và Noel. Icon, nút bấm, âm thanh và chú thỏ đều làm từ chất liệu của theme. Liquid Glass và tùy chọn Frosted không còn nữa.
- Theme Noel có cây thông, người tuyết và dây đèn. Mỗi file tải xong là một hộp quà dưới gốc cây, còn dây đèn sáng dần theo tiến độ tải.
- Chi tiết tải xuống cho thấy các phần của file đang được tải.
- Windows không tự ngủ khi đang tải. UDM có thể cho máy ngủ hoặc tắt máy khi tải xong hết.
- Nút trên thanh tác vụ hiện tiến độ chung, và thông báo mở được file vừa tải xong hoặc thư mục chứa nó.
- Thêm giới hạn tốc độ thứ hai cho khung giờ bạn chọn, proxy HTTP hoặc SOCKS5 riêng, và thư mục, số kết nối, đăng nhập cho từng trang web.
- UDM giải nén được file ZIP, 7z, RAR và TAR đã tải xong vào một thư mục bên cạnh. Tính năng này tắt sẵn, bạn bật trong Cài đặt.
- Mục **Mức ghi nhật ký** trong Cài đặt nay có tác dụng, và nhật ký ghi lý do mỗi lần UDM đóng.
- Tải xuống dùng cả IPv4 và IPv6 khi cả hai đều tới được máy chủ, để một họ địa chỉ chậm không kéo chậm cả file. Địa chỉ đi qua proxy vẫn đi qua proxy.
- Với tiện ích trình duyệt 0.12.0, bạn chọn được nhiều liên kết trên một trang và gửi sang UDM cùng lúc.

## 0.13.0

### Thay đổi

- Icon trong menu và nút bấm mượt hơn, logo thỏ và icon cửa sổ luôn nét ở mọi tỉ lệ hiển thị của Windows.
- Luồng MPEG-TS có video HEVC hoặc âm thanh MP3, AC-3 hay E-AC-3 nay lưu được thành MP4.

### Sửa lỗi

- UDM hiện lại đáng tin cậy sau khi cập nhật hoặc khi bạn mở lại lúc ứng dụng đang ẩn dưới khay hệ thống.

## 0.12.1

### Thay đổi

- UDM dùng Cino UI 0.15.4: nút phụ có viền mảnh nên dễ thấy hơn.
- Bộ cài nhẹ hơn khoảng 10%.
- Hướng dẫn sử dụng được viết lại thành các trang ngắn, mỗi trang một việc, bằng tiếng Việt và tiếng Anh.

### Sửa lỗi

- Trang Hàng đợi không còn hiện thanh cuộn ngang ở kích thước cửa sổ mặc định.

## 0.12.0

### Thay đổi

- UDM tải media dạng luồng (HLS và DASH) thành một tệp MP4, cho chọn chất lượng, chỉ âm thanh hoặc phụ đề.
- Tiện ích trình duyệt tìm media trên trang và hiện nút tải ngay trên video, không làm gián đoạn việc xem. Nội dung phát trực tiếp và media được bảo vệ thì không tải, và UDM nói rõ lý do.
- Hàng đợi gom tệp lại để tải sau, hoặc chạy và dừng theo ngày giờ bạn đặt khi UDM đang mở.
- Lượt tải có đường dẫn hết hạn sẽ tải tiếp bằng đường dẫn mới, và mục Thay đường dẫn cho bạn tự dán đường dẫn mới.
- Ngôn ngữ và màu nhấn có thêm lựa chọn Tự động.
- Cửa sổ Chi tiết lượt tải gọn hơn, khi có lỗi thì hiện rõ lý do.
- HTTP/3 chạy được qua IPv6, và tự tắt với địa chỉ đi qua proxy hệ thống.
- Tệp tải xong mang dấu "từ Internet" của Windows, để Windows kiểm tra khi bạn mở tệp.
- Trang Giới thiệu được sắp xếp lại, danh sách chọn, ô số và nút bấm đồng bộ một kiểu theo Cino UI 0.15.3.

### Sửa lỗi

- Lượt tải qua HTTP/3 không còn đứng lâu rồi mới tải xong.
- Cửa sổ Chi tiết lượt tải không còn cắt mất nút, và hiện giờ theo múi giờ của bạn.
- Sau khi cập nhật trong ứng dụng, danh sách ứng dụng của Windows hiện đúng phiên bản mới.
- Chữ vẫn dễ đọc trên kính mỏng ở chế độ sáng khi hình nền tối.
- Kết nối trình duyệt Chromium không còn đòi nhập ID tiện ích khi bạn dùng bản trên cửa hàng.
- Dung lượng và tốc độ dùng dấu phẩy thập phân ở mọi nơi khi UDM hiển thị tiếng Việt.

## 0.11.0

### Thay đổi

- Giao diện chuyển sang cino-ui 0.11.2.
- UDM theo chủ đề tương phản và cỡ chữ của Windows, trong ứng dụng và trong tiện ích trình duyệt.
- Logo UDM nằm trên ô nền theo theme: graphite ở chế độ tối, sáng ở chế độ sáng, kính ở Liquid Glass. Thỏ giữ nguyên màu.
- Icon khay theo màu thanh tác vụ, viền sáng theo màu nhấn khi đang tải, và có bản mới thì hiện chấm xanh dương kiểu Windows 11.
- Icon ứng dụng mới: thỏ trên ô graphite, cho ứng dụng, setup, thông báo và tiện ích trình duyệt.
- Màu nhấn của tiện ích trình duyệt khớp với ứng dụng ở cả chế độ sáng và tối.

## 0.10.0

### Thay đổi

- Giao diện chuyển sang cino-ui 0.11.0.
- Setup dùng lại thư mục UDM đã cài và đề nghị cập nhật tại chỗ thay vì cài thêm một bản thứ hai.

### Sửa lỗi

- Logo của setup luôn nét ở mọi tỉ lệ hiển thị Windows từ 125% đến 300%.
- Thư mục chỉ định bằng /D luôn thắng thư mục đã cài và thư mục mặc định, nên cài đặt bằng script và bản portable nằm đúng nơi được chỉ định.
- Settings không còn nhảy khi đóng hướng dẫn.

## 0.9.1

### Thay đổi

- Giao diện chuyển sang cino-ui 0.10.0 với biểu tượng vector sắc nét, nền Liquid Glass frosted đúng và chữ rõ hơn.
- Tải xuống giữ tốc độ tốt hơn nhờ chia việc động trên HTTP/1.1, cửa sổ thích ứng trên HTTP/2 và tốc độ trung bình của phiên đang tải.

### Sửa lỗi

- HTTP/3 không còn bỏ phản hồi hợp lệ khi máy chủ ngừng đọc yêu cầu sớm.
- Menu bật lên, thẻ danh mục và mục Show details hiển thị và hoạt động đúng, cửa sổ chi tiết và khay hệ thống giữ bo góc đúng.

## 0.9.0

### Thay đổi

- Giao diện chuyển sang cino-ui 0.9.1 với trình kết xuất femtovg, biểu tượng Liquid Glass và bề mặt kéo caption gốc trên mọi cửa sổ.
- Tiện ích trình duyệt đi theo màu accent của ứng dụng qua bắt tay hello appearance.

### Sửa lỗi

- Bảng tải xuống giữ rãnh thanh cuộn, các cột thẳng hàng với tiêu đề.
- Các trường văn bản Add và quick-add hiển thị lại nhãn trợ năng.
- Không nạp thủ công tệp zip tiện ích Firefox dưới dạng tiện ích tạm; cài từ Firefox Add-ons.

## 0.8.0

### Thay đổi

- Cửa sổ chính được thiết kế lại: Library và Categories lên đầu thanh bên, thẻ điều khiển gọn trong hai hàng với một nút Add, các cột thu gọn dưới tên tệp khi cửa sổ hẹp, "Move to Recycle Bin" là mục xóa duy nhất còn "Remove from List" là một mục trình đơn riêng, toàn bộ trình đơn, thanh công cụ và vùng chọn dùng được bằng bàn phím.
- Các cửa sổ tray popup, batch, quick-add, browser download và Add dùng chung kiểu mới: tiêu đề có tổng số và tốc độ màu lime, thẻ tệp, chips danh mục, thẻ xem trước với liên kết đánh số, cuối cửa sổ chỉ còn các nút cần thiết.
- Settings chuyển vào thanh bên của cửa sổ chính, tiêu đề nhóm nằm trên các thẻ bo tròn, thêm ô chọn "Theme" liệt kê Cinder và Liquid Glass (Cinder là dòng đang dùng), hàng "Color mode" ("Follow Windows", "Light", "Dark"), công tắc "Frosted" và các màu accent; mọi nhãn mới đều có tiếng Việt.
- Cửa sổ bo góc mượt trên Windows 11, phông Inter, bề mặt sáng và tối mới.
- Popup, trang options và trang Sent của tiện ích được thiết kế lại theo đúng app, trang options lưu ngay mọi thay đổi mà không có nút Save.
- Các trang của tiện ích theo đúng giao diện của app ("Theme", "Color mode", "Frosted"), cuối trang popup và trang options đều có liên kết đến GitHub và GitLab.
- Settings có thêm "Show a Windows notification" (mặc định bật), giới hạn tốc độ tổng và "Try again after an error" cho lỗi mạng (thử tối đa 3 lần, mỗi lần cách nhau 30 giây; mọi thao tác lên lượt tải sẽ hủy lần thử lại).
- Kéo thả tệp từ Explorer vào cửa sổ chính sẽ mở quick-add để kiểm duyệt như nút Add, giữ nguyên đường dẫn kể cả dấu cách và dấu tiếng Việt; thả tệp .url sẽ mở đúng địa chỉ đích.
- Trình cài đặt theo ngôn ngữ hiển thị của Windows với tiếng Việt cạnh tiếng Anh, ảnh chào và kết thúc mang thương hiệu "UDM · Cino", trang cuối có tùy chọn "Open UDM".

### Sửa lỗi

- Thông báo tải xong ở lại trong Action Center dưới dạng toast của Windows cho đến khi bạn đóng; nhấn vào toast không làm gì, như trước.
- UDM không còn chớp khung đen khi khởi động ở chế độ sáng; mọi cửa sổ vẽ khung đầu tiên bằng màu của theme.
- Drop Target là hộp thoại cỡ cố định, nút "Review URLs" chỉ bật khi có liên kết hợp lệ; nội dung đã dán được giữ lại kèm lý do khi có lỗi.
- Hộp thoại chi tiết lượt tải có cỡ cố định, không còn nút phóng to; tên tệp dài được rút gọn và hiện đầy đủ trong chú thích.
- Hộp thoại tải từ trình duyệt có cỡ cố định, danh mục cân đối, nhãn đọc rõ ràng.
- Hàng logo trên thanh bên sáng lên khi rê chuột, khi nhấn và khi focus bàn phím như mọi hàng khác.
- Popup ở khay hệ thống vừa khít nội dung.
- Các lượt tải do tiện ích Firefox chuyển sang được nhận trở lại: tiện ích giữ kết nối loopback theo đúng chính sách nội dung của Gecko.
- Lượt tải từ form POST chuyển hướng sang máy chủ chỉ phục vụ GET không còn gửi lại POST ở địa chỉ cuối (lỗi HTTP 405); UDM gửi lại yêu cầu gốc và theo chuyển hướng như trình duyệt.
- Trình cài đặt đóng bản UDM vừa tự mở lại rồi thử tiếp, kiểm tra tệp mới đã thay thế tệp cũ trước khi kết thúc, và nêu đúng bước gặp lỗi khi sự cố lặng lẽ chặn cài đặt.
- Trình cài đặt đọc kịch bản dưới dạng UTF-8 trên mọi đường build, nên chữ tiếng Việt không bao giờ bị lỗi mã.

## 0.7.0

### Thay đổi

- Theo mặc định, UDM vẫn hỏi trước khi nhận lượt tải từ trình duyệt. Tắt tùy chọn "Ask before capturing downloads" trong phần cài đặt để bắt đầu tải theo các giá trị mặc định của hộp thoại.
- Các nút thao tác trong phần cài đặt có thêm biểu tượng và đường viền. Bạn có thể chọn biểu tượng tương ứng để mở trực tiếp Chrome Web Store, Microsoft Edge Add-ons, Firefox Add-ons, GitHub hoặc GitLab.
- Danh sách tải xuống hiển thị tổng dung lượng các tệp đã chọn và số tệp chưa rõ dung lượng.
- Bạn có thể chuyển các tệp đã tải xong vào Thùng rác của Windows ngay trong UDM.
- Thanh tiêu đề trải rộng hết cửa sổ, phía trên trình đơn và thanh bên. Phiên bản và thông tin bản quyền nằm bên phải ở cuối cửa sổ.
- Trình đọc màn hình có thể đọc tên các mục điều hướng, lệnh trong trình đơn, ô nhập liệu và danh sách thả xuống.
- Cửa sổ bật lên vừa với nội dung và xếp các nút phía dưới trên một hàng. Hộp thoại nhận lượt tải hiển thị nút trả lượt tải về trình duyệt cùng đồng hồ đếm ngược ở cuối hộp thoại.
- Thư viện lõi Usagi có thể phân tích manifest HLS và DASH để lập kế hoạch tải nội dung đa phương tiện không mã hóa.
- UDM chuyển sang [giấy phép PolyForm Noncommercial 1.0.0](LICENSE) dành cho mục đích phi thương mại.

### Sửa lỗi

- Trên Windows 64 bit, trình cài đặt và trình gỡ cài đặt nay đóng các tiến trình UDM đang chạy từ thư mục đã chọn và dừng lại nếu tệp vẫn bị khóa.
- Cập nhật hoặc gỡ cài đặt khi UDM đang chạy không còn bị treo: trình cài đặt đóng bản đang chạy trong thời gian chờ có giới hạn trước khi thay thế tệp.
- Trên Chromium, tiện ích có thể bỏ sót các header cần thiết để tải tệp. Tiện ích nay yêu cầu quyền truy cập tất cả các trang web khi cài đặt thay vì dùng quyền tùy chọn.
- Lượt tải không còn dừng giữa chừng khi máy chủ chỉ trả về một phần dải byte yêu cầu. UDM tiếp tục yêu cầu các byte còn lại.
- Khi bạn mở lại UDM sau khi thu nhỏ hoặc ẩn xuống khay hệ thống, cửa sổ hiện lại trên màn hình và giữ nguyên kích thước.
- Các nút sao chép trong hộp thoại nhận lượt tải từ trình duyệt không còn lấn sang vùng bên cạnh. Nhãn sau khi dịch hiển thị vừa vặn trong hộp thoại chi tiết lượt tải.

## 0.6.3

- Lượt tải không còn gửi địa chỉ trang giới thiệu (Referer) sang một
  origin khác khi việc tải chuyển sang máy chủ khác, nên đích chuyển
  hướng và máy chủ tải từng segment không nhận được URL trang riêng
  tư của trang khác.
- Khung chi tiết lượt tải nay ẩn đi khi không còn lượt tải nào được
  chọn, thay vì tiếp tục hiển thị chi tiết của lượt vừa bị bỏ chọn
  hoặc bị xóa.
- Các bài kiểm tra pipe tích hợp trình duyệt nay dùng tên pipe riêng,
  nên các lần chạy kiểm tra song song không thể kết nối nhầm vào pipe
  UDM trên Windows.
- Các nút điều khiển cửa sổ nay hoạt động ổn định: thu nhỏ, phóng
  to, khôi phục từ menu hệ thống, kéo và đổi kích thước từ mọi cạnh
  và góc, với khung cửa sổ dùng chung cino-ui 0.4.6.
- Hộp thoại tải từ trình duyệt và cửa sổ chi tiết lượt tải đã được
  thiết kế lại: bố cục rõ ràng hơn, có danh mục tải, và mọi điều
  khiển đều hoạt động.
- Đăng ký tích hợp trình duyệt nay tự sửa: nếu đăng ký native host
  hoặc manifest đã cũ hay bị thiếu, UDM sửa lại khi khởi động, và mọi
  tiện ích trình duyệt đã được nhận vẫn giữ đăng ký qua các lần khởi
  động lại thay vì bị loại bỏ.

## 0.6.2

- Sửa lỗi một số lượt tải thất bại ở 0 B ngay khi bắt đầu. Tệp tải
  dở cùng tên còn sót lại từ lần trước không còn chặn lượt tải mới,
  và lượt tải do tiện ích trình duyệt chuyển sang nay gửi kèm địa
  chỉ trang (Referer), nên các trang cần thông tin này kiểm tra và
  tải được bình thường.
- Mọi cửa sổ của UDM nay có chung một kiểu: không có thanh tiêu đề
  của Windows, góc bo tròn, các nút thu nhỏ, phóng to, đóng do UDM
  tự vẽ, vẫn kéo và đổi kích thước được.
- Các nút trong cửa sổ chi tiết lượt tải nay thẳng hàng trên một
  dòng, và nút nào cũng có biểu tượng.
- Popup ở khay hệ thống gọn hơn: các thao tác là nút biểu tượng có
  chú thích khi rê chuột, nút Ẩn (biểu tượng thu nhỏ) và nút Update
  nằm ở hàng trên cạnh Settings, nút Quit dùng biểu tượng nguồn màu
  đỏ.
- Các hướng dẫn tích hợp trình duyệt trong Settings nay mở bằng nút
  Hướng dẫn, giúp trang Settings ngắn gọn hơn.
- Chú thích của thanh công cụ trong cửa sổ chính nay hiện phía trên
  thanh URL thay vì bị che khuất, và lý do lượt tải lỗi nay đọc được
  đầy đủ.
- Hộp thoại Tải từ trình duyệt gọn gàng hơn: chỉ một ô thư mục với
  nút Browse…, các nút đều có biểu tượng, và mọi điều khiển đều hoạt
  động.
- Khi xóa lượt tải, UDM nay hỏi xác nhận trong một thanh nổi bật có
  biểu tượng xóa màu đỏ, và khung chi tiết ở cuối cửa sổ chính gọn
  hơn, nhãn và giá trị thẳng hàng.
- Tiện ích trình duyệt không còn chuyển sang UDM các lượt tải từ cửa
  sổ riêng tư (ẩn danh); các lượt tải này vẫn do trình duyệt xử lý.
- Tiện ích trình duyệt hiển thị tên và mô tả bằng tiếng Việt khi
  trình duyệt dùng tiếng Việt, và nay có sẵn biểu tượng ở các kích
  thước nhỏ mà trình duyệt dùng cho thanh công cụ.
- Tiện ích cho Firefox nay cần Firefox 140 trở lên; khi cài, Firefox
  liệt kê các loại dữ liệu mà tiện ích gửi đến UDM trên máy của bạn.

## 0.6.1

- Công cụ build và phát hành nay chạy bằng Python thay vì PowerShell;
  ứng dụng đã cài và các lượt tải không thay đổi.
- Sửa lỗi cửa sổ chính không kéo được bằng thanh tiêu đề và các
  nút thu nhỏ, phóng to, đóng không hoạt động. Khung cửa sổ nay
  được cài đúng ở mọi lần mở, kể cả khi khởi động thu nhỏ xuống
  khay hệ thống.
- Sửa lỗi popup ở khay hệ thống hiển thị nền trong suốt, khó đọc.
  Popup nay dùng bề mặt đặc theo giao diện ở cả hai chế độ tối và
  sáng.
- Popup ở khay hệ thống có thêm nút Update gọn, chỉ sáng khi có
  bản cập nhật. Nhấn chuột phải vào biểu tượng ở khay nay mở và
  đóng popup, và popup có nút Hide để ẩn; nhấn chuột trái mở
  cửa sổ chính.
- Sửa lỗi cài đặt cho mọi người dùng bị báo lỗi quyền, và nhãn
  phạm vi cài đặt hiển thị sai chế độ. Đăng ký tiện ích trình
  duyệt nay theo đúng phạm vi đã ghi lúc cài: phạm vi máy đăng ký
  cho mọi người dùng qua đường nâng quyền, phạm vi riêng từng
  người dùng đăng ký không cần nâng quyền.
- Trình cài đặt nay đóng bản đang chạy một cách êm ái trước khi
  nâng cấp; nếu không thay được file chương trình đang bị khóa, trình
  cài đặt dừng lại và báo lỗi rõ ràng, giữ nguyên bản cũ - thay vì
  lặng lẽ bỏ qua file bị khóa trong khi sổ đăng ký đã lật sang bản
  mới.
- Biểu tượng giao diện được làm mới theo bộ biểu tượng hiện hành
  trên cửa sổ chính, popup và các hộp thoại.

## 0.6.0

- Trình cài đặt nay cho chọn cài cho riêng tài khoản của bạn hoặc
  cho mọi người dùng trên máy, và cài mới mặc định chọn mọi người
  dùng. Gỡ cài đặt sẽ xóa đúng các mục thuộc phạm vi bạn đã cài.
- Popup ở khay hệ thống: thao tác Mở tệp và Thử lại nay dùng được
  ngay trong popup cho cả lượt tải đã xong và lượt tải lỗi.
- Thuật ngữ trong giao diện được thống nhất khắp ứng dụng, cùng
  một thao tác mang cùng một tên ở cửa sổ chính, popup khay, hộp
  thoại và Cài đặt.
- Trong hộp thoại tải mới, nhấn Enter nay bắt đầu tải, và phím
  Tab di chuyển qua các điều khiển trong hộp thoại theo đúng thứ
  tự.
- Thẻ lưu trữ trong Cài đặt dùng thanh dung lượng một màu liền,
  và danh sách cuộn về đầu khi bạn chuyển chế độ xem.
- Đã sửa lỗi lượt tải âm thầm rơi về kết nối chậm hơn sau khi
  máy chủ quảng bá một điểm cuối HTTP/3 mới giữa phiên. Lượt tải
  nay giữ kết nối HTTP/3 đang hoạt động.
- Đã sửa lỗi nâng cấp từ 0.5.3 làm mất cài đặt: một trường
  cài đặt bị đổi tên khiến 0.6.0 từ chối bộ cài đặt do 0.5.3
  lưu như dữ liệu hỏng. Cài đặt hiện có nay được giữ nguyên.

## 0.5.3

- Sửa lỗi cập nhật trong ứng dụng chuyển bản cài đặt sang chế độ
  di động. Cập nhật từ 0.5.1 hoặc 0.5.2 có thể khiến UDM mở một
  thư mục dữ liệu di động trống trong khi danh sách tải của bạn vẫn
  nằm ở thư mục dữ liệu theo người dùng. Bộ cập nhật nay giữ nguyên
  chế độ cài đặt của bạn, và UDM tự sửa một bản cài đã bị chuyển
  khi khởi động: danh sách tải được khôi phục, còn cơ sở dữ liệu di
  động có dữ liệu được cất sang bản sao lưu có dấu thời gian thay
  vì bị gộp hoặc xóa.

## 0.5.2

- Tải nhiều segment chạy lại đúng tốc độ đường truyền. Trên
  Windows, tệp tạm được cấp phát trước khiến hệ thống tệp phải
  zero-fill hàng gigabyte trong lúc các segment ghi, làm tốc độ
  tụt còn khoảng một nửa; nay tệp tạm được đánh dấu sparse trong
  lúc tải.
- Hộp thoại lưu tệp nay lấy tên tệp từ đích chuyển hướng khi máy
  chủ không gửi tên tệp, thay vì giữ tên từ liên kết gốc.
- Popover khay hệ thống: nút bánh răng mở Cài đặt, nút Cập nhật
  xuất hiện khi có bản mới, nhấp đúp biểu tượng khay mở cửa sổ
  chính, và tiện ích Firefox cập nhật được từ popover sau khi
  UDM cập nhật.
- Màn hình chi tiết tải xuống có thêm hành động Mở tệp và Mở
  trong UDM, kèm tùy chọn tự mở tệp khi tải xong (mặc định tắt).
- Diện mạo mới: logo Usagi và bộ biểu tượng rực rỡ trên ứng
  dụng, khay hệ thống, trình cài đặt và tiện ích trình duyệt,
  nền cửa sổ đồng nhất ở cả hai giao diện.
- Toàn vẹn bản phát hành: `SHA256SUMS.txt` nay được ký Sigstore
  (keyless). README hướng dẫn xác minh chữ ký bằng cosign trước
  khi tin vào mã băm.

## 0.5.1

- Sửa gói tiện ích trình duyệt: tệp menu chuột phải (`menus.js`) bị thiếu
  trong các gói tiện ích của 0.5.0, nên menu chuột phải không bao giờ
  xuất hiện. Các gói nay đã gồm tệp này, và một bài kiểm đóng gói giữ
  mọi tệp chạy thật luôn nằm trong gói.

- Sửa ghi chú 0.5.0 bên dưới: hẹn giờ hàng đợi và tự thử lại chưa hoạt
  động.

## 0.5.0

- Hàng đợi tải có quản lý: nhóm các lượt tải vào hàng đợi với giới hạn tải
  song song riêng, và bắt đầu hoặc dừng cả hàng đợi cùng lúc. Các lệnh
  hàng đợi cũng có trong công cụ dòng lệnh. Hẹn giờ hàng đợi và tự thử
  lại chưa hoạt động trong bản này.
- Popover khay hệ thống được làm lại và bộ biểu tượng ứng dụng mới.
- UDM nay viết hoa trên Windows: `UDM.exe`, `UDM-cli.exe` và
  `UDM-host.exe`, trình cài đặt và thư mục dữ liệu
  (`%LOCALAPPDATA%\UDM`). Bản cài hiện có được tự đổi tên trong lần chạy
  đầu tiên của 0.5.0; lượt tải và cài đặt được giữ nguyên.
- Sửa các lỗi từ báo cáo thực tế của 0.4.0 ở engine tải, cửa sổ chính và
  tiện ích trình duyệt.
- Cột thao tác tiếng Việt nay vừa trong bảng tải.


## 0.4.0

- Thanh menu mới (Downloads, Tasks, View, Help) với phím tắt như Ctrl+F để tìm, và các lệnh tương tự trong danh sách tải.
- Hộp thoại Add Download mới: dán một hoặc nhiều liên kết, xem trước tên file và dung lượng, kiểm tra trùng lặp trước khi bắt đầu. "Later" thêm lượt tải ở trạng thái tạm dừng.
- Trình tạo tải hàng loạt: mẫu file đánh số (ví dụ file001 đến file100) với bản xem trước trước khi thêm.
- Theo dõi clipboard tùy chọn: khi bạn sao chép liên kết tải, UDM đề nghị thêm vào. Mặc định tắt.
- Trình sửa danh mục: đổi tên danh mục, thay thư mục và loại file, thêm danh mục riêng.
- Cài đặt cột cho danh sách tải, được ghi nhớ qua các lần khởi động.
- Mở cửa sổ chi tiết cho bất kỳ lượt tải nào từ danh sách, không chỉ lượt tải từ trình duyệt.
- Tiện ích trình duyệt: menu chuột phải cho liên kết, trang và ảnh; thanh tải của trình duyệt ẩn khi tính năng bắt liên kết đang bật; nút trên thanh công cụ hiện huy hiệu khi có lượt tải cần chú ý.
- UDM có thể ghi nhớ thư mục bạn chọn theo từng danh mục.

## 0.3.4

- Các mục tải đã hoàn thành mà file bị di chuyển hoặc xoá nay tự biến mất khỏi danh sách, thay vì biến thành mục lỗi khi khởi động lại.
- Cửa sổ chi tiết tải xuống nay vẽ lại đầy đủ và hiển thị số liệu hiện tại sau khi thu nhỏ rồi khôi phục.
- Mô tả ở biểu tượng khay hệ thống dùng gạch ngang thường.

## 0.3.3

- **Cơ chế cập nhật, xây lại**: trình cập nhật giờ phát hiện bản mới từ file `version.json` đi kèm mỗi bản phát hành, và phiên bản tối thiểu được chấp nhận (0.3.2) được biên dịch sẵn trong ứng dụng.
- **Kiểm chứng cập nhật, theo từng file**: file portable zip giờ được kiểm chứng bằng file `.sha256` riêng của nó thay vì `SHA256SUMS.txt`, và việc cài đặt chạy qua một handle giữ khóa từ lúc kiểm chứng tới lúc đổi tên.
- **Dọn dẹp lúc khởi động, rộng hơn**: dọn dẹp giờ chạy cả cho công cụ dòng lệnh, và trình cập nhật xoá các file extension Firefox cũ (`udm-extension-firefox-*.zip`) trong thư mục cài đặt, chỉ giữ lại bản hiện tại.
- **Giữ nguyên từ trước**: pin chữ ký SPKI và kiểm tra song song cả hai host phát hành.

## 0.3.2

- **Thanh bên đã căn thẳng**: các hàng Library và Categories nay thẳng một cột thay vì lệch dần vào giữa.
- **Icon trình duyệt chính xác**: icon Chrome và Firefox trong Settings nay là logo thật của hãng.
- **Cửa sổ chi tiết download**: các thông số (dung lượng, tiến độ, tốc độ) nổi bật hơn nhãn, và cửa sổ mở ra ôm sát nội dung thay vì thừa khoảng trống lớn.
- **Nút bấm đã căn thẳng**: icon trên các nút Add Download và Clear finished nay ngang hàng với chữ.
- **Thông tin phiên bản đã đúng**: phiên bản hiển thị của `udm.exe` trong Windows nay khớp với bản phát hành (trước đây đứng yên ở 0.2.0).

## 0.3.1

- **Hộp thoại chuyển tải, hoàn thiện**: hộp thoại xác nhận lượt tải từ trình duyệt nay vừa nội dung, kéo giãn được, và tự nổi lên trước khi có lượt tải đến.
- **Một cửa sổ cho mỗi lượt tải**: bấm Tải sẽ mở cửa sổ chi tiết gọn cho lượt tải đó — tiến độ, tốc độ, và Tạm dừng / Tiếp tục / Hủy / Thử lại / Mở thư mục mà không cần quay về cửa sổ chính.
- **Làm mới cửa sổ chính**: thanh công cụ phía trên đưa Thêm lượt tải và các thao tác tác vụ ra trước; hai mục Thư viện và Danh mục ở thanh bên thu gọn được; icon nay là icon màu sống động.
- **Khay hệ thống**: click chuột trái vào icon khay mở cửa sổ chính (menu vẫn ở chuột phải).
- **Cài đặt gọn gàng hơn**: các trình duyệt được nhóm kèm icon và trạng thái, các ô nhập vừa nội dung, và nhóm Chrome có giải thích về tùy chọn "Hỏi nơi lưu mỗi file" — tùy chọn có thể khiến Chrome hiện hộp thoại Lưu thành trước khi UDM nhận lượt tải.
- **Tiện ích**: đổi tên thành "Universal Download Manager"; popup của tiện ích nay chỉ liệt kê các lượt tải cần chú ý.
- **Đã sửa**: UDM có thể thoát im lặng khi khởi động, và không bao giờ hiện hộp thoại xác nhận, khi còn một lượt chuyển tải từ trình duyệt đang chờ.

## 0.3.0

- **Danh mục trong cửa sổ chính**: thanh bên nay hiện các danh mục tải kèm số lượng của từng mục. Chọn một danh mục để lọc danh sách tác vụ, kết hợp được với bộ lọc trạng thái và tìm kiếm; có thêm chế độ xem đã hoàn thành và chưa hoàn thành.
- **Lượt tải từ trình duyệt nay hỏi trước**: khi tiện ích chuyển một lượt tải sang, UDM hiện hộp thoại xác nhận với tên file, dung lượng và nguồn tải. Bạn chọn thư mục lưu và danh mục, rồi tải ngay, thêm lượt tải ở trạng thái tạm dừng, hoặc bỏ hẳn. Nếu hộp thoại hết hạn mà chưa được trả lời, một thông báo trong cửa sổ chính giữ cho lượt tải không bị mất.

## 0.2.4

- **Kiểm tra cập nhật, đã sửa**: sau một lần kiểm tra thành công, kiểm tra lại không còn báo lỗi từ chối "manifest epoch". Kiểm tra nay là thao tác chỉ đọc thuần túy — kiểm tra lại bao nhiêu lần cũng cho cùng một đáp án, và "Đã là bản mới nhất" được báo đúng.
- **Bộ cập nhật viết lại theo hai host phát hành**: UDM nay hỏi GitHub và GitLab bản phát hành mới nhất song song và lấy bản mới hơn. Một bản cập nhật chỉ được chấp nhận khi SHA-256 của file nén khớp `SHA256SUMS.txt` đã công bố và mọi file chương trình mang chữ ký số hợp lệ của UDM.

## 0.2.3

- **Đóng xuống khay, đã sửa**: đóng cửa sổ khi bật "Đóng xuống khay" nay giữ UDM chạy trong khay; ứng dụng không còn tự thoát khi cửa sổ bị ẩn.
- **Thu nhỏ xuống khay, đã sửa**: thu nhỏ khi bật "Thu nhỏ xuống khay" không còn bật cửa sổ trở lại ngay.
- **Cài đặt từ dòng lệnh**: `udm-cli settings set` nay nhận `close_to_tray`, `minimize_to_tray`, `start_minimized` và `start_with_windows`.
- **Nhận lượt tải từ trình duyệt, chắc chắn hơn**: tiện ích hủy lượt tải của trình duyệt trước, nên hộp thoại Save As của Chrome không còn chặn việc bàn giao; lượt tải nào trình duyệt giữ lại sẽ được trình duyệt tiếp tục thay vì bị bỏ.
- **Khay hệ thống**: **Kiểm tra cập nhật** nay mở lại cửa sổ chính trước khi bắt đầu kiểm tra, nên kết quả hiển thị được.
- **Sửa căn chỉnh**: các nhãn ở trang Giới thiệu, biểu tượng và nhãn của nút thương hiệu, và các chấm trạng thái trình duyệt ở Cài đặt đã được căn giữa theo hàng.
- **Menu khay theo giao diện**: menu khay nay tối khi ứng dụng tối, sáng khi ứng dụng sáng.

## 0.2.2

- **Tải không còn chết vì nghẽn**: khi một kết nối của một lượt tải
  nhiều đoạn bị nghẽn, UDM thử lại đúng đoạn đó thay vì khởi động lại
  cả lượt, và hàng tác vụ hiển thị lần thử lại trong lúc nó diễn ra.
  Một lượt tải trước đây có thể đốt hết số lần thử vì vài kết nối
  nghẽn rồi thất bại, nay tự hồi phục.
- **Nhận lượt tải từ trình duyệt, chắc chắn hơn**: việc hủy phía
  Chrome được xác nhận trước khi quyền sở hữu chuyển giao, và lượt
  tải nào trình duyệt giữ lại sẽ được trình duyệt tiếp tục trên mọi
  đường thoát.
- **Tiện ích Firefox dưới dạng tệp cài được**: bộ cài và bản portable
  kèm tiện ích Firefox dưới dạng tệp zip trong thư mục `extension` —
  chọn tệp đó tại **Load Temporary Add-on**. Mọi tệp zip đóng gói nay
  ghi tên mục theo dạng portable, nên biểu tượng tiện ích hiển thị
  đúng trong Firefox.
- **Khay hệ thống**: thêm mục **Kiểm tra cập nhật** vào menu khay, và
  các liên kết GitHub/GitLab ở trang Giới thiệu có logo hãng.
- **Đã sửa**: cửa sổ tải đang chạy có thể mở vắt qua hai màn hình.
- **Đã sửa**: lỗi hết giờ từng báo "timed out after 0s"; nay hiển thị
  thời gian chờ đo thật.

## 0.2.1

- **Tiện ích trình duyệt nay đi kèm UDM**: bộ cài và bản portable mang
  theo tiện ích trong thư mục `extension` (hai thư mục con `chrome` và
  `firefox`), và mỗi bản phát hành cũng đính kèm tiện ích dưới dạng zip
  riêng. Hướng dẫn cài đặt trong Cài đặt và README đã được viết lại theo
  cách đóng gói mới.
- **Trang Giới thiệu gọn lại**: phiên bản thật, dòng tác giả và giấy
  phép, liên kết dự án (GitHub, GitLab) và nơi lưu dữ liệu. Các đoạn văn
  dài đã chuyển ra; chúng nằm trong README và tài liệu riêng tư.
- **Đổi tên thư mục dữ liệu**: thư mục dữ liệu người dùng không còn dùng
  mật danh tiền phát hành `quget`; các bản đã cài được tự di cư sang
  `udm` ở lần khởi động đầu tiên, toàn bộ dữ liệu (gồm cả trạng thái cập
  nhật) đi theo.
- **User-Agent luôn mới**: User-Agent còn ở mặc định gốc nay theo phiên
  bản hiện tại thay vì phiên bản lúc mới cài UDM; giá trị đã tuỳ chỉnh
  được giữ nguyên.
- **Đã sửa**: ghi chú cuối mục **Cài đặt → Trình duyệt** có thể bị cắt
  khi hiển thị.
- **Đã sửa**: tiện ích trên Chrome nhận nhầm Chrome hiện nay là Firefox
  nên gọi sai host native, khiến việc chuyển không bao giờ kết nối được.
  Trang tuỳ chọn của tiện ích nay hiển thị ID tiện ích và chỉ tới phần
  đăng ký trong **Cài đặt → Trình duyệt** thay cho lệnh terminal.

## 0.2.0

- **Nhận lượt tải từ trình duyệt, tích hợp sẵn**: bộ cài và bản portable nay
  kèm `udm-host.exe`, và mỗi trình duyệt được bật từ **Cài đặt → Trình duyệt**
  (Chrome và Firefox). Nạp tiện ích thủ công (xem hướng dẫn cài tiện ích),
  bật công tắc, và các lượt tải bạn bắt đầu trong trình duyệt sẽ được chuyển
  cho UDM; tắt công tắc thì trình duyệt tự giữ lượt tải của mình. Hàng cài
  đặt trình duyệt hiển thị lần kết nối gần nhất của trình duyệt.
- **Tự động kiểm tra cập nhật**: UDM nay kiểm tra cập nhật lúc khởi động và
  mỗi 6 giờ (mặc định bật; tắt tại **Cài đặt → Bật kiểm tra cập nhật**). Bản
  cập nhật đã sẵn sàng sẽ hiện huy hiệu trên biểu tượng khay. Việc áp dụng
  cập nhật vẫn luôn là thao tác **Áp dụng** chủ động của bạn.
- **Xác thực cập nhật chặt hơn**: manifest cập nhật phải qua kiểm tra nhà
  phát hành và phiên bản nghiêm ngặt hơn trước khi được xếp chờ, nên
  manifest cũ hoặc bị thay thế sẽ bị từ chối thay vì được chào cài.

## 0.1.0

Bản phát hành công khai đầu tiên của Universal Download Manager cho Windows 11 x64.

- **Engine tải Usagi**: tải chia đoạn qua HTTP và HTTPS trên HTTP/1.1, HTTP/2 và HTTP/3
  (QUIC); dùng HTTP/3 khi có thể và chuyển giao thức khi chính sách truyền tải cho phép.
- **Tiếp tục tải an toàn**: điểm lưu được đồng bộ xuống đĩa và kiểm tra phiên bản tệp, nên dữ
  liệu tải dở chỉ được dùng lại khi đúng là cùng một tệp.
- **Kiểm tra checksum tùy chọn**: SHA-256, SHA-512, SHA-1, MD5 hoặc BLAKE3, kiểm tra trước khi
  hoàn tất.
- **Phân loại thư mục** (mặc định tắt) xếp tệp tải vào thư mục con theo loại tệp.
- **Biểu tượng khay hệ thống** hiển thị tổng tốc độ và cửa sổ nhỏ các lượt đang tải; đóng cửa
  sổ thì UDM vẫn tải tiếp dưới khay.
- **Tiếng Anh và tiếng Việt**, giao diện Tối/Sáng/Tự động và nhiều màu nhấn.
- **Khởi động cùng Windows** (tùy chọn), chỉ ghi vào khóa Run của người dùng hiện tại.
- **Nhận lượt tải từ trình duyệt** Chrome và Firefox qua native messaging host cục bộ. Bản này
  chưa kèm host và tiện ích mở rộng; xem docs/BUILD.md.
- **Bộ cài cho từng người dùng và bản portable ZIP**: không cần quyền quản trị, không dịch vụ,
  không telemetry và không tự kiểm tra cập nhật.
- File chạy và bộ cài được ký bằng chứng chỉ ký mã self-signed của UDM.
