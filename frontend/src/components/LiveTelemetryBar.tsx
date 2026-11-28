import React from 'react';
import { ChevronDown, ChevronUp } from 'lucide-react';
import { AnimatePresence, motion } from 'motion/react';
import { useT } from '../i18n/translations';
import { useCageStore } from '../store/useCageStore';

const fmtRate = (v: number) =>
  v >= 1000 ? `${(v / 1000).toFixed(1)}k t/s` : `${v.toFixed(1)} t/s`;

export const LiveTelemetryBar: React.FC = () => {
  const t = useT();
  const telemetry = useCageStore((s) => s.telemetry);
  const overview = useCageStore((s) => s.overview);
  const open = useCageStore((s) => s.telemetryOpen);
  const setOpen = useCageStore((s) => s.setTelemetryOpen);
  const reducedMotion = useCageStore((s) => s.uiSettings.reduced_motion || s.uiSettings.low_performance);

  const requests = (overview?.requests || []).slice(0, 20);

  return (
    <div className="telemetry-dock">
      <AnimatePresence>
        {open && (
          <motion.div
            initial={reducedMotion ? false : { height: 0, opacity: 0 }}
            animate={{ height: 220, opacity: 1 }}
            exit={reducedMotion ? undefined : { height: 0, opacity: 0 }}
            transition={{ duration: 0.18 }}
            style={{
              maxWidth: 1440,
              margin: '0 auto',
              overflow: 'auto',
              borderBottom: '1px solid var(--border)',
              padding: '8px 20px',
            }}
          >
            <div style={{ display: 'grid', gridTemplateColumns: '1.2fr 1.2fr 0.8fr 0.8fr 0.8fr 0.8fr 0.7fr', fontSize: 11, color: 'var(--muted)', paddingBottom: 4, borderBottom: '1px solid var(--border)' }}>
              <span>{t.telemetry.time}</span>
              <span>{t.telemetry.model}</span>
              <span>{t.telemetry.input}</span>
              <span>{t.telemetry.output}</span>
              <span>{t.telemetry.cached}</span>
              <span>{t.telemetry.latency}</span>
              <span>{t.telemetry.status}</span>
            </div>
            {requests.length === 0 ? (
              <div style={{ padding: 14, color: 'var(--muted)', fontSize: 12 }}>{t.telemetry.empty}</div>
            ) : (
              requests.map((r) => {
                const cached = r.cached_input_tokens ?? 0;
                const uncachedIn = Math.max(0, (r.prompt_tokens ?? 0) - cached);
                return (
                  <div
                    key={r.id}
                    className="tabular"
                    style={{
                      display: 'grid',
                      gridTemplateColumns: '1.2fr 1.2fr 0.8fr 0.8fr 0.8fr 0.8fr 0.7fr',
                      fontSize: 11,
                      padding: '4px 0',
                      borderBottom: '1px solid var(--border)',
                    }}
                  >
                    <span>{new Date(r.created_at).toLocaleTimeString()}</span>
                    <span>{r.model}</span>
                    <span>{uncachedIn}</span>
                    <span>{r.completion_tokens ?? 0}</span>
                    <span>{cached}</span>
                    <span>{r.duration_ms}ms</span>
                    <span style={{ color: r.status_code < 400 ? 'var(--accent)' : 'var(--danger)' }}>
                      {r.status_code}
                    </span>
                  </div>
                );
              })
            )}
          </motion.div>
        )}
      </AnimatePresence>

      <div className="telemetry-bar" onClick={() => setOpen(!open)} role="button" tabIndex={0}>
        <div style={{ display: 'flex', alignItems: 'center', gap: 18, flexWrap: 'wrap' }}>
          <span style={{ display: 'inline-flex', alignItems: 'center', gap: 7, fontWeight: 700, letterSpacing: '0.08em' }}>
            <span className="pulse-dot" /> {t.telemetry.live}
          </span>
          <span className="tabular" style={{ minWidth: 110, color: 'var(--primary)' }}>
            IN {fmtRate(telemetry?.in_tokens_per_sec ?? 0)}
          </span>
          <span className="tabular" style={{ minWidth: 115, color: 'var(--secondary)' }}>
            OUT {fmtRate(telemetry?.out_tokens_per_sec ?? 0)}
          </span>
          <span className="tabular" style={{ minWidth: 130, color: 'var(--accent)' }}>
            CACHE {fmtRate(telemetry?.cached_tokens_per_sec ?? 0)}
          </span>
        </div>

        <div style={{ display: 'inline-flex', alignItems: 'center', gap: 6, color: 'var(--muted)', fontSize: 11 }}>
          <span>{open ? t.telemetry.hideLog : t.telemetry.showLog}</span>
          {open ? <ChevronDown size={14} /> : <ChevronUp size={14} />}
        </div>
      </div>
    </div>
  );
};
