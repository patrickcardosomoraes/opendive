import { useEffect, useState } from "react";

export interface Point {
  x: number;
  y: number;
  /** Muda quando ela chega a cada botão, e então aparece a onda. */
  turn?: number;
}

const BODY =
  "M3 3 L30.5 14.2 C32.6 15.1 32.5 17.9 30.3 18.5 L19.8 21.6 C19 21.8 18.4 22.4 18.1 23.2 L14.2 33.3 C13.4 35.4 10.5 35.3 9.8 33.2 Z";
const SHADE = [6, 9, 12, 15];

/**
 * A setinha do OpenDive: mostra onde ele age em um app que está atrás. Não é o mouse da pessoa, que
 * não sai do lugar, e por isso tem outra forma e outra cor. A janela dela é pequena e é quem
 * desliza até o botão: aqui a ponta fica sempre no mesmo lugar.
 */
export function Pointer({ at }: { at: Point | null }) {
  const [place, setPlace] = useState<Point | null>(null);
  // Some aos poucos, no lugar em que estava.
  useEffect(() => {
    if (at) setPlace(at);
  }, [at]);

  if (!place) return null;
  return (
    <div
      className="pointer"
      data-shown={!!at}
      style={{ translate: `${place.x}px ${place.y}px` }}
    >
      {/* Uma onda no ponto em que ele aperta, a cada botão. */}
      {!!at?.turn && <i key={at.turn} className="pointer-press" />}
      <svg width="62" height="66" viewBox="-12 -12 62 66" aria-hidden="true">
        {SHADE.map((width) => (
          <path
            key={width}
            className="pointer-shade"
            d={BODY}
            strokeWidth={width}
            strokeLinejoin="round"
            transform="translate(0 2.5)"
          />
        ))}
        <path className="pointer-body" d={BODY} />
        <circle cx="26.5" cy="29.5" r="5" />
      </svg>
    </div>
  );
}
