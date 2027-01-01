import type { ReactNode } from 'react';

function Icon({ children, size = 18 }: { children: ReactNode; size?: number }) {
  return (
    <svg
      aria-hidden="true"
      width={size}
      height={size}
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.8"
      strokeLinecap="round"
      strokeLinejoin="round"
    >
      {children}
    </svg>
  );
}

/** Dois programas ligados. */
export const IconPlug = () => (
  <Icon>
    <path d="M9 3v5M15 3v5M6 8h12v3a6 6 0 0 1-12 0zM12 17v4" />
  </Icon>
);

/** Marca do OpenDive: o traço de um mergulho, com descida, ponto mais fundo e parada na subida. */
export function Mark({ size = 30, live = false, bare = false }: { size?: number; live?: boolean; bare?: boolean }) {
  return (
    <svg aria-hidden="true" className="mark" data-live={live} data-bare={bare} width={size} height={size} viewBox={bare ? '3 4 26 24' : '0 0 32 32'}>
      <rect className="mark-bg" width="32" height="32" rx="9" />
      <path
        className="mark-line"
        pathLength={1}
        d="M5 10h4.2l4.6 12.4L19 15h3.6L26 10"
        fill="none"
        strokeWidth="2.6"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
      <circle className="mark-dot" cx="13.8" cy="22.4" r="3.1" />
    </svg>
  );
}

export const IconPoint = () => (
  <Icon size={16}>
    <circle cx="12" cy="12" r="3" />
    <path d="M12 3v3M12 18v3M3 12h3M18 12h3" />
  </Icon>
);
export const IconTogether = () => (
  <Icon size={16}>
    <path d="M5 4l6.5 15 2-6.2 6-2.1z" />
  </Icon>
);
export const IconAlone = () => (
  <Icon size={16}>
    <path d="M4 6l7 6-7 6zM13 6l7 6-7 6z" />
  </Icon>
);
export const IconMic = () => (
  <Icon>
    <rect x="9" y="3" width="6" height="11" rx="3" />
    <path d="M5.5 11.5a6.5 6.5 0 0 0 13 0M12 18v3" />
  </Icon>
);
export const IconSend = () => (
  <Icon>
    <path d="M12 19V5M6 11l6-6 6 6" />
  </Icon>
);
export const IconGear = () => (
  <Icon>
    <path d="M4 7h9M17 7h3M4 17h3M11 17h9" />
    <circle cx="15" cy="7" r="2" />
    <circle cx="9" cy="17" r="2" />
  </Icon>
);
export const IconHide = () => (
  <Icon>
    <path d="M6 9.5l6 6 6-6" />
  </Icon>
);
export const IconClose = ({ size = 18 }: { size?: number }) => (
  <Icon size={size}>
    <path d="M6.5 6.5l11 11M17.5 6.5l-11 11" />
  </Icon>
);
export const IconNew = () => (
  <Icon>
    <path d="M12 5v14M5 12h14" />
  </Icon>
);
/** Gravar: o que a pessoa faz vira os passos. */
export const IconTeach = () => (
  <Icon>
    <circle cx="12" cy="12" r="8.5" />
    <circle cx="12" cy="12" r="3.5" fill="currentColor" stroke="none" />
  </Icon>
);
export const IconStop = () => (
  <Icon>
    <rect x="7" y="7" width="10" height="10" rx="2" fill="currentColor" />
  </Icon>
);
export const IconAlert = () => (
  <Icon size={15}>
    <path d="M12 4.5l8.5 14.5h-17zM12 10.5v3.8M12 16.6v.1" />
  </Icon>
);
export const IconBack = () => (
  <Icon>
    <path d="M19 12H5M11 6l-6 6 6 6" />
  </Icon>
);
export const IconCheck = ({ size = 16 }: { size?: number }) => (
  <Icon size={size}>
    <path d="M5 12.5l4.5 4.5L19 7.5" />
  </Icon>
);
export const IconBrain = () => (
  <Icon>
    <path d="M12 4l1.9 5.1L19 11l-5.1 1.9L12 18l-1.9-5.1L5 11l5.1-1.9z" />
  </Icon>
);
export const IconKey = () => (
  <Icon>
    <rect x="4" y="10" width="16" height="10" rx="2.5" />
    <path d="M8 10V7.5a4 4 0 0 1 8 0V10" />
  </Icon>
);
export const IconShield = () => (
  <Icon>
    <path d="M12 3l7 2.6v5.6c0 4.6-2.9 7.9-7 9.8-4.1-1.9-7-5.2-7-9.8V5.6z" />
  </Icon>
);
export const IconClock = () => (
  <Icon>
    <circle cx="12" cy="12" r="8.5" />
    <path d="M12 7.5V12l3 2" />
  </Icon>
);
