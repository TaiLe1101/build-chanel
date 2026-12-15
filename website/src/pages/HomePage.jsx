import React from 'react';

const PIPELINE_STAGES = [
  {
    step: '01',
    accent: 'sky',
    tag: 'AI Planning & Script',
    title: 'Gemini Script',
    desc: 'Lập kế hoạch Series dài tập và sinh kịch bản 2 luồng tự động: văn bản hiển thị chuẩn kỹ thuật song song với bản phiên âm tối ưu cho giọng đọc tiếng Việt.',
    meta: 'JSON Schema · SEO VN',
  },
  {
    step: '02',
    accent: 'gold',
    tag: 'Local Speech Synthesis',
    title: 'CIT Voice TTS',
    desc: 'Tổng hợp giọng đọc tự nhiên ngay trên máy cục bộ, tự động căn chỉnh mốc thời gian cho từng câu thoại (subtitles[].startSecs) với độ chính xác từng mili-giây.',
    meta: 'WAV/MP3 · Sentence Sync',
  },
  {
    step: '03',
    accent: 'emerald',
    tag: 'Kinetic Video Engine',
    title: 'Remotion 1080p',
    desc: 'Kết xuất video Full HD 1920×1080 @ 30fps theo phong cách Dark Engineering Whiteboard, chuyển cảnh Kinetic Micro-Scenes mượt mà mỗi 3–7 giây khớp từng câu nói.',
    meta: '16:9 · Clean Canvas',
  },
  {
    step: '04',
    accent: 'red',
    tag: 'Official Publishing',
    title: 'YouTube API v3',
    desc: 'Tải video qua giao thức Resumable Upload chính thức, tự động gắn tiêu đề, mô tả, thẻ tag, hẹn giờ publishAt và thiết lập Custom Thumbnail theo cấu hình của bạn.',
    meta: 'OAuth2 · Resumable',
  },
];

const CORE_FEATURES = [
  {
    accent: 'sky',
    title: 'Lập kế hoạch Series AI & Timeline thông minh',
    desc: 'Khởi tạo kế hoạch 30+ tập cho kênh chỉ từ một chủ đề. Chọn ngày bắt đầu và tự động cascade lịch chiếu +1 ngày/tập theo cơ chế Just-in-Time để tiết kiệm tối đa API token.',
    badge: 'Just-in-Time Scheduler',
    icon: (
      <svg width="22" height="22" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.9" strokeLinecap="round" strokeLinejoin="round">
        <rect width="18" height="18" x="3" y="4" rx="2" />
        <line x1="16" x2="16" y1="2" y2="6" />
        <line x1="8" x2="8" y1="2" y2="6" />
        <line x1="3" x2="21" y1="10" y2="10" />
        <path d="m9 16 2 2 4-4" />
      </svg>
    ),
  },
  {
    accent: 'gold',
    title: 'Kịch bản 2 luồng (Hiển thị chuẩn & Phiên âm TTS)',
    desc: 'Hiển thị chính xác ký hiệu kỹ thuật như C++, SQLite, API trên màn hình và phụ đề, trong khi bộ đọc TTS nhận bản phiên âm tự nhiên như "Xi cộng cộng" giúp giọng đọc trôi chảy.',
    badge: 'Dual-Track Script',
    icon: (
      <svg width="22" height="22" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.9" strokeLinecap="round" strokeLinejoin="round">
        <path d="M12 20h9" />
        <path d="M16.5 3.5a2.12 2.12 0 0 1 3 3L7 19l-4 1 1-4Z" />
        <path d="m15 5 3 3" />
      </svg>
    ),
  },
  {
    accent: 'red',
    title: 'Remotion 1080p Kinetic Micro-Scenes (3–7s/cảnh)',
    desc: 'Thiết kế Dark Engineering Whiteboard sắc nét, loại bỏ chi tiết thừa (Clean Canvas). Mỗi cảnh kéo dài 3–7 giây, đồng bộ 1–2 câu nói cùng hiệu ứng SfxTrack sống động.',
    badge: '1920×1080 @ 30fps',
    icon: (
      <svg width="22" height="22" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.9" strokeLinecap="round" strokeLinejoin="round">
        <rect width="20" height="14" x="2" y="5" rx="2" />
        <polygon points="10 9 15 12 10 15 10 9" fill="currentColor" stroke="none" />
      </svg>
    ),
  },
  {
    accent: 'emerald',
    title: 'RedisMQ + System Tray chạy nền 0% CPU/GPU',
    desc: 'Thu gọn ứng dụng xuống Windows System Tray khi không thao tác. Hàng đợi RedisMQ điều phối lịch render và xuất bản bền vững, giữ 0% tài nguyên CPU/GPU khi ở trạng thái chờ.',
    badge: 'Zero-Idle Overhead',
    icon: (
      <svg width="22" height="22" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.9" strokeLinecap="round" strokeLinejoin="round">
        <rect width="16" height="16" x="4" y="4" rx="2" />
        <rect width="6" height="6" x="9" y="9" rx="1" />
        <path d="M15 2v2" /><path d="M15 20v2" /><path d="M2 15h2" /><path d="M2 9h2" />
        <path d="M20 15h2" /><path d="M20 9h2" /><path d="M9 2v2" /><path d="M9 20v2" />
      </svg>
    ),
  },
  {
    accent: 'sky',
    title: 'Live Log AI Realtime',
    desc: 'Theo dõi trực tiếp từng hành động của AI thông qua luồng stream-json ngay trên bảng điều khiển: từ sinh kịch bản, tạo audio, render từng khung hình đến phản hồi YouTube API.',
    badge: 'stream-json Telemetry',
    icon: (
      <svg width="22" height="22" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.9" strokeLinecap="round" strokeLinejoin="round">
        <polyline points="4 17 10 11 4 5" />
        <line x1="12" x2="20" y1="19" y2="19" />
      </svg>
    ),
  },
  {
    accent: 'emerald',
    title: 'Local-First & Bảo mật tuyệt đối',
    desc: 'Toàn bộ kế hoạch, kịch bản, API key và OAuth token chỉ lưu cục bộ trong SQLite (data/auto_youtube.db). Không có máy chủ trung gian thu thập dữ liệu; hỗ trợ Dry-Run kiểm thử an toàn.',
    badge: 'SQLite · OAuth2 · Dry-Run',
    icon: (
      <svg width="22" height="22" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.9" strokeLinecap="round" strokeLinejoin="round">
        <path d="M12 22s8-4 8-10V5l-8-3-8 3v7c0 6 8 10 8 10" />
        <path d="m9 12 2 2 4-4" />
      </svg>
    ),
  },
];

