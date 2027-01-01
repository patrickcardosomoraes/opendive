import { useEffect, useRef, useState } from 'react';
import type { ModelOption } from '../../types/opendive';

interface ModelPickerProps {
  id: string;
  label: string;
  detail: string;
  value: string | null;
  models: ModelOption[];
  /** Texto da opção que deixa o campo vazio. Sem ele, um modelo é obrigatório. */
  emptyLabel?: string;
  /** O sugerido pelo OpenDive. `null` sugere a opção vazia, e sem valor nada é sugerido. */
  recommended?: string | null;
  onPick: (model: string | null) => void;
}

/** Lista com busca. O que a pessoa digitar e não estiver na lista também pode ser usado. */
export function ModelPicker(props: ModelPickerProps) {
  const { id, value, models, emptyLabel, recommended } = props;
  // `null` é a lista fechada. Vazio é a lista aberta, ainda sem busca.
  const [search, setSearch] = useState<string | null>(null);
  const [marked, setMarked] = useState(0);
  const listRef = useRef<HTMLUListElement>(null);
  const isOpen = search !== null;

  const typed = search?.trim() ?? '';
  const words = typed.toLowerCase().split(/\s+/);
  const options: { model: string | null; name: string; note?: string }[] = models
    .filter((m) => words.every((w) => `${m.name} ${m.id}`.toLowerCase().includes(w)))
    .map((m) => ({ model: m.id, name: m.name, note: m.name === m.id ? undefined : m.id }));
  if (emptyLabel && !typed) options.unshift({ model: null, name: emptyLabel });
  if (typed && !models.some((m) => m.id === typed)) {
    options.push({ model: typed, name: `Usar “${typed}”`, note: 'digitado por você' });
  }

  // Só o que está na lista: o plano da pessoa pode não ter o sugerido.
  const suggestion =
    recommended === null ? emptyLabel : models.find((m) => m.id === recommended)?.name;
  const current = models.find((m) => m.id === value)?.name ?? value ?? emptyLabel ?? '';

  useEffect(() => {
    if (isOpen) listRef.current?.scrollIntoView?.({ block: 'nearest' });
  }, [isOpen]);
  useEffect(() => {
    if (isOpen) listRef.current?.children[marked]?.scrollIntoView?.({ block: 'nearest' });
  }, [isOpen, marked]);

  const openList = () => {
    if (isOpen) return;
    setSearch('');
    const offset = emptyLabel ? 1 : 0;
    const at = models.findIndex((m) => m.id === value);
    setMarked(at < 0 ? 0 : at + offset);
  };
  const pick = (model: string | null) => {
    setSearch(null);
    if (model !== value) props.onPick(model);
  };

  return (
    <div className="field picker">
      <label htmlFor={id}>{props.label}</label>
      <div className="picker-box">
        <input
          id={id}
          role="combobox"
          aria-expanded={isOpen}
          aria-controls={`${id}-list`}
          aria-autocomplete="list"
          aria-activedescendant={isOpen && options[marked] ? `${id}-${marked}` : undefined}
          aria-describedby={`${id}-detail`}
          autoComplete="off"
          spellCheck={false}
          placeholder={isOpen ? 'Busque ou digite o nome de um modelo' : undefined}
          value={search ?? current}
          onClick={openList}
          onChange={(e) => {
            // Fechada, a primeira tecla entra junto com o nome que estava no campo.
            setSearch(isOpen ? e.target.value : ((e.nativeEvent as InputEvent).data ?? ''));
            setMarked(0);
          }}
          onBlur={() => setSearch(null)}
          onKeyDown={(e) => {
            if (e.key === 'Escape' && isOpen) {
              e.stopPropagation();
              setSearch(null);
            } else if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
              e.preventDefault();
              if (!isOpen) return openList();
              const step = e.key === 'ArrowDown' ? 1 : -1;
              setMarked((marked + step + options.length) % Math.max(options.length, 1));
            } else if (e.key === 'Enter') {
              e.preventDefault();
              if (!isOpen) openList();
              else if (options[marked]) pick(options[marked].model);
            }
          }}
        />
        {isOpen && (
          <ul id={`${id}-list`} ref={listRef} role="listbox" aria-label={props.label}>
            {options.map((option, i) => (
              <li
                key={`${option.model}-${option.note}`}
                id={`${id}-${i}`}
                role="option"
                aria-selected={option.model === value}
                data-marked={i === marked}
                // Quando a lista rola sozinha, o navegador avisa um movimento que não houve.
                onMouseMove={(e) => (e.movementX || e.movementY) && setMarked(i)}
                // Antes do blur do campo, que fecharia a lista.
                onMouseDown={(e) => {
                  e.preventDefault();
                  pick(option.model);
                }}
              >
                <span>
                  {option.name}
                  {option.model === recommended && !typed && <em>recomendado</em>}
                </span>
                {option.note && <small>{option.note}</small>}
              </li>
            ))}
          </ul>
        )}
      </div>
      <small id={`${id}-detail`}>
        {props.detail}
        {suggestion && recommended !== value && ` Recomendado: ${suggestion}.`}
      </small>
    </div>
  );
}
