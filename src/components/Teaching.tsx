import { useEffect, useRef, useState } from 'react';
import {
  asTable,
  ITEM,
  readAmount,
  readItems,
  receiptTitle,
  stepParts,
  withText,
  type Paused,
  type TeachTools,
} from '../lib/recipes';
import type { ItemResult, Receipt, Recipe, Rehearsal, RepeatChoice } from '../types/recipe';
import { IconAlert, IconCheck, IconClose } from './Icons';
import { Note } from './Notes';

/** Um "sim" pode cair bem embaixo do cursor: só vale depois deste tempo. */
const ARM_DELAY_MS = 450;

function Close({ onClose }: { onClose: () => void }) {
  return (
    <button type="button" className="note-close" onClick={onClose} aria-label="Fechar" title="Fechar">
      <IconClose size={14} />
    </button>
  );
}

const itemsOf = (recipe: Recipe) =>
  recipe.items.length === 0 ? 'uma vez' : recipe.items.length === 1 ? '1 item' : `${recipe.items.length} itens`;

function List({ recipes, teach }: { recipes: Recipe[]; teach: TeachTools }) {
  const [asked, setAsked] = useState<string | null>(null);
  return (
    <Note className="teach" aria-labelledby="teach-title">
      <Close onClose={teach.close} />
      <h2 id="teach-title" className="note-title">
        {recipes.length > 0 ? 'Tarefas que você ensinou' : 'Mostre uma vez, e eu repito'}
      </h2>
      {recipes.length === 0 && (
        <p className="note-body">
          Faça a tarefa com um item. Eu monto os passos, ensaio sem mexer em nada e só repito com o seu sim. A demonstração fica neste Mac.
        </p>
      )}
      {recipes.length > 0 && (
        <ul className="recipes">
          {recipes.map((r) => (
            <li key={r.id}>
              <button type="button" className="recipe" onClick={() => teach.edit(r)} aria-label={`Abrir ${r.name}`}>
                <b>{r.name}</b>
                <span>
                  {itemsOf(r)}
                  {r.limits.onlyRead ? ' · só leitura' : ''}
                </span>
              </button>
              <button
                type="button"
                className="link"
                onClick={() => (asked === r.id ? teach.remove(r.id) : setAsked(r.id))}
                aria-label={`${asked === r.id ? 'Confirmar: excluir' : 'Excluir'} ${r.name}`}
              >
                {asked === r.id ? 'Excluir mesmo' : 'Excluir'}
              </button>
            </li>
          ))}
        </ul>
      )}
      <div className="ask-actions">
        <span className="ask-space" />
        <button type="button" className="btn btn-small btn-go" onClick={teach.start}>
          Ensinar uma tarefa
        </button>
      </div>
    </Note>
  );
}

const SHOWN_ACTS = 5;

function Showing({ acts, hidden }: { acts: string[]; hidden: boolean }) {
  return (
    <Note className="teach" role="status">
      <h2 className="note-title">Faça a tarefa com um item, como sempre</h2>
      <p className="note-body">
        {hidden
          ? 'Um app protegido está na frente, então não estou guardando nada.'
          : 'Para eu aprender a ler um valor, copie ele com ⌘C. No fim, volte para a tela do começo. Senhas não são gravadas.'}
      </p>
      {acts.length > 0 && (
        <ol className="steps">
          {acts.slice(-SHOWN_ACTS).map((text, i) => (
            <li key={Math.max(acts.length - SHOWN_ACTS, 0) + i} data-state="done">
              <span className="step-dot">
                <IconCheck size={12} />
              </span>
              <span className="step-text">{text}</span>
            </li>
          ))}
        </ol>
      )}
    </Note>
  );
}

