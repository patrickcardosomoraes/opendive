import { useEffect, useRef, useState } from 'react';
import { appName, approvalText } from '../lib/session';
import type { ApprovalRequest } from '../types/opendive';
import { IconAlert } from './Icons';
import { Note } from './Notes';

/** O cartão pode aparecer bem embaixo do cursor: o "sim" só vale depois deste tempo. */
export const ARM_DELAY_MS = 450;

interface ApprovalCardProps {
  request: ApprovalRequest;
  requestedBy: string | null;
  onDecision: (requestId: string, approved: boolean) => void;
}

export function ApprovalCard({ request, requestedBy, onDecision }: ApprovalCardProps) {
  const [armed, setArmed] = useState(false);
  const refuseRef = useRef<HTMLButtonElement>(null);
  const text = approvalText(request);
  const canFold = request.riskLevel === 'low';
  // A pessoa não leu o pedido que outro programa fez: o que vai rodar já vem à vista.
  const [open, setOpen] = useState(!canFold || requestedBy !== null);
  // Um comando com muitas linhas em branco esconderia o fim fora da área visível.
  const isLong = text.exact ? text.exact.length > 320 || text.exact.split('\n').length > 5 : false;
  const context = [requestedBy && `Pedido do ${requestedBy}`, request.app && `No ${appName(request.app)}`]
    .filter(Boolean)
    .join(' · ');
  const borrows = 'Ele só aceita isto com a janela na frente. Vou usar o mouse até terminar e depois devolvo a tela.';

  useEffect(() => {
    refuseRef.current?.focus({ preventScroll: true });
    const timer = setTimeout(() => setArmed(true), ARM_DELAY_MS);
    return () => clearTimeout(timer);
  }, []);

  return (
    <Note
      className="ask"
      role="alertdialog"
      aria-labelledby="ask-title"
      aria-describedby="ask-about"
    >
      <h2 id="ask-title">{text.question}</h2>
      <div id="ask-about">
        {text.claim && <p className="ask-claim">Segundo a IA: {text.claim}</p>}
        {request.needsScreen && <p className="ask-claim">{borrows}</p>}
        {request.needsScreen && requestedBy && <p className="ask-claim">Pedido do {requestedBy}</p>}
        {!request.needsScreen && !text.claim && context && <p className="ask-claim">{context}</p>}
        {text.claim && requestedBy && <p className="ask-claim">{context}</p>}
        {request.askedOnScreen && <p className="ask-claim">O Mac pergunta: {request.askedOnScreen}</p>}
        {text.exact && open && (
          <pre className="ask-exact" tabIndex={isLong ? 0 : undefined}>
            {text.exact}
          </pre>
        )}
        {isLong && open && <p className="ask-claim">É longo. Role até o fim antes de decidir.</p>}
        {request.irreversible && (
          <p className="ask-risk">
            <IconAlert />
            Pode não dar para desfazer.
          </p>
        )}
      </div>
      <div className="ask-actions">
        {text.exact && canFold && (
          <button type="button" className="link" aria-expanded={open} onClick={() => setOpen(!open)}>
            {open ? 'Esconder detalhes' : 'Ver detalhes'}
          </button>
        )}
        <span className="ask-space" />
        <button
          ref={refuseRef}
          type="button"
          className="btn btn-small"
          onClick={() => onDecision(request.requestId, false)}
        >
          Agora não
        </button>
        <button
          type="button"
          className="btn btn-small btn-go"
          disabled={!armed}
          onClick={() => onDecision(request.requestId, true)}
        >
          {text.confirm}
        </button>
      </div>
    </Note>
  );
}
