interface StepsToggleProps {
  count: number;
  open: boolean;
  onToggle: () => void;
}

export function StepsToggle({ count, open, onToggle }: StepsToggleProps) {
  if (count === 0) return null;
  return (
    <button
      type="button"
      className="steps-toggle"
      aria-expanded={open}
      aria-controls="steps"
      onClick={onToggle}
    >
      {count === 1 ? '1 passo' : `${count} passos`}
    </button>
  );
}