function Edit({ given, isNew, busy, teach }: { given: Recipe; isNew: boolean; busy: boolean; teach: TeachTools }) {
  const [recipe, setRecipe] = useState(given);
  const [items, setItems] = useState(given.items.join(', '));
  const [apart, setApart] = useState(given.limits.apartAbove?.toLocaleString('pt-BR') ?? '');
  const [most, setMost] = useState(String(given.limits.maxItems));
  const usesItem = recipe.steps.some((s) => stepParts(s.does, s.app).text?.includes(ITEM));
  const reads = recipe.steps.some((s) => s.does.kind === 'read');
  const list = readItems(items);
  const first = list[0] ?? '';

  const change = (id: string, text: string) =>
    setRecipe({ ...recipe, steps: recipe.steps.map((s) => (s.id === id ? { ...s, does: withText(s.does, text) } : s)) });
  const save = () =>
    teach.rehearse({
      ...recipe,
      items: usesItem ? list : [],
      limits: { ...recipe.limits, apartAbove: readAmount(apart), maxItems: Math.max(1, Number.parseInt(most, 10) || 1) },
    });

  return (
    <Note className="teach wide" aria-labelledby="recipe-name">
      <Close onClose={isNew ? teach.close : teach.openList} />
      <label className="sr-only" htmlFor="recipe-name">
        Nome da tarefa
      </label>
      <input
        id="recipe-name"
        className="recipe-name"
        value={recipe.name}
        onChange={(e) => setRecipe({ ...recipe, name: e.target.value })}
        maxLength={60}
      />
      <ol className="recipe-steps">
        {recipe.steps.map((s, i) => {
          const { verb, text } = stepParts(s.does, s.app);
          return (
            <li key={s.id} data-each={s.each}>
              <label htmlFor={`step-${s.id}`}>{verb}</label>
              {text !== null && (
                <input
                  id={`step-${s.id}`}
                  value={text}
                  onChange={(e) => change(s.id, e.target.value)}
                  title={text.includes(ITEM) ? `Agora: ${text.replaceAll(ITEM, first)}` : undefined}
                />
              )}
              <button
                type="button"
                className="tool"
                onClick={() => setRecipe({ ...recipe, steps: recipe.steps.filter((x) => x.id !== s.id) })}
                aria-label={`Tirar o passo ${i + 1}: ${verb} ${text ?? ''}`.trim()}
                title="Tirar este passo"
              >
                <IconClose size={13} />
              </button>
            </li>
          );
        })}
      </ol>
      {usesItem && (
        <div className="recipe-row">
          <label htmlFor="recipe-items">
            Repetir para <small>no lugar de {ITEM}</small>
          </label>
          <textarea id="recipe-items" rows={2} value={items} onChange={(e) => setItems(e.target.value)} />
        </div>
      )}
      <div className="recipe-limits">
        {usesItem && (
          <label>
            No máximo
            <input inputMode="numeric" value={most} onChange={(e) => setMost(e.target.value.replace(/\D/g, ''))} aria-label="Máximo de itens por vez" />
            por vez
          </label>
        )}
        {reads && (
          <label>
            Separar acima de R$
            <input inputMode="decimal" value={apart} onChange={(e) => setApart(e.target.value)} placeholder="sem limite" aria-label="Separar valores acima de" />
          </label>
        )}
        <label>
          <input
            type="checkbox"
            className="switch"
            checked={recipe.limits.onlyRead}
            onChange={(e) => setRecipe({ ...recipe, limits: { ...recipe.limits, onlyRead: e.target.checked } })}
          />
          Só abrir e ler
        </label>
      </div>
      <div className="ask-actions">
        <button type="button" className="link" onClick={isNew ? teach.close : teach.openList}>
          {isNew ? 'Descartar' : 'Voltar'}
        </button>
        <span className="ask-space" />
        <button type="button" className="btn btn-small btn-go" onClick={save} disabled={busy}>
          {busy ? 'Ensaiando' : 'Guardar e ensaiar'}
        </button>
      </div>
    </Note>
  );
}

function Lines({ title, lines, risk = false }: { title: string; lines: string[]; risk?: boolean }) {
  if (lines.length === 0) return null;
  return (
    <div className="plan-part" data-risk={risk}>
      <h3>{title}</h3>
      <ul>
        {lines.map((l) => (
          <li key={l}>{l}</li>
        ))}
      </ul>
    </div>
  );
}

