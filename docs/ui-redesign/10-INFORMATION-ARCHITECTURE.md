# Điều hướng đề xuất

```mermaid
flowchart LR
 title[Title bar / workspace / commands] --> rail[Sidebar optional]
 title --> main[Active route]
 rail --> alive[Live panes and attention]
 alive --> main
 main --> dev[Files · Git · Tasks · Docker · Ports · Review]
 main --> work[Home agents / Terminal groups]
 main --> admin[Agents / Settings]
 work --> side[Optional context inspector]
 admin --> side
 side --> read[Reader and conversations / preview]
 side --> share[Thread and explicit access / handoffs]
 side --> maintenance[Health / adapter / export]
 main --> status[Status and recovery]
```

**Giữ đường cũ.** R024 vẫn có Alt+1…0, Menu đổi nhãn hiển thị thành Settings nếu phù hợp. Sidebar chứa workspace thực và pane sống, không tự biến conversation lịch sử thành process. Files và Git vẫn sở hữu sidebar nghiệp vụ. Tại một thời điểm chỉ một bản ContextPanelView được gắn. Mở panel từ Agents hoặc terminal dùng cùng selection, không tự bật sharing.

**Luật thu hẹp đề xuất.** Tính theo viewport thực và số cột. Bảo toàn min pane theo C/layout.rs. Nếu thiếu chỗ, rút metric phụ rồi thu rail, sau đó inspector thành sheet có nút đóng. Khi 4 cột vẫn thiếu, đề nghị Grid hoặc zoom có lối quay lại. Không ép đổi layout đã lưu. 1100×650 và 1280×720 ưu tiên một vùng chính. 1366/1440 cho một rail nếu đủ. 1920/2560 cho hai vùng phụ nếu viewport thực cho phép.

**Focus.** Lưu trigger và pane ID khi mở overlay. Back/Esc chỉ pop lớp trên, nếu ID biến mất thì focus vùng điều hướng và yêu cầu chọn đích, không chuyển input sang pane đầu. Palette lọc action theo workspace, surface, focus, capability và availability. Không đưa body, terminal buffer hay command line vào index. Search files, documents, conversations và search output có semantics khác nhau, không hợp nhất nguồn dữ liệu.
