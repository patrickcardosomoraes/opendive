import type { OverlayAnnotation } from '../types/opendive';

interface OverlayCanvasProps {
  annotations: OverlayAnnotation[];
  sourceWidth?: number;
  sourceHeight?: number;
}

/** A IA costuma repetir o número no texto ("1. Clique aqui"), que já aparece no selo. */
export function labelText(annotation: OverlayAnnotation): string {
  return annotation.stepNumber
    ? annotation.label.replace(/^\s*\d+\s*[.):-]\s*/, '')
    : annotation.label;
}

/**
 * Marcações do modo Mostrar, na janela transparente que cobre a tela.
 * A cor é sempre a do OpenDive: a que a IA sugere não garante contraste com o app embaixo.
 */
export function OverlayCanvas({
  annotations,
  sourceWidth = 1440,
  sourceHeight = 900,
}: OverlayCanvasProps) {
  return (
    <div className="marks">
      {annotations.map((ann, i) => {
        const left = (ann.x / sourceWidth) * 100;
        const top = (ann.y / sourceHeight) * 100;
        const v = top > 55 ? 'above' : 'below';
        const h = left > 55 ? 'right' : 'left';
        return (
          <div
            key={ann.id || i}
            className="mark-target"
            data-shape={ann.shape}
            style={{
              left: `${left}%`,
              top: `${top}%`,
              width: `${((ann.width ?? 120) / sourceWidth) * 100}%`,
              height: `${((ann.height ?? 36) / sourceHeight) * 100}%`,
            }}
          >
            {ann.shape === 'arrow' ? (
              <svg className="mark-arrow" data-v={v} viewBox="0 0 26 44">
                <path d="M9 2h8v22h7L13 42 2 24h7z" />
              </svg>
            ) : (
              <div className="mark-ring" />
            )}
            <div className="mark-label" data-v={v} data-h={h} data-number={Boolean(ann.stepNumber)}>
              {ann.stepNumber ? <b>{ann.stepNumber}</b> : null}
              {labelText(ann)}
            </div>
          </div>
        );
      })}
    </div>
  );
}
