import { useState } from 'react';

export default function HomeScreen({ tools, onSelect }) {
  const [hovered, setHovered] = useState(null);

  const morphTools  = tools.filter(t => t.category === 'morph');
  const createTools = tools.filter(t => t.category === 'create');
  const editTools   = tools.filter(t => t.category === 'edit');
  const pdfTools    = tools.filter(t => t.category === 'tools');

  return (
    <div className="animate-in">
      {/* Hero */}
      <div style={{ textAlign: 'center', padding: '44px 0 40px' }}>
        <div style={{
          fontFamily: 'var(--font-mono)',
          fontSize: 11, letterSpacing: 3, textTransform: 'uppercase',
          color: 'var(--accent-blue)', marginBottom: 16,
          display: 'flex', alignItems: 'center', justifyContent: 'center', gap: 12,
        }}>
          <span style={{ width: 28, height: 1, background: 'var(--accent-blue)', opacity: 0.3, display: 'inline-block' }} />
          All-in-One PDF Toolkit
          <span style={{ width: 28, height: 1, background: 'var(--accent-blue)', opacity: 0.3, display: 'inline-block' }} />
        </div>

        <h1 style={{
          fontFamily: 'var(--font-display)',
          fontSize: 'clamp(32px, 5vw, 52px)',
          fontWeight: 400, fontStyle: 'italic',
          lineHeight: 1.15, marginBottom: 14,
        }}>
          <span style={{
            background: 'linear-gradient(135deg, #fff 0%, #a5b4fc 45%, #818cf8 75%, #c4b5fd 100%)',
            WebkitBackgroundClip: 'text', WebkitTextFillColor: 'transparent', backgroundClip: 'text',
          }}>
            Morph any PDF into anything.
          </span>
          <br />
          <span style={{ color: 'var(--text-secondary)', fontSize: '0.72em' }}>
            No subscriptions. No uploads. No nonsense.
          </span>
        </h1>

        <p style={{
          fontSize: 15, color: 'var(--text-secondary)',
          maxWidth: 480, margin: '0 auto 28px', lineHeight: 1.6,
        }}>
          Convert, create, edit, merge, split, protect — everything runs locally
          on your machine. Your files never leave your device.
        </p>

        <div style={{ display: 'flex', justifyContent: 'center', gap: 8, flexWrap: 'wrap' }}>
          {[
            { icon: '🔒', text: '100% Offline' },
            { icon: '⚡', text: 'Native Speed' },
            { icon: '∞', text: 'Unlimited' },
            { icon: '💎', text: 'One-Time Purchase' },
          ].map((b, i) => (
            <span key={i} style={{
              display: 'inline-flex', alignItems: 'center', gap: 5,
              background: 'rgba(255,255,255,0.025)',
              border: '1px solid var(--border-subtle)',
              borderRadius: 100, padding: '6px 13px',
              fontSize: 11, color: 'var(--text-secondary)',
            }}>
              <span style={{ fontSize: 12 }}>{b.icon}</span>
              {b.text}
            </span>
          ))}
        </div>
      </div>

      <SectionHeader title="Morph" subtitle="Transform between file formats" />
      <ToolGrid tools={morphTools} hovered={hovered} setHovered={setHovered} onSelect={onSelect} />

      <SectionHeader title="Create" subtitle="Generate new PDFs from scratch" />
      <ToolGrid tools={createTools} hovered={hovered} setHovered={setHovered} onSelect={onSelect} />

      <SectionHeader title="Edit" subtitle="Modify and annotate your PDFs" />
      <ToolGrid tools={editTools} hovered={hovered} setHovered={setHovered} onSelect={onSelect} />

      <SectionHeader title="Tools" subtitle="Manage and optimize your PDFs" />
      <ToolGrid tools={pdfTools} hovered={hovered} setHovered={setHovered} onSelect={onSelect} />

      <div style={{
        textAlign: 'center', padding: '36px 0 16px',
        fontFamily: 'var(--font-mono)',
        fontSize: 11, color: 'var(--text-muted)', letterSpacing: 0.5,
      }}>
        Files never leave your device · No cloud · Powered by Rust
      </div>
    </div>
  );
}

function SectionHeader({ title, subtitle }) {
  return (
    <div style={{ marginTop: 36, marginBottom: 14 }}>
      <h2 style={{ fontSize: 18, fontWeight: 700, color: 'var(--text-primary)', marginBottom: 3 }}>{title}</h2>
      <p style={{ fontSize: 13, color: 'var(--text-muted)' }}>{subtitle}</p>
    </div>
  );
}

function ToolGrid({ tools, hovered, setHovered, onSelect }) {
  return (
    <div style={{
      display: 'grid',
      gridTemplateColumns: 'repeat(auto-fill, minmax(200px, 1fr))',
      gap: 10,
    }}>
      {tools.map(t => {
        const isHovered = hovered === t.id;
        return (
          <div
            key={t.id}
            onClick={() => onSelect(t.id)}
            onMouseEnter={() => setHovered(t.id)}
            onMouseLeave={() => setHovered(null)}
            style={{
              background: isHovered ? 'var(--bg-elevated)' : 'var(--bg-surface)',
              border: `1px solid ${isHovered ? 'var(--border-medium)' : 'var(--border-subtle)'}`,
              borderRadius: 'var(--radius-md)',
              padding: '18px 16px',
              cursor: 'pointer',
              transition: 'all 0.3s cubic-bezier(0.4, 0, 0.2, 1)',
              position: 'relative', overflow: 'hidden',
              transform: isHovered ? 'translateY(-2px)' : 'none',
              boxShadow: isHovered ? '0 8px 30px rgba(0,0,0,0.3)' : 'none',
            }}
          >
            {/* Top accent bar */}
            <div style={{
              position: 'absolute', top: 0, left: 0, right: 0, height: 2,
              background: `linear-gradient(90deg, ${t.color}, ${t.color}88)`,
              opacity: isHovered ? 1 : 0, transition: 'opacity 0.3s',
            }} />
            <div style={{ display: 'flex', alignItems: 'center', gap: 11, marginBottom: 8 }}>
              <div style={{
                width: 38, height: 38, borderRadius: 10,
                background: t.colorLight,
                display: 'flex', alignItems: 'center', justifyContent: 'center',
                fontSize: 18, flexShrink: 0,
                border: `1px solid ${t.color}18`,
              }}>
                {t.icon}
              </div>
              <h3 style={{ fontSize: 14, fontWeight: 700, color: 'var(--text-primary)' }}>{t.label}</h3>
            </div>
            <p style={{ fontSize: 12, color: 'var(--text-muted)', lineHeight: 1.45 }}>{t.desc}</p>
          </div>
        );
      })}
    </div>
  );
}