function Plan({ plan, busy, teach }: { plan: Rehearsal; busy: boolean; teach: TeachTools }) {
  const [armed, setArmed] = useState(false);
  useEffect(() => {
    const timer = setTimeout(() => setArmed(true), ARM_DELAY_MS);
    return () => clearTimeout(timer);
  }, []);
  const several = plan.recipe.items.length > 0;
  const n = plan.items.length;
  const stuck = plan.blocked.length > 0;
  // Nenhum dos itens à vista: começar agora só daria numa pausa.
  const lost = !stuck && plan.notFound.length > 0 && plan.found.length === 0;
  return (
    <Note className="teach wide" role="alertdialog" aria-labelledby="plan-title">
      <h2 id="plan-title" className="note-title">
        {stuck
          ? 'Assim eu não posso repetir'
          : lost
            ? 'Volte para a tela em que a tarefa começa'
            : several ? `Repetir para ${n === 1 ? '1 item' : `${n} itens`}?`
              : 'Repetir a tarefa?'}
      </h2>
      <p className="note-body">Este foi só o ensaio: nada foi clicado nem mudado.</p>
      <Lines title="Impede de começar" lines={plan.blocked} risk />
      {several && <Lines title="Itens" lines={[plan.items.join(', ')]} />}
      <Lines title={several ? `Em cada um, como em ${plan.items[0]}` : 'Passos'} lines={several ? plan.each : [...plan.once, ...plan.each]} />
      <Lines title="O que muda no Mac" lines={plan.changes.length > 0 ? plan.changes : ['Nada. Eu só abro e leio.']} />
      {plan.notFound.length > 0 && <Lines title="Não está na tela agora" lines={[plan.notFound.join(', ')]} />}
      <Lines title="Só dá para saber na hora" lines={plan.unknown} />
      <div className="ask-actions">
        <button type="button" className="link" onClick={() => teach.edit(plan.recipe)}>
          Mudar os passos
        </button>
        <span className="ask-space" />
        {lost && (
          <button type="button" className="btn btn-small btn-go" disabled={busy} onClick={() => teach.rehearse(plan.recipe)}>
            Ensaiar de novo
          </button>
        )}
        {!stuck && !lost && (
          <button type="button" className="btn btn-small btn-go" disabled={!armed || busy} onClick={() => teach.repeat(plan)}>
            {several && n > 1 ? `Repetir os ${n}` : 'Repetir'}
          </button>
        )}
      </div>
    </Note>
  );
}

function PausedCard({ paused, onAnswer }: { paused: Paused; onAnswer: (id: string, choice: RepeatChoice) => void }) {
  const [armed, setArmed] = useState(false);
  const stopRef = useRef<HTMLButtonElement>(null);
  useEffect(() => {
    stopRef.current?.focus({ preventScroll: true });
    const timer = setTimeout(() => setArmed(true), ARM_DELAY_MS);
    return () => clearTimeout(timer);
  }, []);
  const answer = (choice: RepeatChoice) => () => onAnswer(paused.id, choice);
  return (
    <Note className="ask teach-paused" role="alertdialog" aria-labelledby="paused-title">
      <h2 id="paused-title">{paused.person ? 'Esta parte é sua' : 'Parei, porque a tela não é a esperada'}</h2>
      <p className="ask-claim">
        {paused.item && `Item ${paused.item}. `}
        {paused.reason}
        {/[.!?]$/.test(paused.reason) ? '' : '.'}
      </p>
      <div className="ask-actions">
        <button ref={stopRef} type="button" className="btn btn-small" onClick={answer('stop')}>
          Parar aqui
        </button>
        <span className="ask-space" />
        {paused.item && (
          <button type="button" className="btn btn-small" disabled={!armed} onClick={answer('skip')}>
            Pular este
          </button>
        )}
        <button type="button" className="btn btn-small btn-go" disabled={!armed} onClick={answer('again')}>
          {paused.person ? 'Continuar' : 'Olhar de novo'}
        </button>
      </div>
    </Note>
  );
}

const STATE_WORD: Record<ItemResult['state'], string> = {
  ok: 'conferido',
  apart: 'para você olhar',
  skipped: 'pulado',
  not_done: 'não feito',
};

