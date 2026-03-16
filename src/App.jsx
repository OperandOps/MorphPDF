import { useState } from 'react';
import Titlebar, { initTheme } from './components/Titlebar';
import HomeScreen from './components/HomeScreen';
import Workspace from './components/Workspace';
import PageManager from './components/PageManager';

// Apply saved/OS theme before first render — prevents flash of wrong theme
initTheme();
import CreatePDF from './components/CreatePDF';
import AmbientBackground from './components/AmbientBackground';

export const ALL_TOOLS = [
  // ─── Morph (Convert) ───
  {
    id: 'docx-to-pdf',
    category: 'morph',
    type: 'workspace',
    label: 'DOCX → PDF',
    from: 'Word Document',
    to: 'PDF',
    accept: '.docx,.doc',
    icon: '📄',
    color: '#2B6CB0',
    colorLight: 'rgba(43,108,176,0.12)',
    desc: 'Morph Word documents into PDF',
    command: 'convert_docx_to_pdf',
    multi: false,
    outputExt: '.pdf',
  },
  {
    id: 'pdf-to-docx',
    category: 'morph',
    type: 'workspace',
    label: 'PDF → DOCX',
    from: 'PDF',
    to: 'Word',
    accept: '.pdf',
    icon: '📝',
    color: '#C53030',
    colorLight: 'rgba(197,48,48,0.12)',
    desc: 'Morph PDFs into editable Word documents',
    command: 'convert_pdf_to_docx',
    multi: false,
    outputExt: '.docx',
  },
  {
    id: 'img-to-pdf',
    category: 'morph',
    type: 'workspace',
    label: 'Images → PDF',
    from: 'Images',
    to: 'PDF',
    accept: '.png,.jpg,.jpeg,.gif,.webp,.bmp,.tiff,.tif',
    icon: '🖼️',
    color: '#0EA5E9',
    colorLight: 'rgba(14,165,233,0.12)',
    desc: 'Combine images into a single PDF',
    command: 'convert_images_to_pdf',
    multi: true,
    outputExt: '.pdf',
  },
  {
    id: 'pdf-to-img',
    category: 'morph',
    type: 'workspace',
    label: 'PDF → Images',
    from: 'PDF',
    to: 'Images',
    accept: '.pdf',
    icon: '📸',
    color: '#8B5CF6',
    colorLight: 'rgba(139,92,246,0.12)',
    desc: 'Extract pages as PNG or JPG images',
    command: 'convert_pdf_to_images',
    multi: false,
    outputExt: '.zip',
  },
  // ─── Create ───
  {
    id: 'create-pdf',
    category: 'create',
    type: 'create',
    label: 'Create PDF',
    from: null,
    to: 'PDF',
    accept: null,
    icon: '✨',
    color: '#F59E0B',
    colorLight: 'rgba(245,158,11,0.12)',
    desc: 'Create blank, lined, grid, or dot-grid PDFs',
    command: 'create_pdf',
    multi: false,
    outputExt: '.pdf',
  },
  // ─── Edit ───
  {
    id: 'page-manager',
    category: 'edit',
    type: 'page-manager',
    label: 'Page Manager',
    from: 'PDF',
    to: 'PDF',
    accept: '.pdf',
    icon: '📋',
    color: '#10B981',
    colorLight: 'rgba(16,185,129,0.12)',
    desc: 'Reorder, delete, duplicate, and insert pages',
    command: 'manage_pages',
    multi: false,
    outputExt: '.pdf',
  },
  {
    id: 'watermark-pdf',
    category: 'edit',
    type: 'workspace',
    label: 'Watermark',
    from: 'PDF',
    to: 'PDF',
    accept: '.pdf',
    icon: '💧',
    color: '#6366F1',
    colorLight: 'rgba(99,102,241,0.12)',
    desc: 'Stamp a text watermark on every page',
    command: 'watermark_pdf',
    multi: false,
    outputExt: '.pdf',
  },
  {
    id: 'add-page-numbers',
    category: 'edit',
    type: 'workspace',
    label: 'Page Numbers',
    from: 'PDF',
    to: 'PDF',
    accept: '.pdf',
    icon: '🔢',
    color: '#EC4899',
    colorLight: 'rgba(236,72,153,0.12)',
    desc: 'Add page numbers to every page',
    command: 'add_page_numbers',
    multi: false,
    outputExt: '.pdf',
  },
  {
    id: 'redact-pdf',
    category: 'edit',
    type: 'workspace',
    label: 'Redact Pages',
    from: 'PDF',
    to: 'PDF',
    accept: '.pdf',
    icon: '⬛',
    color: '#374151',
    colorLight: 'rgba(55,65,81,0.2)',
    desc: 'Permanently destroy page content — irreversible',
    command: 'redact_pdf',
    multi: false,
    outputExt: '.pdf',
  },
  // ─── PDF Tools ───
  {
    id: 'merge-pdf',
    category: 'tools',
    type: 'workspace',
    label: 'Merge PDFs',
    from: 'PDF files',
    to: 'PDF',
    accept: '.pdf',
    icon: '📎',
    color: '#14B8A6',
    colorLight: 'rgba(20,184,166,0.12)',
    desc: 'Combine multiple PDFs into one',
    command: 'merge_pdfs',
    multi: true,
    minFiles: 2,
    outputExt: '.pdf',
  },
  {
    id: 'split-pdf',
    category: 'tools',
    type: 'workspace',
    label: 'Split PDF',
    from: 'PDF',
    to: 'PDFs',
    accept: '.pdf',
    icon: '✂️',
    color: '#F97316',
    colorLight: 'rgba(249,115,22,0.12)',
    desc: 'Split a PDF into individual pages',
    command: 'split_pdf',
    multi: false,
    outputExt: '.zip',
  },
  {
    id: 'compress-pdf',
    category: 'tools',
    type: 'workspace',
    label: 'Compress PDF',
    from: 'PDF',
    to: 'PDF',
    accept: '.pdf',
    icon: '🗜️',
    color: '#84CC16',
    colorLight: 'rgba(132,204,22,0.12)',
    desc: 'Reduce PDF file size',
    command: 'compress_pdf',
    multi: false,
    outputExt: '.pdf',
  },
  {
    id: 'rotate-pdf',
    category: 'tools',
    type: 'workspace',
    label: 'Rotate Pages',
    from: 'PDF',
    to: 'PDF',
    accept: '.pdf',
    icon: '🔄',
    color: '#A78BFA',
    colorLight: 'rgba(167,139,250,0.12)',
    desc: 'Rotate PDF pages by 90°, 180°, or 270°',
    command: 'rotate_pdf',
    multi: false,
    outputExt: '.pdf',
  },
  {
    id: 'protect-pdf',
    category: 'tools',
    type: 'workspace',
    label: 'Protect PDF',
    from: 'PDF',
    to: 'PDF',
    accept: '.pdf',
    icon: '🔒',
    color: '#F43F5E',
    colorLight: 'rgba(244,63,94,0.12)',
    desc: 'Add password protection to a PDF',
    command: 'protect_pdf',
    multi: false,
    needsPassword: true,
    outputExt: '.pdf',
  },
  {
    id: 'unlock-pdf',
    category: 'tools',
    type: 'workspace',
    label: 'Unlock PDF',
    from: 'PDF',
    to: 'PDF',
    accept: '.pdf',
    icon: '🔓',
    color: '#38BDF8',
    colorLight: 'rgba(56,189,248,0.12)',
    desc: 'Remove password protection from a PDF',
    command: 'unlock_pdf',
    multi: false,
    needsPassword: true,
    outputExt: '.pdf',
  },
];

