# Privacy Policy — Build Channel

**Ứng dụng / Application:** Build Channel (Auto YouTube Studio — Windows Desktop Application)  
**Ngày có hiệu lực / Effective Date:** `2026-12-10`  
**Cập nhật lần cuối / Last Updated:** `2026-12-10`

Chính sách Quyền riêng tư này (**Privacy Policy**) mô tả cách ứng dụng **Build Channel** ("chúng tôi" hoặc "Ứng dụng") xử lý, lưu trữ và bảo vệ dữ liệu của bạn khi bạn sử dụng phần mềm desktop trên Windows để lập kế hoạch kênh YouTube, tạo kịch bản AI, dựng video Remotion và đăng tải video thông qua **YouTube Data API v3**.

---

## 1. Kiến trúc Local-First (Local-First Architecture)

Build Channel được thiết kế theo kiến trúc **100% Local-First** chạy trực tiếp trên máy tính Windows của người dùng:

- **Không có máy chủ trung tâm (No Central Backend Server):** Build Channel **không** vận hành bất kỳ máy chủ đám mây nào để thu thập, đồng bộ, theo dõi hành vi (telemetry/analytics) hay lưu trữ dữ liệu cá nhân của bạn.
- **Lưu trữ hoàn toàn cục bộ (Strict Local Storage):** Toàn bộ dữ liệu ứng dụng — bao gồm kế hoạch chuỗi video (series plans), kịch bản, cấu hình, khóa API (API keys), mã thông báo OAuth (access token / refresh token) — được lưu trữ duy nhất trong cơ sở dữ liệu SQLite cục bộ tại `data/auto_youtube.db` trên thiết bị của bạn.
- **Tệp phương tiện cục bộ:** Toàn bộ tệp âm thanh, khung hình tạm và video MP4 đã kết xuất (rendered videos) được lưu trực tiếp trong thư mục `output/` trên máy tính của bạn.
- **Bảo mật hiển thị thông tin nhạy cảm:** Các khóa bí mật (Gemini API Key, YouTube Client Secret, OAuth tokens) được ẩn mặc định trong giao diện cài đặt và không bao giờ được ghi nguyên văn ra nhật ký hoạt động (Live Log).

---

## 2. Dữ liệu Google & YouTube API và Phạm vi Quyền (Google & YouTube API Data Usage)

Khi bạn chủ động kết nối tài khoản Google/YouTube của mình qua luồng xác thực **Google OAuth 2.0 Desktop Loopback** (`http://127.0.0.1:8765/oauth2callback`), Build Channel chỉ yêu cầu hai phạm vi quyền (OAuth scopes) tối thiểu sau:

| OAuth Scope | Mục đích sử dụng duy nhất (Sole Purpose) |
| --- | --- |
| `https://www.googleapis.com/auth/youtube.readonly` (`youtube.readonly`) | Xác thực tài khoản Google/YouTube và truy xuất tên kênh đang kết nối (`channels?part=snippet&mine=true`) để hiển thị chính xác kênh đích trong giao diện Ứng dụng. |
| `https://www.googleapis.com/auth/youtube.upload` (`youtube.upload`) | Tải lên các tệp video đã kết xuất cùng siêu dữ liệu (tiêu đề, mô tả, thẻ tags, chế độ hiển thị privacy status) và thiết lập hình thu nhỏ tùy chỉnh (custom thumbnails) lên kênh YouTube của bạn **chỉ theo yêu cầu rõ ràng của bạn**. |

**Nguyên tắc xử lý dữ liệu YouTube API:**
- Dữ liệu nhận được từ Google/YouTube APIs **chỉ** được sử dụng trực tiếp trên thiết bị của bạn để thực hiện các tác vụ đăng tải và quản lý kênh mà bạn khởi chạy.
- OAuth `access_token` và `refresh_token` được lưu cục bộ trong `data/auto_youtube.db` để duy trì phiên đăng nhập và tự động làm mới token khi hết hạn mà không cần gửi qua máy chủ bên thứ ba.
- Ứng dụng không đọc, thu thập hay sửa đổi dữ liệu người xem, bình luận, danh sách đăng ký hoặc bất kỳ dữ liệu nào ngoài phạm vi hai quyền nêu trên.

---

## 3. Chính sách Dữ liệu Người dùng của Dịch vụ Google API (Google API Services User Data Policy — Limited Use Disclosure)

