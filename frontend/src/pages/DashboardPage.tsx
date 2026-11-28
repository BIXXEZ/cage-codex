import React, { useEffect, useRef, useState } from 'react';
import { GripVertical, Eye, EyeOff, LayoutGrid, Move, RotateCcw } from 'lucide-react';
import { AnalyticsPanel } from '../components/AnalyticsPanel';
import { OverallStatsPanel } from '../components/OverallStatsPanel';
import { AccountsTable } from '../components/AccountsTable';
import { CodexMascotWidget } from '../components/CodexMascotWidget';
import { useT } from '../i18n/translations';
import { useCageStore } from '../store/useCageStore';
import type { DashboardBlockLayout, LayoutPreset } from '../types';

const DEFAULT_FREE_POS: Record<DashboardBlockLayout['id'], { x: number; y: number; w: number; z: number }> = {
  analytics: { x: 0, y: 0, w: 66, z: 1 },
  stats: { x: 67.5, y: 0, w: 32.5, z: 2 },
  accounts: { x: 0, y: 395, w: 74, z: 3 },
  mascot: { x: 75.5, y: 395, w: 24.5, z: 4 },
};

function ensureFreeBlocks(blocks: DashboardBlockLayout[]): DashboardBlockLayout[] {
  return blocks.map((b, i) => {
    const def = DEFAULT_FREE_POS[b.id];
    const w = b.w ?? Math.max(22, Math.min(100, Math.round((b.span / 12) * 100)));
    return {
      ...b,
      x: b.x ?? def.x,
      y: b.y ?? def.y,
      w,
      z: b.z ?? i + 1,
    };
  });
}

