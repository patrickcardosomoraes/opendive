import { useEffect, useRef, useState } from 'react';
import type { Knock } from '../types/opendive';
import { ARM_DELAY_MS } from './ApprovalCard';
import { Note } from './Notes';

interface KnockCardProps {
  knock: Knock;
  onAnswer: (id: string, yes: boolean) => void;
}

/** Um agente bateu à porta. Sem o sim daqui, ele não vê nem faz nada. */
export function KnockCard({ knock, onAnswer }: KnockCardProps) {
  const [armed, setArmed] = useState(false);
  const refuseRef = useRef<HTMLButtonElement>(null);

  useEffect(() => {
    refuseRef.current?.focus({ preventScroll: true });
    const timer = setTimeout(() => setArmed(true), ARM_DELAY_MS);
    return () => clearTimeout(timer);
  }, []);

  return (
    <Note className="ask" role="alertdialog" aria-labelledby="knock-title" aria-describedby="knock-about">
      <h2 id="knock-title">
        {knock.again ? `Deixar o ${knock.name} continuar pedindo?` : `Conectar o ${knock.name} ao OpenDive?`}
      </h2>
      <div id="knock-about">
        {knock.again ? (
          <p className="ask-claim">Você parou a última tarefa dele.</p>
        ) : (
          <>
            <p className="ask-claim">
              Ele vai poder ver o nome do app e dos botões na tela e pedir tarefas. Apagar, enviar, pagar e rodar
              comandos continuam esperando o seu sim.
            </p>
            <p className="ask-claim">O nome é o que o programa diz de si. Só conecte se foi você que ligou os dois.</p>
          </>
        )}
      </div>
      <div className="ask-actions">
        <span className="ask-space" />
        <button ref={refuseRef} type="button" className="btn btn-small" onClick={() => onAnswer(knock.id, false)}>
          Agora não
        </button>
        <button
          type="button"
          className="btn btn-small btn-go"
          disabled={!armed}
          onClick={() => onAnswer(knock.id, true)}
        >
          {knock.again ? 'Deixar' : 'Conectar'}
        </button>
      </div>
    </Note>
  );
}
