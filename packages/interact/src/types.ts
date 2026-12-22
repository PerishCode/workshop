export type Timeout = "adopt_default" | "escalate" | "hold" | "expire";

export type Priority = "normal" | "high" | "critical";

export type When = {
  path: string;
  eq?: unknown;
  ne?: unknown;
  in?: unknown[];
};

export type Choice = {
  const: string | number | boolean;
  title: string;
  description?: string;
};

export type Property = {
  type: "boolean" | "string" | "number" | "integer" | "object";
  title?: string;
  description?: string;
  default?: unknown;
  enum?: (string | number | boolean)[];
  "oneOf"?: Choice[];
  "maxLength"?: number;
  minimum?: number;
  maximum?: number;
  "multipleOf"?: number;
  "writeOnly"?: boolean;
  format?: "secret" | string;
  properties?: Record<string, Property>;
  required?: string[];
  "x-when"?: When;
};

export type Schema = {
  type: "object";
  properties: Record<string, Property>;
  required?: string[];
  default?: Record<string, unknown>;
  title?: string;
  description?: string;
};

export type Diagnostic = {
  path: string;
  message: string;
};

export type Fieldstate = {
  key: string;
  path: string;
  property: Property;
  required: boolean;
  visible: boolean;
  secret: boolean;
  value: unknown;
  error?: string;
  children?: Fieldstate[];
};

export type Snapshot = {
  fields: Fieldstate[];
  values: Record<string, unknown>;
  errors: Diagnostic[];
  valid: boolean;
  hasdefault: boolean;
};

export type Graph = {
  state(): Snapshot;
  set(path: string, value: unknown): void;
  reset(): void;
  redacted(): Record<string, unknown>;
  payload(): Record<string, unknown>;
  subscribe(fn: () => void): () => void;
};
