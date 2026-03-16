import React, { useState, useCallback, useEffect, useRef } from 'react';

// ─── Tauri Bridge ───────────────────────────────────────────────────────────

async function invokeConvert(command, args) {
  if (window.__TAURI__) {
    const { invoke } = await import('@tauri-apps/api/tauri');
    return invoke(command, args);
  }
  // Dev mode simulation
  return new Promise((resolve) => {
    setTimeout(() => resolve({
      success: true,
      output_path: args.output_path || '/tmp/output',
      message: 'Converted successfully (dev mode)',
    }), 1800);
  });
}

async function pickSaveLocation(defaultName) {
  if (window.__TAURI__) {
    const { save } = await import('@tauri-apps/api/dialog');
    return save({ defaultPath: defaultName });
  }
  return `/tmp/${defaultName}`;
}

async function pickOutputFolder() {
  if (window.__TAURI__) {
    const { open } = await import('@tauri-apps/api/dialog');
    return open({ directory: true, title: 'Choose output folder' });
  }
  return '/tmp';
}

async function pickOpenFiles(accept, multi) {
  if (window.__TAURI__) {
    const { open } = await import('@tauri-apps/api/dialog');
    // Build filters from the accept string e.g. ".pdf,.docx"
    const exts = accept
      .split(',')
      .map(e => e.trim().replace(/^\./, ''))
      .filter(Boolean);

    const result = await open({
      multiple: multi,
      filters: [{ name: 'Files', extensions: exts }],
    });

    if (!result) return [];
    const paths = Array.isArray(result) ? result : [result];
    return paths.map(p => ({
      name: p.split(/[\\/]/).pop(),
      path: p,
    }));
  }
  // Dev fallback — can't get real paths in browser
  return [];
}

function formatBytes(b) {
  if (b < 1024) return b + ' B';
  if (b < 1048576) return (b / 1024).toFixed(1) + ' KB';
  return (b / 1048576).toFixed(1) + ' MB';
}

// ─── Drop Zone ─────────────────────────────────────────────────────────────
// Uses Tauri's native file-drop event to receive OS-level paths.
// Falls back to the HTML file input (no paths) only in dev/browser mode.

