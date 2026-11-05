# Garen — Windows VM preflight và bắt đầu công việc

2026-11-05. Owner sẽ cấp VM; chưa được xác nhận đã dùng được. Đọc dispatch mới
agent-work-dispatch-windows-vm-2026-11-05.md trước mọi source claim.

## G0 — xác nhận thật, không tự cài/chỉnh security để vượt lỗi

1. Ghi Windows edition/build/architecture, standard-user/elevation status, CPU,
   vCPU/RAM/disk, display resolution/scaling, VM renderer và remote interaction.
   Windows 11 x64 là mục tiêu; VM khác thì ghi giới hạn, không đổi tên môi trường.
2. Xác nhận có terminal/cargo/MSVC/SDK thực thi được và có quyền truy cập GUI.
   Ghi rustc/cargo/toolchain, Slint lock version (hiện 1.18.1), target MSVC. Baseline
   rust-version >=1.92 theo manifest; không tự thay OS/toolchain hoặc trust store.
3. Có checkout GitHub private, fetch, branch/SHA/tree, root notes latest; credentials
   không in ra log. Không chạy source chưa biết hoặc assume có U1 local branch.
4. Dùng fixture/data/download dir riêng, không DB/download cá nhân. Run core+GUI
   tests và dual Slint build theo baseline hiện tại; regenerate nếu .slint đổi.
   Ghi failure cụ thể, không sửa engine chỉ để hết lỗi môi trường.
5. Native GUI screenshot thực sự xem được, thao tác keyboard/mouse được; app đã
   chạy không chứng minh resize/focus/IME hoặc clean install đã PASS. Tool UI
   automation không được bypass antivirus/firewall/security/privacy prompts.
6. Ghi IPv4/IPv6/UDP/H3/Chrome/Firefox có sẵn và version; không tự bật/tắt adapter,
   route, proxy, firewall hoặc install extension/cert. Thiếu thì ghi NOT RUN,
   nêu fixture nào có thể chạy. Loopback không chứng minh WAN routing throughput.
7. Inno/NSIS/build signing tools: inventory, không tự sign/import root. Package
   smoke cần clean snapshot/user và data isolation; xin đúng setup còn thiếu,
   không mặc định reset VM xóa dữ liệu của người khác.

Báo cáo G0 trong review-artifacts/garen-vm-readiness-<date>.md, đăng ký cleanup
manifest; note commit/capabilities và các NOT RUN. Không gọi VM ready nếu chỉ
thấy screenshot. Owner gửi access thì Garen tự thực hiện; Codex chưa chạy VM.

## G1 — task code đầu sau U1 handoff và ownership

Đọc Darius U1 review handoff và resize/Clear finished gate. Source U1 0a41cca
chỉ local, chưa remote; chờ source baseline hợp lệ. Không reimplement U1 từ lời
mô tả hoặc tạo source branch từ stale main rồi coi U1 đã merge.

- Input toolbar nhận phần width còn lại, không công thức root.width trừ constant
  trong khi selected/bulk controls còn cần chỗ. Với min-width hiện tại, bố trí
  bulk actions riêng nếu cần. Clear finished vẫn label rõ, luôn click/focus được.
- Không clip control để qua screenshot, không tăng min-window để né issue;
  preserve native edge/corner resize, snap, maximize/restore, cino native frame.
- Test min/normal/maximized, DPI 100–200%, EN/VI, light/dark; selected 0/1/n,
  armed Remove, filter dài, detail mở/đóng. Header drag/fit và horizontal scroll
  không regress. Clear finished chỉ remove Completed không delete file.
- Compile cả hai paths + regenerate strict UTF-8/relative includes, core/GUI tests,
  native candidate/screenshot. Nếu không thật sự chạy, ghi NOT RUN.

Garen code → Darius independent review; Codex review/integrate. Chưa merge hoặc
release. Chỉ làm package G2 sau handoff, với contract category đã có và bổ sung
route/.part/explicit-path design được Codex chốt.
