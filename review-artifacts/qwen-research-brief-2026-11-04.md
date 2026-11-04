# UDM — Bộ câu hỏi nghiên cứu cho Windows 11 stable đầu tiên

## Vai trò và yêu cầu đầu ra

Bạn là researcher của dự án Usagi Download Manager (UDM), đồng thời có thể
đảm nhận vai trò phản biện khi được giao riêng. Lượt này chỉ nghiên cứu các câu
hỏi dưới đây, không code, không thay đổi repository, không mở rộng roadmap.

Chủ dự án trực tiếp chuyển tài liệu và kết quả giữa các agent. Codex chịu trách
nhiệm chính về thiết kế, quyết định kỹ thuật, tích hợp và xác minh. Antigravity
hỗ trợ các phần code có phạm vi rõ, độ khó vừa phải. Người code và người review
phải khác nhau: Codex code thì Antigravity review và ngược lại.

UDM là companion mang tinh thần Usagi trong Chiikawa: nhanh, tinh nghịch, bền bỉ,
đáng tin và không làm phiền. Hai ưu tiên cốt lõi là tốc độ tải và stability/tính
toàn vẹn dữ liệu. Giảm RAM và CPU trong giới hạn bảo toàn hai ưu tiên này.

Rust là core dùng chung; bản stable đầu tiên chỉ cho Windows 11. Kiến trúc cần
giữ khả năng mở rộng nền tảng nhưng chưa nghiên cứu triển khai OS khác. Không
telemetry, không quyền admin, không services, không ghi registry theo quy ước
workspace. English/tiếng Việt đầy đủ; dark/light; accent; logo mới; tray menu.

Stack hiện tại để đối chiếu: Rust, Tokio, reqwest/rustls cho HTTP/1.1+2,
quinn+h3 cho HTTP/3, redb, Slint với software renderer. Không giả định đổi stack.
Nếu không có source thì chỉ đề xuất cách xác minh, không tuyên bố đã audit code.

Với mỗi nhóm câu hỏi, trả lời theo mẫu:
- Kết luận ngắn và phương án khuyến nghị cho v1.
- Nguồn chính thức/primary source, URL, ngày kiểm tra, phiên bản liên quan.
- Phân biệt rõ thông tin được nguồn xác nhận, suy luận và điều cần đo thử.
- Tradeoff về tốc độ, ổn định, RAM/CPU, độ phức tạp và dependency.
- Phép kiểm chứng trên Windows 11, tiêu chí đạt và điều kiện không nên áp dụng.
- Phân loại: cần trước stable / tùy chọn nếu đủ bằng chứng / hoãn sau stable.

Không dùng benchmark khác máy để cam kết hiệu năng UDM. Không gọi một thuật
toán là “nhanh nhất/tốt nhất” nếu không nêu workload và điều kiện đo. Đề xuất
ngân sách tài nguyên là giả thuyết cần đo, chưa phải quyết định của dự án.

## 1. Định nghĩa stable và hệ thống đo

1. Bộ điều kiện tối thiểu nào đủ để phát hành một download manager Windows 11
   stable? Phân biệt blocker về mất dữ liệu, crash, sai trạng thái và lỗi thẩm mỹ.
2. Đo RAM/CPU thế nào để tránh nhầm working set, private bytes và cache của OS?
   Cần ghi nhận thêm handle count, thread count, disk I/O, wakeup và mức tăng RAM
   theo số task thế nào? Đề xuất công cụ và quy trình có thể lặp lại.
3. Ma trận benchmark tối thiểu nào bao phủ idle cửa sổ mở, idle ở tray, tải một
   file, nhiều file, resume, checksum và lịch sử nhiều task? Nêu cấu hình máy,
   phiên bản OS, cold/warm cache, số lần chạy và cách trình bày độ biến thiên.
4. So sánh throughput và tổng thời gian hoàn tất thế nào cho công bằng khi client
   dùng số connection/stream khác nhau? Khi nào thêm RAM/CPU là đánh đổi hợp lý?