function DropZone({ tool, files, onFiles, onRemove }) {
  const [drag, setDrag] = useState(false);
  const zoneRef = useRef();
  const inputRef = useRef();

  // Listen for Tauri native file-drop events (gives real OS paths)
  useEffect(() => {
    if (!window.__TAURI__) return;

    let unlistenDrop, unlistenHover, unlistenCancel;

    (async () => {
      const { listen } = await import('@tauri-apps/api/event');

      unlistenHover = await listen('tauri://file-drop-hover', () => {
        setDrag(true);
      });

      unlistenCancel = await listen('tauri://file-drop-cancelled', () => {
        setDrag(false);
      });

      unlistenDrop = await listen('tauri://file-drop', (event) => {
        setDrag(false);
        const droppedPaths = event.payload; // string[]
        if (!droppedPaths?.length) return;

        // Filter to accepted extensions
        const acceptedExts = tool.accept
          .split(',')
          .map(e => e.trim().toLowerCase());

        const refs = droppedPaths
          .filter(p => acceptedExts.some(ext => p.toLowerCase().endsWith(ext)))
          .map(p => ({ name: p.split(/[\\/]/).pop(), path: p }));

        if (refs.length) onFiles(refs);
      });
    })();

    return () => {
      unlistenDrop?.();
      unlistenHover?.();
      unlistenCancel?.();
    };
  }, [tool.accept, onFiles]);

  const handleBrowse = async () => {
    const refs = await pickOpenFiles(tool.accept, tool.multi);
    if (refs.length) onFiles(refs);
  };

  // Browser-mode fallback (dev only — no real paths, just names for display)
  const handleBrowserDrop = (e) => {
    if (window.__TAURI__) return; // handled by native event above
    e.preventDefault();
    setDrag(false);
    const items = Array.from(e.dataTransfer.files).map(f => ({
      name: f.name,
      path: f.name, // no real path in browser
    }));
    if (items.length) onFiles(items);
  };

  return (
    <div
      ref={zoneRef}
      className="no-select"
      onDragOver={e => { if (!window.__TAURI__) { e.preventDefault(); setDrag(true); } }}
      onDragLeave={() => { if (!window.__TAURI__) setDrag(false); }}
      onDrop={handleBrowserDrop}
      onClick={handleBrowse}
      style={{
        border: `2px dashed ${drag ? tool.color : 'var(--border-medium)'}`,
        borderRadius: 'var(--radius-lg)',
        padding: files.length ? '16px' : '44px 24px',
        textAlign: 'center', cursor: 'pointer',
        transition: 'all 0.3s',
        background: drag ? `${tool.color}08` : 'rgba(255,255,255,0.01)',
        minHeight: 150,
        display: 'flex', flexDirection: 'column',
        alignItems: 'center', justifyContent: 'center', gap: 8,
      }}
    >
      {files.length === 0 ? (
        <>
          <svg width="40" height="40" viewBox="0 0 24 24" fill="none"
            stroke="rgba(255,255,255,0.22)" strokeWidth="1.5" strokeLinecap="round">
            <path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4" />
            <polyline points="17 8 12 3 7 8" /><line x1="12" y1="3" x2="12" y2="15" />
          </svg>
          <div style={{ color: 'var(--text-secondary)', fontSize: 14 }}>
            Drop {tool.from.toLowerCase()} file{tool.multi ? 's' : ''} here
          </div>
          <div style={{ color: 'var(--text-muted)', fontSize: 12 }}>
            or click to browse · {tool.accept.replace(/\./g, '').toUpperCase().replace(/,/g, ', ')}
          </div>
          {tool.minFiles && (
            <div style={{ color: 'var(--text-muted)', fontSize: 11, marginTop: 2 }}>
              Minimum {tool.minFiles} files required
            </div>
          )}
        </>
      ) : (
        <div style={{ width: '100%', display: 'flex', flexDirection: 'column', gap: 5 }}>
          {files.map((f, i) => (
            <div key={i} style={{
              display: 'flex', alignItems: 'center', justifyContent: 'space-between',
              background: 'rgba(255,255,255,0.04)', borderRadius: 8, padding: '9px 12px',
            }}>
              <div style={{ display: 'flex', alignItems: 'center', gap: 8, overflow: 'hidden' }}>
                <span style={{ fontSize: 15 }}>{tool.icon}</span>
                <span style={{
                  color: 'var(--text-primary)', fontSize: 13,
                  whiteSpace: 'nowrap', overflow: 'hidden',
                  textOverflow: 'ellipsis', maxWidth: 280,
                }}>{f.name}</span>
                <span style={{
                  color: 'var(--text-muted)', fontSize: 10,
                  fontFamily: 'var(--font-mono)',
                  maxWidth: 200, overflow: 'hidden', textOverflow: 'ellipsis',
                  whiteSpace: 'nowrap',
                }}>{f.path}</span>
              </div>
              <button onClick={e => { e.stopPropagation(); onRemove(i); }}
                style={{
                  background: 'rgba(244,63,94,0.1)', border: 'none',
                  color: 'var(--accent-rose)', borderRadius: 5,
                  padding: '3px 8px', cursor: 'pointer', fontSize: 11,
                  fontFamily: 'var(--font-body)',
                }}>Remove</button>
            </div>
          ))}
          {tool.multi && (
            <div style={{ color: 'var(--text-muted)', fontSize: 11, textAlign: 'center', marginTop: 3 }}>
              + Drop or click to add more
            </div>
          )}
        </div>
      )}
    </div>
  );
}

// ─── Options Panels ─────────────────────────────────────────────────────────

function Note({ children }) {
  return (
    <div style={{
      marginTop: 10, padding: '8px 12px',
      background: 'rgba(255,255,255,0.03)',
      border: '1px solid var(--border-subtle)',
      borderRadius: 8, fontSize: 11,
      color: 'var(--text-muted)', lineHeight: 1.5,
    }}>
      ℹ️ {children}
    </div>
  );
}

