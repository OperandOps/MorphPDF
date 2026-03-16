import { useState, useEffect, useCallback } from 'react';
import { version } from '../../package.json';

// Persist theme to localStorage so it survives restarts
const THEME_KEY = 'morphpdf-theme';

function getInitialTheme() {
  try {
    const saved = localStorage.getItem(THEME_KEY);
    if (saved === 'light' || saved === 'dark') return saved;
  } catch {}
  // Respect OS preference on first launch
  return window.matchMedia?.('(prefers-color-scheme: dark)').matches ? 'dark' : 'light';
}

function applyTheme(theme) {
  document.documentElement.setAttribute('data-theme', theme === 'light' ? 'light' : '');
}

// Export so App.jsx can call on mount
export function initTheme() {
  const theme = getInitialTheme();
  applyTheme(theme);
  return theme;
}

export default function Titlebar() {
  const [theme, setTheme] = useState(getInitialTheme);

  useEffect(() => {
    applyTheme(theme);
    try { localStorage.setItem(THEME_KEY, theme); } catch {}
  }, [theme]);

  const toggle = useCallback(() => {
    setTheme(t => t === 'dark' ? 'light' : 'dark');
  }, []);

  const isDark = theme === 'dark';

  return (
    <div
      data-tauri-drag-region
      style={{
        height: 48,
        display: 'flex',
        alignItems: 'center',
        justifyContent: 'space-between',
        padding: '0 20px',
        background: 'transparent',
        borderBottom: '1px solid var(--border-subtle)',
        flexShrink: 0,
        zIndex: 10,
        position: 'relative',
        WebkitAppRegion: 'drag',
      }}
    >
      {/* Brand */}
      <div style={{
        display: 'flex', alignItems: 'center', gap: 10,
        WebkitAppRegion: 'no-drag',
      }}>
        <div style={{
          width: 28, height: 28, borderRadius: 8,
          background: 'linear-gradient(135deg, var(--accent-blue), var(--accent-violet))',
          display: 'flex', alignItems: 'center', justifyContent: 'center',
          fontSize: 13,
          boxShadow: '0 2px 8px rgba(79,124,247,0.2)',
        }}>
          ⚡
        </div>
        <span style={{
          fontFamily: 'var(--font-mono)',
          fontSize: 11,
          letterSpacing: 2,
          textTransform: 'uppercase',
          color: 'var(--text-muted)',
        }}>
          MorphPDF
        </span>
      </div>

      {/* Right side: theme toggle + version */}
      <div style={{
        display: 'flex', alignItems: 'center', gap: 10,
        WebkitAppRegion: 'no-drag',
      }}>
        {/* Theme toggle */}
        <button
          onClick={toggle}
          title={isDark ? 'Switch to light mode' : 'Switch to dark mode'}
          style={{
            background: 'rgba(255,255,255,0.04)',
            border: '1px solid var(--border-subtle)',
            borderRadius: 6,
            padding: '4px 8px',
            cursor: 'pointer',
            fontSize: 13,
            lineHeight: 1,
            color: 'var(--text-muted)',
            display: 'flex', alignItems: 'center', justifyContent: 'center',
            transition: 'background 0.15s, border-color 0.15s',
          }}
          onMouseEnter={e => e.currentTarget.style.background = 'rgba(255,255,255,0.08)'}
          onMouseLeave={e => e.currentTarget.style.background = 'rgba(255,255,255,0.04)'}
        >
          {isDark ? '☀️' : '🌙'}
        </button>

        {/* Version tag */}
        <div style={{
          fontFamily: 'var(--font-mono)',
          fontSize: 10,
          color: 'var(--text-muted)',
          background: 'rgba(255,255,255,0.03)',
          border: '1px solid var(--border-subtle)',
          borderRadius: 4,
          padding: '3px 8px',
        }}>
          v{version}
        </div>
      </div>
    </div>
  );
}
