export type Query = "tabs" | "page" | "text" | "elements" | "records" | "rect" | "guard" | "url" | "title" | "focus";
export type BrowserRequest = { version: number, id: string, op: Query, tab: number | null, expected_url: string | null, selector: string | null, fields?: { [key in string]: string }, point: [number, number] | null, };
export type Hello = { version: number, profile: string, secret: string, family: string, invitation?: string, };
export type Tab = { id: number, window: number, index: number, active: boolean, focused: boolean, url: string, title: string, bounds: [number, number, number, number], zoom: number, };
