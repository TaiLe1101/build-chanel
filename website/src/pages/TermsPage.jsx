import React from 'react';

export default function TermsPage({ onNavigate }) {
  const handleBack = (e) => {
    e.preventDefault();
    onNavigate('/');
  };

  const handlePrivacy = (e) => {
    e.preventDefault();
    onNavigate('/privacy');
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
          <span className="section-eyebrow">TERMS &amp; CONDITIONS</span>
          <h1 className="legal-title">Terms of Service — Build Channel</h1>
          <p className="legal-lead">
            Điều khoản sử dụng này quy định quyền và trách nhiệm của bạn khi cài đặt và sử dụng phần mềm
            desktop <strong>Build Channel</strong> để lập kế hoạch nội dung, dựng video tự động và xuất bản
            lên YouTube.
          </p>
        </header>

        <div className="legal-callout callout-red">
          <div className="callout-badge">YOUTUBE TERMS OF SERVICE COMPLIANCE</div>
          <p className="callout-quote">
            Bằng việc sử dụng tính năng kết nối và tải video lên YouTube trong Build Channel, bạn đồng ý bị
            ràng buộc bởi{' '}
            <a
              href="https://www.youtube.com/t/terms"
              target="_blank"
              rel="noopener noreferrer"
            >
              YouTube Terms of Service (https://www.youtube.com/t/terms)
            </a>
            ,{' '}
            <a
              href="https://www.youtube.com/howyoutubeworks/policies/community-guidelines/"
              target="_blank"
              rel="noopener noreferrer"
            >
              YouTube Community Guidelines
            </a>{' '}
            và{' '}
            <a
              href="https://policies.google.com/privacy"
              target="_blank"
              rel="noopener noreferrer"
            >
              Google Privacy Policy
            </a>{' '}
            đối với toàn bộ nội dung được xuất bản.
          </p>
        </div>

        <div className="legal-body">
          <section className="legal-section">
            <h2>1. Chấp nhận điều khoản &amp; Mô tả dịch vụ</h2>
            <p>
              Build Channel là công cụ hỗ trợ sáng tạo nội dung chạy cục bộ trên máy tính cá nhân (Local-First
              Desktop Studio), giúp người dùng tự động hóa việc lập dàn ý series, viết kịch bản bằng AI, tổng
              hợp giọng đọc TTS, kết xuất video 1080p bằng Remotion/FFmpeg và tải video lên kênh YouTube của
              chính người dùng thông qua YouTube Data API v3.
            </p>
            <p>
              Khi tải xuống, cài đặt hoặc sử dụng Build Channel, bạn xác nhận đã đọc, hiểu và đồng ý tuân thủ
              các điều khoản này cùng{' '}
              <a href="/privacy" onClick={handlePrivacy}>
                Chính sách bảo mật (Privacy Policy)
              </a>
              .
            </p>
          </section>

          <section className="legal-section">
            <h2>2. Trách nhiệm của người dùng</h2>
            <ul>
              <li>
                <strong>Quản lý khóa API và tài khoản:</strong> Bạn tự chịu trách nhiệm bảo mật Google OAuth
                Client credentials, Gemini API Key và tài khoản YouTube được cấu hình trên thiết bị cục bộ của
                mình.
              </li>
              <li>
                <strong>Nội dung và bản quyền:</strong> Bạn giữ toàn bộ quyền sở hữu và chịu hoàn toàn trách
                nhiệm pháp lý đối với kịch bản, âm thanh, hình ảnh, video và metadata mà bạn tạo ra hoặc tải
                lên YouTube. Không sử dụng ứng dụng để sản xuất nội dung vi phạm bản quyền, spam, lừa đảo hoặc
                vi phạm pháp luật hiện hành.
              </li>
              <li>
                <strong>Kiểm duyệt trước khi xuất bản:</strong> Bạn có trách nhiệm rà soát kịch bản và video
                thành phẩm (khuyến nghị sử dụng chế độ <strong>Dry-Run</strong> hoặc trạng thái tải lên{' '}
                <code>Private</code>/<code>Unlisted</code>) trước khi công khai trên YouTube.
              </li>
              <li>
                <strong>Tuân thủ chính sách YouTube:</strong> Mọi video tải lên thông qua Build Channel đều
                phải tuân thủ{' '}
                <a
                  href="https://www.youtube.com/t/terms"
                  target="_blank"
                  rel="noopener noreferrer"
                >
                  Điều khoản dịch vụ của YouTube
                </a>{' '}
                và chính sách nội dung tổng hợp/AI của YouTube.
              </li>
            </ul>
          </section>

          <section className="legal-section">
            <h2>3. Sở hữu trí tuệ</h2>
            <p>
              Mã nguồn, thiết kế giao diện, biểu trưng và tên thương hiệu <strong>Build Channel</strong> thuộc
              quyền sở hữu của nhóm phát triển dự án. Bạn được cấp quyền sử dụng phần mềm cho mục đích quản lý
              và sản xuất nội dung cho kênh YouTube của mình theo đúng giấy phép phát hành kèm theo.
            </p>
            <p>
              Bạn giữ 100% quyền sở hữu trí tuệ đối với các kế hoạch, kịch bản và video mà bạn tự tạo bằng ứng
              dụng.
            </p>
          </section>

          <section className="legal-section">
            <h2>4. Tuyên bố miễn trừ trách nhiệm đối với phần mềm cục bộ</h2>
            <ul>
              <li>
                Build Channel được cung cấp theo nguyên trạng (<strong>“AS IS”</strong>) và không đi kèm bất
                kỳ bảo đảm ngầm định nào về tính khả dụng liên tục không gián đoạn.
              </li>
              <li>
                Vì phần mềm thực thi cục bộ và phụ thuộc vào các dịch vụ bên thứ ba do bạn tự kết nối (Google
                YouTube Data API v3, Google Gemini AI, công cụ TTS/FFmpeg/Remotion), nhóm phát triển không
                chịu trách nhiệm cho các sự cố phát sinh từ hạn mức quota API, thay đổi chính sách của bên thứ
                ba, gián đoạn mạng hoặc lỗi phần cứng trên thiết bị của người dùng.
              </li>
              <li>
                Trong mọi trường hợp, nhóm phát triển không chịu trách nhiệm đối với thiệt hại gián tiếp, mất
                dữ liệu cục bộ do không sao lưu <code>data/auto_youtube.db</code> hoặc các biện pháp xử lý
                kênh từ phía YouTube do nội dung người dùng tự xuất bản.
              </li>
            </ul>
          </section>

          <section className="legal-section">
            <h2>5. Thay đổi điều khoản &amp; Liên hệ</h2>
            <p>
              Chúng tôi có thể cập nhật Điều khoản sử dụng này theo thời gian để phản ánh các cải tiến của
              phần mềm hoặc yêu cầu tuân thủ mới từ Google / YouTube API Services. Ngày hiệu lực mới nhất sẽ
              luôn được hiển thị rõ ở đầu trang này.
            </p>
            <p>
              Bạn có thể chấm dứt sử dụng Dịch vụ bất cứ lúc nào bằng cách gỡ cài đặt ứng dụng, xóa dữ liệu cục
              bộ (<code>data/auto_youtube.db</code> và <code>output/</code>), đồng thời thu hồi quyền truy cập
              Google/YouTube OAuth tại{' '}
              <a
                href="https://myaccount.google.com/permissions"
                target="_blank"
                rel="noopener noreferrer"
              >
                https://myaccount.google.com/permissions
              </a>
              . Mọi thắc mắc liên quan đến Điều khoản sử dụng, vui lòng liên hệ:{' '}
              <code>support@yourdomain.com</code>.
            </p>
          </section>
        </div>

        <div className="legal-footer-nav">
          <a href="/" onClick={handleBack} className="btn btn-secondary">
            Quay lại trang chủ
          </a>
          <a href="/privacy" onClick={handlePrivacy} className="btn btn-primary">
            Xem Privacy Policy
          </a>
        </div>
      </div>
    </div>
  );
}
