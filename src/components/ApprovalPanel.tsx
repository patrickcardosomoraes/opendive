import { useEffect, useRef, useState } from 'react';
import { approvalText } from '../lib/session';
import type { ApprovalRequest } from '../types/opendive';

/** A barra pode crescer bem embaixo do cursor: o "pode" só vale depois deste tempo. */
const ARM_DELAY_MS = 450;

interface ApprovalPanelProps {
  request: ApprovalRequest;
  requestedBy: string | null;
  activeApp: string | null;
  onDecision: (requestId: string, approved: boolean) => void;
}

export function ApprovalPanel({ request, requestedBy, activeApp, onDecision }: ApprovalPanelProps) {
  const [armed, setArmed] = useState(false);
  const refuseRef = useRef<HTMLButtonElement>(null);
  const text = approvalText(request);
  // Um comando com muitas linhas em branco esconderia o fim fora da área visível.
  const isLong = text.exact ? text.exact.length > 480 || text.exact.split('\n').length > 6 : false;

  useEffect(() => {
    refuseRef.current?.focus();
    const timer = setTimeout(() => setArmed(true), ARM_DELAY_MS);
    return () => clearTimeout(timer);
  }, []);

  return (
    <section
      className="turn"
      role="alertdialog"
      aria-labelledby="approval-title"
      aria-describedby="approval-exact"
    >
      <p className="turn-tag">
        Sua vez
        {(requestedBy || activeApp) && (
          <span>
            {requestedBy ? `Pedido do ${requestedBy}` : `No ${activeApp}`}
            {requestedBy && activeApp ? `, no ${activeApp}` : ''}
          </span>
        )}
      </p>
      <h2 id="approval-title">{text.question}</h2>
      <div id="approval-exact">
        {text.exact && <pre className="exact">{text.exact}</pre>}
        {isLong && <p className="turn-risk">É longo. Role até o fim antes de decidir.</p>}
        {text.summary && (
          <p className="turn-note">
            {text.exact ? `Segundo a IA, isto serve para: ${text.summary}` : text.summary}
          </p>
        )}
        {request.riskLevel === 'high' && (
          <p className="turn-risk">Pode não dar para desfazer. Confira antes.</p>
        )}
      </div>
      <div className="turn-actions">
        <button
          ref={refuseRef}
          type="button"
          className="btn"
          onClick={() => onDecision(request.requestId, false)}
        >
          Não, pare aqui
        </button>
        <button
          type="button"
          className="btn btn-strong"
          disabled={!armed}
          onClick={() => onDecision(request.requestId, true)}
        >
          Pode fazer
        </button>
      </div>
    </section>
  );
}
