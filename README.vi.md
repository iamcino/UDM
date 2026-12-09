<div align="center">

<img src="crates/gui/assets/icon-256.png" width="96" alt="UDM">

# Universal Download Manager

**Giữ các lượt tải luôn tiến bước với ứng dụng gốc dành cho Windows 11, do bạn làm chủ.**<br>
UDM chia tệp lớn thành các luồng tải đồng thời, lưu tiến độ có thể khôi phục trên ổ đĩa và gom mọi lượt tải vào một giao diện yên tĩnh. Không tài khoản, không telemetry, không cần quyền quản trị.

[English](README.md) · **Tiếng Việt**

[![GitHub release](https://img.shields.io/github/v/release/iamcino/udm?label=GitHub&logo=github&color=0a7aff)](https://github.com/iamcino/udm/releases)
[![GitLab release](https://img.shields.io/gitlab/v/release/cino-group/udm?label=GitLab&logo=gitlab&color=fc6d26)](https://gitlab.com/cino-group/udm/-/releases)
![Platform](https://img.shields.io/badge/platform-Windows%2011%20x64-0a7aff)
![Rust](https://img.shields.io/badge/Rust-stable-000000?logo=rust)
[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-green)](LICENSE)

### ⬇ Tải bộ cài: [từ GitHub](https://github.com/iamcino/udm/releases/latest) · [từ GitLab](https://gitlab.com/cino-group/udm/-/releases/permalink/latest/downloads/UDM-setup.exe)

Phát hành: [GitHub](https://github.com/iamcino/udm/releases) · [GitLab](https://gitlab.com/cino-group/udm/-/releases) · [Có gì mới](CHANGELOG.vi.md) · [Báo lỗi](https://github.com/iamcino/udm/issues)

</div>

---

## Dùng ngay trong một phút

1. **Tải** `UDM-<phiên bản>-setup.exe` [từ GitHub](https://github.com/iamcino/udm/releases/latest) hoặc [từ GitLab](https://gitlab.com/cino-group/udm/-/releases/permalink/latest/downloads/UDM-setup.exe) và chạy. Mặc định bộ cài cài cho mọi người dùng trên máy nên Windows sẽ hỏi duyệt quyền quản trị một lần; chạy với `/PERUSER` nếu chỉ muốn cài cho tài khoản của bạn, khi đó không hỏi quyền quản trị. Bộ cài 0.5.0 là `UDM-0.5.0-setup.exe`.
2. **Dán liên kết.** Sao chép liên kết HTTP hoặc HTTPS trực tiếp đến tệp, dán vào thanh công cụ rồi nhấn Enter.
3. **Theo dõi.** Danh sách hiển thị tiến độ, tốc độ, trạng thái và giao thức đang dùng. Tạm dừng, tiếp tục hoặc mở tệp đã tải xong ngay trên từng dòng.

Vậy là xong. Đóng cửa sổ thì UDM vẫn chạy dưới khay hệ thống (góc phải thanh
tác vụ) để tải tiếp. Nhấp chuột trái hoặc phải vào biểu tượng khay sẽ mở một
cửa sổ nhỏ; chọn **Thoát** ở đó để thoát hẳn. Nếu Windows hiện cảnh báo, xem
[Cảnh báo của Windows](#cảnh-báo-của-windows-và-phần-mềm-diệt-virus).

> Không muốn cài? Giải nén `UDM-<phiên bản>-portable.zip` (0.5.0:
> `UDM-0.5.0-portable.zip`) vào thư mục bạn có quyền ghi rồi chạy `UDM.exe`.
> Zip của bản này vẫn lưu chương trình bằng tên viết thường (`udm.exe` cùng
> CLI và host tương ứng); ứng dụng đổi tên thành chữ hoa ở lần chạy đầu. Dữ
> liệu nằm ngay cạnh chương trình. Bản cài 0.4.0 cũng được đổi tên theo cách
> đó, và các lượt tải cùng cài đặt được giữ nguyên.

## Vì sao chọn UDM

| | |
|---|---|
| 🚀 **Tải đồng thời** | Tệp lớn được tải thành nhiều khoảng byte cùng lúc, qua HTTP/1.1, HTTP/2 hoặc HTTP/3 (QUIC). Số lượt tải chạy cùng lúc có giới hạn riêng. |
| ↩️ **Tiếp tục tải an toàn** | Điểm lưu được ghi xuống đĩa và mỗi lần tải tiếp đều kiểm tra đúng là cùng một tệp, nên dữ liệu dở chỉ được dùng lại khi an toàn và không bao giờ trộn phiên bản. |
| ✅ **Checksum** | Nhập SHA-256, SHA-512, SHA-1, MD5 hoặc BLAKE3 của bên phát hành, UDM kiểm tra tệp trước khi báo hoàn tất. |
| 🗂️ **Tệp gọn gàng** | Tùy chọn phân loại đưa tệp vào thư mục con theo loại tệp. Mặc định tắt. |
| 🌐 **Nhận từ trình duyệt** | Tiện ích Chrome hoặc Firefox chuyển lượt tải cho ứng dụng đang chạy qua native messaging host cục bộ. Bạn chủ động bật. |
| 🔒 **Riêng tư, theo từng người dùng** | Không phân tích, quảng cáo hay báo lỗi từ xa. Kiểm tra cập nhật mặc định bật, chạy lúc khởi động và mỗi 6 giờ; việc áp dụng bản cập nhật luôn là thao tác Áp dụng rõ ràng của bạn. Không dịch vụ, không quyền quản trị; cài đặt và lịch sử nằm trong thư mục của bạn. |
| 🪶 **Nhẹ và gốc** | Một ứng dụng Rust với giao diện [Slint](https://slint.dev), kèm công cụ dòng lệnh dùng chung engine. |

## Ảnh chụp màn hình

Cửa sổ chính với giao diện tối và sáng:

![Cửa sổ chính, giao diện tối](docs/screenshots/main-dark.png)

![Cửa sổ chính, giao diện sáng](docs/screenshots/main-light.png)

Trọn bộ - hộp thoại Thêm lượt tải, popup khay hệ thống khi đang tải và
popup khay hệ thống khi tạm dừng, mỗi loại ở cả hai giao diện - nằm
trong [docs/screenshots](docs/screenshots/).

## Tính năng

### Usagi: engine tải

- **Tải chia đoạn** qua HTTP/1.1, HTTP/2 và HTTP/3. UDM dùng HTTP/3 khi máy chủ
  hỗ trợ và chuyển giao thức khi chính sách truyền tải cho phép.
- **Tiến độ bền vững.** Điểm lưu được đồng bộ trước khi tính, tệp dở nằm cạnh
  đích với tên `<tên-tệp>.udm.part`.
- **Kiểm tra phiên bản tệp.** Chỉ dùng lại byte đã lưu khi máy chủ chứng minh tệp
  không đổi; nếu không, lượt tải bắt đầu lại thay vì tạo ra tệp hỏng.
- **Checksum** được kiểm tra trước khi lượt tải được đánh dấu hoàn tất.

### Ứng dụng

- Tiếng Anh hoặc tiếng Việt, giao diện Tối, Sáng hoặc Tự động (theo Windows) và
  nhiều màu nhấn.
- **Cửa sổ khay.** Nhấp chuột trái hoặc phải vào biểu tượng khay sẽ mở phần
  tóm tắt các lượt đang tải, với tạm dừng, tiếp tục và mở thư mục trên từng
  dòng, cùng nút **Mở UDM** và **Thoát**. Không có menu khay riêng của Windows.
- **Thêm lượt tải** để nhập nhiều liên kết, chọn thư mục, checksum, xem lại
  bản trùng trước khi bắt đầu, và dựng lượt tải hàng loạt theo mẫu số. **Để
  sau** thêm lượt tải ở trạng thái tạm dừng.
- **Thanh menu** (Lượt tải, Tác vụ, Xem, Trợ giúp) có phím tắt, gồm Ctrl+F
  để tìm. Bố cục cột được nhớ. Cửa sổ chi tiết mở được cho mọi lượt tải trong
  danh sách.
- **Phân loại.** Tùy chọn đưa tệp vào thư mục theo loại, trình sửa tên, thư
  mục và loại tệp, và thư mục được nhớ theo từng phân loại.
- **Theo dõi clipboard**, mặc định tắt. Khi bật, sao chép một liên kết sẽ mở
  bản nháp xem lại, sao chép nhiều liên kết sẽ mở xem trước hàng loạt. Không
  có gì bắt đầu cho tới khi bạn bấm Bắt đầu.
- **Khởi động cùng Windows**, khởi động thu nhỏ và thu nhỏ xuống khay là các tùy
  chọn riêng, mặc định đều tắt. Khởi động cùng Windows chỉ ghi mục của UDM vào
  `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` và xóa mục đó khi tắt.
- **Kiểm tra cập nhật** lúc khởi động và mỗi 6 giờ khi UDM chạy (mặc định bật),
  với huy hiệu mũi tên lên trên biểu tượng khay khi có bản cập nhật được
  mời. Việc áp dụng bản cập nhật luôn là thao tác Áp dụng rõ ràng của bạn;
  tắt kiểm tra trong Cài đặt.

### Nhận lượt tải từ trình duyệt

Bộ cài và bản portable kèm `UDM-host.exe` ngay cạnh ứng dụng, và kèm cả
tiện ích trong thư mục `extension` (mỗi trình duyệt một thư mục con, kèm
bản Firefox dưới dạng tệp zip cài được); mỗi bản phát hành cũng đính kèm
tiện ích riêng dưới dạng
`udm-extension-chrome-<phiên bản>.zip` và `udm-extension-firefox-<phiên bản>.zip`.
Bật trình duyệt tại **Cài đặt → Trình duyệt**:

- **Firefox**: mở `about:debugging`, chọn **This Firefox**, bấm
  **Load Temporary Add-on** và chọn tệp zip kèm theo
  `udm-extension-firefox-<phiên bản>.zip` trong thư mục `extension`,
  rồi bật công tắc Firefox. (Firefox cài từ tệp, không cài từ thư mục
  `extension\firefox`.) Không cần chép ID - Firefox dùng ID tiện ích cố
  định. Tiện ích nạp tạm thời sẽ mất khi khởi động lại trình duyệt.
- **Chrome**: mở `chrome://extensions`, bật **Developer mode**, bấm
  **Load unpacked** và chọn thư mục `extension\chrome`. Sau đó mở trang
  options của tiện ích và chép extension ID hiển thị ở đó, dán vào hàng
  Chrome trong Cài đặt, rồi bật công tắc.

Công tắc đăng ký native messaging host ngay lập tức; không có bước Lưu, và
việc dời thư mục ứng dụng sẽ được tự sửa ở lần khởi động UDM kế tiếp. Mỗi
hàng hiển thị **kết nối gần nhất** sau khi trình duyệt đó đã chuyển một
lượt tải. Tắt công tắc thì trình duyệt tự giữ lượt tải của mình. Quy trình
chuyển tải dùng bản ghi prepare/commit bền vững; mục nào chưa khớp được
với tác vụ sẽ hiện thành dòng chỉ đọc **Cần khôi phục** trong mục **Tất cả**.

Khi bắt liên kết đang bật, tiện ích có thể ẩn kệ tải của trình duyệt, thêm
menu chuột phải cho liên kết, trang hoặc ảnh, và hiện huy hiệu trên nút thanh
công cụ khi có việc cần xem. Nút **Clear** trên popup xóa các mục chú ý đã
cũ. Tiện ích không lấy luồng media. Lấy media không có trong 0.5.0 (dự kiến
ở 0.6.0).

## Mẹo nhanh

| Để… | Làm thế này |
|---|---|
| Thêm nhiều liên kết cùng lúc | **Thêm lượt tải**, mỗi dòng một liên kết |
| Kiểm tra tệp theo mã của bên phát hành | **Thêm lượt tải** › checksum, hoặc `UDM-cli get <url> --hash sha256:<digest>` |
| Xếp tệp vào thư mục theo loại | Bật phân loại trong cài đặt |
| Dùng mạng bắt buộc qua HTTP proxy | Đặt truyền tải thành **Không dùng HTTP/3** (QUIC dùng UDP, không qua proxy hệ thống) |
| Mở lại cửa sổ | Nhấp biểu tượng khay, rồi **Mở UDM** |
| Thoát hẳn | Cửa sổ khay › **Thoát** |

## Tệp được lưu ở đâu?

| Chế độ | Dữ liệu ứng dụng |
|---|---|
| Đã cài, hoặc chỉ chạy tệp thực thi | `%LOCALAPPDATA%\UDM` |
| Portable (`UDM.portable` cạnh tệp thực thi, hoặc `UDM_PORTABLE=1`) | `data\` cạnh tệp thực thi |
| Chỉ định riêng | Thư mục trong `UDM_DATA_DIR` |

Tệp tải về nằm trong thư mục tải đã cấu hình, thường là Downloads của Windows.
Portable chỉ chuyển dữ liệu ứng dụng, **không** chuyển tệp tải về. Cả hai
marker `UDM.portable` và `udm.portable` (viết thường, bản cũ) đều được chấp nhận.
Cơ sở dữ liệu là `udm.redb` ở schema 5; log là `logs\udm.log`; chuyển tải từ
trình duyệt lưu thêm tệp trong `handoff\`. Lần chạy đầu của 0.5.0 chuyển thư
mục dữ liệu `udm` hoặc `quget` cũ sang `UDM` và mở store ở schema 5. Lượt tải
và cài đặt được giữ. UDM 0.4.0 không mở được store schema 5, nên hãy giữ một
bản sao thư mục đó nếu bạn có thể cần quay lại. Tên biến môi trường cũ vẫn
dùng được. Đọc [vận hành và sao lưu](docs/OPERATIONS.md) trước khi di chuyển
dữ liệu.

## Dòng lệnh

`UDM-cli` chạy cùng engine Usagi mà không cần giao diện:

```powershell
UDM-cli get https://example.com/file.iso --segments 8
UDM-cli probe https://example.com/file.iso
UDM-cli import urls.txt
UDM-cli list
UDM-cli settings --list
UDM-cli settings segments_per_task=12
UDM-cli doctor
UDM-cli queue create Work --cap 2
UDM-cli queue list
UDM-cli queue start Work
UDM-cli queue stop Work
```

Chạy `UDM-cli --help` để xem lệnh và `UDM-cli <lệnh> --help` để xem tùy chọn.
`queue` còn có `add` (một URL ở trạng thái tạm dừng) và `reorder`. Lần
`queue create` đầu tiên bật hàng đợi có quản lý và tạo hàng tên Main; các
tác vụ đã có trong danh sách giữ nguyên chỗ. Các lệnh này chỉ sửa hàng đợi.
Chúng không truyền dữ liệu và không điều khiển cửa sổ UDM đang chạy.
`UDM-cli watch` mới thực hiện việc truyền. Cửa sổ chưa có màn hình hàng đợi,
lịch hay giới hạn tốc độ trong 0.5.0 (các mục menu đó luôn tắt).

Ứng dụng và CLI không mở cùng một cơ sở dữ liệu được, nên hãy thoát UDM từ
khay trước khi dùng CLI trên dữ liệu đó.

## Yêu cầu hệ thống

- **Windows 11 x64.**
- **Cần duyệt quản trị một lần, chỉ cho kiểu cài mặc định.** Mặc định bộ
  cài cài cho mọi người dùng, vào `%PROGRAMFILES%\UDM`. Chạy với
  `/PERUSER` để cài theo từng người dùng vào `%LOCALAPPDATA%\Programs\UDM`
  mà không cần quyền quản trị; bản thân ứng dụng chạy không cần quyền
  quản trị trong mọi trường hợp.

## Cập nhật

UDM tự kiểm tra cập nhật: một lần lúc khởi động và mỗi 6 giờ khi đang chạy, cũng
như khi bạn bấm **Kiểm tra cập nhật**. Kiểm tra mặc định bật. Mỗi lần kiểm tra đọc
`version.json` từ [GitHub](https://github.com/iamcino/udm/releases) và
[GitLab](https://gitlab.com/cino-group/udm/-/releases) cùng lúc, rồi lấy
`latestWinVersion` chấp nhận được mới nhất. User-Agent của yêu cầu là
`UDM/<phiên bản>` và không gửi gì thêm. Nếu có bản mới hơn, Áp dụng tải zip
portable và tệp `.sha256` của nó, kiểm tra mã băm, và chỉ nhận các chương trình
khi chữ ký khớp pin đã ghim. **Việc áp dụng bản cập nhật luôn là thao tác Áp
dụng rõ ràng của bạn** - không cài đặt gì cho tới khi bạn bấm, và cài đặt, lịch
sử cùng tệp tải về vẫn được giữ.

Tắt kiểm tra bằng **Cài đặt › Bật kiểm tra cập nhật**, hoặc
`UDM-cli update checks off`. Tắt kiểm tra sẽ ngăn các lần kiểm tra mới bắt đầu;
một lần kiểm tra đang chạy sẽ hoàn tất. Khi kiểm tra tắt, không lần kiểm tra mới
nào mở socket cập nhật. Bạn vẫn có thể tự cài bản mới đè lên bản cũ từ các trang
phát hành. `UDM-cli update pin` chỉ in pin chữ ký đã ghim và không dùng mạng.
Mỗi bản phát hành cũng kèm báo cáo `virustotal-<tag>.json` (ví dụ
`virustotal-v0.1.0.json`) dẫn tới kết quả quét VirusTotal của bộ cài đã phát hành.

## Hỏi đáp

**UDM có thu thập dữ liệu không?**
Không. Không phân tích, quảng cáo hay báo lỗi từ xa. UDM kết nối tới máy chủ của
các lượt tải bạn tạo và, để kiểm tra cập nhật, tới hai máy chủ phát hành (chỉ
`version.json` - xem [Cập nhật](#cập-nhật)). Log và URL tải nằm trên máy bạn nhưng
có thể chứa thông tin nhạy cảm, hãy xem lại trước khi chia sẻ. Xem
[chính sách quyền riêng tư](docs/PRIVACY.md).

**Đây có phải ứng dụng torrent hay công cụ lấy video không?**
Không. UDM tải tệp từ liên kết HTTP và HTTPS. Chuyển tải từ trình duyệt chỉ gửi URL
cho UDM, không sao chép phiên đăng nhập của bạn.

**Sao có lượt tải lại bắt đầu lại từ đầu?**
UDM chỉ dùng lại byte đã lưu khi máy chủ chứng minh tệp không đổi. Chỉ có ETag yếu
hoặc ngày Last-Modified thì chưa đủ.

**Gỡ cài đặt thế nào?**
Tắt **Khởi động cùng Windows** và hủy đăng ký host trình duyệt nếu đã bật, thoát UDM
từ khay, rồi vào **Cài đặt › Ứng dụng › UDM › Gỡ cài đặt**. Trình gỡ giữ lại dữ liệu
ứng dụng và tệp tải về. Bản portable chỉ cần xóa sau các bước trên. Xem
[hướng dẫn gỡ bỏ](docs/OPERATIONS.md#removing-udm).

## Xử lý sự cố

### Cảnh báo của Windows và phần mềm diệt virus

Các bản phát hành UDM có chữ ký số, nhưng bằng chứng chỉ riêng của dự án chứ không
phải chứng chỉ thương mại, nên lần đầu Windows có thể hiện "Windows protected your
PC" hoặc "Unknown publisher". Bấm **More info › Run anyway**. Để chắc bản tải là thật:

- **Chỉ tải** từ trang phát hành chính thức trên [GitHub](https://github.com/iamcino/udm/releases) hoặc [GitLab](https://gitlab.com/cino-group/udm/-/releases).
- **Kiểm tra chữ ký:** mở PowerShell trong thư mục chứa tệp và chạy
  `(Get-AuthenticodeSignature .\UDM.exe).SignerCertificate.Thumbprint`.
  Kết quả phải là `9FEE47A048EB37ABD97751E89DD750F75A38C5D4`
  (chứng chỉ ở [docs/signing/UDM-codesign.cer](docs/signing/UDM-codesign.cer)).
- **Kiểm tra mã băm** với `SHA256SUMS.txt` của cùng bản phát hành.

### Thêm trợ giúp

[Vận hành](docs/OPERATIONS.md) hướng dẫn sao lưu, khôi phục sau khi ứng dụng bị
tắt đột ngột hoặc lượt tải bị gián đoạn, khôi phục chuyển tải trình duyệt và các
lỗi thường gặp.

## Giới hạn hiện tại

- Cửa sổ chưa quản lý hàng đợi, lịch hay giới hạn tốc độ trong 0.5.0. Các mục
  menu đó luôn tắt. Hàng đợi có tên là tính năng dòng lệnh (xem trên). Engine
  có thể áp một ngân sách byte đã lưu cho cả ứng dụng, một hàng đợi, hoặc một
  lượt tải; khi chưa lưu ngân sách, việc truyền chạy như không có giới hạn.
  Chưa có lệnh hay mục cài đặt nào ghi ngân sách đó. Lịch bật/tắt hàng đợi và
  tự thử lại thành viên hàng đợi bị lỗi chỉ là module trong engine: 0.5.0
  không lưu lịch và vòng tải đang chạy không gọi chúng.
- Không có torrent. Lấy media không có trong 0.5.0 (dự kiến ở 0.6.0).
- Đoạn tải là yêu cầu đồng thời, không phải kết nối vật lý: HTTP/2 và HTTP/3 có
  thể ghép nhiều đoạn trên một kết nối.
- Kiểm tra cập nhật chạy lúc khởi động và mỗi 6 giờ, nhưng việc áp dụng bản cập
  nhật luôn là thủ công; không cài đặt âm thầm. Chưa dùng IPv4 và IPv6 cùng lúc
  và chưa chia một lượt tải qua nhiều họ địa chỉ.

## Dành cho nhà phát triển

UDM viết bằng Rust với giao diện [Slint](https://slint.dev), chia thành các crate:
`usagi` (`crates/core`, engine), `udm-gui` (`crates/gui`, ứng dụng), `udm-cli`
(`crates/cli`) và `udm-host` (`crates/host`, native messaging host cho trình duyệt, tệp `UDM-host.exe`).

```
 Tiện ích trình duyệt ── Native Messaging ──► UDM-host
                                                 │ named pipe theo người dùng
                                                 ▼
 UDM.exe (giao diện Slint, khay) ──────► Engine Usagi ◄─── UDM-cli.exe (khi CSDL rảnh)
                                                 │
                         ┌───────────────────────┼───────────────────────┐
                         ▼                       ▼                       ▼
                    HTTP/3 · HTTP/2          udm.redb            .udm.part → tệp hoàn tất
                    · HTTP/1.1
```

| Bạn muốn… | Tài liệu |
|---|---|
| Build ứng dụng, bộ cài và bản phát hành | [Hướng dẫn build](docs/BUILD.md) |
| Hiểu các crate, lưu trữ và IPC | [Kiến trúc](docs/ARCHITECTURE.md) |
| Theo dõi từ URL đến tệp hoàn tất | [Engine Usagi](docs/ENGINE.md) |
| Hiểu giao diện | [Thiết kế](docs/DESIGN.md) |
| Chạy, sao lưu hoặc xử lý sự cố UDM | [Vận hành](docs/OPERATIONS.md) |
| Tìm tiêu chuẩn và dự án nền tảng | [Tham khảo](docs/REFERENCES.md) |

## Giấy phép và ghi công

Copyright (c) 2026 UDM contributors

UDM là phần mềm tự do, mã nguồn mở, cấp phép kép [MIT OR Apache-2.0](LICENSE).
Giao diện dùng [Slint](https://slint.dev) theo Slint Royalty-free License 2.0,
[thư viện cino-ui đi kèm](crates/gui/vendor/cino-ui/LICENSE) và phông
[Be Vietnam Pro](crates/gui/vendor/cino-ui/ui/fonts/OFL.txt) (SIL OFL 1.1). Các thư
viện Rust giữ giấy phép riêng.

UDM được cung cấp "nguyên trạng", không kèm bảo đảm. Chỉ tải những tệp bạn có
quyền tải.
