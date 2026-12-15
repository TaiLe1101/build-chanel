# Terms of Service — Build Channel

**Ứng dụng / Application:** Build Channel (Auto YouTube Studio — Windows Desktop Application)  
**Ngày có hiệu lực / Effective Date:** `2026-12-10`  
**Cập nhật lần cuối / Last Updated:** `2026-12-10`

Chào mừng bạn đến với **Build Channel**. Bằng việc cài đặt, mở hoặc sử dụng ứng dụng desktop **Build Channel** ("Dịch vụ" hoặc "Ứng dụng"), bạn đồng ý bị ràng buộc bởi các Điều khoản Dịch vụ này (**Terms of Service**). Nếu bạn không đồng ý với bất kỳ điều khoản nào dưới đây, vui lòng ngừng sử dụng Ứng dụng.

---

## 1. Chấp nhận Điều khoản & Mô tả Dịch vụ (Acceptance of Terms & Description of Service)

**Build Channel** là công cụ studio sáng tạo nội dung chạy cục bộ (**local-first Windows desktop application**) hỗ trợ nhà sáng tạo nội dung:

- Lập kế hoạch chuỗi video (series planning) và lịch đăng tải theo ngày.
- Tạo kịch bản, tiêu đề, mô tả và thẻ SEO thông qua dịch vụ AI do người dùng tự cấu hình (Google Gemini API / CLI).
- Tổng hợp giọng đọc cục bộ (CIT Voice Studio TTS / Windows SAPI) và dựng video đồ họa chuyển động (Remotion / FFmpeg) ngay trên máy tính cá nhân.
- Tải video và hình thu nhỏ (custom thumbnails) trực tiếp lên kênh YouTube của chính người dùng thông qua **YouTube Data API v3**.

Build Channel hoạt động như một phần mềm công cụ độc lập trên máy cục bộ của bạn và **không** có liên kết, tài trợ hay chứng thực bởi Google LLC hoặc YouTube.

---

## 2. Tuân thủ Điều khoản Dịch vụ của YouTube (YouTube Terms of Service Compliance)

Build Channel sử dụng **YouTube API Services** để hỗ trợ kết nối kênh và đăng tải video theo yêu cầu của bạn. Khi sử dụng các tính năng liên quan đến YouTube trong Build Channel, bạn xác nhận và đồng ý bị ràng buộc bởi:

