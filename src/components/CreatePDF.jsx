import { useState } from 'react';

async function invokeCmd(command, args) {
  if (window.__TAURI__) {
    const { invoke } = await import('@tauri-apps/api/tauri');
    return invoke(command, args);
  }
  return new Promise(res => setTimeout(() => res({ success: true, output_path: '/tmp/out.pdf', message: 'Created (dev)' }), 1000));
}

async function pickSave(name) {
  if (window.__TAURI__) {
    const { save } = await import('@tauri-apps/api/dialog');
    return save({ defaultPath: name });
  }
  return `/tmp/${name}`;
}

const TEMPLATES = [
  { id: 'blank',   label: 'Blank',    icon: '⬜', desc: 'Clean empty pages' },
  { id: 'lined',   label: 'Lined',    icon: '📓', desc: 'Horizontal ruled lines' },
  { id: 'grid',    label: 'Grid',     icon: '▦',  desc: 'Square graph paper grid' },
  { id: 'dotgrid', label: 'Dot Grid', icon: '⁘',  desc: 'Dot grid for bullet journals' },
];

export default function CreatePDF({ tool, onBack }) {
  const [template, setTemplate]   = useState('blank');
  const [pageSize, setPageSize]   = useState('a4');
  const [orient, setOrient]       = useState('portrait');
  const [pageCount, setPageCount] = useState(1);
  const [title, setTitle]         = useState('');
  const [state, setState]         = useState('idle'); // idle | creating | done | error
  const [progress, setProgress]   = useState(0);
  const [result, setResult]       = useState(null);
  const [error, setError]         = useState('');

  const color = tool.color;

  const handleCreate = async () => {
    setState('creating'); setError(''); setProgress(0);

    let unlisten = null;
    if (window.__TAURI__) {
      const { listen } = await import('@tauri-apps/api/event');
      unlisten = await listen('morph-progress', (event) => {
        setProgress(Number(event.payload));
      });
    }

    try {
      const name = (title || `MorphPDF_${template}`).replace(/[^a-zA-Z0-9_\- ]/g, '');
      const savePath = await pickSave(`${name}.pdf`);
      if (!savePath) {
        if (unlisten) unlisten();
        setState('idle');
        return;
      }

      const res = await invokeCmd('create_pdf', {
        outputPath: savePath,
        options: {
          template,
          page_size: pageSize,
          orientation: orient,
          page_count: pageCount,
          doc_title: title || `MorphPDF Document`,
        },
      });

      if (unlisten) unlisten();
      setState('done');
      setResult({ path: savePath, message: res.message });
    } catch (e) {
      if (unlisten) unlisten();
      setError(e.message || 'Failed to create PDF');
      setState('idle');
    }
  };

  const reset = () => {
    setTemplate('blank'); setPageSize('a4'); setOrient('portrait');
    setPageCount(1); setTitle(''); setState('idle'); setResult(null); setError('');
  };

  const openFolder = async () => {
    if (window.__TAURI__ && result?.path) {
      const { invoke } = await import('@tauri-apps/api/tauri');
      invoke('show_in_folder', { path: result.path });
    }
  };

  return (
    <div className="animate-in" style={{ paddingTop: 24 }}>
      <button onClick={onBack} style={{
        background: 'rgba(255,255,255,0.04)', border: '1px solid var(--border-subtle)',
        color: 'var(--text-secondary)', borderRadius: 8, padding: '8px 14px',
        fontSize: 13, fontFamily: 'var(--font-body)', cursor: 'pointer',
        display: 'inline-flex', alignItems: 'center', gap: 7, marginBottom: 18,
      }}>← All tools</button>

      <div style={{
        background: 'var(--bg-surface)', border: '1px solid var(--border-subtle)',
        borderRadius: 'var(--radius-xl)', padding: '28px 26px',
      }}>
        {/* Header */}
        <div style={{ display: 'flex', alignItems: 'center', gap: 14, marginBottom: 26 }}>
          <div style={{
            width: 44, height: 44, borderRadius: 12, background: tool.colorLight,
            display: 'flex', alignItems: 'center', justifyContent: 'center',
            fontSize: 20, border: `1px solid ${color}20`,
          }}>{tool.icon}</div>
          <div>
            <h2 style={{ fontSize: 20, fontWeight: 700 }}>{tool.label}</h2>
            <p style={{ fontSize: 13, color: 'var(--text-muted)', marginTop: 1 }}>{tool.desc}</p>
          </div>
        </div>

        {state === 'done' ? (
          <div className="animate-in" style={{ textAlign: 'center', padding: '24px 0' }}>
            <div style={{
              width: 64, height: 64, borderRadius: '50%',
              background: `${color}14`, border: `2px solid ${color}30`,
              display: 'flex', alignItems: 'center', justifyContent: 'center',
              margin: '0 auto 18px',
            }}>
              <svg width="28" height="28" viewBox="0 0 24 24" fill="none"
                stroke={color} strokeWidth="2.5" strokeLinecap="round"><polyline points="20 6 9 17 4 12" /></svg>
            </div>
            <h3 style={{ fontSize: 20, fontWeight: 700, marginBottom: 5 }}>Created!</h3>
            <p style={{ fontSize: 14, color: 'var(--text-secondary)', marginBottom: 6 }}>{result?.message}</p>
            {result?.path && (
              <p style={{ fontSize: 11, color: 'var(--text-muted)', fontFamily: 'var(--font-mono)', marginBottom: 24, wordBreak: 'break-all' }}>
                Saved to: {result.path}
              </p>
            )}
            <div style={{ display: 'flex', gap: 10, justifyContent: 'center' }}>
              <button onClick={openFolder} style={{
                border: 'none', borderRadius: 'var(--radius-md)', padding: '12px 24px',
                fontSize: 14, fontWeight: 600, fontFamily: 'var(--font-body)',
                cursor: 'pointer', color: 'white',
                background: `linear-gradient(135deg, ${color}, ${color}CC)`,
              }}>Show in Folder</button>
              <button onClick={reset} style={{
                background: 'rgba(255,255,255,0.05)', border: '1px solid var(--border-subtle)',
                color: 'var(--text-secondary)', borderRadius: 'var(--radius-md)',
                padding: '12px 20px', fontSize: 13, fontFamily: 'var(--font-body)', cursor: 'pointer',
              }}>Create Another</button>
            </div>
          </div>
        ) : (
          <>
            {/* Template picker */}
            <div style={{ marginBottom: 22 }}>
              <Label>Template</Label>
              <div style={{ display: 'grid', gridTemplateColumns: 'repeat(4, 1fr)', gap: 8, marginTop: 8 }}>
                {TEMPLATES.map(t => (
                  <div
                    key={t.id}
                    onClick={() => setTemplate(t.id)}
                    style={{
                      border: `2px solid ${template === t.id ? color : 'var(--border-subtle)'}`,
                      borderRadius: 12, padding: '14px 10px',
                      textAlign: 'center', cursor: 'pointer',
                      background: template === t.id ? `${color}10` : 'rgba(255,255,255,0.02)',
                      transition: 'all 0.2s',
                    }}
                  >
                    <div style={{ fontSize: 24, marginBottom: 6 }}>{t.icon}</div>
                    <div style={{
                      fontSize: 13, fontWeight: 600,
                      color: template === t.id ? color : 'var(--text-primary)',
                    }}>{t.label}</div>
                    <div style={{ fontSize: 10, color: 'var(--text-muted)', marginTop: 3 }}>{t.desc}</div>
                  </div>
                ))}
              </div>
            </div>

            {/* Settings row */}
            <div style={{ display: 'flex', gap: 12, flexWrap: 'wrap', marginBottom: 18 }}>
              <Sel label="Page Size" value={pageSize} onChange={setPageSize}
                items={[['a4','A4'],['letter','US Letter'],['legal','US Legal'],['a5','A5'],['a3','A3']]} />
              <Sel label="Orientation" value={orient} onChange={setOrient}
                items={[['portrait','Portrait'],['landscape','Landscape']]} />
              <div style={{ flex: 1, minWidth: 120 }}>
                <Label>Page Count</Label>
                <input
                  type="number" min={1} max={200} value={pageCount}
                  onChange={e => setPageCount(Math.max(1, Math.min(200, parseInt(e.target.value) || 1)))}
                  style={{
                    width: '100%', padding: '9px 12px', marginTop: 5,
                    background: 'rgba(255,255,255,0.04)', border: '1px solid var(--border-subtle)',
                    borderRadius: 8, color: 'var(--text-primary)',
                    fontFamily: 'var(--font-body)', fontSize: 13, outline: 'none',
                  }}
                />
              </div>
            </div>

            {/* Title */}
            <div style={{ marginBottom: 22 }}>
              <Label>Document Title <span style={{ color: 'var(--text-muted)', fontWeight: 400 }}>(optional)</span></Label>
              <input
                type="text" value={title} placeholder="My Document"
                onChange={e => setTitle(e.target.value)}
                style={{
                  width: '100%', padding: '9px 12px', marginTop: 5,
                  background: 'rgba(255,255,255,0.04)', border: '1px solid var(--border-subtle)',
                  borderRadius: 8, color: 'var(--text-primary)',
                  fontFamily: 'var(--font-body)', fontSize: 13, outline: 'none',
                }}
              />
            </div>

            {error && (
              <div style={{
                marginBottom: 14, padding: '10px 14px',
                background: 'rgba(244,63,94,0.07)', border: '1px solid rgba(244,63,94,0.18)',
                borderRadius: 8, color: 'var(--accent-rose)', fontSize: 13,
              }}>{error}</div>
            )}

            <button
              disabled={state === 'creating'}
              onClick={handleCreate}
              style={{
                width: '100%', border: 'none', borderRadius: 'var(--radius-md)',
                padding: '14px', fontSize: 15, fontWeight: 600,
                fontFamily: 'var(--font-body)', cursor: 'pointer', color: 'white',
                background: `linear-gradient(135deg, ${color}, ${color}CC)`,
                display: 'flex', alignItems: 'center', justifyContent: 'center', gap: 9,
                boxShadow: `0 4px 18px ${color}28`, transition: 'all 0.3s',
                opacity: state === 'creating' ? 0.7 : 1,
              }}
            >
              {state === 'creating' ? (
                <>
                  <span style={{
                    width: 15, height: 15, border: '2px solid rgba(255,255,255,0.3)',
                    borderTopColor: 'white', borderRadius: '50%',
                    animation: 'spin 0.7s linear infinite', display: 'inline-block',
                  }} />
                  {progress > 0 ? `${Math.round(progress)}%` : 'Creating...'}
                </>
              ) : `Generate ${pageCount > 1 ? pageCount + ' Page ' : ''}PDF`}
            </button>
          </>
        )}
      </div>
    </div>
  );
}