const TECH_STACK = [
  {
    name: 'Rust (eframe / egui)',
    role: 'Native Desktop GUI',
    detail: 'Giao diện 60fps siêu nhẹ, tách biệt hoàn toàn UI thread và Tokio async engine.',
  },
  {
    name: 'Remotion 16:9',
    role: 'Programmatic Video',
    detail: 'Render React-to-MP4 1080p @ 30fps chuẩn xác từng khung hình theo timeline.',
  },
  {
    name: 'CIT Voice Studio',
    role: 'Vietnamese Neural TTS',
    detail: 'Giọng đọc tiếng Việt tự nhiên chạy cục bộ, xuất audio kèm timestamps.',
  },
  {
    name: 'RedisMQ',
    role: 'Background Queue',
    detail: 'Điều phối hàng đợi tác vụ sản xuất và xuất bản tự động bền vững.',
  },
  {
    name: 'SQLite (WAL)',
    role: 'Local-First Storage',
    detail: 'Lưu trữ tập trung, an toàn và tức thì ngay trên máy người dùng.',
  },
  {
    name: 'YouTube Data API v3',
    role: 'Official Publishing',
    detail: 'OAuth2 Desktop loopback, Resumable Upload, hẹn giờ & Custom Thumbnail.',
  },
];

export default function HomePage({ onNavigate }) {
  const handleNav = (e, path, sectionId = null) => {
    e.preventDefault();
    onNavigate(path, sectionId);
  };

  return (
    <div className="home-page">
      {/* HERO SECTION */}
      <section className="hero-section">
        <div className="hero-bg-grid" aria-hidden="true" />
        <div className="hero-glow hero-glow-red" aria-hidden="true" />
        <div className="hero-glow hero-glow-sky" aria-hidden="true" />

        <div className="container hero-grid">
          <div className="hero-copy">
            <div className="hero-pill">
              <img src="/icon_512x512.png" alt="" className="hero-pill-icon" />
              <span>Build Channel · Desktop AI Studio</span>
            </div>

            <h1 className="hero-title">
              Desktop AI Studio tự động hóa{' '}
              <span className="text-accent-red">sản xuất &amp; đăng video YouTube</span>
            </h1>

            <p className="hero-subtitle">
              Từ ý tưởng chủ đề đến video Full HD 1080p hoàn chỉnh và xuất bản tự động lên kênh của bạn.
              Kiến trúc <strong>Local-First</strong> chạy hoàn toàn trên máy tính Windows — làm chủ dữ liệu,
              API key và quy trình sáng tạo từ A đến Z.
            </p>

            <div className="hero-cta-row">
              <a
                href="/#pipeline"
                className="btn btn-primary"
                onClick={(e) => handleNav(e, '/', 'pipeline')}
              >
                <span>Xem quy trình 4 bước</span>
                <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
                  <path d="M5 12h14" />
                  <path d="m12 5 7 7-7 7" />
                </svg>
              </a>
              <a
                href="/privacy"
                className="btn btn-secondary"
                onClick={(e) => handleNav(e, '/privacy')}
              >
                <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
                  <path d="M12 22s8-4 8-10V5l-8-3-8 3v7c0 6 8 10 8 10" />
                </svg>
                <span>Chính sách bảo mật</span>
              </a>
            </div>

            <div className="hero-metrics">
              <div className="metric-item">
                <span className="metric-value">1080p</span>
                <span className="metric-label">Remotion 30fps</span>
              </div>
              <div className="metric-divider" aria-hidden="true" />
              <div className="metric-item">
                <span className="metric-value">0%</span>
                <span className="metric-label">CPU/GPU khi chờ nền</span>
              </div>
              <div className="metric-divider" aria-hidden="true" />
              <div className="metric-item">
                <span className="metric-value">100%</span>
                <span className="metric-label">Local-First SQLite</span>
              </div>
            </div>
          </div>

          {/* DARK STUDIO VISUAL MOCKUP CARD */}
          <div className="hero-visual">
            <div className="studio-window">
              <div className="studio-window-header">
                <div className="window-dots" aria-hidden="true">
                  <span className="dot red" />
                  <span className="dot gold" />
                  <span className="dot emerald" />
                </div>
                <div className="window-title">
                  <img src="/icon_512x512.png" alt="" className="window-title-icon" />
                  <span>build-channel-studio · Episode #12 Pipeline</span>
                </div>
                <span className="live-badge">
                  <span className="pulse-dot" />
                  LIVE
                </span>
              </div>

              <div className="studio-window-body">
                <div className="pipeline-preview-list">
                  <div className="preview-stage done">
                    <div className="preview-stage-left">
                      <span className="stage-index sky">01</span>
                      <div>
                        <div className="preview-stage-name">Gemini Script</div>
                        <div className="preview-stage-sub">Dual-track: "C++" → "Xi cộng cộng" · 18 cảnh</div>
                      </div>
                    </div>
                    <span className="stage-status emerald">DONE</span>
                  </div>

                  <div className="preview-stage done">
                    <div className="preview-stage-left">
                      <span className="stage-index gold">02</span>
                      <div>
                        <div className="preview-stage-name">CIT Voice TTS</div>
                        <div className="preview-stage-sub">48kHz WAV · subtitles[].startSecs synced</div>
                      </div>
                    </div>
                    <span className="stage-status emerald">DONE</span>
                  </div>

                  <div className="preview-stage active">
                    <div className="preview-stage-left">
                      <span className="stage-index emerald">03</span>
                      <div>
                        <div className="preview-stage-name">Remotion 1080p</div>
                        <div className="preview-stage-sub">Kinetic Micro-Scenes (3–7s) · Dark Whiteboard</div>
                      </div>
                    </div>
                    <span className="stage-status sky">78%</span>
                    <div className="stage-progress-track">
                      <div className="stage-progress-fill" style={{ width: '78%' }} />
                    </div>
                  </div>

                  <div className="preview-stage queued">
                    <div className="preview-stage-left">
                      <span className="stage-index red">04</span>
                      <div>
                        <div className="preview-stage-name">YouTube API v3</div>
                        <div className="preview-stage-sub">Resumable Upload · publishAt 19:00 ICT</div>
                      </div>
                    </div>
                    <span className="stage-status muted">QUEUED</span>
                  </div>
                </div>

                <div className="studio-log-strip">
                  <div className="log-line">
                    <span className="log-time">23:41:08</span>
                    <span className="log-tag sky">[stream-json]</span>
                    <span className="log-msg">slide_timings[14] locked @ 64.2s · SfxTrack mixed</span>
                  </div>
                  <div className="log-line">
                    <span className="log-time">23:41:11</span>
                    <span className="log-tag emerald">[SQLite WAL]</span>
                    <span className="log-msg">checkpoint saved → data/auto_youtube.db · Dry-Run OK</span>
                  </div>
                </div>
              </div>
            </div>
          </div>
        </div>
      </section>

      {/* 4-STAGE AUTOMATED PIPELINE */}
      <section id="pipeline" className="section section-surface">
        <div className="container">
          <div className="section-header">
            <span className="section-eyebrow">QUY TRÌNH KHÉP KÍN</span>
            <h2 className="section-title">4 giai đoạn tự động hóa hoàn toàn</h2>
            <p className="section-subtitle">
              Mỗi tập video được điều phối tuần tự qua 4 chặng rõ ràng, có thể theo dõi theo thời gian thực,
              tạm dừng an toàn hoặc chạy thử với chế độ Dry-Run trước khi xuất bản.
            </p>
          </div>

          <div className="pipeline-grid">
            {PIPELINE_STAGES.map((item) => (
              <article key={item.step} className={`pipeline-card accent-${item.accent}`}>
                <div className="pipeline-card-top">
                  <span className={`pipeline-step-num ${item.accent}`}>{item.step}</span>
                  <span className="pipeline-tag">{item.tag}</span>
                </div>
                <h3 className="pipeline-card-title">{item.title}</h3>
                <p className="pipeline-card-desc">{item.desc}</p>
                <div className="pipeline-card-footer">
                  <span className="mono-chip">{item.meta}</span>
                </div>
              </article>
            ))}
          </div>
        </div>
      </section>

      {/* CORE FEATURES GRID (6 CARDS) */}
      <section id="features" className="section">
        <div className="container">
          <div className="section-header">
            <span className="section-eyebrow">TÍNH NĂNG CỐT LÕI</span>
            <h2 className="section-title">Thiết kế cho nhà sáng tạo kỹ thuật &amp; tự động hóa</h2>
            <p className="section-subtitle">
              Mọi chi tiết trong Build Channel đều được tối ưu cho chất lượng nội dung tiếng Việt,
              hiệu năng phần cứng và quyền kiểm soát dữ liệu tuyệt đối.
            </p>
          </div>

          <div className="features-grid">
            {CORE_FEATURES.map((feat) => (
              <article key={feat.title} className="feature-card">
                <div className="feature-card-top">
                  <div className={`feature-icon ${feat.accent}`}>{feat.icon}</div>
                  <span className="mono-chip subtle">{feat.badge}</span>
                </div>
                <h3 className="feature-title">{feat.title}</h3>
                <p className="feature-desc">{feat.desc}</p>
              </article>
            ))}
          </div>
        </div>
      </section>

      {/* ARCHITECTURE / TECH STACK STRIP */}
      <section id="architecture" className="section section-surface">
        <div className="container">
          <div className="section-header">
            <span className="section-eyebrow">KIẾN TRÚC &amp; CÔNG NGHỆ</span>
            <h2 className="section-title">Nền tảng bản địa mạnh mẽ, bền bỉ theo thời gian</h2>
            <p className="section-subtitle">
              Kết hợp sức mạnh native của Rust, hệ sinh thái đồ họa lập trình Remotion và giao thức chuẩn
              của Google YouTube Data API v3.
            </p>
          </div>

          <div className="tech-grid">
            {TECH_STACK.map((tech) => (
              <div key={tech.name} className="tech-card">
                <div className="tech-role">{tech.role}</div>
                <h3 className="tech-name">{tech.name}</h3>
                <p className="tech-detail">{tech.detail}</p>
              </div>
            ))}
          </div>
        </div>
      </section>

      {/* TRUST & COMPLIANCE CTA */}
      <section className="section compliance-section">
        <div className="container">
          <div className="compliance-banner">
            <div className="compliance-copy">
              <div className="compliance-eyebrow">
                <span className="status-dot emerald" />
                <span>GOOGLE API SERVICES USER DATA POLICY · LIMITED USE</span>
              </div>
              <h2 className="compliance-title">Minh bạch dữ liệu &amp; Tuân thủ chuẩn Google OAuth2</h2>
              <p className="compliance-desc">
                Build Channel hoạt động theo mô hình Local-First, không có máy chủ thu thập dữ liệu người dùng.
                Ứng dụng chỉ sử dụng quyền <code>youtube.upload</code> và <code>youtube.readonly</code> theo đúng
                yêu cầu trực tiếp từ bạn và tuân thủ nghiêm ngặt chính sách Limited Use của Google.
              </p>
            </div>
            <div className="compliance-actions">
              <a
                href="/privacy"
                className="btn btn-primary"
                onClick={(e) => handleNav(e, '/privacy')}
              >
                Đọc Privacy Policy
              </a>
              <a
                href="/terms"
                className="btn btn-secondary"
                onClick={(e) => handleNav(e, '/terms')}
              >
                Đọc Terms of Service
              </a>
            </div>
          </div>
        </div>
      </section>
    </div>
  );
}
