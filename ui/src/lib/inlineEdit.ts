// State machine #11 — inline rename (sections, page titles).
//
//   viewing ─start─▶ editing ─commit(valid)─▶ committing ─done─▶ viewing
//                      │  └─commit(invalid)─▶ invalid ─change─▶ editing
//                      └─cancel (Esc)─▶ viewing (draft discarded)
//   committing ─failed─▶ editing (draft kept, error shown)
//
// Pure reducer: no React, fully unit-tested. Invalid events leave the state unchanged.

export type EditState =
  | { kind: "viewing" }
  | { kind: "editing"; original: string; draft: string; error?: string }
  | { kind: "invalid"; original: string; draft: string; error: string }
  | { kind: "committing"; original: string; value: string };

export type EditEvent =
  | { type: "start"; value: string }
  | { type: "change"; draft: string }
  | { type: "commit" }
  | { type: "cancel" }
  | { type: "done" }
  | { type: "failed"; error: string };

export const MAX_NAME = 255;

export function validateName(raw: string): string | null {
  const v = raw.trim();
  if (v.length === 0) return "Name can't be empty.";
  if ([...v].length > MAX_NAME) return `Name can be at most ${MAX_NAME} characters.`;
  // eslint-disable-next-line no-control-regex
  if (/[\u0000-\u001f\u007f‪-‮⁦-⁩]/.test(v)) return "Name contains invalid characters.";
  return null;
}

export function editReducer(
  state: EditState,
  event: EditEvent,
  validate: (v: string) => string | null = validateName,
): EditState {
  switch (state.kind) {
    case "viewing":
      return event.type === "start" ? { kind: "editing", original: event.value, draft: event.value } : state;
    case "editing":
    case "invalid":
      switch (event.type) {
        case "change":
          return { kind: "editing", original: state.original, draft: event.draft };
        case "cancel":
          return { kind: "viewing" };
        case "commit": {
          const value = state.draft.trim();
          if (value === state.original) return { kind: "viewing" }; // nothing changed
          const error = validate(state.draft);
          return error
            ? { kind: "invalid", original: state.original, draft: state.draft, error }
            : { kind: "committing", original: state.original, value };
        }
        default:
          return state;
      }
    case "committing":
      if (event.type === "done") return { kind: "viewing" };
      if (event.type === "failed")
        return { kind: "editing", original: state.original, draft: state.value, error: event.error };
      return state;
  }
}