function Results({ results, proofs }: { results: ItemResult[]; proofs: boolean }) {
  return (
    <ul className="results" data-text>
      {results.map((r) => (
        <li key={r.item} data-state={r.state}>
          <span className="result-mark" title={STATE_WORD[r.state]}>
            {r.state === 'ok' ? <IconCheck size={13} /> : r.state === 'apart' ? <IconAlert /> : <IconClose size={13} />}
            <span className="sr-only">{STATE_WORD[r.state]}</span>
          </span>
          <div>
            <p className="result-line">
              {r.item && <b>{r.item}</b>}
              {r.fields.map((f) => (
                <span key={f.name}>{f.value}</span>
              ))}
            </p>
            {r.notes.map((n) => (
              <p key={n} className="result-note">
                {n}
              </p>
            ))}
            {proofs && (
              <ul className="proofs">
                {r.fields.map((f) => (
                  <li key={f.name}>
                    “{f.line}”, em {f.place}
                  </li>
                ))}
                {r.done.map((d, i) => (
                  <li key={i} data-ok={d.ok}>
                    <time>{new Date(d.at).toLocaleTimeString('pt-BR')}</time> {d.text}
                    {d.ok ? '' : ' (não confirmado)'}
                  </li>
                ))}
              </ul>
            )}
          </div>
        </li>
      ))}
    </ul>
  );
}

function ReceiptNote({ receipt, undone, teach }: { receipt: Receipt; undone: string | null; teach: TeachTools }) {
  const [proofs, setProofs] = useState(false);
  const [copied, setCopied] = useState(false);
  const seconds = Math.max(1, Math.round((Date.parse(receipt.endedAt) - Date.parse(receipt.startedAt)) / 1000));
  const copy = async () => {
    await navigator.clipboard.writeText(asTable(receipt));
    setCopied(true);
  };
  return (
    <Note className="teach wide" aria-labelledby="receipt-title">
      <Close onClose={teach.close} />
      <h2 id="receipt-title" className="note-title">
        {receiptTitle(receipt)}
      </h2>
      <p className="note-body">
        {receipt.name}, em {seconds} s.{' '}
        {undone ?? (receipt.onlyRead ? 'Só abri e li: nada mudou no Mac.' : receipt.written.length > 0 ? 'Escrevi na tela, e dá para desfazer.' : '')}
      </p>
      {receipt.stopped && <p className="result-note">Parou antes do fim: {receipt.stopped}</p>}
      <Results results={receipt.items} proofs={proofs} />
      <div className="ask-actions">
        <button type="button" className="link" aria-expanded={proofs} onClick={() => setProofs(!proofs)}>
          {proofs ? 'Esconder as provas' : 'Ver as provas'}
        </button>
        <span className="ask-space" />
        {receipt.written.length > 0 && (
          <button type="button" className="btn btn-small" onClick={() => teach.undo(receipt)}>
            Desfazer
          </button>
        )}
        <button type="button" className="btn btn-small" onClick={copy}>
          {copied ? 'Copiada' : 'Copiar tabela'}
        </button>
      </div>
    </Note>
  );
}

/** Tudo o que envolve ensinar uma tarefa e repetir, pendurado na barra como as outras notas. */
export function Teaching({ teach }: { teach: TeachTools }) {
  const { stage, problem } = teach;
  return (
    <>
      {/* Fora da lista, que rola: o que espera a pessoa nunca sai da vista. */}
      {stage.at === 'repeating' && stage.paused && <PausedCard key={stage.paused.id} paused={stage.paused} onAnswer={teach.answer} />}
      <div className="notes" role="log" aria-label="Ensinar uma tarefa">
        {problem && (
          <Note role="alert" data-kind="problem">
            <Close onClose={teach.dismiss} />
            <p className="note-body" data-lead="true" data-text>
              {problem}
            </p>
          </Note>
        )}
        {stage.at === 'list' && <List recipes={stage.recipes} teach={teach} />}
        {stage.at === 'teaching' && <Showing acts={stage.acts} hidden={stage.hidden} />}
        {stage.at === 'edit' && <Edit key={stage.recipe.id} given={stage.recipe} isNew={stage.isNew} busy={stage.busy} teach={teach} />}
        {stage.at === 'rehearsal' && <Plan key={stage.plan.id} plan={stage.plan} busy={stage.busy} teach={teach} />}
        {stage.at === 'repeating' && stage.results.length > 0 && (
          <Note className="teach wide">
            <Results results={stage.results} proofs={false} />
          </Note>
        )}
        {stage.at === 'receipt' && <ReceiptNote receipt={stage.receipt} undone={stage.undone} teach={teach} />}
      </div>
    </>
  );
}
