# Garen — Category và lưu tự động vào subfolder

Yêu cầu mới 2026-11-05; xem pre-release-expansion-plan cùng thư mục.
Chưa claim source trong lúc Codex đang làm U1. Sau handoff, tạo branch riêng từ
baseline đã tích hợp, ghi ownership trong notes. Darius review, Codex rà logic
path/rename/checkpoint. Không triển khai extension/updater trong commit này.

## Hành vi

- Một option phân loại tự động, mặc định tắt cho config hiện có. Bật từ Settings;
  root là thư mục tải mặc định. Add preview thể hiện đúng đường dẫn có category.
- Category khởi đầu: Documents, Music, Videos, Images, Archives, Programs, Disk
  images, Other. UI EN/VI; folder IDs/tên vật lý ổn định qua đổi language.
- Rule theo extension không phân biệt hoa/thường, hỗ trợ longest suffix .tar.gz,
  .tar.xz trước .gz; URL query/fragment không tham gia phân loại; không đuôi/không
  biết → Other. User sửa mapping/folder trong phạm vi base được validate, không
  lấy category bằng cách chạy file hay tải MIME để sniff.
- Tên sau sanitize được dùng để chọn category. Đối chiếu probe Content-Disposition
  với filename request/URL; phải chốt route trước khi claim .part/preallocate.
  Nếu metadata chưa có, ghi rõ policy provisional và thời điểm chốt; không đổi
  dest sau khi đã ghi byte. Không tự move task cũ/completed.
- Explicit dest_dir của GUI/CLI/browser thắng rule tự động. Không biến thư mục
  mặc định được UI tự điền thành explicit override khiến category luôn bị bỏ qua;
  phân biệt ý định user và default tại AddRequest adapter.
- Tạo folder khi cần; task lưu dest cuối đã chốt. Resume/restart/settings đổi không
  reroute .part. Collision theo policy engine hiện tại, không overwrite im lặng.
- Path traversal/absolute/UNC/ADS/device names/trailing dots, symlink/reparse escape
  phải validate theo policy; custom mapping không được tạo path ngoài root bằng
  dữ liệu website/extension. No broad permissions/admin changes.

## Files để điều tra (không xem danh sách là patch bắt buộc)

crates/core/src/config.rs; engine/mod.rs Engine::add và AddRequest;
engine/task.rs (probe/final filename/.part ownership); store records/settings
serde defaults/migration; GUI Add/Settings/state; CLI settings adapter.
Giữ URL/hash/Range correctness, không dùng file extension làm security verdict.

## Kiểm chứng meaningful

Cases: bật/tắt + legacy config; upper/multi-suffix/unknown/signed URL; explicit
folder; Content-Disposition khác URL; collision; create folder denied; resume sau
settings/rule/language đổi; reboot từ .part; path escape/reparse. Loopback download
với expected SHA-256 chứng minh bytes và final path. CLI/GUI cùng policy.
Native screenshot preview/Add/Settings EN/VI × dark/light; core/GUI tests + dual
Slint build/regeneration + native Windows candidate. Garen không có cargo/Windows
phải ghi NOT RUN, giao một checklist Darius, không claim PASS.

Bàn giao commit list, schema/config compatibility, test results/limits, hash/path
fixture, docs report mới vào cleanup manifest. Không release/tag/public.
