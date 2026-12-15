import React, { useEffect, useState, useCallback } from 'react';
import Navbar from './components/Navbar';
import Footer from './components/Footer';
import HomePage from './pages/HomePage';
import PrivacyPage from './pages/PrivacyPage';
import TermsPage from './pages/TermsPage';

function resolveRoute() {
  const hash = (window.location.hash || '').replace(/^#/, '');
  const pathname = window.location.pathname || '/';

  // Priority to hash routes (#/privacy, #/terms) so static hosts without rewrite rules work seamlessly
  if (hash.startsWith('/')) {
    const cleanHash = hash.replace(/\/+$/, '') || '/';
    if (cleanHash === '/privacy' || cleanHash === '/privacy-policy') return '/privacy';
    if (cleanHash === '/terms' || cleanHash === '/terms-of-service') return '/terms';
    if (cleanHash === '/') return '/';
  }

  const cleanPath = pathname.replace(/\/+$/, '') || '/';
  if (cleanPath === '/privacy' || cleanPath === '/privacy-policy') return '/privacy';
  if (cleanPath === '/terms' || cleanPath === '/terms-of-service') return '/terms';
  return '/';
}

const ROUTE_TITLES = {
  '/': 'Build Channel — Desktop AI Studio tự động hóa YouTube',
  '/privacy': 'Privacy Policy — Build Channel',
  '/terms': 'Terms of Service — Build Channel',
};

export default function App() {
  const [route, setRoute] = useState(() => resolveRoute());

  useEffect(() => {
    const onRouteChange = () => {
      const next = resolveRoute();
      setRoute(next);
      window.scrollTo({ top: 0, behavior: 'auto' });
    };

    window.addEventListener('popstate', onRouteChange);
    window.addEventListener('hashchange', onRouteChange);
    return () => {
      window.removeEventListener('popstate', onRouteChange);
      window.removeEventListener('hashchange', onRouteChange);
    };
  }, []);

  useEffect(() => {
    document.title = ROUTE_TITLES[route] || ROUTE_TITLES['/'];
  }, [route]);

  const navigate = useCallback((targetPath, sectionId = null) => {
    const normalized =
      targetPath === '/privacy' || targetPath === '/terms' ? targetPath : '/';

    const currentHashRouting =
      window.location.protocol === 'file:' || window.location.hash.startsWith('#/');

    if (currentHashRouting) {
      window.location.hash = `#${normalized}`;
    } else if (window.location.pathname !== normalized || window.location.hash) {
      window.history.pushState({}, '', normalized);
    }

    setRoute(normalized);

    if (sectionId) {
      requestAnimationFrame(() => {
        setTimeout(() => {
          const el = document.getElementById(sectionId);
          if (el) {
            el.scrollIntoView({ behavior: 'smooth', block: 'start' });
          }
        }, 40);
      });
    } else {
      window.scrollTo({ top: 0, behavior: 'smooth' });
    }
  }, []);

  return (
    <div className="app-shell">
      <Navbar currentRoute={route} onNavigate={navigate} />
      <main className="main-content">
        {route === '/privacy' && <PrivacyPage onNavigate={navigate} />}
        {route === '/terms' && <TermsPage onNavigate={navigate} />}
        {route === '/' && <HomePage onNavigate={navigate} />}
      </main>
      <Footer onNavigate={navigate} />
    </div>
  );
}