- **Điều khoản Dịch vụ của YouTube (YouTube Terms of Service):** [https://www.youtube.com/t/terms](https://www.youtube.com/t/terms)
- **Nguyên tắc Cộng đồng của YouTube (YouTube Community Guidelines):** [https://www.youtube.com/howyoutubeworks/policies/community-guidelines/](https://www.youtube.com/howyoutubeworks/policies/community-guidelines/)
- **Chính sách Quyền riêng tư của Google (Google Privacy Policy):** [https://policies.google.com/privacy](https://policies.google.com/privacy)

Bạn cam kết rằng toàn bộ kịch bản, giọng đọc, hình ảnh, hình thu nhỏ, siêu dữ liệu và video do bạn tạo hoặc đăng tải thông qua Build Channel đều tuân thủ nghiêm ngặt Điều khoản Dịch vụ và Nguyên tắc Cộng đồng của YouTube. Bạn không được sử dụng Ứng dụng để phát tán thư rác (spam), nội dung gây hiểu lầm, vi phạm bản quyền, lừa đảo hoặc bất kỳ hành vi tự động hóa trái phép nào bị YouTube cấm.

---

## 3. Trách nhiệm của Người dùng (User Responsibilities)

Khi sử dụng Build Channel, bạn chịu hoàn toàn trách nhiệm về:

1. **Bảo mật Khóa API & Thông tin Xác thực (API Keys & Credentials):**
   - Bạn tự đăng ký, quản lý và bảo mật khóa API cá nhân (Google Gemini API Key, Google Cloud OAuth Client ID / Client Secret) cũng như bảo vệ thiết bị Windows nơi lưu trữ tệp cơ sở dữ liệu `data/auto_youtube.db`.
   - Bạn chịu trách nhiệm về mọi chi phí phát sinh (nếu có) từ nhà cung cấp API bên thứ ba do bạn tự kết nối.
2. **Quyền sở hữu Nội dung & Tuân thủ Bản quyền (Content Ownership & Copyright Compliance):**
   - Bạn giữ **100% quyền sở hữu** đối với mọi kế hoạch, kịch bản, tệp âm thanh, hình thu nhỏ và video mà bạn tạo ra bằng Build Channel.
   - Bạn có trách nhiệm đảm bảo mọi tài nguyên sử dụng trong video (văn bản, âm thanh, nhạc nền, hình ảnh, phông chữ) đều hợp pháp và không xâm phạm quyền sở hữu trí tuệ hoặc quyền riêng tư của bên thứ ba.
3. **Kiểm duyệt Trước khi Xuất bản (Review Before Publishing):**
   - Nội dung do AI tạo ra có thể chứa sai sót về thông tin, ngữ cảnh hoặc chính tả. Bạn có trách nhiệm xem xét, chỉnh sửa và phê duyệt kịch bản, siêu dữ liệu (tiêu đề, mô tả, tags, chế độ công khai/riêng tư) trước khi đăng tải công khai lên YouTube.
4. **Kiểm thử bằng Chế độ Dry-Run (Dry-Run Testing):**
   - Trước khi chạy quy trình tự động hóa thực tế, bạn được khuyến nghị sử dụng chế độ **Dry-Run** tích hợp sẵn trong Build Channel để kiểm tra đầu ra âm thanh, chất lượng video kết xuất cục bộ và luồng xử lý mà không tiêu tốn hạn mức (quota) YouTube Data API v3 hoặc đăng tải nhầm lên kênh thật.
5. **Sử dụng Hợp lệ (Acceptable Use):**
   - Không tìm cách vượt qua giới hạn tốc độ (rate limits), cơ chế xác thực hoặc các biện pháp bảo vệ của Google/YouTube API.

---

## 4. Quyền Sở hữu Trí tuệ & Tuyên bố Miễn trừ Thực thi Cục bộ (Intellectual Property & Local Execution Disclaimer)

- **Quyền sở hữu phần mềm:** Mã nguồn, giao diện, thiết kế và nhãn hiệu **Build Channel** thuộc quyền sở hữu của nhà phát triển Build Channel (trừ các thư viện mã nguồn mở đi kèm tuân theo giấy phép tương ứng).
- **Cung cấp theo nguyên trạng ("AS IS" & "AS AVAILABLE"):** Build Channel là phần mềm desktop chạy cục bộ trên phần cứng và hệ điều hành của bạn, được cung cấp theo nguyên trạng (**"AS IS"**) và sẵn có (**"AS AVAILABLE"**), không đi kèm bất kỳ bảo đảm rõ ràng hay ngụ ý nào về khả năng hoạt động không gián đoạn hoặc tính phù hợp cho một mục đích thương mại cụ thể.
- **Giới hạn Hạn mức API Bên thứ ba (API Quota Limits):** Khả năng tạo kịch bản AI hoặc đăng tải video phụ thuộc trực tiếp vào trạng thái hoạt động, giới hạn hạn mức hàng ngày (daily API quota) và chính sách của Google/YouTube Data API v3 cũng như Google Gemini API. Chúng tôi không chịu trách nhiệm khi các API bên thứ ba bị gián đoạn, thay đổi chính sách hoặc từ chối yêu cầu do vượt hạn mức.
- **Giới hạn Trách nhiệm (Limitation of Liability):** Trong phạm vi tối đa pháp luật cho phép, Build Channel và nhà phát triển không chịu trách nhiệm đối với bất kỳ thiệt hại gián tiếp, ngẫu nhiên, đặc biệt hoặc mang tính hệ quả nào — bao gồm mất dữ liệu cục bộ, gián đoạn kênh, cảnh cáo bản quyền/nguyên tắc cộng đồng từ nền tảng bên thứ ba, hoặc mất quyền truy cập tài khoản — phát sinh từ việc bạn sử dụng hoặc không thể sử dụng Ứng dụng.

---

## 5. Thay đổi Điều khoản & Chấm dứt Sử dụng (Changes to Terms & Termination)

- Chúng tôi có thể cập nhật các Điều khoản Dịch vụ này bất cứ lúc nào để phù hợp với tính năng mới hoặc yêu cầu pháp lý/chính sách của YouTube API Services. Việc bạn tiếp tục sử dụng Build Channel sau khi phiên bản mới có hiệu lực đồng nghĩa với việc bạn chấp nhận các thay đổi đó.
- Bạn có thể chấm dứt sử dụng Dịch vụ bất kỳ lúc nào bằng cách gỡ cài đặt ứng dụng, xóa dữ liệu cục bộ (`data/auto_youtube.db` và `output/`), đồng thời thu hồi quyền truy cập Google/YouTube OAuth tại [https://myaccount.google.com/permissions](https://myaccount.google.com/permissions).

---

## 6. Thông tin Liên hệ (Contact Information)

Nếu bạn có câu hỏi hoặc yêu cầu hỗ trợ liên quan đến Điều khoản Dịch vụ này, vui lòng liên hệ:

- **Ứng dụng:** Build Channel (Auto YouTube Studio)
- **Email hỗ trợ / Legal Contact:** `support@yourdomain.com` *(cập nhật bằng địa chỉ email liên hệ chính thức của nhà phát hành trước khi công bố)*
- **Tài liệu liên quan:** [Privacy Policy — Build Channel](./privacy-policy.md)
