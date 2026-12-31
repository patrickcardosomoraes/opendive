import { depthOf, type SessionStep, type SessionStatus } from '../lib/session';

interface DiveProfileProps {
  steps: SessionStep[];
  status: SessionStatus;
}

const WIDTH = 600;
const HEIGHT = 112;
const SURFACE = 19;
const LEVEL = 19.5;
const START = 30;
const END = 492;
const DEPTH_NAMES = ['abrir', 'clicar', 'digitar', 'rodar script'];

// Duas ondas por largura, desenhadas com folga para deslizar sem emenda.
const WAVE =
  `M-300 ${SURFACE}` +
  Array.from({ length: 8 }, () => 'q37.5 -5 75 0t75 0').join('') +
  `V${HEIGHT}H-300Z`;

const depthY = (depth: number) => SURFACE + LEVEL * depth;

/**
 * O traço de mergulho: cada passo é um ponto, e a profundidade diz quanto a ação mexe
 * no Mac, de só olhar (superfície) a rodar script ou Terminal (fundo).
 * No fim da tarefa, o traço volta à superfície.
 */
export function DiveProfile({ steps, status }: DiveProfileProps) {
  const ended = status === 'done';
  const slots = Math.max(steps.length + (ended ? 1 : 0), 6);
  const gap = (END - START) / slots;
  const points = [
    { x: START, y: SURFACE },
    ...steps.map((s, i) => ({ x: START + gap * (i + 1), y: depthY(depthOf(s.action)) })),
  ];
  if (ended) points.push({ x: START + gap * (steps.length + 1), y: SURFACE });
  const last = points[points.length - 1];

  return (
    <svg
      className="dive"
      data-status={status}
      viewBox={`0 0 ${WIDTH} ${HEIGHT}`}
      role="img"
      aria-label={
        steps.length === 1 ? '1 passo até agora' : `${steps.length} passos até agora`
      }
    >
      <defs>
        <linearGradient id="water" x1="0" y1="0" x2="0" y2="1">
          <stop offset="0.1" stopColor="#2f78f7" />
          <stop offset="1" stopColor="#06276b" />
        </linearGradient>
      </defs>
      <path className="dive-wave dive-wave-back" d={WAVE} />
      <path className="dive-wave" d={WAVE} fill="url(#water)" />

      {DEPTH_NAMES.map((name, i) => (
        <g key={name}>
          <line className="dive-level" x1={START} x2={END} y1={depthY(i + 1)} y2={depthY(i + 1)} />
          <text className="dive-name" x={WIDTH - 17} y={depthY(i + 1) + 4} textAnchor="end">
            {name}
          </text>
        </g>
      ))}

      {points.slice(1).map((p, i) => {
        const from = points[i];
        const mid = (from.x + p.x) / 2;
        const d = `M${from.x} ${from.y}C${mid} ${from.y} ${mid} ${p.y} ${p.x} ${p.y}`;
        return (
          <g key={i}>
            <path className="dive-trail" d={`${d}V${SURFACE}H${from.x}Z`} />
            <path className="dive-line" d={d} pathLength={1} />
          </g>
        );
      })}

      {points.slice(0, -1).map((p, i) => (
        <circle key={i} className="dive-dot" cx={p.x} cy={p.y} r="3" />
      ))}
      {status === 'running' && <circle className="dive-pulse" cx={last.x} cy={last.y} r="6" />}
      <circle className="dive-dot dive-now" data-status={status} cx={last.x} cy={last.y} r="6" />
    </svg>
  );
}
