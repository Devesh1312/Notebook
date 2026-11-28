import { useEffect, useReducer, useRef } from "react";
import { editReducer, type EditEvent, type EditState } from "../lib/inlineEdit";

interface Props {
  value: string;
  /** Controlled start of editing (context menu "Rename", F2, new item). */
  editing?: boolean;
  onDone?: () => void;
  onCommit: (value: string) => Promise<void>;
  className?: string;
  ariaLabel: string;
}

/** Double-click / F2 to rename; Enter commits, Esc reverts. Driven by machine #11. */
export function InlineEdit({ value, editing = false, onDone, onCommit, className, ariaLabel }: Props) {
  const [state, send] = useReducer((s: EditState, e: EditEvent) => editReducer(s, e), { kind: "viewing" } as EditState);
  const input = useRef<HTMLInputElement>(null);

  useEffect(() => {
    if (editing) send({ type: "start", value });
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [editing]);

  useEffect(() => {
    if (state.kind === "editing" || state.kind === "invalid") input.current?.focus();
    if (state.kind === "viewing") onDone?.();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [state.kind]);

  useEffect(() => {
    if (state.kind !== "committing") return;
    let cancelled = false;
    onCommit(state.value).then(
      () => !cancelled && send({ type: "done" }),
      (e: unknown) => !cancelled && send({ type: "failed", error: (e as { message?: string }).message ?? "Rename failed." }),
    );
    return () => {
      cancelled = true;
    };
  }, [state, onCommit]);

  if (state.kind === "viewing" || state.kind === "committing") {
    return (
      <span
        className={className}
        onDoubleClick={(e) => {
          e.stopPropagation();
          send({ type: "start", value });
        }}
        title={value}
      >
        {state.kind === "committing" ? state.value : value}
      </span>
    );
  }

  return (
    <span className="inline-edit" onClick={(e) => e.stopPropagation()}>
      <input
        ref={input}
        aria-label={ariaLabel}
        aria-invalid={state.kind === "invalid"}
        value={state.draft}
        maxLength={300}
        onChange={(e) => send({ type: "change", draft: e.target.value })}
        onBlur={() => send({ type: "commit" })}
        onKeyDown={(e) => {
          e.stopPropagation();
          if (e.key === "Enter") send({ type: "commit" });
          if (e.key === "Escape") send({ type: "cancel" });
        }}
        onFocus={(e) => e.target.select()}
      />
      {(state.kind === "invalid" || state.error) && (
        <span role="alert" className="inline-edit-error">
          {state.error}
        </span>
      )}
    </span>
  );
}
