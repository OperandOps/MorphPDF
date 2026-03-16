import { useEffect, useState } from 'react';

export default function AmbientBackground() {
  // Respect prefers-reduced-motion — skip animation on low-power/accessibility settings
  const [animate, setAnimate] = useState(
    () => !window.matchMedia('(prefers-reduced-motion: reduce)').matches
  );

  useEffect(() => {
    const mq = window.matchMedia('(prefers-reduced-motion: reduce)');
    setAnimate(!mq.matches);
    const handler = (e) => setAnimate(!e.matches);
    mq.addEventListener('change', handler);
    return () => mq.removeEventListener('change', handler);
  }, []);

  const orbStyle = (extra) => ({
    position: 'absolute',
    borderRadius: '50%',
    filter: 'blur(100px)',
    animation: animate ? 'orbFloat 25s ease-in-out infinite' : 'none',
    ...extra,
  });

  return (
    <div style={{
      position: 'fixed', inset: 0,
      pointerEvents: 'none', zIndex: 0, overflow: 'hidden',
    }}>
      <div style={orbStyle({
        width: 500, height: 500, top: '-12%', right: '-6%',
        background: 'radial-gradient(circle, rgba(79,124,247,0.07), transparent 70%)',
      })} />
      <div style={orbStyle({
        width: 400, height: 400, bottom: '-8%', left: '-4%',
        background: 'radial-gradient(circle, rgba(139,92,246,0.05), transparent 70%)',
        animationDelay: '-12s',
      })} />
      <div style={orbStyle({
        width: 300, height: 300, top: '45%', left: '55%',
        filter: 'blur(80px)',
        background: 'radial-gradient(circle, rgba(16,185,129,0.04), transparent 70%)',
        animationDelay: '-6s',
      })} />

      {/* Noise grain overlay */}
      <div style={{
        position: 'absolute', inset: 0, opacity: 0.02,
        backgroundImage: `url("data:image/svg+xml,%3Csvg viewBox='0 0 256 256' xmlns='http://www.w3.org/2000/svg'%3E%3Cfilter id='n'%3E%3CfeTurbulence type='fractalNoise' baseFrequency='0.9' numOctaves='4' stitchTiles='stitch'/%3E%3C/filter%3E%3Crect width='100%25' height='100%25' filter='url(%23n)'/%3E%3C/svg%3E")`,
      }} />
    </div>
  );
}