function ToolOptions({ tool, options, setOpt }) {
  const id = tool.id;

  if (id === 'docx-to-pdf') {
    return <Note>Images and basic formatting are preserved. Complex tables and advanced layouts may simplify.</Note>;
  }
  if (id === 'pdf-to-docx') {
    return <Note>Text is extracted but formatting, tables, and images are not preserved. Works best on text-heavy PDFs.</Note>;
  }
  if (id === 'img-to-pdf') {
    return (
      <Row>
        <Sel label="Page Size" value={options.page_size || 'a4'} onChange={v => setOpt('page_size', v)}
          items={[['a4','A4'],['letter','US Letter'],['legal','US Legal'],['fit','Fit to Image']]} />
        <Sel label="Orientation" value={options.orientation || 'portrait'} onChange={v => setOpt('orientation', v)}
          items={[['portrait','Portrait'],['landscape','Landscape'],['auto','Auto-detect']]} />
        <Sel label="Quality" value={options.quality || 'high'} onChange={v => setOpt('quality', v)}
          items={[['high','High'],['medium','Medium'],['low','Low']]} />
      </Row>
    );
  }
  if (id === 'pdf-to-img') {
    return (
      <>
        <Row>
          <Sel label="Format" value={options.format || 'png'} onChange={v => setOpt('format', v)}
            items={[['png','PNG (lossless)'],['jpg','JPEG (smaller)']]} />
          <Sel label="Resolution" value={options.dpi || '150'} onChange={v => setOpt('dpi', v)}
            items={[['72','72 DPI'],['150','150 DPI'],['300','300 DPI (print)']]} />
        </Row>
        <Note>Renders each page as an image using the bundled pdftoppm engine.</Note>
      </>
    );
  }
  if (id === 'split-pdf') {
    return (
      <Row>
        <TextInput label="Pages" placeholder="e.g. 1-3, 5, 7-9 or leave blank for all"
          value={options.pages || ''} onChange={v => setOpt('pages', v)} />
      </Row>
    );
  }
  if (id === 'compress-pdf') {
    return (
      <Row>
        <Sel label="Compression Level" value={options.compress_level || 'medium'} onChange={v => setOpt('compress_level', v)}
          items={[['low','Low (faster)'],['medium','Medium (balanced)'],['high','High (smallest file)']]} />
      </Row>
    );
  }
  if (id === 'rotate-pdf') {
    return (
      <Row>
        <Sel label="Rotation" value={String(options.rotation || 90)} onChange={v => setOpt('rotation', parseInt(v))}
          items={[['90','90° clockwise'],['180','180°'],['270','90° counter-clockwise']]} />
        <TextInput label="Pages" placeholder="all (or e.g. 1-3, 5)"
          value={options.pages || ''} onChange={v => setOpt('pages', v)} />
      </Row>
    );
  }
  if (id === 'protect-pdf' || id === 'unlock-pdf') {
    return (
      <Row>
        <TextInput label="Password" placeholder={id === 'protect-pdf' ? 'Enter password to set' : 'Enter current password'}
          value={options.password || ''} onChange={v => setOpt('password', v)} type="password" />
      </Row>
    );
  }
  if (id === 'watermark-pdf') {
    return (
      <Row>
        <TextInput label="Watermark Text" placeholder="e.g. CONFIDENTIAL, DRAFT, DO NOT COPY"
          value={options.watermark_text || ''} onChange={v => setOpt('watermark_text', v)} />
        <Sel label="Position" value={options.position || 'diagonal'} onChange={v => setOpt('position', v)}
          items={[['diagonal','Diagonal (center)'],['center','Centered'],['top','Top'],['bottom','Bottom']]} />
        <Sel label="Opacity" value={options.opacity || '0.25'} onChange={v => setOpt('opacity', v)}
          items={[['0.1','Very light'],['0.25','Light (default)'],['0.5','Medium'],['0.8','Bold']]} />
      </Row>
    );
  }
  if (id === 'add-page-numbers') {
    return (
      <Row>
        <Sel label="Position" value={options.position || 'bottom-center'} onChange={v => setOpt('position', v)}
          items={[
            ['bottom-center','Bottom Center'],['bottom-left','Bottom Left'],['bottom-right','Bottom Right'],
            ['top-center','Top Center'],['top-left','Top Left'],['top-right','Top Right'],
          ]} />
        <TextInput label="Start Number" placeholder="1"
          value={options.start_number || ''} onChange={v => setOpt('start_number', parseInt(v) || 1)} />
      </Row>
    );
  }
  if (id === 'redact-pdf') {
    return (
      <>
        <Row>
          <TextInput label="Pages to Redact" placeholder="e.g. 1,3,5-7 or leave blank for all"
            value={options.pages || ''} onChange={v => setOpt('pages', v)} />
        </Row>
        <div style={{
          marginTop: 10, padding: '9px 14px',
          background: 'rgba(244,63,94,0.08)',
          border: '1px solid rgba(244,63,94,0.35)',
          borderRadius: 8, fontSize: 11,
          color: '#f87171', lineHeight: 1.55,
        }}>
          ⚠️ <strong>This is permanent.</strong> Content streams, fonts, images, and annotations
          on the selected pages are destroyed and cannot be recovered — not even with a PDF editor.
          Work on a copy if you're unsure.
        </div>
      </>
    );
  }
  return null;
}

