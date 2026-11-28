import React, { useEffect, useRef, useState } from 'react';
import * as echarts from 'echarts';
import { AnimatePresence, motion } from 'motion/react';
import { ThemedPanel } from './ThemedPanel';
import { useT } from '../i18n/translations';
import { useCageStore } from '../store/useCageStore';
import type { AnalyticsMode, AnalyticsRange } from '../types';

const fmtNum = (n: number) =>
  n >= 1_000_000_000
    ? `${(n / 1_000_000_000).toFixed(2)}B`
    : n >= 1_000_000
      ? `${(n / 1_000_000).toFixed(2)}M`
      : n >= 1_000
        ? `${(n / 1_000).toFixed(1)}k`
        : String(Math.round(n));

const EChartBox: React.FC<{ option: echarts.EChartsOption; height?: number }> = ({
  option,
  height = 200,
}) => {
  const divRef = useRef<HTMLDivElement | null>(null);
  const chartRef = useRef<echarts.ECharts | null>(null);

  useEffect(() => {
    if (!divRef.current) return;
    const inst = echarts.init(divRef.current);
    chartRef.current = inst;
    const ro = new ResizeObserver(() => inst.resize());
    ro.observe(divRef.current);
    return () => {
      ro.disconnect();
      inst.dispose();
    };
  }, []);

  useEffect(() => {
    chartRef.current?.setOption(option, true);
  }, [option]);

  return <div ref={divRef} style={{ width: '100%', height }} />;
};