function Label({ children }) {
  return (
    <div style={{
      fontSize: 10, fontWeight: 600, color: 'var(--text-secondary)',
      textTransform: 'uppercase', letterSpacing: 0.5, fontFamily: 'var(--font-mono)',
    }}>{children}</div>
  );
}

function Sel({ label, value, onChange, items }) {
  return (
    <div style={{ flex: 1, minWidth: 130 }}>
      <Label>{label}</Label>
      <select value={value} onChange={e => onChange(e.target.value)}
        style={{
          width: '100%', padding: '9px 12px', marginTop: 5,
          background: 'rgba(255,255,255,0.04)', border: '1px solid var(--border-subtle)',
          borderRadius: 8, color: 'var(--text-primary)',
          fontFamily: 'var(--font-body)', fontSize: 13,
          outline: 'none', cursor: 'pointer', appearance: 'none',
          backgroundImage: `url("data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' width='12' height='12' viewBox='0 0 24 24' fill='none' stroke='rgba(255,255,255,0.3)' stroke-width='2'%3E%3Cpolyline points='6 9 12 15 18 9'%3E%3C/polyline%3E%3C/svg%3E")`,
          backgroundRepeat: 'no-repeat', backgroundPosition: 'right 10px center',
        }}>
        {items.map(([v, l]) => <option key={v} value={v} style={{ background: '#1a1a2e' }}>{l}</option>)}
      </select>
    </div>
  );
}
