import { useReducer } from "react";
import { validate, type Settings } from "../model";

export type Preference = Pick<Settings, "theme" | "start_at_login">;
export type Draft = {
  saved: Settings;
  draft: Settings;
  keys: Record<string, string>;
  undo?: Partial<Preference>;
};
type Action =
  | { type: "change"; patch: Partial<Settings> }
  | { type: "keys"; keys: Draft["keys"] }
  | { type: "applied"; patch: Partial<Preference>; undoing: boolean }
  | { type: "saved"; settings: Settings }
  | { type: "discard" };

export function settingsReducer(state: Draft, event: Action): Draft {
  switch (event.type) {
    case "change":
      return { ...state, draft: { ...state.draft, ...event.patch } };
    case "keys":
      return { ...state, keys: event.keys };
    case "applied": {
      const previous = Object.fromEntries(
        Object.keys(event.patch).map((k) => [
          k,
          state.saved[k as keyof Preference],
        ]),
      );
      return {
        ...state,
        draft: { ...state.draft, ...event.patch },
        saved: { ...state.saved, ...event.patch },
        undo: event.undoing ? undefined : previous,
      };
    }
    case "saved":
      return { draft: event.settings, saved: event.settings, keys: {} };
    case "discard":
      return { draft: state.saved, saved: state.saved, keys: {} };
  }
}
export function useSettings(initial: Settings) {
  const [state, dispatch] = useReducer(settingsReducer, {
    draft: initial,
    saved: initial,
    keys: {},
  });
  const dirty =
    JSON.stringify(state.draft) !== JSON.stringify(state.saved) ||
    Object.values(state.keys).some(Boolean);
  return { ...state, dispatch, dirty, problem: validate(state.draft) };
}
