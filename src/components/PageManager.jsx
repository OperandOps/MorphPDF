import { useState, useCallback, useEffect } from 'react';

async function invokeCmd(command, args) {
  if (window.__TAURI__) {
    const { invoke } = await import('@tauri-apps/api/tauri');
    return invoke(command, args);
  }
  return new Promise(res => setTimeout(() => res({ success: true, output_path: '/tmp/out.pdf', message: 'Done (dev)' }), 800));
}

async function pickSave(name) {
  if (window.__TAURI__) {
    const { save } = await import('@tauri-apps/api/dialog');
    return save({ defaultPath: name });
  }
  return `/tmp/${name}`;
}

async function pickOpen(accept) {
  if (window.__TAURI__) {
    const { open } = await import('@tauri-apps/api/dialog');
    const exts = accept.split(',').map(e => e.trim().replace(/^\./, ''));
    const result = await open({ multiple: false, filters: [{ name: 'PDF', extensions: exts }] });
    if (!result) return null;
    return { name: result.split(/[\\/]/).pop(), path: result };
  }
  return null;
}

export default function PageManager({ tool, onBack }) {
  const [fileRef, setFileRef]   = useState(null);
  const [pageCount, setPageCount] = useState(0);
  const [pages, setPages]       = useState([]); // [{ id: number, label: string, originalPage: number|0 }]
  const [drag, setDrag]         = useState(false);
  const [loading, setLoading]   = useState(false);
  const [state, setState]       = useState('idle'); // idle | loaded | saving | done | error
  const [progress, setProgress] = useState(0);
  const [result, setResult]     = useState(null);
  const [error, setError]       = useState('');
  const [nextId, setNextId]     = useState(1);

  // ── Load PDF via Tauri native file-drop ──────────────────────────────────
  useEffect(() => {
    if (!window.__TAURI__) return;
    let unDrop, unHover, unCancel;
    (async () => {
      const { listen } = await import('@tauri-apps/api/event');
      unHover  = await listen('tauri://file-drop-hover', () => setDrag(true));
      unCancel = await listen('tauri://file-drop-cancelled', () => setDrag(false));
      unDrop   = await listen('tauri://file-drop', async (event) => {
        setDrag(false);
        const paths = event.payload || [];
        const pdf = paths.find(p => p.toLowerCase().endsWith('.pdf'));
        if (pdf) loadPdf({ name: pdf.split(/[\\/]/).pop(), path: pdf });
      });
    })();
    return () => { unDrop?.(); unHover?.(); unCancel?.(); };
  }, []);

  const loadPdf = useCallback(async (ref) => {
    setLoading(true);
    setError('');
    try {
      const info = await invokeCmd('get_pdf_info', { fileRefs: [ref] });
      const count = info.pages || 0;
      setFileRef(ref);
      setPageCount(count);
      // Build initial page list (1-indexed, in order)
      let id = 1;
      const initial = Array.from({ length: count }, (_, i) => ({
        id: id++,
        label: `Page ${i + 1}`,
        originalPage: i + 1,
      }));
      setPages(initial);
      setNextId(id);
      setState('loaded');
    } catch (e) {
      setError(e.message || 'Failed to read PDF');
      setState('error');
    } finally {
      setLoading(false);
    }
  }, []);

  const handleBrowse = async () => {
    const ref = await pickOpen('.pdf');
    if (ref) loadPdf(ref);
  };

  // ── Page operations ───────────────────────────────────────────────────────
  const moveUp = (idx) => {
    if (idx === 0) return;
    setPages(prev => {
      const arr = [...prev];
      [arr[idx - 1], arr[idx]] = [arr[idx], arr[idx - 1]];
      return arr;
    });
  };

  const moveDown = (idx) => {
    setPages(prev => {
      if (idx >= prev.length - 1) return prev;
      const arr = [...prev];
      [arr[idx], arr[idx + 1]] = [arr[idx + 1], arr[idx]];
      return arr;
    });
  };

  const deletePage = (idx) => {
    setPages(prev => prev.filter((_, i) => i !== idx));
  };

  const duplicatePage = (idx) => {
    setPages(prev => {
      const arr = [...prev];
      const copy = { ...arr[idx], id: nextId };
      setNextId(n => n + 1);
      arr.splice(idx + 1, 0, copy);
      return arr;
    });
  };

  const addBlankPage = () => {
    setPages(prev => [...prev, {
      id: nextId,
      label: 'Blank Page',
      originalPage: 0, // 0 = blank in Rust
    }]);
    setNextId(n => n + 1);
  };

  // ── Save ─────────────────────────────────────────────────────────────────
  const handleSave = async () => {
    if (!fileRef || pages.length === 0) return;
    setState('saving');
    setError('');

    let unlisten = null;
    if (window.__TAURI__) {
      const { listen } = await import('@tauri-apps/api/event');
      unlisten = await listen('morph-progress', (event) => {
        setProgress(Number(event.payload));
      });
    }

    try {
      const baseName = fileRef.name.replace(/\.pdf$/i, '');
      const savePath = await pickSave(`${baseName}_managed.pdf`);
      if (!savePath) {
        if (unlisten) unlisten();
        setState('loaded');
        return;
      }

      const pageOrder = pages.map(p => p.originalPage).join(',');

      const res = await invokeCmd('manage_pages', {
        fileRefs: [fileRef],
        outputPath: savePath,
        options: { page_order: pageOrder },
      });

      if (unlisten) unlisten();
      setState('done');
      setResult({ path: savePath, message: res.message });
    } catch (e) {
      if (unlisten) unlisten();
      setError(e.message || 'Failed to save PDF');
      setState('loaded');
    }
  };

  const reset = () => {
    setFileRef(null); setPageCount(0); setPages([]);
    setState('idle'); setResult(null); setError(''); setNextId(1);
  };

  const openFolder = async () => {
    if (window.__TAURI__ && result?.path) {
      const { invoke } = await import('@tauri-apps/api/tauri');
      invoke('show_in_folder', { path: result.path });
    }
  };

  const color = tool.color;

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
        <div style={{ display: 'flex', alignItems: 'center', gap: 14, marginBottom: 22 }}>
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
            <h3 style={{ fontSize: 20, fontWeight: 700, marginBottom: 5 }}>Done!</h3>
            <p style={{ fontSize: 14, color: 'var(--text-secondary)', marginBottom: 6 }}>{result?.message}</p>
            {result?.path && (
              <p style={{ fontSize: 11, color: 'var(--text-muted)', fontFamily: 'var(--font-mono)', marginBottom: 24, wordBreak: 'break-all' }}>
                Saved to: {result.path}
              </p>
            )}
            <div style={{ display: 'flex', gap: 10, justifyContent: 'center' }}>
              <button onClick={openFolder} style={{
                border: 'none', borderRadius: 'var(--radius-md)', padding: '12px 24px',
                fontSize: 14, fontWeight: 600, fontFamily: 'var(--font-body)', cursor: 'pointer',
                color: 'white', background: `linear-gradient(135deg, ${color}, ${color}CC)`,
              }}>Show in Folder</button>
              <button onClick={reset} style={{
                background: 'rgba(255,255,255,0.05)', border: '1px solid var(--border-subtle)',
                color: 'var(--text-secondary)', borderRadius: 'var(--radius-md)',
                padding: '12px 20px', fontSize: 13, fontFamily: 'var(--font-body)', cursor: 'pointer',
              }}>Start Over</button>
            </div>
          </div>
        ) : state === 'idle' || !fileRef ? (
          /* Drop zone */
          <div
            onDragOver={e => { if (!window.__TAURI__) { e.preventDefault(); setDrag(true); }}}
            onDragLeave={() => { if (!window.__TAURI__) setDrag(false); }}
            onDrop={e => { if (!window.__TAURI__) { e.preventDefault(); setDrag(false); }}}
            onClick={handleBrowse}
            style={{
              border: `2px dashed ${drag ? color : 'var(--border-medium)'}`,
              borderRadius: 'var(--radius-lg)', padding: '44px 24px',
              textAlign: 'center', cursor: 'pointer',
              background: drag ? `${color}08` : 'rgba(255,255,255,0.01)',
              transition: 'all 0.3s', minHeight: 180,
              display: 'flex', flexDirection: 'column', alignItems: 'center', justifyContent: 'center', gap: 8,
            }}
          >
            {loading ? (
              <div style={{ color: 'var(--text-secondary)', fontSize: 14 }}>Loading PDF info...</div>
            ) : (
              <>
                <svg width="40" height="40" viewBox="0 0 24 24" fill="none"
                  stroke="rgba(255,255,255,0.22)" strokeWidth="1.5" strokeLinecap="round">
                  <path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4" />
                  <polyline points="17 8 12 3 7 8" /><line x1="12" y1="3" x2="12" y2="15" />
                </svg>
                <div style={{ color: 'var(--text-secondary)', fontSize: 14 }}>Drop a PDF here</div>
                <div style={{ color: 'var(--text-muted)', fontSize: 12 }}>or click to browse</div>
              </>
            )}
          </div>
        ) : (
          /* Page editor */
          <>
            {/* File info bar */}
            <div style={{
              display: 'flex', alignItems: 'center', justifyContent: 'space-between',
              background: 'rgba(255,255,255,0.03)', border: '1px solid var(--border-subtle)',
              borderRadius: 10, padding: '10px 14px', marginBottom: 18,
            }}>
              <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
                <span style={{ fontSize: 15 }}>📄</span>
                <span style={{ color: 'var(--text-primary)', fontSize: 13 }}>{fileRef.name}</span>
                <span style={{ color: 'var(--text-muted)', fontSize: 11, fontFamily: 'var(--font-mono)' }}>
                  {pageCount} pages originally
                </span>
              </div>
              <button onClick={reset} style={{
                background: 'none', border: '1px solid var(--border-subtle)',
                color: 'var(--text-muted)', borderRadius: 6, padding: '3px 9px',
                fontSize: 11, cursor: 'pointer', fontFamily: 'var(--font-body)',
              }}>Change file</button>
            </div>

            {/* Page list */}
            <div style={{ display: 'flex', flexDirection: 'column', gap: 6, marginBottom: 16 }}>
              {pages.length === 0 ? (
                <div style={{
                  textAlign: 'center', padding: '24px', color: 'var(--text-muted)', fontSize: 13,
                  border: '1px dashed var(--border-subtle)', borderRadius: 10,
                }}>
                  All pages deleted — add some back or add blank pages
                </div>
              ) : (
                pages.map((page, idx) => (
                  <div key={page.id} style={{
                    display: 'flex', alignItems: 'center', gap: 8,
                    background: 'rgba(255,255,255,0.03)', border: '1px solid var(--border-subtle)',
                    borderRadius: 10, padding: '10px 12px',
                    transition: 'background 0.15s',
                  }}>
                    {/* Position number */}
                    <span style={{
                      width: 24, textAlign: 'center',
                      fontFamily: 'var(--font-mono)', fontSize: 10,
                      color: 'var(--text-muted)',
                    }}>{idx + 1}</span>

                    {/* Page icon + label */}
                    <div style={{
                      width: 32, height: 40, borderRadius: 4, flexShrink: 0,
                      background: page.originalPage === 0
                        ? 'rgba(255,255,255,0.06)'
                        : `${color}15`,
                      border: `1px solid ${page.originalPage === 0 ? 'var(--border-subtle)' : color + '30'}`,
                      display: 'flex', alignItems: 'center', justifyContent: 'center',
                      fontSize: 10, color: page.originalPage === 0 ? 'var(--text-muted)' : color,
                      fontFamily: 'var(--font-mono)', fontWeight: 600,
                    }}>
                      {page.originalPage === 0 ? '∅' : page.originalPage}
                    </div>

                    <span style={{ flex: 1, fontSize: 13, color: 'var(--text-primary)' }}>
                      {page.label}
                    </span>

                    {/* Controls */}
                    <div style={{ display: 'flex', gap: 4 }}>
                      <IconBtn title="Move up" disabled={idx === 0} onClick={() => moveUp(idx)}>↑</IconBtn>
                      <IconBtn title="Move down" disabled={idx === pages.length - 1} onClick={() => moveDown(idx)}>↓</IconBtn>
                      <IconBtn title="Duplicate" onClick={() => duplicatePage(idx)}>⧉</IconBtn>
                      <IconBtn title="Delete" onClick={() => deletePage(idx)} danger>✕</IconBtn>
                    </div>
                  </div>
                ))
              )}
            </div>

            {/* Add blank page */}
            <button onClick={addBlankPage} title="Insert a blank page at the end of the list. Drag it to any position using the ↑↓ arrows." style={{
              width: '100%', background: 'rgba(255,255,255,0.02)',
              border: '1px dashed var(--border-medium)', borderRadius: 10,
              color: 'var(--text-muted)', padding: '10px', fontSize: 13,
              cursor: 'pointer', fontFamily: 'var(--font-body)', marginBottom: 18,
              transition: 'all 0.2s',
            }}>
              + Insert Blank Page
            </button>

            {/* Summary */}
            <div style={{
              fontSize: 12, color: 'var(--text-muted)', textAlign: 'center', marginBottom: 16,
              fontFamily: 'var(--font-mono)',
            }}>
              {pages.length} page{pages.length !== 1 ? 's' : ''} in output
              {pages.length !== pageCount && (
                <span style={{ color: color, marginLeft: 8 }}>
                  (was {pageCount})
                </span>
              )}
            </div>

            {error && (
              <div style={{
                marginBottom: 14, padding: '10px 14px',
                background: 'rgba(244,63,94,0.07)', border: '1px solid rgba(244,63,94,0.18)',
                borderRadius: 8, color: 'var(--accent-rose)', fontSize: 13,
              }}>{error}</div>
            )}

            <button
              disabled={pages.length === 0 || state === 'saving'}
              onClick={handleSave}
              style={{
                width: '100%', border: 'none', borderRadius: 'var(--radius-md)',
                padding: '14px', fontSize: 15, fontWeight: 600,
                fontFamily: 'var(--font-body)', cursor: pages.length > 0 ? 'pointer' : 'not-allowed',
                color: 'white',
                background: `linear-gradient(135deg, ${color}, ${color}CC)`,
                opacity: pages.length > 0 ? 1 : 0.35,
                display: 'flex', alignItems: 'center', justifyContent: 'center', gap: 9,
                boxShadow: pages.length > 0 ? `0 4px 18px ${color}28` : 'none',
                transition: 'all 0.3s',
              }}
            >
              {state === 'saving' ? (
                <>
                  <span style={{
                    width: 15, height: 15, border: '2px solid rgba(255,255,255,0.3)',
                    borderTopColor: 'white', borderRadius: '50%',
                    animation: 'spin 0.7s linear infinite', display: 'inline-block',
                  }} />
                  {progress > 0 ? `${Math.round(progress)}%` : 'Saving...'}
                </>
              ) : 'Save PDF'}
            </button>
          </>
        )}
      </div>
    </div>
  );
}

function IconBtn({ children, onClick, disabled, danger, title }) {
  return (
    <button
      title={title}
      disabled={disabled}
      onClick={onClick}
      style={{
        width: 28, height: 28,
        background: danger ? 'rgba(244,63,94,0.08)' : 'rgba(255,255,255,0.05)',
        border: `1px solid ${danger ? 'rgba(244,63,94,0.2)' : 'var(--border-subtle)'}`,
        color: disabled ? 'var(--text-muted)' : danger ? 'var(--accent-rose)' : 'var(--text-secondary)',
        borderRadius: 6, cursor: disabled ? 'not-allowed' : 'pointer',
        fontSize: 12, display: 'flex', alignItems: 'center', justifyContent: 'center',
        opacity: disabled ? 0.35 : 1, transition: 'all 0.15s',
        fontFamily: 'var(--font-body)',
      }}
    >
      {children}
    </button>
  );
}
