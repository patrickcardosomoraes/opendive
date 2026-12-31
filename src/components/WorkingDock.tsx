import { currentPhrase, type SessionView } from '../lib/session';
import { Mark } from './Icons';
import { StepsToggle } from './StepsToggle';

interface WorkingDockProps {
  session: SessionView;
  showSteps: boolean;
  onToggleSteps: () => void;
  /** O atalho global está livre. Se não estiver, não prometer que ele funciona. */
  stopShortcut: boolean;
  onStop: () => void;
}

/** Ocupa o lugar do campo de texto enquanto há uma tarefa em andamento. */
export function WorkingDock({
  session,
  showSteps,
  onToggleSteps,
  stopShortcut,
  onStop,
}: WorkingDockProps) {
  return (
    <div className="working">
      <span className="grip" data-tauri-drag-region title="Arraste para mover">
        <Mark />
      </span>
      <div className="working-text">
        <p className="working-now" aria-live="polite">
          {currentPhrase(session)}
        </p>
        <p className="working-goal">
          {session.requestedBy ? `${session.requestedBy} pediu: ` : ''}
          {session.goal}
        </p>
      </div>
      <StepsToggle count={session.steps.length} open={showSteps} onToggle={onToggleSteps} />
      <button type="button" className="btn btn-stop" onClick={onStop}>
        Parar {stopShortcut && <kbd>⌘⇧Esc</kbd>}
      </button>
    </div>
  );
}