Build Channel tuân thủ đầy đủ [Google API Services User Data Policy](https://developers.google.com/terms/api-services-user-data-policy), bao gồm các yêu cầu về Giới hạn Sử dụng (**Limited Use**):

> **Build Channel's use and transfer of information received from Google APIs to any other app will adhere to the [Google API Services User Data Policy](https://developers.google.com/terms/api-services-user-data-policy), including the Limited Use requirements.**

Cụ thể:
- Chúng tôi **không** chuyển giao dữ liệu người dùng Google cho bên thứ ba (ngoại trừ việc gửi trực tiếp từ máy của bạn tới API chính thức của Google/YouTube để hoàn tất tác vụ bạn yêu cầu).
- Chúng tôi **không** sử dụng dữ liệu thu thập từ Google APIs cho mục đích quảng cáo, tiếp thị lại (retargeting), phân tích hành vi người dùng, hoặc huấn luyện các mô hình AI/ML tổng quát.
- Con người không đọc hoặc truy cập dữ liệu người dùng Google của bạn vì mọi dữ liệu đều nằm hoàn toàn cục bộ trên máy tính cá nhân của bạn.

---

## 4. Dịch vụ Bên thứ ba & Thành phần Cục bộ (Third-Party Services & Local Components)

Trong quá trình sử dụng, Build Channel kết nối trực tiếp từ máy tính của bạn tới các dịch vụ bên thứ ba (do bạn tự cấu hình khóa API/tài khoản) hoặc chạy các thành phần cục bộ sau:

1. **Google & YouTube API Services:**
   - Khi bạn đăng nhập OAuth hoặc tải video/thumbnail lên YouTube, dữ liệu video và siêu dữ liệu được truyền trực tiếp từ thiết bị của bạn tới máy chủ chính thức của Google qua HTTPS.
   - Việc sử dụng chịu sự điều chỉnh của [Google Privacy Policy](https://policies.google.com/privacy) và [YouTube Terms of Service](https://www.youtube.com/t/terms).
2. **Google Gemini AI (User-Supplied API Key / Local CLI):**
   - Dùng để tạo kế hoạch series và kịch bản video khi bạn kích hoạt tính năng tạo nội dung AI bằng khóa Gemini API cá nhân hoặc công cụ Gemini CLI cục bộ.
   - Chỉ nội dung prompt/chủ đề bạn nhập được gửi trực tiếp tới Google Gemini API; Build Channel không bao giờ gửi dữ liệu OAuth token của YouTube tới Gemini.
   - Tham khảo thêm tại [Google Privacy Policy](https://policies.google.com/privacy) và [Gemini API Terms of Service](https://ai.google.dev/gemini-api/terms).
3. **CIT Voice Studio TTS (Local Text-to-Speech):**
   - Dịch vụ tổng hợp giọng nói chạy cục bộ trên máy tính của bạn (hoặc Windows SAPI cục bộ) để chuyển đổi kịch bản thành tệp âm thanh thuyết minh mà không cần gửi kịch bản lên máy chủ trung gian của Build Channel.
4. **Redis cục bộ (Optional Local Redis):**
   - Thành phần tùy chọn chạy hoàn toàn trên máy cục bộ (localhost) nếu bạn bật cấu hình hàng đợi/bộ nhớ đệm cục bộ; không chia sẻ dữ liệu ra ngoài mạng internet.

---

## 5. Lưu trữ Dữ liệu & Thu hồi Quyền truy cập (Data Retention & Revoking Access)

Bạn có toàn quyền kiểm soát và xóa bỏ dữ liệu của mình bất kỳ lúc nào:

1. **Thu hồi quyền truy cập Google / YouTube OAuth (Revoking Access):**
   - Bạn có thể ngắt kết nối và thu hồi toàn bộ quyền đã cấp cho Build Channel bất cứ lúc nào thông qua trang quản lý quyền bảo mật của Google tại:  
     **[https://myaccount.google.com/permissions](https://myaccount.google.com/permissions)**
   - Sau khi thu hồi, mọi mã thông báo OAuth lưu trên máy tính của bạn sẽ ngay lập tức mất hiệu lực và Build Channel không thể truy cập kênh YouTube của bạn nữa.
2. **Xóa toàn bộ dữ liệu cục bộ (Local Data Deletion):**
   - Xóa tệp cơ sở dữ liệu cục bộ `data/auto_youtube.db` (cùng các tệp WAL/SHM đi kèm nếu có) để xóa vĩnh viễn toàn bộ kế hoạch, kịch bản, API keys và OAuth tokens.
   - Xóa thư mục `output/` để gỡ bỏ toàn bộ video và tệp âm thanh đã kết xuất.
   - Gỡ cài đặt ứng dụng Build Channel khỏi máy tính Windows của bạn nếu không còn nhu cầu sử dụng.

---

## 6. Không Bán Dữ liệu (No Sale of Data)

Build Channel **không bao giờ** bán, cho thuê, trao đổi hoặc chia sẻ dữ liệu cá nhân, nội dung sáng tạo, khóa API hay mã thông báo OAuth của bạn cho bất kỳ bên môi giới dữ liệu, mạng quảng cáo hay tổ chức bên thứ ba nào.

---

## 7. Quyền riêng tư của Trẻ em (Children's Privacy)

Build Channel không hướng đến người dùng dưới 13 tuổi (hoặc độ tuổi tối thiểu theo quy định pháp luật tại quốc gia của bạn). Chúng tôi không cố ý thu thập thông tin cá nhân từ trẻ em.

---

## 8. Thay đổi Chính sách Quyền riêng tư (Changes to This Privacy Policy)

Chúng tôi có thể cập nhật Chính sách Quyền riêng tư này theo thời gian để phản ánh các cải tiến kỹ thuật hoặc yêu cầu tuân thủ mới từ Google/YouTube API. Ngày có hiệu lực (`Effective Date`) ở đầu tài liệu sẽ luôn thể hiện phiên bản mới nhất.

---

## 9. Thông tin Liên hệ (Contact Information)

Nếu bạn có bất kỳ câu hỏi nào về Chính sách Quyền riêng tư này, cách xử lý dữ liệu hoặc yêu cầu hỗ trợ liên quan đến xác minh Google OAuth / YouTube API Services, vui lòng liên hệ:

- **Ứng dụng:** Build Channel (Auto YouTube Studio)
- **Email hỗ trợ / Privacy Contact:** `support@yourdomain.com` *(cập nhật bằng địa chỉ email liên hệ chính thức của nhà phát hành trước khi gửi Google OAuth Verification)*
- **Tài liệu liên quan:** [Terms of Service — Build Channel](./terms-of-service.md)