export const AnalyticsPanel: React.FC = () => {
  const t = useT();
  const analytics = useCageStore((s) => s.analytics);
  const mode = useCageStore((s) => s.analyticsMode);
  const range = useCageStore((s) => s.analyticsRange);
  const setMode = useCageStore((s) => s.setAnalyticsMode);
  const setRange = useCageStore((s) => s.setAnalyticsRange);
  const themeCfg = useCageStore((s) => s.getActiveThemeConfig());
  const reducedMotion = useCageStore((s) => s.uiSettings.reduced_motion || s.uiSettings.low_performance);

  const [fromStr, setFromStr] = useState('');
  const [toStr, setToStr] = useState('');

  const ranges: { id: AnalyticsRange; label: string }[] = [
    { id: '1h', label: t.analytics.ranges['1h'] },
    { id: '24h', label: t.analytics.ranges['24h'] },
    { id: '7d', label: t.analytics.ranges['7d'] },
    { id: '30d', label: t.analytics.ranges['30d'] },
    { id: 'all', label: t.analytics.ranges.all },
    { id: 'custom', label: t.analytics.ranges.custom },
  ];

  const modeLabels: Record<AnalyticsMode, string> = {
    spend: t.analytics.spend,
    requests: t.analytics.requests,
    tokens: t.analytics.tokens,
  };

  const p = themeCfg?.palette || {
    primary: '#00E5FF',
    secondary: '#FF39D4',
    accent: '#39FF88',
    muted: '#8A98B2',
    text: '#F1F4F8',
    border: '#1E2D45',
    danger: '#FF4567',
    surface: '#10141C',
  };
  const chartStyle = themeCfg?.chartStyle || 'neon';
  const buckets = analytics?.buckets || [];
  const labels = buckets.map((b) => b.label);

  const baseAxis = {
    axisLine: { lineStyle: { color: p.border } },
    axisLabel: { color: p.muted, fontSize: 10 },
    splitLine: { lineStyle: { color: p.border, opacity: 0.35 } },
  };

  const spendOption: echarts.EChartsOption = {
    animationDuration: reducedMotion ? 0 : 280,
    tooltip: { trigger: 'axis' },
    grid: { left: 44, right: 16, top: 20, bottom: 26 },
    xAxis: { type: 'category', data: labels, ...baseAxis },
    yAxis: { type: 'value', ...baseAxis, axisLabel: { color: p.muted, fontSize: 10, formatter: '${value}' } },
    series: [
      {
        name: t.analytics.actualSeries,
        type: 'line',
        smooth: chartStyle !== 'retro' && chartStyle !== 'hatched',
        data: buckets.map((b) => Number(b.spend_actual_usd.toFixed(4))),
        lineStyle: { color: p.primary, width: 2 },
        itemStyle: { color: p.primary },
        areaStyle: { color: p.primary, opacity: chartStyle === 'minimal' ? 0.08 : 0.18 },
      },
      {
        name: t.analytics.estimatedSeries,
        type: 'line',
        smooth: chartStyle !== 'retro' && chartStyle !== 'hatched',
        data: buckets.map((b) => Number(b.spend_estimated_usd.toFixed(4))),
        lineStyle: { color: p.secondary, width: 2, type: 'dashed' },
        itemStyle: { color: p.secondary },
      },
    ],
  };

  const requestsOption: echarts.EChartsOption = {
    animationDuration: reducedMotion ? 0 : 280,
    tooltip: { trigger: 'axis' },
    grid: { left: 42, right: 16, top: 20, bottom: 26 },
    xAxis: { type: 'category', data: labels, ...baseAxis },
    yAxis: { type: 'value', ...baseAxis },
    series: [
      {
        name: t.analytics.success,
        type: chartStyle === 'hatched' ? 'bar' : 'line',
        stack: chartStyle === 'hatched' ? 'req' : undefined,
        smooth: chartStyle !== 'hatched' && chartStyle !== 'retro',
        data: buckets.map((b) => b.requests_success),
        itemStyle: {
          color: p.accent,
          decal: chartStyle === 'hatched' ? { symbol: 'rect', dashArrayX: [1, 0], dashArrayY: [2, 3], rotation: -Math.PI / 4 } : undefined,
        },
        areaStyle: chartStyle !== 'hatched' ? { color: p.accent, opacity: 0.14 } : undefined,
      },
      {
        name: t.analytics.failed,
        type: chartStyle === 'hatched' ? 'bar' : 'line',
        stack: chartStyle === 'hatched' ? 'req' : undefined,
        data: buckets.map((b) => b.requests_failed),
        itemStyle: { color: p.danger },
      },
    ],
  };

  const makeTokenLine = (title: string, color: string, values: number[]): echarts.EChartsOption => ({
    animationDuration: reducedMotion ? 0 : 240,
    tooltip: { trigger: 'axis' },
    grid: { left: 42, right: 10, top: 14, bottom: 22 },
    xAxis: { type: 'category', data: labels, ...baseAxis },
    yAxis: { type: 'value', ...baseAxis, axisLabel: { color: p.muted, fontSize: 9, formatter: (v: number) => fmtNum(v) } },
    series: [
      {
        name: title,
        type: 'line',
        smooth: chartStyle !== 'retro' && chartStyle !== 'hatched',
        showSymbol: false,
        data: values,
        lineStyle: { color, width: 2 },
        itemStyle: { color },
        areaStyle: { color, opacity: 0.14 },
      },
    ],
  });

  const deltaBadge = (pct: number | null | undefined) => {
    if (pct === null || pct === undefined) {
      return <span style={{ color: 'var(--muted)', fontSize: 11 }}>{t.analytics.vsPrev}: {t.analytics.na}</span>;
    }
    const up = pct >= 0;
    return (
      <span className="tabular" style={{ fontSize: 11, color: up ? 'var(--accent)' : 'var(--warning)' }}>
        {up ? '+' : ''}{pct.toFixed(1)}% {t.analytics.vsPrev}
      </span>
    );
  };

  return (
    <ThemedPanel
      title={t.analytics.title}
      right={
        <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap', alignItems: 'center' }}>
          <div style={{ display: 'inline-flex', gap: 4 }}>
            {(['spend', 'requests', 'tokens'] as AnalyticsMode[]).map((m) => (
              <button
                key={m}
                className={`btn ${mode === m ? 'primary' : ''}`}
                style={{ padding: '4px 10px' }}
                onClick={() => setMode(m)}
              >
                {modeLabels[m]}
              </button>
            ))}
          </div>
          <select
            className="select"
            aria-label="Analytics Time Range"
            value={range}
            onChange={(e) => {
              const r = e.target.value as AnalyticsRange;
              void setRange(r, fromStr || undefined, toStr || undefined);
            }}
            style={{ padding: '4px 8px' }}
          >
            {ranges.map((r) => (
              <option key={r.id} value={r.id}>
                {r.label}
              </option>
            ))}
          </select>
        </div>
      }
    >
      {range === 'custom' && (
        <div style={{ display: 'flex', gap: 8, marginBottom: 10, alignItems: 'center', flexWrap: 'wrap' }}>
          <input
            type="datetime-local"
            className="input"
            value={fromStr}
            onChange={(e) => setFromStr(e.target.value)}
          />
          <input
            type="datetime-local"
            className="input"
            value={toStr}
            onChange={(e) => setToStr(e.target.value)}
          />
          <button
            className="btn primary"
            onClick={() =>
              void setRange(
                'custom',
                fromStr ? new Date(fromStr).toISOString() : undefined,
                toStr ? new Date(toStr).toISOString() : undefined,
              )
            }
          >
            {t.analytics.apply}
          </button>
        </div>
      )}

      <AnimatePresence mode="wait">
        {mode === 'spend' && (
          <motion.div
            key="spend"
            initial={reducedMotion ? false : { opacity: 0, y: 6 }}
            animate={{ opacity: 1, y: 0 }}
            exit={reducedMotion ? undefined : { opacity: 0, y: -4 }}
            transition={{ duration: 0.16 }}
          >
            <div style={{ display: 'flex', gap: 18, alignItems: 'baseline', marginBottom: 6, flexWrap: 'wrap' }}>
              <span className="tabular" style={{ fontSize: 22, fontWeight: 700 }}>
                ${((analytics?.total_spend_actual_usd ?? 0) + (analytics?.total_spend_estimated_usd ?? 0)).toFixed(4)}
              </span>
              <span style={{ fontSize: 12, color: 'var(--primary)' }}>
                {t.analytics.actual}: ${(analytics?.total_spend_actual_usd ?? 0).toFixed(4)}
              </span>
              <span style={{ fontSize: 12, color: 'var(--secondary)' }}>
                {t.analytics.estimated}: ${(analytics?.total_spend_estimated_usd ?? 0).toFixed(4)}
              </span>
              {deltaBadge(analytics?.spend_delta_pct)}
            </div>
            <EChartBox option={spendOption} height={190} />
          </motion.div>
        )}

        {mode === 'requests' && (
          <motion.div
            key="requests"
            initial={reducedMotion ? false : { opacity: 0, y: 6 }}
            animate={{ opacity: 1, y: 0 }}
            exit={reducedMotion ? undefined : { opacity: 0, y: -4 }}
            transition={{ duration: 0.16 }}
          >
            <div style={{ display: 'flex', gap: 18, alignItems: 'baseline', marginBottom: 6, flexWrap: 'wrap' }}>
              <span className="tabular" style={{ fontSize: 22, fontWeight: 700 }}>
                {fmtNum(analytics?.total_requests ?? 0)}
              </span>
              <span style={{ fontSize: 12, color: 'var(--accent)' }}>
                {t.analytics.success}: {analytics?.success_requests ?? 0}
              </span>
              <span style={{ fontSize: 12, color: 'var(--danger)' }}>
                {t.analytics.failed}: {analytics?.failed_requests ?? 0}
              </span>
              {deltaBadge(analytics?.requests_delta_pct)}
            </div>
            <EChartBox option={requestsOption} height={190} />
          </motion.div>
        )}

        {mode === 'tokens' && (
          <motion.div
            key="tokens"
            initial={reducedMotion ? false : { opacity: 0, y: 6 }}
            animate={{ opacity: 1, y: 0 }}
            exit={reducedMotion ? undefined : { opacity: 0, y: -4 }}
            transition={{ duration: 0.16 }}
          >
            <div style={{ display: 'grid', gridTemplateColumns: 'repeat(3, minmax(0, 1fr))', gap: 12 }}>
              <div style={{ background: 'var(--surface-alt)', border: '1px solid var(--border)', borderRadius: 'var(--radius)', padding: 10 }}>
                <div style={{ fontSize: 11, color: 'var(--muted)' }}>{t.analytics.inputTokens}</div>
                <div className="tabular" style={{ fontSize: 18, fontWeight: 700, color: 'var(--primary)' }}>
                  {fmtNum(analytics?.total_input_tokens ?? 0)}
                </div>
                <EChartBox option={makeTokenLine(t.analytics.inputTokens, p.primary, buckets.map((b) => b.input_tokens))} height={135} />
              </div>
              <div style={{ background: 'var(--surface-alt)', border: '1px solid var(--border)', borderRadius: 'var(--radius)', padding: 10 }}>
                <div style={{ fontSize: 11, color: 'var(--muted)' }}>{t.analytics.outputTokens}</div>
                <div className="tabular" style={{ fontSize: 18, fontWeight: 700, color: 'var(--secondary)' }}>
                  {fmtNum(analytics?.total_output_tokens ?? 0)}
                </div>
                <EChartBox option={makeTokenLine(t.analytics.outputTokens, p.secondary, buckets.map((b) => b.output_tokens))} height={135} />
              </div>
              <div style={{ background: 'var(--surface-alt)', border: '1px solid var(--border)', borderRadius: 'var(--radius)', padding: 10 }}>
                <div style={{ fontSize: 11, color: 'var(--muted)' }}>{t.analytics.cachedTokens}</div>
                <div className="tabular" style={{ fontSize: 18, fontWeight: 700, color: 'var(--accent)' }}>
                  {fmtNum(analytics?.total_cached_input_tokens ?? 0)}
                </div>
                <EChartBox option={makeTokenLine(t.analytics.cachedTokens, p.accent, buckets.map((b) => b.cached_input_tokens))} height={135} />
              </div>
            </div>
          </motion.div>
        )}
      </AnimatePresence>
    </ThemedPanel>
  );
};
