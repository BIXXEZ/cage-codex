import React from 'react';
import { useCageStore } from '../store/useCageStore';

interface Props {
  title: string;
  right?: React.ReactNode;
  children: React.ReactNode;
  style?: React.CSSProperties;
}

export const ThemedPanel: React.FC<Props> = ({ title, right, children, style }) => {
  const themeCfg = useCageStore((s) => s.getActiveThemeConfig());
  const windowStyle = themeCfg?.shape.windowStyle || 'cyber';
  const showDecor = themeCfg?.effects.decorationsEnabled ?? true;

  if (windowStyle === 'xp') {
    return (
      <section className="cage-card" style={style}>
        <div className="xp-panel-head">
          <span>{title}</span>
          <div>{right}</div>
        </div>
        <div className="xp-panel-body">{children}</div>
      </section>
    );
  }

  return (
    <section className="cage-card" style={style}>
      <div
        style={{
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'space-between',
          gap: 10,
          marginBottom: 12,
        }}
      >
        <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
          <span
            style={{
              fontWeight: 700,
              fontSize: 12,
              letterSpacing: windowStyle === 'macos' ? '0.01em' : '0.08em',
              textTransform: windowStyle === 'macos' ? 'none' : 'uppercase',
            }}
          >
            {title}
          </span>
          {windowStyle === 'brutalist' && showDecor && <span className="blacksite-hatch" />}
        </div>
        <div>{right}</div>
      </div>
      {children}
    </section>
  );
};
