# Checklist thực hiện

Chỉ tick bằng chứng đã có. Dòng con là tiêu chí trong task, không cộng thêm vào tổng task. Trước code xác nhận milestone, sau code thực hiện gate của repo và cập nhật PLAN nếu milestone được giao.

## U0-01 · Repository Discovery · DONE

- [x] Đối chiếu HEAD và index source, xác nhận 4 crate
- [x] 10 tab, 138 điểm có nguồn
- [x] Bằng chứng T20 · source.csv, render.csv, 01 và 03

## U1-01 · Agent Skills · PARTIAL

- [ ] So hash, thử load trong Neon và Claude không gửi source
- [ ] 5 skill xác nhận từng CLI hoặc ghi giới hạn
- [ ] Bằng chứng T20 + skills/list · ghi ảnh, log sạch và giới hạn
- [x] Cài cục bộ và xác nhận Codex nhận đủ năm skill

## U2-01 · Reference Research · DONE

- [x] So 8 sản phẩm theo thao tác và chi phí
- [x] Mỗi hàng có nguồn và tradeoff
- [x] Bằng chứng Review 08 · 08

## U3-01 · UI/UX Audit · PARTIAL

- [ ] Bổ sung native Wayland và desktop thật, so F01–20
- [ ] Ghi rõ pass, fail và unknown theo thiết bị
- [ ] Bằng chứng T01–T19 · ghi ảnh, log sạch và giới hạn
- [x] Inventory, ba hướng thiết kế, walkthrough, desktop ảo và bộ đo trong 14

## U4-01 · Design Direction · PROPOSED

- [ ] So A/B/C với cùng nội dung thử và chiều rộng
- [ ] Có lý do, phạm vi và ngoại lệ được duyệt
- [ ] Bằng chứng T02,T08,T09 · ghi ảnh, log sạch và giới hạn

## U5-01 · Design System · PLANNED

- [ ] Thêm semantic alias, kiểm cả nền sáng tối, giữ ANSI
- [ ] Không cắt glyph, contrast đạt mục tiêu
- [ ] Bằng chứng T06,T16,T17 · ghi ảnh, log sạch và giới hạn

## U6-01 · Component Library · PLANNED

- [ ] Trích Button, Field và Surface, thử 2 caller trước
- [ ] Click và keyboard cùng đích, owner giữ state
- [ ] Bằng chứng T07,T16,T17 · ghi ảnh, log sạch và giới hạn

## U7-01 · Main Window · PLANNED

- [ ] Tách slot shell nhưng giữ entity và CSD
- [ ] Không restart job khi đổi route
- [ ] Bằng chứng T01,T02,T04,T18 · ghi ảnh, log sạch và giới hạn

## U8-01 · Title Bar & Tabs · PLANNED

- [ ] Overflow + nhãn accessible, tách drag với hit
- [ ] 1100 tới đủ 10 tab, Alt+digit ổn định
- [ ] Bằng chứng T02,T07 · ghi ảnh, log sạch và giới hạn

## U9-01 · Sidebar · PLANNED

- [ ] Thêm rail theo snapshot, áp khung list/detail cho sáu công cụ, giữ action riêng
- [ ] Switch không unload, không poll ẩn hay mất filter
- [ ] Bằng chứng T04,T13–T15,T18 · ghi ảnh, log sạch và giới hạn

## U10-01 · Terminal Pane · PLANNED

- [ ] Tách header, tab overflow, reuse splitter. Không bọc lại canvas
- [ ] Đổi group không nhầm đích, IME và FIFO nguyên vẹn
- [ ] Bằng chứng T03–T07 · ghi ảnh, log sạch và giới hạn

## U11-01 · Multi-Agent UX · PLANNED

- [ ] Row chung và explicit target, phân biệt Open và Launch
- [ ] 2 Agy trùng tên phân biệt, không double launch
- [ ] Bằng chứng T08,T14 · ghi ảnh, log sạch và giới hạn

## U12-01 · Shared Memory · PLANNED

- [ ] Một panel, các chế độ ở 11. Tách health khỏi sync, không sửa receipt
- [ ] Không grant ngầm, clear state, revoke tới được, ghi F01 riêng
- [ ] Bằng chứng T09–12,T19 · ghi ảnh, log sạch và giới hạn

## U13-01 · Command Palette · PLANNED

- [ ] Registry action typed bọc handler cũ. Duyệt chord trước nối
- [ ] Không route phím gõ shell, Esc trả focus
- [ ] Bằng chứng T07,T10,T14 · ghi ảnh, log sạch và giới hạn

## U14-01 · Settings · PLANNED

- [ ] Form theo hàng và lỗi inline. Giữ toàn bộ preset và reset
- [ ] Save lỗi còn draft, restart giữ giá trị đã lưu
- [ ] Bằng chứng T16,T17 · ghi ảnh, log sạch và giới hạn

## U15-01 · Dialogs & Notifications · PLANNED

- [ ] Xác nhận theo đích, local error và focus return, dùng lại cho mọi mutation rủi ro
- [ ] Hủy không tác dụng phụ. Denied không hiện empty
- [ ] Bằng chứng T01,T07,T11,T15,T19 · ghi ảnh, log sạch và giới hạn

## U16-01 · Onboarding · PLANNED

- [ ] CTA từ empty gọi handler sẵn có, phân biệt Missing và disabled
- [ ] Shell dùng được khi không có provider, sharing tắt
- [ ] Bằng chứng T01,T08,T19 · ghi ảnh, log sạch và giới hạn

## U17-01 · Performance · PLANNED

- [ ] Đo lại trước khi tối ưu. Theo dõi invalidation và leak
- [ ] Không tăng liên tục và không notify terminal khi chỉ đổi selection
- [ ] Bằng chứng T18,T03 · ghi ảnh, log sạch và giới hạn

## U18-01 · Visual QA · PLANNED

- [ ] Chụp after cùng fixture và đánh giá từng cặp. Sửa từng finding
- [ ] Đủ matrix và không có blocker chưa xử lý
- [ ] Bằng chứng T01–T19 · ghi ảnh, log sạch và giới hạn

## U19-01 · Cleanup · PLANNED

- [ ] Trace caller và chỉ xóa nhánh không còn dùng. Không đụng migration
- [ ] Không dependency mới, không dead code, mỗi file đạt giới hạn
- [ ] Bằng chứng T20,T04,T10 · ghi ảnh, log sạch và giới hạn

## U20-01 · Final Review · PLANNED

- [ ] Build release, full gate và so ảnh. Bàn giao Codex review độc lập
- [ ] Không che lỗi baseline, mọi ngoại lệ có owner, commit và bằng chứng
- [ ] Bằng chứng T01–T20 · ghi ảnh, log sạch và giới hạn
