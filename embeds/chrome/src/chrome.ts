export type Chrometab = {
  id?: number;
  url?: string;
  title?: string;
  active?: boolean;
  status?: string;
  "windowId"?: number;
};

export type Chromemessage = (
  message: unknown,
  sender: unknown,
  reply: (response?: unknown) => void,
) => boolean | undefined;

export type Chromeapi = {
  runtime: {
    id: string;
    "getManifest": () => { version: string };
    "getURL"?: (path: string) => string;
    "sendMessage": (message: unknown) => Promise<unknown>;
    "onMessage": { "addListener": (listener: Chromemessage) => void };
    "onInstalled"?: { "addListener": (listener: () => void) => void };
    "onStartup"?: { "addListener": (listener: () => void) => void };
  };
  storage: {
    local: {
      get: (keys: string[]) => Promise<Record<string, unknown>>;
      set: (items: Record<string, unknown>) => Promise<void>;
    };
    "onChanged": {
      "addListener": (listener: (changes: Record<string, unknown>, area: string) => void) => void;
    };
  };
  tabs: {
    query: (query: Record<string, unknown>) => Promise<Chrometab[]>;
    get: (id: number) => Promise<Chrometab>;
    update: (id: number, props: Record<string, unknown>) => Promise<Chrometab>;
    create: (props: Record<string, unknown>) => Promise<Chrometab>;
    reload: (id: number) => Promise<void>;
    "captureVisibleTab": (windowid: number, options: { format: "png" }) => Promise<string>;
    "onUpdated": {
      "addListener": (listener: (id: number, info: { status?: string }, tab: Chrometab) => void) => void;
      "removeListener"?: (listener: (id: number, info: { status?: string }, tab: Chrometab) => void) => void;
    };
    "onRemoved": { "addListener": (listener: (id: number) => void) => void };
    "onActivated": { "addListener": (listener: () => void) => void };
  };
  scripting: {
    "executeScript": <T>(injection: {
      target: { "tabId": number };
      world?: "MAIN" | "ISOLATED";
      "injectImmediately"?: boolean;
      func: (...args: never[]) => T;
      args?: unknown[];
    }) => Promise<Array<{ result?: T }>>;
  };
  alarms?: {
    create: (name: string, info: { "periodInMinutes": number }) => void;
    "onAlarm": { "addListener": (listener: (alarm: { name: string }) => void) => void };
  };
};

declare global {
  const chrome: Chromeapi;
}