export const DashboardPage: React.FC = () => {
  const t = useT();
  const editMode = useCageStore((s) => s.editMode);
  const uiSettings = useCageStore((s) => s.uiSettings);
  const getActiveLayout = useCageStore((s) => s.getActiveLayout);
  const updateLayoutPreset = useCageStore((s) => s.updateLayoutPreset);

  const layout = getActiveLayout();
  const isFree = layout.layoutMode === 'free';
  const [newPresetName, setNewPresetName] = useState('');

  const canvasRef = useRef<HTMLDivElement | null>(null);
  const [dragState, setDragState] = useState<{
    id: DashboardBlockLayout['id'];
    startX: number;
    startY: number;
    dx: number;
    dy: number;
    originX: number;
    originY: number;
    hoverTargetId: DashboardBlockLayout['id'] | null;
  } | null>(null);
  const dragRef = useRef(dragState);
  dragRef.current = dragState;

  const saveLayout = (next: LayoutPreset) => {
    void updateLayoutPreset(uiSettings.active_layout_preset || 'default', next);
  };

  useEffect(() => {
    if (!dragState) return;

    const onMove = (ev: PointerEvent) => {
      const cur = dragRef.current;
      if (!cur) return;
      const dx = ev.clientX - cur.startX;
      const dy = ev.clientY - cur.startY;

      let hoverTargetId: DashboardBlockLayout['id'] | null = null;
      if (!isFree) {
        const cards = document.querySelectorAll<HTMLElement>('[data-dash-block]');
        cards.forEach((el) => {
          const bid = el.dataset.dashBlock as DashboardBlockLayout['id'] | undefined;
          if (!bid || bid === cur.id) return;
          const r = el.getBoundingClientRect();
          if (ev.clientX >= r.left && ev.clientX <= r.right && ev.clientY >= r.top && ev.clientY <= r.bottom) {
            hoverTargetId = bid;
          }
        });
      }

      setDragState((prev) => (prev ? { ...prev, dx, dy, hoverTargetId } : null));
    };

    const onUp = () => {
      const cur = dragRef.current;
      setDragState(null);
      if (!cur) return;

      if (isFree) {
        const cw = canvasRef.current?.clientWidth || 1200;
        const blocks = ensureFreeBlocks(layout.blocks);
        const me = blocks.find((b) => b.id === cur.id);
        if (!me) return;
        const wPct = me.w ?? 33;
        const dxPct = (cur.dx / cw) * 100;
        const rawX = cur.originX + dxPct;
        const rawY = cur.originY + cur.dy;
        const nextX = Math.max(0, Math.min(100 - Math.min(wPct, 95), Math.round(rawX * 2) / 2));
        const nextY = Math.max(0, Math.round(rawY / 10) * 10);
        const maxZ = blocks.reduce((m, b) => Math.max(m, b.z ?? 1), 1);
        saveLayout({
          ...layout,
          blocks: blocks.map((b) =>
            b.id === cur.id ? { ...b, x: nextX, y: nextY, z: maxZ + 1 } : b,
          ),
        });
      } else if (cur.hoverTargetId && cur.hoverTargetId !== cur.id) {
        const blocks = [...layout.blocks];
        const fromIdx = blocks.findIndex((b) => b.id === cur.id);
        const toIdx = blocks.findIndex((b) => b.id === cur.hoverTargetId);
        if (fromIdx >= 0 && toIdx >= 0) {
          const [moved] = blocks.splice(fromIdx, 1);
          blocks.splice(toIdx, 0, moved);
          saveLayout({ ...layout, blocks });
        }
      }
    };

    window.addEventListener('pointermove', onMove);
    window.addEventListener('pointerup', onUp);
    window.addEventListener('pointercancel', onUp);
    return () => {
      window.removeEventListener('pointermove', onMove);
      window.removeEventListener('pointerup', onUp);
      window.removeEventListener('pointercancel', onUp);
    };
  }, [Boolean(dragState), isFree, layout]);

  const startPointerDrag = (ev: React.PointerEvent, block: DashboardBlockLayout) => {
    if (!editMode) return;
    ev.preventDefault();
    const def = DEFAULT_FREE_POS[block.id];
    setDragState({
      id: block.id,
      startX: ev.clientX,
      startY: ev.clientY,
      dx: 0,
      dy: 0,
      originX: block.x ?? def.x,
      originY: block.y ?? def.y,
      hoverTargetId: null,
    });
  };

  const renderBlock = (id: DashboardBlockLayout['id']) => {
    switch (id) {
      case 'analytics':
        return <AnalyticsPanel />;
      case 'stats':
        return <OverallStatsPanel />;
      case 'accounts':
        return <AccountsTable />;
      case 'mascot':
        return layout.mascotSlot === 'floating' ? null : <CodexMascotWidget />;
    }
  };

  const blockTitle = (id: DashboardBlockLayout['id']) => {
    switch (id) {
      case 'analytics':
        return t.analytics.title;
      case 'stats':
        return t.stats.title;
      case 'accounts':
        return t.accountsTable.title;
      case 'mascot':
        return t.mascot.title;
    }
  };

  const presetNames = Object.keys(uiSettings.layouts_json || { default: layout });

  const orderedBlocks = [...(isFree ? ensureFreeBlocks(layout.blocks) : layout.blocks)];
  if (!isFree && layout.mascotSlot === 'left') {
    const mIdx = orderedBlocks.findIndex((b) => b.id === 'mascot');
    const aIdx = orderedBlocks.findIndex((b) => b.id === 'accounts');
    if (mIdx > aIdx && mIdx !== -1 && aIdx !== -1) {
      const [m] = orderedBlocks.splice(mIdx, 1);
      orderedBlocks.splice(aIdx, 0, m);
    }
  }

  const visibleBlocks = orderedBlocks
    .filter((b) => b.visible)
    .filter((b) => !(b.id === 'mascot' && layout.mascotSlot === 'floating'));

  const canvasMinHeight = isFree
    ? Math.max(760, ...visibleBlocks.map((b) => (b.y ?? 0) + 410))
    : undefined;

  return (
    <div style={{ display: 'flex', flexDirection: 'column', gap: 14 }}>
      {editMode && (
        <div
          className="cage-card"
          style={{
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'space-between',
            flexWrap: 'wrap',
            gap: 10,
            borderColor: 'var(--primary)',
          }}
        >
          <div style={{ display: 'flex', alignItems: 'center', gap: 8, flexWrap: 'wrap' }}>
            <strong style={{ fontSize: 12 }}>{t.edit.title}</strong>
            <div style={{ display: 'inline-flex', border: '1px solid var(--border)', borderRadius: 'var(--radius)', overflow: 'hidden' }}>
              <button
                className={`btn ${!isFree ? 'primary' : ''}`}
                style={{ border: 'none', borderRadius: 0, padding: '4px 8px', fontSize: 11 }}
                onClick={() => saveLayout({ ...layout, layoutMode: 'grid' })}
              >
                <LayoutGrid size={12} /> {t.edit.modeGrid}
              </button>
              <button
                className={`btn ${isFree ? 'primary' : ''}`}
                style={{ border: 'none', borderRadius: 0, padding: '4px 8px', fontSize: 11 }}
                onClick={() =>
                  saveLayout({
                    ...layout,
                    layoutMode: 'free',
                    blocks: ensureFreeBlocks(layout.blocks),
                  })
                }
              >
                <Move size={12} /> {t.edit.modeFree}
              </button>
            </div>
            <select
              className="select"
              value={uiSettings.active_layout_preset}
              onChange={(e) => {
                const name = e.target.value;
                const found = uiSettings.layouts_json?.[name];
                if (found) void updateLayoutPreset(name, found);
              }}
            >
              {presetNames.map((n) => (
                <option key={n} value={n}>
                  {t.edit.presetPrefix}: {n}
                </option>
              ))}
            </select>
            <select
              className="select"
              value={layout.density}
              onChange={(e) => saveLayout({ ...layout, density: e.target.value as 'compact' | 'expanded' })}
            >
              <option value="compact">{t.edit.densityCompact}</option>
              <option value="expanded">{t.edit.densityExpanded}</option>
            </select>
            <select
              className="select"
              value={layout.mascotSlot}
              onChange={(e) =>
                saveLayout({ ...layout, mascotSlot: e.target.value as 'right' | 'left' | 'floating' })
              }
            >
              <option value="right">{t.edit.mascotRight}</option>
              <option value="left">{t.edit.mascotLeft}</option>
              <option value="floating">{t.edit.mascotFloating}</option>
            </select>
          </div>

          <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap', alignItems: 'center' }}>
            <span style={{ fontSize: 11, color: 'var(--muted)' }}>{t.edit.dragHint}</span>
            {layout.blocks.map((b) => (
              <button
                key={b.id}
                className={`btn ${b.visible ? 'primary' : ''}`}
                style={{ padding: '4px 8px', fontSize: 11 }}
                onClick={() =>
                  saveLayout({
                    ...layout,
                    blocks: layout.blocks.map((x) => (x.id === b.id ? { ...x, visible: !x.visible } : x)),
                  })
                }
              >
                {b.visible ? <Eye size={12} /> : <EyeOff size={12} />} {blockTitle(b.id)}
              </button>
            ))}
            <input
              className="input"
              placeholder={t.edit.newPresetPlaceholder}
              value={newPresetName}
              onChange={(e) => setNewPresetName(e.target.value)}
              style={{ width: 120, padding: '4px 8px' }}
            />
            <button
              className="btn"
              onClick={() => {
                const n = newPresetName.trim();
                if (n) {
                  void updateLayoutPreset(n, layout);
                  setNewPresetName('');
                }
              }}
            >
              {t.edit.savePreset}
            </button>
            <button
              className="btn"
              onClick={() =>
                saveLayout({
                  density: 'compact',
                  mascotSlot: 'right',
                  layoutMode: 'grid',
                  blocks: [
                    { id: 'analytics', visible: true, span: 8, ...DEFAULT_FREE_POS.analytics },
                    { id: 'stats', visible: true, span: 4, ...DEFAULT_FREE_POS.stats },
                    { id: 'accounts', visible: true, span: 9, ...DEFAULT_FREE_POS.accounts },
                    { id: 'mascot', visible: true, span: 3, ...DEFAULT_FREE_POS.mascot },
                  ],
                })
              }
            >
              <RotateCcw size={12} /> {t.edit.reset}
            </button>
          </div>
        </div>
      )}

      <div
        ref={canvasRef}
        className={`${isFree ? 'dash-canvas' : 'dash-grid'} ${editMode && isFree ? 'editing' : ''}`}
        style={{
          gap: !isFree ? (layout.density === 'expanded' ? 20 : 12) : undefined,
          minHeight: canvasMinHeight,
        }}
      >
        {visibleBlocks.map((block) => {
          const isDragged = dragState?.id === block.id;
          const isDropTarget = !isFree && dragState?.hoverTargetId === block.id;
          const wPct = block.w ?? Math.round((block.span / 12) * 100);
          const freePosStyle: React.CSSProperties = isFree
            ? {
                position: 'absolute',
                left: `${block.x ?? 0}%`,
                top: `${block.y ?? 0}px`,
                width: `calc(${wPct}% - 8px)`,
                zIndex: isDragged ? 60 : (block.z ?? 1),
                transform: isDragged ? `translate3d(${dragState.dx}px, ${dragState.dy}px, 0) scale(1.01)` : undefined,
              }
            : {
                gridColumn: `span ${block.span}`,
                position: 'relative',
                zIndex: isDragged ? 60 : undefined,
                transform: isDragged ? `translate3d(${dragState.dx}px, ${dragState.dy}px, 0) scale(1.01)` : undefined,
              };

          return (
            <div
              key={block.id}
              data-dash-block={block.id}
              className={`${isDragged ? 'dash-drag-active' : ''} ${isDropTarget ? 'dash-drop-target' : ''}`}
              style={{
                ...freePosStyle,
                display: 'flex',
                flexDirection: 'column',
                gap: editMode ? 6 : 0,
                outline: editMode ? '1px dashed var(--primary)' : 'none',
                padding: editMode ? 6 : 0,
                borderRadius: 'var(--radius)',
                transition: isDragged ? 'none' : 'left 120ms ease, top 120ms ease, box-shadow 120ms ease',
              }}
            >
              {editMode && (
                <div
                  onPointerDown={(ev) => startPointerDrag(ev, block)}
                  style={{
                    display: 'flex',
                    justifyContent: 'space-between',
                    gap: 6,
                    background: 'var(--surface-solid)',
                    padding: '4px 8px',
                    borderRadius: 'var(--radius)',
                    border: '1px solid var(--border)',
                    alignItems: 'center',
                    fontSize: 10,
                    cursor: isDragged ? 'grabbing' : 'grab',
                    touchAction: 'none',
                    userSelect: 'none',
                  }}
                >
                  <span style={{ display: 'inline-flex', alignItems: 'center', gap: 4, fontWeight: 700, textTransform: 'uppercase', color: 'var(--muted)' }}>
                    <GripVertical size={12} />
                    {blockTitle(block.id)}
                  </span>
                  <div
                    style={{ display: 'flex', gap: 3 }}
                    onPointerDown={(e) => e.stopPropagation()}
                  >
                    {[3, 4, 6, 8, 9, 12].map((sp) => (
                      <button
                        key={sp}
                        className={`btn ${block.span === sp ? 'primary' : ''}`}
                        style={{ padding: '1px 6px', fontSize: 10 }}
                        onClick={() =>
                          saveLayout({
                            ...layout,
                            blocks: layout.blocks.map((x) =>
                              x.id === block.id
                                ? { ...x, span: sp, w: Math.max(24, Math.min(100, Math.round((sp / 12) * 100))) }
                                : x,
                            ),
                          })
                        }
                      >
                        {sp}
                      </button>
                    ))}
                  </div>
                </div>
              )}
              {renderBlock(block.id)}
            </div>
          );
        })}
      </div>

      {layout.mascotSlot === 'floating' && layout.blocks.find((b) => b.id === 'mascot')?.visible && (
        <div style={{ position: 'fixed', right: 20, bottom: 52, width: 250, zIndex: 25 }}>
          <CodexMascotWidget />
        </div>
      )}
    </div>
  );
};
