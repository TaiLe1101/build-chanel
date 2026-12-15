import React, { useState } from 'react';

export default function Navbar({ currentRoute, onNavigate }) {
  const [menuOpen, setMenuOpen] = useState(false);

  const handleNavClick = (e, path, sectionId = null) => {
    e.preventDefault();
    setMenuOpen(false);
    onNavigate(path, sectionId);
  };

  return (
    <header className="navbar">
      <div className="container navbar-inner">
        <a
          href="/"
          className="navbar-brand"
          onClick={(e) => handleNavClick(e, '/')}
          aria-label="Build Channel Home"
        >
          <img
            src="/logo_wordmark_transparent_1200x360.png"
            alt="Build Channel"
            className="navbar-logo"
          />
        </a>

        <nav className="navbar-links" aria-label="Điều hướng chính">
          <a
            href="/#features"
            className={`nav-link ${currentRoute === '/' ? '' : ''}`}
            onClick={(e) => handleNavClick(e, '/', 'features')}
          >
            Tính năng
          </a>
          <a
            href="/#pipeline"
            className="nav-link"
            onClick={(e) => handleNavClick(e, '/', 'pipeline')}
          >
            Quy trình
          </a>
          <a
            href="/#architecture"
            className="nav-link"
            onClick={(e) => handleNavClick(e, '/', 'architecture')}
          >
            Kiến trúc
          </a>
          <span className="nav-divider" aria-hidden="true" />
          <a
            href="/privacy"
            className={`nav-link ${currentRoute === '/privacy' ? 'active' : ''}`}
            onClick={(e) => handleNavClick(e, '/privacy')}
          >
            Privacy Policy
          </a>
          <a
            href="/terms"
            className={`nav-link ${currentRoute === '/terms' ? 'active' : ''}`}
            onClick={(e) => handleNavClick(e, '/terms')}
          >
            Terms of Service
          </a>
        </nav>

        <div className="navbar-actions">
          <a
            href="/#pipeline"
            className="btn btn-primary btn-sm"
            onClick={(e) => handleNavClick(e, '/', 'pipeline')}
          >
            <span>Khám phá Studio</span>
            <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
              <path d="M5 12h14" />
              <path d="m12 5 7 7-7 7" />
            </svg>
          </a>

          <button
            type="button"
            className="mobile-menu-btn"
            aria-label="Mở menu điều hướng"
            aria-expanded={menuOpen}
            onClick={() => setMenuOpen((prev) => !prev)}
          >
            {menuOpen ? (
              <svg width="22" height="22" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
                <path d="M18 6 6 18" />
                <path d="m6 6 12 12" />
              </svg>
            ) : (
              <svg width="22" height="22" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
                <line x1="4" x2="20" y1="6" y2="6" />
                <line x1="4" x2="20" y1="12" y2="12" />
                <line x1="4" x2="20" y1="18" y2="18" />
              </svg>
            )}
          </button>
        </div>
      </div>

      {menuOpen && (
        <div className="mobile-drawer">
          <div className="container mobile-drawer-inner">
            <a href="/#features" className="mobile-link" onClick={(e) => handleNavClick(e, '/', 'features')}>
              Tính năng nổi bật
            </a>
            <a href="/#pipeline" className="mobile-link" onClick={(e) => handleNavClick(e, '/', 'pipeline')}>
              Quy trình 4 giai đoạn
            </a>
            <a href="/#architecture" className="mobile-link" onClick={(e) => handleNavClick(e, '/', 'architecture')}>
              Kiến trúc &amp; Tech Stack
            </a>
            <div className="mobile-divider" />
            <a
              href="/privacy"
              className={`mobile-link ${currentRoute === '/privacy' ? 'active' : ''}`}
              onClick={(e) => handleNavClick(e, '/privacy')}
            >
              Privacy Policy
            </a>
            <a
              href="/terms"
              className={`mobile-link ${currentRoute === '/terms' ? 'active' : ''}`}
              onClick={(e) => handleNavClick(e, '/terms')}
            >
              Terms of Service
            </a>
          </div>
        </div>
      )}
    </header>
  );
}
