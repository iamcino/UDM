# Cài đặt, cập nhật và gỡ UDM

[English](INSTALL.md) · **Tiếng Việt** · [Mục lục](README.md)

UDM chạy trên Windows 11 bản 64 bit.

## Chọn bản tải

Tải từ [GitHub](https://github.com/iamcino/udm/releases/latest) hoặc [GitLab](https://gitlab.com/cino-group/udm/-/releases). Hai nơi có cùng một bộ tệp.

| Tệp | Dành cho |
|---|---|
| `UDM-<phiên bản>-setup.exe` | Hầu hết mọi người. Có lối tắt, tự cập nhật trong ứng dụng. |
| `UDM-<phiên bản>-portable.zip` | Chạy không cần cài. Giải nén vào thư mục bạn ghi được rồi mở `UDM.exe`. Dữ liệu nằm trong thư mục `data` ngay cạnh. |

Bộ cài là một cửa sổ với một nút. Ô **Cài cho mọi người dùng máy này** quyết định UDM nằm ở đâu:

- **Có chọn**: vào `Program Files`, cần quyền quản trị.
- **Không chọn**: vào thư mục cá nhân, không cần quyền quản trị. Cài bằng dòng lệnh thì thêm `/PERUSER`.

Máy đã có UDM thì bộ cài cập nhật ngay tại thư mục đó, giữ nguyên lượt tải và cài đặt.

## Khi Windows cảnh báo

UDM ký bằng chứng chỉ của riêng dự án nên lần đầu Windows có thể hiện "Windows protected your PC". Chọn **More info**, rồi **Run anyway**. Muốn chắc chắn thì kiểm tra tệp trước.

## Kiểm tra tệp đã tải

Mở PowerShell ở thư mục chứa tệp:

```powershell
(Get-AuthenticodeSignature .\UDM-*-setup.exe).SignerCertificate.Thumbprint
Get-FileHash .\UDM-*-setup.exe -Algorithm SHA256
```

- Dòng đầu phải là `9FEE47A048EB37ABD97751E89DD750F75A38C5D4`, khớp [chứng chỉ của dự án](signing/UDM-codesign.cer).
- Dòng sau phải khớp với tệp `SHA256SUMS.txt` đi kèm bản phát hành. Tệp đó có chữ ký Sigstore, kiểm tra được bằng `cosign verify-blob` với `SHA256SUMS.txt.sigstore.json`.

## Cập nhật

UDM tìm bản mới lúc khởi động và mỗi 6 giờ. Không có gì được cài cho đến khi bạn bấm **Cài bản mới** trong **Cài đặt > Cập nhật và dữ liệu**. Trước khi thay tệp, UDM kiểm tra mã SHA-256 và chữ ký. UDM cài cho mọi người thì Windows hỏi quyền quản trị trước.

Tiện ích trình duyệt cài từ cửa hàng thì trình duyệt tự cập nhật, thường chậm hơn cửa hàng vài giờ đến vài ngày.

## Chuyển sang máy khác hoặc sao lưu

1. Thoát hẳn UDM: bấm chuột phải vào biểu tượng ở khay, chọn **Thoát hẳn**.
2. Chép thư mục `%LOCALAPPDATA%\UDM` (bản portable: thư mục `data`).
3. Chép cả các tệp `.udm.part` đang tải dở trong thư mục tải xuống.

Lượt tải nhớ đường dẫn đầy đủ, nên tệp tải dở cần nằm đúng chỗ cũ mới tải tiếp được.

## Gỡ UDM

1. Tắt **Khởi động cùng Windows** trong **Cài đặt > Chung** nếu đang bật.
2. Gỡ trong **Windows Settings > Apps**. Bản portable thì xoá thư mục.
3. Gỡ tiện ích trong trình duyệt.

Trình gỡ giữ lại dữ liệu phòng khi bạn cài lại. Đánh dấu ô **Xoá cả danh sách tải và cài đặt** nếu không cần nữa.