## 2. Toàn vẹn file, resume và vòng đời task

5. Trên Windows, cần phân biệt những bảo đảm nào giữa write, flush BufWriter,
   flush của file và sync xuống thiết bị? Thứ tự lưu file/DB nào bảo đảm resume
   không vượt dữ liệu còn lại sau process kill hoặc mất điện? Có giới hạn nào
   phải công bố thay vì hứa tuyệt đối?
6. Cách xử lý đúng khi .part mất, bị truncate, bị thay nội dung nhưng vẫn cùng
   kích thước, hoặc bị antivirus/ứng dụng khác khóa là gì?
7. Quy tắc kiểm tra 200/206/416, Content-Range, độ dài response, ETag mạnh/yếu,
   Last-Modified và If-Range nào cần thiết để không ghép các phiên bản tài nguyên?
   Nếu không có validator đáng tin, nên cho phép resume ở mức bảo đảm nào?
8. Thiết kế ownership và tên file tạm nào ngăn hai task trùng tên ghi chung file?
   Hoàn tất/rename, overwrite, đổi thư mục, cancel/remove và shutdown cần thứ tự
   nào để không mất file hoặc làm task đã xóa xuất hiện lại?
9. Các ca kill/resume, stall rồi remove, pause rồi resume nhanh, hết dung lượng,
   lỗi ghi giữa chừng và shutdown khi checksum cần được kiểm chứng ra sao?

## 3. Điều phối tải và giao thức — chỉ phạm vi thiết yếu cho stable

10. Phân biệt chunk lưu tiến độ, byte range của request, worker, stream và
    connection thế nào trong thiết kế? Hàng đợi nhiều vùng byte nhỏ có lợi/hại
    gì so với các segment lớn cố định trên HDD, SSD, H1, H2 và H3?
11. Có nên giữ cơ chế hiện có cho v1 hay thêm điều phối thích ứng? Nếu thêm,
    dùng tín hiệu và hysteresis nào để tăng/giảm concurrency, tránh dao động,
    request quá nhiều, server throttling và worker chậm ở cuối file?
12. Bộ giới hạn tối thiểu nào cần có theo task, origin và toàn engine? Đề xuất
    điểm bắt đầu để đo thay vì mặc định dùng số nhân CPU hoặc mở 32–64 kết nối.
13. Với phiên bản thư viện hiện tại, H1/H2 đã có Happy Eyeballs ở mức nào? UDM
    còn thiếu gì ở H3 về IPv4/IPv6, UDP bị chặn, timeout, proxy và fallback?
    Hạng mục nào là sửa độ tin cậy hiện hữu; hạng mục nào là HEv3 đầy đủ nên hoãn?
14. Alt-Svc với cổng/host khác origin phải được xử lý ra sao để giữ đúng URL,
    authority, SNI, xác minh chứng chỉ và redirect? Thiết kế test tối thiểu là gì?

## 4. Hash và thông tin xác minh cho người dùng

15. Chính sách nào phù hợp khi nhà phát hành cung cấp SHA-256, SHA-512, BLAKE3,
    MD5/SHA-1 hoặc không cung cấp checksum? Phân biệt file không hỏng, khớp
    checksum tham chiếu và tính xác thực của nhà phát hành/chữ ký số.
16. Với tải nhiều segment, hash toàn file sau khi ghi hay hash khi tải có thể
    bảo đảm điều gì? Trường hợp nào bắt buộc đọc lại file để kiểm tra nội dung
    cuối cùng? Tránh đề xuất ghép digest segment thành digest chuẩn toàn file.
17. BLAKE3 song song có lợi trên workload/ổ đĩa nào, và khi nào chỉ tăng CPU hoặc
    cạnh tranh I/O? API/feature và giới hạn concurrency nào phù hợp stack Rust?
18. Nhập checksum thế nào để không đoán nhầm SHA-256 và BLAKE3 cùng dài 64 hex?
    Những trạng thái và thông báo nào giúp người dùng hiểu chính xác mức xác minh?

