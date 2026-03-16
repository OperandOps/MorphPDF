export default function Titlebar() {
  const isTauri = window.__TAURI__ !== undefined;

  // Only show custom titlebar inside Tauri (not in browser dev)
  // In production Tauri, we use a frameless window with custom drag region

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
        // Allow dragging the window from titlebar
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

      {/* Version tag */}
      <div style={{
        fontFamily: 'var(--font-mono)',
        fontSize: 10,
        color: 'var(--text-muted)',
        background: 'rgba(255,255,255,0.03)',
        border: '1px solid var(--border-subtle)',
        borderRadius: 4,
        padding: '3px 8px',
        WebkitAppRegion: 'no-drag',
      }}>
        v1.2.0
      </div>

      {/* Window controls are handled natively by Tauri on Windows/Linux */}
      {/* On macOS, the native traffic lights show automatically */}
    </div>
  );
}