export default function App() {
  const [activeId, setActiveId] = useState(null);
  const activeTool = ALL_TOOLS.find(t => t.id === activeId);

  function renderActive() {
    if (!activeTool) return (
      <HomeScreen tools={ALL_TOOLS} onSelect={setActiveId} />
    );
    if (activeTool.type === 'page-manager') return (
      <PageManager tool={activeTool} onBack={() => setActiveId(null)} />
    );
    if (activeTool.type === 'create') return (
      <CreatePDF tool={activeTool} onBack={() => setActiveId(null)} />
    );
    return (
      <Workspace conversion={activeTool} onBack={() => setActiveId(null)} />
    );
  }

  return (
    <div style={{
      height: '100vh',
      display: 'flex',
      flexDirection: 'column',
      background: 'var(--bg-deep)',
      position: 'relative',
      overflow: 'hidden',
    }}>
      <AmbientBackground />
      <Titlebar />
      <main style={{ flex: 1, overflow: 'auto', position: 'relative', zIndex: 1 }}>
        <div style={{ maxWidth: 980, margin: '0 auto', padding: '0 28px 60px' }}>
          {renderActive()}
        </div>
      </main>
    </div>
  );
}

// ─── Auto-updater ────────────────────────────────────────────────────────────
// Checks for updates on launch. Tauri shows a native dialog when one is found.
// dialog: true in tauri.conf.json means this is fully automatic — no UI needed here.
if (window.__TAURI__) {
  import('@tauri-apps/api/updater').then(({ checkUpdate, installUpdate }) => {
    checkUpdate().then(({ shouldUpdate }) => {
      if (shouldUpdate) installUpdate();
    }).catch(() => {
      // Silently ignore — no internet, update server down, etc.
      // Users are never interrupted by update check failures.
    });
  }).catch(() => {});
}