## 5. UI nhẹ, English/tiếng Việt, dark/light và accent

19. Slint/software renderer hiện tại có thể giảm polling, model rebuild,
    layout, redraw và animation thế nào khi idle, minimized hoặc ở tray?
    Cách đo nào chứng minh thay đổi giảm CPU mà không khiến progress bị trễ?
20. Kiến trúc localization nào phù hợp để toàn bộ UI, lỗi, tooltip, tray menu,
    thông báo và định dạng số/ngày đều nhất quán? Chuyển ngôn ngữ lúc chạy có
    cần cho v1? Kiểm tra dấu tiếng Việt, chuỗi dài và Windows scaling ra sao?
21. Tổ chức design token cho dark/light/accent thế nào để giữ tương phản, focus,
    selection, hover và trạng thái lỗi? Accent tùy chọn không được làm mất ý nghĩa
    màu cảnh báo hoặc khiến thông tin chỉ còn phân biệt bằng màu.
22. Bảng download cần bố trí/resize, chọn nhiều dòng, bàn phím và context menu
    tối thiểu nào để đủ chức năng nhưng không chật? Đề xuất tiêu chí kiểm chứng
    ở DPI 100/125/150/200%, cửa sổ nhỏ và tên file/lỗi dài.

## 6. Tray, icon và bản sắc companion

23. Với Rust + Slint trên Windows 11, cách tích hợp tray menu nào ít dependency,
    ổn định và không làm lệch event loop? So sánh tối đa hai phương án thực tế.
24. Close, minimize, hide-to-tray và Exit nên khác nhau thế nào? Nếu Explorer
    restart thì làm sao khôi phục tray icon và không để ứng dụng chạy mà mất
    điểm truy cập? Tooltip và thông báo cần giới hạn cập nhật thế nào?
25. Icon đổi theo accent có bảo đảm nào với window, Alt+Tab, tray, taskbar đang
    chạy và icon đã pin? Nêu rõ ảnh hưởng của AppUserModelID, shortcut/icon cache,
    các trường hợp không cập nhật ngay và phương án fallback không cần registry,
    không sửa shortcut người dùng hoặc restart Explorer.
26. Bộ logo cần những kích thước/định dạng/biến thể nào để rõ ở tray 16–24 px,
    taskbar và DPI cao? Viết brief logo nguyên bản mang tinh thần nhanh, vui,
    bền bỉ; giữ silhouette nhất quán khi đổi accent, không cần vẽ ảnh trong lượt này.
27. Cách biểu đạt companion nào giúp người dùng mà không tăng phiền nhiễu hoặc
    tài nguyên? Đề xuất nguyên tắc microcopy/animation; tránh nhân hóa khiến người
    dùng hiểu nhầm retry, hoàn tất hoặc mức bảo đảm toàn vẹn.

## 7. Kết luận để Codex quyết định

28. Chọn tối đa 10 khuyến nghị cần cho Windows 11 stable, xếp theo rủi ro và
    phụ thuộc. Với mỗi mục: kết quả mong muốn, bằng chứng còn thiếu và test nhận bàn giao.
29. Những đề xuất hấp dẫn nào nên chủ động hoãn để không làm chậm stable?
    Không mở nghiên cứu OS khác, FastCDC/dedup, updater hoặc thay stack trong lượt này.
30. Liệt kê các mâu thuẫn giữa yêu cầu sản phẩm, quy ước workspace và thực tế
    implementation cần chủ dự án/Codex quyết định. Ví dụ nếu installer có ghi
    registry nhưng quy ước nói không registry, chỉ nêu xung đột và lựa chọn;
    không tự quyết định bỏ quy ước.

Đầu ra cuối: bản tóm tắt quyết định ngắn, bảng khuyến nghị v1, câu trả lời theo
nhóm, danh sách nguồn, và danh sách điều chưa biết. Không tạo patch hoặc tự nhận
đã benchmark/kiểm thử những điều bạn chưa thực hiện.
