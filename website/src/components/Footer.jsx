import React from 'react';

export default function Footer({ onNavigate }) {
  const handleLink = (e, path, sectionId = null) => {
    e.preventDefault();
    onNavigate(path, sectionId);
  };

  return (
    <footer className="footer">
      <div className="container footer-grid">
        <div className="footer-brand-col">
          <a
            href="/"
            className="footer-brand"
            onClick={(e) => handleLink(e, '/')}
            aria-label="Build Channel Home"
          >
            <img
              src="/logo_wordmark_transparent_1200x360.png"
              alt="Build Channel"
              className="footer-logo"
            />
          </a>
          <p className="footer-desc">
            Desktop AI Studio chạy cục bộ (Local-First) trên Windows — tự động hóa từ lập kế hoạch Series,
            viết kịch bản 2 luồng, tổng hợp giọng đọc, dựng video Remotion 1080p đến xuất bản YouTube Data API v3.
          </p>
          <div className="footer-badges">
            <span className="mono-badge">
              <span className="status-dot emerald" />
              Local-First SQLite
            </span>
            <span className="mono-badge">
              <span className="status-dot sky" />
              OAuth2 Official
            </span>
          </div>
        </div>

        <div className="footer-links-col">
          <h4 className="footer-heading">Sản phẩm</h4>
          <ul className="footer-list">
            <li>
              <a href="/#pipeline" onClick={(e) => handleLink(e, '/', 'pipeline')}>
                Quy trình tự động 4 bước
              </a>
            </li>
            <li>
              <a href="/#features" onClick={(e) => handleLink(e, '/', 'features')}>
                Tính năng cốt lõi
              </a>
            </li>
            <li>
              <a href="/#architecture" onClick={(e) => handleLink(e, '/', 'architecture')}>
                Kiến trúc &amp; Tech Stack
              </a>
            </li>
          </ul>
        </div>

        <div className="footer-links-col">
          <h4 className="footer-heading">Pháp lý &amp; Tuân thủ</h4>
          <ul className="footer-list">
            <li>
              <a href="/privacy" onClick={(e) => handleLink(e, '/privacy')}>
                Privacy Policy (Chính sách bảo mật)
              </a>
            </li>
            <li>
              <a href="/terms" onClick={(e) => handleLink(e, '/terms')}>
                Terms of Service (Điều khoản sử dụng)
              </a>
            </li>
            <li>
              <a
                href="https://www.youtube.com/t/terms"
                target="_blank"
                rel="noopener noreferrer"
              >
                YouTube Terms of Service
              </a>
            </li>
            <li>
              <a
                href="https://policies.google.com/privacy"
                target="_blank"
                rel="noopener noreferrer"
              >
                Google Privacy Policy
              </a>
            </li>
          </ul>
        </div>
      </div>

      <div className="footer-bottom">
        <div className="container footer-bottom-inner">
          <p className="footer-copy">
            © {new Date().getFullYear()} Build Channel Studio. Local-First Windows Desktop Application.
          </p>
          <div className="footer-bottom-links">
            <a href="/privacy" onClick={(e) => handleLink(e, '/privacy')}>
              Privacy Policy
            </a>
            <span aria-hidden="true">·</span>
            <a href="/terms" onClick={(e) => handleLink(e, '/terms')}>
              Terms of Service
            </a>
          </div>
        </div>
      </div>
    </footer>
  );
}
