import { useReducer } from "react";
import { validate, type Settings, type TokenAction } from "../model";

export type Preference = Pick<Settings, "theme" | "start_at_login">;
export type Draft = {
  saved: Settings;
  draft: Settings;
  token: TokenAction;
  undo?: Partial<Preference>;
};
type Action =
  | { type: "change"; patch: Partial<Settings> }
  | { type: "token"; token: TokenAction }
  | { type: "applied"; patch: Partial<Preference>; undoing: boolean }
  | { type: "saved"; settings: Settings }
  | { type: "dismiss" }
  | { type: "discard" };

export function settingsReducer(state: Draft, event: Action): Draft {
  switch (event.type) {
    case "change":
      return { ...state, draft: { ...state.draft, ...event.patch } };
    case "token":
      return { ...state, token: event.token };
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
      return { draft: event.settings, saved: event.settings, token: "keep" };
    case "dismiss":
      return { ...state, undo: undefined };
    case "discard":
      return { draft: state.saved, saved: state.saved, token: "keep" };
  }
}
export function useSettings(initial: Settings) {
  const [state, dispatch] = useReducer(settingsReducer, {
    draft: initial,
    saved: initial,
    token: "keep",
  });
  const dirty =
    JSON.stringify(state.draft) !== JSON.stringify(state.saved) ||
    state.token !== "keep";
  return { ...state, dispatch, dirty, problem: validate(state.draft) };
}
