# Đo băng thông dual-stack trên garen-pc — bằng chứng đầu tiên cho N2/N3

**Ngày đo:** 2026-11-06 (theo yêu cầu của Cino, trong chat chính)
**Máy đo:** garen-pc (Windows 11 Pro, build 26300), đường VNPT
**Trạng thái:** ĐÃ FILE lên repo UDM tại `review-artifacts/garen-dual-stack-measurement-2026-11-06.md` ngày 2026-11-06 theo duyệt của Cino, và đã đăng ký trong cleanup manifest. Đây là bản ghi số liệu dùng chung cho Zed/Qwen khi bàn N2/N3. Không liên quan tới G1 đang triển khai.

## Kết quả

### 1. Curl tới edge quốc tế của Cloudflare (mỗi phép đo 50 MB, 3 lần, lấy trung bình)

| | Ping tới 1.1.1.1 | Download | Upload |
|---|---|---|---|
| IPv4 | ~30 ms (29–31), 0% mất gói | ~334 Mbps (316–364) | ~42 Mbps |
| IPv6 | ~28 ms (26–36), 0% mất gói | ~323 Mbps (301–354) | ~48 Mbps |
| **Cả hai song song** | — | **~506 Mbps** (IPv4 ~225 + IPv6 ~281) | — |

### 2. Ookla CLI (đã cài theo yêu cầu của Cino; 2 lần chạy, server TP.HCM)

- Download: **~1.146 Gbps cả hai lần** (VNPT-NET và Viettel, khớp nhau gần như tuyệt đối)
- Upload: **~1,125 và ~1,138 Mbps**
- Ping: **1,6–1,7 ms**, jitter < 0,2 ms, mất gói 0%

## Đọc kết quả — và giới hạn của nó

- Đường truyền vật lý là **gigabit đối xứng của VNPT (~1,15 Gbps cả hai chiều tới server nội thành)**. Con số curl ~330 Mbps/family không phải giới hạn của đường dây, mà là cổ chai ở **chặng quốc tế tới edge Cloudflare**.
- Trên chặng quốc tế đó, mỗi family bị chặn quanh ~330 Mbps khi chạy riêng, nhưng chạy song song thì tổng lên ~506 Mbps — **tăng ~53% so với một family đơn lẻ (~1,53×)**. Trần per-family nằm ở tuyến quốc tế, đúng nơi download manager phải chiến đấu.
- Một luồng đơn ra quốc tế chỉ rút được ~29% băng thông đã trả tiền — gần 70% nằm chơi nếu tải kiểu truyền thống. Muốn chạm tới max bandwidth thì buộc phải song song hóa: nhiều kết nối, nhiều range, và cả hai family cùng lúc.
- Cino xác nhận (2026-11-06): kết quả này chứng tỏ suy nghĩ đa luồng / đa family của anh là hợp lý.

## Caveat — phải ghi rõ, không được thổi phồng

- Curl là đo **một luồng mỗi family**, chưa phải bài đo đa luồng kiểu Ookla, và chưa phải throughput của chính UDM (chưa dùng `udm-cli`, chưa đo multi-range).
- Ookla CLI **không có tùy chọn ép IPv4/IPv6** — nó tự chọn IPv6 cả hai lần (server lẫn IP ngoài đều là v6). Muốn có số Ookla phía IPv4 thì phải khóa tạm IPv6 trên VM; việc này **chưa làm** vì chưa được phép đụng vào cấu hình mạng.
- 506 Mbps vẫn còn xa trần 1,15 Gbps của đường dây — đây là bằng chứng trần per-family **không phải** trần của đường truyền, chưa phải bằng chứng UDM sẽ đạt 1,15 Gbps.
- Giới hạn gắn với account/token (không phải IP) thì song song hai family không giúp được — đúng như gate "proof of benefit" trong dispatch đã đặt ra.

## Ý nghĩa cho Zed (N2/N3)

- Đây là **bằng chứng thực nghiệm đầu tiên** cho luận điểm dual-stack của Cino: IPv4 và IPv6 là hai "danh tính" độc lập — định tuyến, shaping và giới hạn riêng theo từng family — nên tải song song hai family có thể vượt trần của một family đơn lẻ trên tuyến quốc tế.
- Nó **ủng hộ việc thiết kế N2 (dual-stack selection/fallback) và nghiên cứu N3 (multi-family range assignment)**, nhưng **không tự nó gỡ gate "proof of benefit"** trước khi ship N3. Bước chứng minh còn thiếu: đo multi-range thực tế bằng chính engine UDM trên cùng tuyến quốc tế, và để Qwen phản biện trước khi chốt.
- Bối cảnh chuẩn vs triển khai (Cino, 2026-11-06): dual-stack trên giấy được thiết kế như chuyển đổi liền mạch, nhưng triển khai thực tế thì mỗi family một phách — khoảng cách đó chính là nơi UDM sống được. Draft IPv8 và các đề xuất thế hệ tiếp theo ngày càng phức tạp, trong khi triển khai luôn chậm hơn một thế hệ.

## Bước tiếp theo

1. Đã file bản ghi này lên UDM `review-artifacts/` (Cino duyệt 2026-11-06) để Zed và Qwen có chung một nguồn số liệu khi bàn N2/N3.
2. Không đo thêm (đặc biệt không khóa IPv6 tạm thời) khi chưa được phép.
3. Khi G1 xong và tới lượt N2/N3, đo lại bằng chính `udm-cli` đa range trên cùng tuyến để có số liệu "proof of benefit" đúng nghĩa.
