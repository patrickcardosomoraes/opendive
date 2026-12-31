import { useEffect, useRef } from 'react';
import type { ApprovalRequest } from '../types/opendive';

interface ApprovalDialogProps {
  request: ApprovalRequest | null;
  onDecision: (requestId: string, approved: boolean) => void;
}

/**
 * Native modal <dialog> for destructive or external action confirmation.
 * Follows Modern Web Guidance: uses showModal(), autofocus on the safe action (Recusar),
 * no redundant role="dialog"/aria-modal, and resets returnValue on close.
 */
export function ApprovalDialog({ request, onDecision }: ApprovalDialogProps) {
  const dialogRef = useRef<HTMLDialogElement>(null);

  useEffect(() => {
    const dialog = dialogRef.current;
    if (!dialog) return;

    if (request && !dialog.open) {
      dialog.showModal();
    } else if (!request && dialog.open) {
      dialog.close();
    }
  }, [request]);

  const handleClose = () => {
    const dialog = dialogRef.current;
    if (!dialog || !request) return;
    const result = dialog.returnValue;
    dialog.returnValue = '';
    onDecision(request.requestId, result === 'approve');
  };

  return (
    <dialog
      ref={dialogRef}
      id="approval-dialog"
      className="od-dialog"
      aria-labelledby="approval-dialog-title"
      onClose={handleClose}
    >
      {request && (
        <>
          <div className="od-dialog-head">
            <div className="od-row-between">
              <h1 id="approval-dialog-title" className="od-dialog-title">
                Confirmar ação sensível
              </h1>
              <span
                className={`od-badge ${
                  request.riskLevel === 'high' ? 'od-badge-danger' : 'od-badge-amber'
                }`}
              >
                Risco {request.riskLevel === 'high' ? 'Alto' : 'Médio'}
              </span>
            </div>
          </div>

          <div className="od-dialog-body">
            <p style={{ margin: 0 }}>{request.reason}</p>
            <div className="od-event-code">{request.actionSummary}</div>
            <p className="od-hint" style={{ margin: 0 }}>
              Você pode recusar com <kbd>Esc</kbd> ou aprovar apenas esta etapa.
            </p>
          </div>

          <form method="dialog" className="od-dialog-foot">
            <button
              type="submit"
              value="reject"
              className="od-btn"
              autoFocus
            >
              Recusar e parar
            </button>
            <button
              type="submit"
              value="approve"
              className="od-btn od-btn-primary"
            >
              Autorizar esta ação
            </button>
          </form>
        </>
      )}
    </dialog>
  );
}
