======================================================================
   AUTO YOUTUBE STUDIO — HƯỚNG DẪN CÀI ĐẶT NHANH (WINDOWS 10/11)
======================================================================

1. CÁCH CÀI ĐẶT 1-CLICK (DỄ NHẤT)
----------------------------------------------------------------------
  - Giải nén toàn bộ file ZIP vào một thư mục bất kỳ.
  - Nhấp đúp chuột vào file:
        Install-AutoYouTubeStudio.bat
  - Chờ trình cài đặt tự động tải và cấu hình toàn bộ môi trường
    (khoảng 2 - 5 phút tùy tốc độ mạng).

  Trình cài đặt sẽ tự động kiểm tra và cài đủ mọi thành phần cần thiết:
    [1] Node.js LTS (>= v18 / mới nhất v22+)
    [2] FFmpeg (xử lý âm thanh & video)
    [3] Antigravity CLI (`agy`) — AI tạo kịch bản & tự code cảnh Remotion
    [4] Ứng dụng Auto YouTube Studio + Remotion Template + CIT Voice nhúng
    [5] Các gói thư viện Remotion + Headless Chromium (dựng video 16:9 & 9:16)
    [6] Môi trường CIT Voice Studio chạy ngầm nội bộ (Python 3.12 + ONNX qua uv)
    [7] Biểu tượng ngoài Desktop & Start Menu

2. CẤU HÌNH LẦN ĐẦU (CHỈ 2 BƯỚC LÀ CHẠY!)
----------------------------------------------------------------------
  Sau khi cài xong:
    - Bước 1: Mở Terminal/PowerShell chạy lệnh `agy` 1 lần để đăng nhập
              tài khoản Google (không cần Gemini API Key).
    - Bước 2: Mở Auto YouTube Studio -> vào mục "Cài đặt" (Settings) ->
              chọn file YouTube OAuth JSON (hoặc kết nối TikTok).
    - CIT Voice Studio sẽ TỰ ĐỘNG chạy ngầm bên trong ứng dụng, không
      cần mở phần mềm giọng đọc ở ngoài.

  Sau đó vào "Kế hoạch Series" -> tạo kế hoạch -> bấm chạy tự động!

3. NÂNG CẤP PHIÊN BẢN MỚI
----------------------------------------------------------------------
  - Khi có phiên bản mới, chỉ cần chạy lại Install-AutoYouTubeStudio.bat.
  - Trình cài đặt LUÔN giữ nguyên thư mục data\ (chứa auto_youtube.db,
    API keys, kế hoạch series, credentials\) và thư mục output\.

4. GỠ CÀI ĐẶT (UNINSTALL)
----------------------------------------------------------------------
  - Mở Start Menu -> Auto YouTube Studio -> "Gỡ cài đặt Auto YouTube Studio"
    hoặc chạy file Uninstall-AutoYouTubeStudio.bat trong thư mục cài đặt:
        %LOCALAPPDATA%\AutoYouTubeStudio
  - Trình gỡ cài đặt sẽ hỏi bạn muốn GIỮ LẠI hay XÓA dữ liệu cá nhân.

5. TÙY CHỌN DÒNG LỆNH NÂNG CAO (CHO KỸ THUẬT VIÊN)
----------------------------------------------------------------------
  powershell -ExecutionPolicy Bypass -File install.ps1 [tham số]
    -InstallDir "D:\AutoYouTubeStudio"   Đổi thư mục cài đặt
    -SkipCitVoice                        Bỏ qua bước CIT Voice Studio
    -NoLaunch                            Không tự mở app sau khi cài
    -Quiet                               Cài không hỏi xác nhận
======================================================================
