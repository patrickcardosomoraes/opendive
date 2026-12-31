import type { OverlayAnnotation } from '../types/opendive';

interface OverlayCanvasProps {
  annotations: OverlayAnnotation[];
  message?: string | null;
  sourceWidth?: number;
  sourceHeight?: number;
  embedded?: boolean;
}

/**
 * Renders animated visual guide markers (circles, highlight boxes, numbered callouts)
 * either fullscreen on the transparent click-through macOS overlay window
 * or proportionally scaled inside the main window preview stage.
 * Automatically flips label placement near right/bottom edges to prevent clipping.
 */
export function OverlayCanvas({
  annotations,
  message,
  sourceWidth = 1440,
  sourceHeight = 900,
  embedded = false,
}: OverlayCanvasProps) {
  if (annotations.length === 0 && !message) {
    return null;
  }

  return (
    <div
      style={{
        position: embedded ? 'absolute' : 'fixed',
        inset: 0,
        pointerEvents: 'none',
        zIndex: 50,
      }}
      aria-label="Anotações do Modo Guia"
    >
      {annotations.map((ann, idx) => {
        const leftPct = (ann.x / sourceWidth) * 100;
        const topPct = (ann.y / sourceHeight) * 100;
        const widthPct = ((ann.width ?? 120) / sourceWidth) * 100;
        const heightPct = ((ann.height ?? 36) / sourceHeight) * 100;
        const accent = ann.color || '#10b981';

        const alignRight = leftPct > 55;
        const placeAbove = topPct > 62;

        return (
          <div
            key={ann.id || idx}
            style={{
              position: 'absolute',
              left: `${leftPct}%`,
              top: `${topPct}%`,
              width: `${widthPct}%`,
              height: `${heightPct}%`,
            }}
          >
            <div
              className="od-overlay-ring"
              style={{
                width: '100%',
                height: '100%',
                border: `2px solid ${accent}`,
                borderRadius: ann.shape === 'circle' ? '999px' : '8px',
                background: `${accent}22`,
                boxShadow: `0 0 0 3px ${accent}20`,
              }}
            />
            <div
              style={{
                position: 'absolute',
                ...(placeAbove
                  ? { bottom: 'calc(100% + 5px)' }
                  : { top: 'calc(100% + 5px)' }),
                ...(alignRight ? { right: 0 } : { left: 0 }),
                display: 'inline-flex',
                alignItems: 'center',
                gap: '5px',
                padding: embedded ? '3px 7px' : '5px 10px',
                borderRadius: '7px',
                background: 'rgba(17, 18, 20, 0.94)',
                color: '#f3f4f6',
                fontSize: embedded ? '10.5px' : '13px',
                fontWeight: 600,
                whiteSpace: 'nowrap',
                border: `1px solid ${accent}`,
                boxShadow: '0 6px 18px rgba(0, 0, 0, 0.35)',
              }}
            >
              {ann.stepNumber ? (
                <span
                  style={{
                    width: embedded ? '15px' : '18px',
                    height: embedded ? '15px' : '18px',
                    borderRadius: '999px',
                    background: accent,
                    color: '#111214',
                    display: 'grid',
                    placeItems: 'center',
                    fontSize: embedded ? '10px' : '11px',
                    fontWeight: 700,
                    flexShrink: 0,
                  }}
                >
                  {ann.stepNumber}
                </span>
              ) : null}
              <span>{ann.label}</span>
            </div>
          </div>
        );
      })}

      {message && (
        <div
          style={{
            position: 'absolute',
            bottom: embedded ? '6px' : '32px',
            left: '50%',
            transform: 'translateX(-50%)',
            background: 'rgba(17, 18, 20, 0.92)',
            color: '#f3f4f6',
            border: '1px solid rgba(255, 255, 255, 0.16)',
            borderRadius: '8px',
            padding: embedded ? '4px 10px' : '10px 16px',
            fontSize: embedded ? '10.5px' : '14px',
            fontWeight: 550,
            maxWidth: '94%',
            whiteSpace: embedded ? 'nowrap' : 'normal',
            overflow: 'hidden',
            textOverflow: 'ellipsis',
            textAlign: 'center',
            boxShadow: '0 8px 24px rgba(0, 0, 0, 0.38)',
          }}
        >
          {message}
        </div>
      )}
    </div>
  );
}