function Row({ children }) {
  return <div style={{ display: 'flex', gap: 12, flexWrap: 'wrap', marginTop: 18 }}>{children}</div>;
}

function Sel({ label, value, onChange, items }) {
  return (
    <div style={{ flex: 1, minWidth: 150 }}>
      <label style={{
        display: 'block', fontSize: 10, fontWeight: 600,
        color: 'var(--text-secondary)', marginBottom: 5,
        textTransform: 'uppercase', letterSpacing: 0.5,
        fontFamily: 'var(--font-mono)',
      }}>{label}</label>
      <select value={value} onChange={e => onChange(e.target.value)}
        onClick={e => e.stopPropagation()}
        style={{
          width: '100%', padding: '9px 12px',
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

function TextInput({ label, value, onChange, placeholder, type = 'text' }) {
  return (
    <div style={{ flex: 1, minWidth: 200 }}>
      <label style={{
        display: 'block', fontSize: 10, fontWeight: 600,
        color: 'var(--text-secondary)', marginBottom: 5,
        textTransform: 'uppercase', letterSpacing: 0.5,
        fontFamily: 'var(--font-mono)',
      }}>{label}</label>
      <input type={type} value={value} placeholder={placeholder}
        onChange={e => onChange(e.target.value)}
        onClick={e => e.stopPropagation()}
        style={{
          width: '100%', padding: '9px 12px',
          background: 'rgba(255,255,255,0.04)', border: '1px solid var(--border-subtle)',
          borderRadius: 8, color: 'var(--text-primary)',
          fontFamily: 'var(--font-body)', fontSize: 13, outline: 'none',
        }}
      />
    </div>
  );
}

// ─── Main Workspace ─────────────────────────────────────────────────────────

export default function Workspace({ conversion: tool, onBack }) {
  const [files, setFiles] = useState([]);
  const [options, setOptions] = useState({});
  const [state, setState] = useState('idle');
  const [progress, setProgress] = useState(0);
  const [result, setResult] = useState(null);
  const [batchResults, setBatchResults] = useState(null); // { done, failed, outputDir }
  const [error, setError] = useState('');

  const setOpt = useCallback((key, val) => {
    setOptions(prev => ({ ...prev, [key]: val }));
  }, []);

  const handleFiles = useCallback((newRefs) => {
    if (tool.multi) setFiles(prev => [...prev, ...newRefs]);
    else setFiles(newRefs.slice(0, 1));
    setState('idle'); setError('');
  }, [tool.multi]);

  const handleRemove = useCallback((idx) => {
    setFiles(prev => prev.filter((_, i) => i !== idx));
    setState('idle');
  }, []);

  const canConvert = () => {
    if (files.length === 0) return false;
    if (tool.minFiles && files.length < tool.minFiles) return false;
    if (tool.needsPassword && !options.password) return false;
    return state !== 'converting';
  };

  const unlistenRef = React.useRef(null);

  // Guarantee listener cleanup if component unmounts mid-conversion
  useEffect(() => {
    return () => {
      if (unlistenRef.current) {
        unlistenRef.current();
        unlistenRef.current = null;
      }
    };
  }, []);

  const handleConvert = useCallback(async () => {
    if (!canConvert()) return;

    const cleanup = () => {
      if (unlistenRef.current) {
        unlistenRef.current();
        unlistenRef.current = null;
      }
    };

    if (window.__TAURI__) {
      const { listen } = await import('@tauri-apps/api/event');
      unlistenRef.current = await listen('morph-progress', (event) => {
        setProgress(Number(event.payload));
      });
    }

    // ── Batch mode: multiple files on a single-file tool ─────────────────────
    // When a user drops multiple files onto a tool that takes one file at a time,
    // ask for an output folder and process each file sequentially.
    const isBatch = !tool.multi && files.length > 1;

    if (isBatch) {
      try {
        setState('converting'); setProgress(0); setError(''); setBatchResults(null);

        const outputDir = await pickOutputFolder();
        if (!outputDir) { cleanup(); setState('idle'); return; }

        let done = 0, failed = 0;
        const errors = [];

        for (let i = 0; i < files.length; i++) {
          const f = files[i];
          const baseName = f.name.replace(/\.[^/.]+$/, '');
          const sep = window.__TAURI__
            ? (navigator.platform.includes('Win') ? '\\' : '/')
            : '/';
          const outputPath = `${outputDir}${sep}${baseName}_${tool.id.replace(/-/g, '_')}${tool.outputExt}`;

          // Overall progress = which file we're on
          setProgress(Math.round((i / files.length) * 100));

          try {
            await invokeConvert(tool.command, {
              fileRefs: [f],
              outputPath,
              options,
            });
            done++;
          } catch (err) {
            failed++;
            errors.push(`${f.name}: ${err.message || err}`);
          }
        }

        cleanup();
        setProgress(100);
        setState('done');
        setBatchResults({ done, failed, errors, outputDir });

      } catch (err) {
        cleanup();
        setState('error');
        setError(err.message || err.toString() || 'Batch processing failed');
      }
      return;
    }

    // ── Single mode ──────────────────────────────────────────────────────────
    try {
      setState('converting'); setProgress(0); setError(''); setBatchResults(null);

      const baseName = files[0].name.replace(/\.[^/.]+$/, '');
      const outputName = `${baseName}_${tool.id.replace(/-/g, '_')}${tool.outputExt}`;
      const savePath = await pickSaveLocation(outputName);
      if (!savePath) {
        cleanup();
        setState('idle');
        return;
      }

      const res = await invokeConvert(tool.command, {
        fileRefs: files,
        outputPath: savePath,
        options,
      });

      cleanup();
      setProgress(100);
      setState('done');
      setResult({ path: savePath, message: res.message });

    } catch (err) {
      cleanup();
      setState('error');
      setError(err.message || err.toString() || 'Something went wrong');
    }
  }, [files, tool, options]);

  const reset = () => {
    setFiles([]); setState('idle'); setProgress(0);
    setResult(null); setBatchResults(null); setError(''); setOptions({});
  };

  const openFolder = async (path) => {
    if (window.__TAURI__ && path) {
      const { invoke } = await import('@tauri-apps/api/tauri');
      invoke('show_in_folder', { path });
    }
  };

  const isBatchMode = !tool.multi && files.length > 1;

  return (
    <div className="animate-in" style={{ paddingTop: 24 }}>
      {/* Back */}
      <button onClick={onBack} style={{
        background: 'rgba(255,255,255,0.04)', border: '1px solid var(--border-subtle)',
        color: 'var(--text-secondary)', borderRadius: 8, padding: '8px 14px',
        fontSize: 13, fontFamily: 'var(--font-body)', cursor: 'pointer',
        display: 'inline-flex', alignItems: 'center', gap: 7, marginBottom: 18,
        transition: 'all 0.2s',
      }}>← All tools</button>

      {/* Panel */}
      <div style={{
        background: 'var(--bg-surface)', border: '1px solid var(--border-subtle)',
        borderRadius: 'var(--radius-xl)', padding: '28px 26px',
      }}>
        {/* Header */}
        <div style={{ display: 'flex', alignItems: 'center', gap: 14, marginBottom: 22 }}>
          <div style={{
            width: 44, height: 44, borderRadius: 12,
            background: tool.colorLight,
            display: 'flex', alignItems: 'center', justifyContent: 'center',
            fontSize: 20, border: `1px solid ${tool.color}20`,
          }}>{tool.icon}</div>
          <div>
            <h2 style={{ fontSize: 20, fontWeight: 700 }}>{tool.label}</h2>
            <p style={{ fontSize: 13, color: 'var(--text-muted)', marginTop: 1 }}>{tool.desc}</p>
          </div>
        </div>

        {state !== 'done' ? (
          <>
            <DropZone tool={tool} files={files} onFiles={handleFiles} onRemove={handleRemove} />
            <ToolOptions tool={tool} options={options} setOpt={setOpt} />

            {state === 'converting' && (
              <div style={{ marginTop: 22 }}>
                <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: 8 }}>
                  <span style={{ fontSize: 13, color: 'var(--text-secondary)' }}>
                    {isBatchMode
                      ? `Processing file ${Math.ceil(progress / 100 * files.length)} of ${files.length}...`
                      : progress < 15 ? 'Reading file...'
                      : progress < 50 ? 'Processing...'
                      : progress < 90 ? 'Morphing...'
                      : 'Saving...'}
                  </span>
                  <span style={{ fontFamily: 'var(--font-mono)', fontSize: 12, color: tool.color }}>
                    {Math.round(progress)}%
                  </span>
                </div>
                <div style={{ width: '100%', height: 5, borderRadius: 3, background: 'rgba(255,255,255,0.06)', overflow: 'hidden' }}>
                  <div style={{
                    height: '100%', width: `${progress}%`,
                    background: `linear-gradient(90deg, ${tool.color}, ${tool.color}CC)`,
                    borderRadius: 3, transition: 'width 0.15s ease-out',
                    boxShadow: `0 0 10px ${tool.color}40`,
                  }} />
                </div>
              </div>
            )}

            {state === 'error' && (
              <div style={{
                marginTop: 18, padding: '12px 16px', whiteSpace: 'pre-wrap',
                background: 'rgba(244,63,94,0.07)', border: '1px solid rgba(244,63,94,0.18)',
                borderRadius: 8, color: 'var(--accent-rose)', fontSize: 13, lineHeight: 1.5,
              }}>{error}</div>
            )}

            <div style={{ marginTop: 22 }}>
              <button
                disabled={!canConvert()}
                onClick={handleConvert}
                style={{
                  width: '100%', border: 'none', borderRadius: 'var(--radius-md)',
                  padding: '14px', fontSize: 15, fontWeight: 600,
                  fontFamily: 'var(--font-body)', cursor: canConvert() ? 'pointer' : 'not-allowed',
                  color: 'white',
                  background: `linear-gradient(135deg, ${tool.color}, ${tool.color}CC)`,
                  opacity: canConvert() ? 1 : 0.35,
                  transition: 'all 0.3s',
                  display: 'flex', alignItems: 'center', justifyContent: 'center', gap: 9,
                  boxShadow: canConvert() ? `0 4px 18px ${tool.color}28` : 'none',
                }}
              >
                {state === 'converting' ? (
                  <>
                    <span style={{
                      width: 15, height: 15, border: '2px solid rgba(255,255,255,0.3)',
                      borderTopColor: 'white', borderRadius: '50%',
                      animation: 'spin 0.7s linear infinite', display: 'inline-block',
                    }} />
                    {isBatchMode ? `Processing ${files.length} files...` : 'Processing...'}
                  </>
                ) : isBatchMode ? (
                  `Batch Process ${files.length} Files`
                ) : (
                  getButtonLabel(tool)
                )}
              </button>
            </div>
          </>
        ) : batchResults ? (
          /* Batch done */
          <div className="animate-in" style={{ textAlign: 'center', padding: '24px 0' }}>
            <div style={{
              width: 64, height: 64, borderRadius: '50%',
              background: batchResults.failed === 0 ? `${tool.color}14` : 'rgba(245,158,11,0.1)',
              border: `2px solid ${batchResults.failed === 0 ? tool.color : '#F59E0B'}30`,
              display: 'flex', alignItems: 'center', justifyContent: 'center',
              margin: '0 auto 18px',
            }}>
              {batchResults.failed === 0
                ? <svg width="28" height="28" viewBox="0 0 24 24" fill="none"
                    stroke={tool.color} strokeWidth="2.5" strokeLinecap="round">
                    <polyline points="20 6 9 17 4 12" />
                  </svg>
                : <span style={{ fontSize: 24 }}>⚠️</span>
              }
            </div>
            <h3 style={{ fontSize: 20, fontWeight: 700, marginBottom: 5 }}>
              {batchResults.failed === 0 ? 'All done!' : 'Partially done'}
            </h3>
            <p style={{ fontSize: 14, color: 'var(--text-secondary)', marginBottom: 4 }}>
              {batchResults.done} of {batchResults.done + batchResults.failed} files processed successfully
            </p>
            {batchResults.failed > 0 && (
              <div style={{
                margin: '12px auto', maxWidth: 420, textAlign: 'left',
                background: 'rgba(244,63,94,0.07)', border: '1px solid rgba(244,63,94,0.18)',
                borderRadius: 8, padding: '10px 14px',
              }}>
                {batchResults.errors.map((e, i) => (
                  <p key={i} style={{ fontSize: 12, color: 'var(--accent-rose)', marginBottom: 3, fontFamily: 'var(--font-mono)' }}>
                    {e}
                  </p>
                ))}
              </div>
            )}
            <p style={{
              fontSize: 11, color: 'var(--text-muted)', fontFamily: 'var(--font-mono)',
              marginBottom: 24, wordBreak: 'break-all', marginTop: 8,
            }}>Output folder: {batchResults.outputDir}</p>
            <div style={{ display: 'flex', gap: 10, justifyContent: 'center', flexWrap: 'wrap' }}>
              <button onClick={() => openFolder(batchResults.outputDir)} style={{
                border: 'none', borderRadius: 'var(--radius-md)',
                padding: '12px 24px', fontSize: 14, fontWeight: 600,
                fontFamily: 'var(--font-body)', cursor: 'pointer', color: 'white',
                background: `linear-gradient(135deg, ${tool.color}, ${tool.color}CC)`,
                display: 'flex', alignItems: 'center', gap: 7,
              }}>
                <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round">
                  <path d="M22 19a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h5l2 3h9a2 2 0 0 1 2 2z" />
                </svg>
                Open Output Folder
              </button>
              <button onClick={reset} style={{
                background: 'rgba(255,255,255,0.05)', border: '1px solid var(--border-subtle)',
                color: 'var(--text-secondary)', borderRadius: 'var(--radius-md)',
                padding: '12px 20px', fontSize: 13, fontFamily: 'var(--font-body)', cursor: 'pointer',
              }}>Convert more</button>
            </div>
          </div>
        ) : (
          /* Single file done */
          <div className="animate-in" style={{ textAlign: 'center', padding: '24px 0' }}>
            <div style={{
              width: 64, height: 64, borderRadius: '50%',
              background: `${tool.color}14`, border: `2px solid ${tool.color}30`,
              display: 'flex', alignItems: 'center', justifyContent: 'center',
              margin: '0 auto 18px',
            }}>
              <svg width="28" height="28" viewBox="0 0 24 24" fill="none"
                stroke={tool.color} strokeWidth="2.5" strokeLinecap="round"><polyline points="20 6 9 17 4 12" /></svg>
            </div>
            <h3 style={{ fontSize: 20, fontWeight: 700, marginBottom: 5 }}>Done!</h3>
            <p style={{ fontSize: 14, color: 'var(--text-secondary)', marginBottom: 6 }}>{result?.message}</p>
            {result?.path && (
              <p style={{
                fontSize: 11, color: 'var(--text-muted)', fontFamily: 'var(--font-mono)',
                marginBottom: 24, wordBreak: 'break-all',
              }}>Saved to: {result.path}</p>
            )}
            <div style={{ display: 'flex', gap: 10, justifyContent: 'center', flexWrap: 'wrap' }}>
              <button onClick={() => openFolder(result?.path)} style={{
                border: 'none', borderRadius: 'var(--radius-md)',
                padding: '12px 24px', fontSize: 14, fontWeight: 600,
                fontFamily: 'var(--font-body)', cursor: 'pointer', color: 'white',
                background: `linear-gradient(135deg, ${tool.color}, ${tool.color}CC)`,
                display: 'flex', alignItems: 'center', gap: 7,
              }}>
                <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round">
                  <path d="M22 19a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h5l2 3h9a2 2 0 0 1 2 2z" />
                </svg>
                Show in Folder
              </button>
              <button onClick={reset} style={{
                background: 'rgba(255,255,255,0.05)', border: '1px solid var(--border-subtle)',
                color: 'var(--text-secondary)', borderRadius: 'var(--radius-md)',
                padding: '12px 20px', fontSize: 13, fontFamily: 'var(--font-body)', cursor: 'pointer',
              }}>Use another tool</button>
            </div>
          </div>
        )}
      </div>
    </div>
  );
}

function getButtonLabel(tool) {
  const map = {
    'docx-to-pdf':      'Morph to PDF',
    'pdf-to-docx':      'Morph to Word',
    'img-to-pdf':       'Morph to PDF',
    'pdf-to-img':       'Extract Images',
    'merge-pdf':        'Merge Files',
    'split-pdf':        'Split PDF',
    'compress-pdf':     'Compress PDF',
    'rotate-pdf':       'Rotate Pages',
    'protect-pdf':      'Protect PDF',
    'unlock-pdf':       'Unlock PDF',
    'watermark-pdf':    'Add Watermark',
    'add-page-numbers': 'Add Page Numbers',
    'redact-pdf':       'Redact Pages',
  };
  return map[tool.id] || `Morph to ${tool.to}`;
}
