import React from 'react';

export default function PrivacyPage({ onNavigate }) {
  const handleBack = (e) => {
    e.preventDefault();
    onNavigate('/');
  };

  const handleTerms = (e) => {
    e.preventDefault();
    onNavigate('/terms');
  };

  return (
    <div className="legal-page">
      <div className="container legal-container">
        <div className="legal-breadcrumb">
          <a href="/" onClick={handleBack} className="back-link">
            <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
              <path d="m15 18-6-6 6-6" />
            </svg>
            <span>Quay lại trang chủ</span>
          </a>
          <span className="mono-badge">Effective Date: 2026-12-10</span>
        </div>

        <header className="legal-header">
          <span className="section-eyebrow">LEGAL &amp; DATA PRIVACY</span>
          <h1 className="legal-title">Privacy Policy — Build Channel</h1>
          <p className="legal-lead">
            Chính sách bảo mật này giải thích cách ứng dụng desktop <strong>Build Channel</strong> xử lý,
            lưu trữ và bảo vệ dữ liệu của bạn khi lập kế hoạch kênh, tạo kịch bản AI, dựng video cục bộ
            và kết nối với <strong>YouTube Data API v3</strong> thông qua Google OAuth 2.0.
          </p>
        </header>

        {/* HIGHLIGHTED GOOGLE API LIMITED USE DISCLOSURE */}
        <div className="legal-callout callout-sky">
          <div className="callout-badge">GOOGLE API SERVICES USER DATA POLICY — LIMITED USE</div>
          <p className="callout-quote">
            “Build Channel&apos;s use and transfer of information received from Google APIs to any other app
            will adhere to the{' '}
            <a
              href="https://developers.google.com/terms/api-services-user-data-policy"
              target="_blank"
              rel="noopener noreferrer"
            >
              Google API Services User Data Policy
            </a>
            , including the <strong>Limited Use</strong> requirements.”
          </p>
          <p className="callout-note">
            Dữ liệu nhận từ Google API chỉ được sử dụng để thực hiện trực tiếp tính năng kết nối và tải video
            lên kênh YouTube của chính bạn; không bao giờ được bán, chia sẻ cho bên thứ ba, dùng cho quảng cáo
            hoặc huấn luyện mô hình AI.
          </p>
        </div>

        <div className="legal-body">
          <section className="legal-section">
            <h2>1. Kiến trúc Local-First — Không có máy chủ trung gian</h2>
            <p>
              Build Channel là ứng dụng desktop chạy hoàn toàn cục bộ trên máy tính Windows của người dùng.
              Chúng tôi <strong>không vận hành máy chủ trung tâm</strong> để thu thập, lưu trữ hay đồng bộ
              dữ liệu cá nhân, kịch bản, video hoặc thông tin đăng nhập của bạn.
            </p>
            <ul>
              <li>
                Toàn bộ kế hoạch series, kịch bản, cấu hình ứng dụng, khóa API (Gemini API Key) và mã thông báo
                Google OAuth (<code>access_token</code>, <code>refresh_token</code>) được lưu trực tiếp trong
                cơ sở dữ liệu SQLite cục bộ tại <code>data/auto_youtube.db</code> trên thiết bị của bạn.
              </li>
              <li>
                Các tệp âm thanh TTS, khung hình và video hoàn chỉnh được kết xuất cục bộ trong thư mục{' '}
                <code>output/</code> trên máy của bạn.
              </li>
              <li>
                Trong giao diện ứng dụng, tất cả các khóa bí mật và token đều được che dấu mặc định và không
                bao giờ bị ghi vào nhật ký hoạt động (Live Log).
              </li>
            </ul>
          </section>

          <section className="legal-section">
            <h2>2. Dữ liệu Google &amp; YouTube API được truy cập</h2>
            <p>
              Khi bạn chủ động nhấn kết nối tài khoản YouTube trong mục Cài đặt, Build Channel sử dụng luồng
              Google OAuth 2.0 Desktop Loopback (<code>http://127.0.0.1:8765/oauth2callback</code>) và chỉ yêu cầu
              tối thiểu 2 phạm vi quyền (scopes) cần thiết:
            </p>

            <div className="legal-table-wrap">
              <table className="legal-table">
                <thead>
                  <tr>
                    <th>OAuth 2.0 Scope</th>
                    <th>Mục đích sử dụng duy nhất</th>
                  </tr>
                </thead>
                <tbody>
                  <tr>
                    <td><code>https://www.googleapis.com/auth/youtube.upload</code></td>
                    <td>
                      Tải video đã dựng lên kênh YouTube của bạn qua giao thức Resumable Upload, thiết lập
                      tiêu đề, mô tả, thẻ tag, trạng thái hiển thị (riêng tư/công khai/hẹn giờ{' '}
                      <code>publishAt</code>) và ảnh thu nhỏ (Custom Thumbnail) theo yêu cầu trực tiếp của bạn.
                    </td>
                  </tr>
                  <tr>
                    <td><code>https://www.googleapis.com/auth/youtube.readonly</code></td>
                    <td>
                      Xác minh kết nối thành công và hiển thị tên/thông tin cơ bản của kênh YouTube đang được
                      liên kết ngay trong ứng dụng để bạn chắc chắn đang đăng lên đúng kênh.
                    </td>
                  </tr>
                </tbody>
              </table>
            </div>

            <p>
              Ứng dụng hỗ trợ chế độ <strong>Dry-Run</strong> giúp bạn kiểm thử toàn bộ quy trình tạo kịch bản,
              đọc giọng và dựng video cục bộ mà không gửi bất kỳ yêu cầu tải lên nào tới YouTube API.
            </p>
          </section>

          <section className="legal-section">
            <h2>3. Dịch vụ bên thứ ba mà bạn tự kết nối</h2>
            <p>
              Vì Build Channel là phần mềm cục bộ, các kết nối mạng ra ngoài chỉ diễn ra trực tiếp giữa máy
              tính của bạn và các dịch vụ do chính bạn cấu hình:
            </p>
            <ul>
              <li>
                <strong>Google &amp; YouTube API Services:</strong> Xử lý xác thực OAuth 2.0 và tải video lên
                YouTube. Việc sử dụng chịu sự điều chỉnh của{' '}
                <a
                  href="https://policies.google.com/privacy"
                  target="_blank"
                  rel="noopener noreferrer"
                >
                  Google Privacy Policy
                </a>
                .
              </li>
              <li>
                <strong>Google Gemini AI:</strong> Sử dụng API Key hoặc CLI do chính bạn cung cấp để tạo dàn ý
                series và kịch bản video (chỉ gửi nội dung prompt/chủ đề, không bao giờ gửi YouTube OAuth token).
                Tham khảo{' '}
                <a
                  href="https://ai.google.dev/gemini-api/terms"
                  target="_blank"
                  rel="noopener noreferrer"
                >
                  Gemini API Terms of Service
                </a>
                .
              </li>
              <li>
                <strong>CIT Voice Studio TTS &amp; RedisMQ (tùy chọn):</strong> Chạy cục bộ trên máy tính của
                bạn để tổng hợp giọng nói và quản lý hàng đợi tác vụ nền.
              </li>
            </ul>
          </section>

          <section className="legal-section">
            <h2>4. Lưu trữ dữ liệu, Xóa dữ liệu &amp; Thu hồi quyền truy cập</h2>
            <p>Bạn có toàn quyền kiểm soát và xóa dữ liệu của mình bất cứ lúc nào:</p>
            <ul>
              <li>
                <strong>Thu hồi quyền truy cập Google / YouTube:</strong> Bạn có thể ngắt kết nối ngay trong
                ứng dụng hoặc thu hồi quyền OAuth của Build Channel bất cứ lúc nào tại trang quản lý bảo mật
                của Google:{' '}
                <a
                  href="https://myaccount.google.com/permissions"
                  target="_blank"
                  rel="noopener noreferrer"
                >
                  https://myaccount.google.com/permissions
                </a>
                .
              </li>
              <li>
                <strong>Xóa toàn bộ dữ liệu cục bộ:</strong> Đóng ứng dụng và xóa tệp cơ sở dữ liệu{' '}
                <code>data/auto_youtube.db</code> cùng thư mục <code>output/</code> trên máy tính của bạn.
                Mọi thông tin cấu hình, kịch bản và OAuth token cục bộ sẽ bị xóa vĩnh viễn.
              </li>
            </ul>
          </section>

          <section className="legal-section">
            <h2>5. Cam kết không bán dữ liệu &amp; Liên hệ</h2>
            <p>
              Build Channel <strong>không bán, không cho thuê và không chia sẻ</strong> bất kỳ dữ liệu người
              dùng nào cho bên thứ ba. Chúng tôi không tích hợp trình theo dõi quảng cáo hay công cụ phân tích
              hành vi ẩn trong ứng dụng desktop.
            </p>
            <p>
              Build Channel không hướng đến người dùng dưới 13 tuổi và không cố ý thu thập thông tin cá nhân từ
              trẻ em. Nếu bạn có câu hỏi về Chính sách bảo mật này hoặc cần hỗ trợ xác minh Google OAuth /
              YouTube API Services, vui lòng liên hệ: <code>support@yourdomain.com</code>.
            </p>
          </section>
        </div>

        <div className="legal-footer-nav">
          <a href="/" onClick={handleBack} className="btn btn-secondary">
            Quay lại trang chủ
          </a>
          <a href="/terms" onClick={handleTerms} className="btn btn-primary">
            Xem Terms of Service
          </a>
        </div>
      </div>
    </div>
  );
}
