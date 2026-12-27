/** wasm-bindgen çıktısının (`npm run web:core`) tarifi; paket üretilmeden de tür denetimi yapılabilsin. */
declare module "*/pkg/snp.js" {
  export function initSync(options: { module: WebAssembly.Module }): unknown;
  export function open(ask: (mode: string, input: Uint8Array) => Uint8Array, start: (id: number, mode: string, request: string) => void, stop: (id: number) => void): void;
  export function call(name: string, args: string): string;
  export function line(id: number, text?: string): void;
  export function tick(save: boolean): boolean;
  export function changes(): number;
  export function image(): Uint8Array;
  export function put(path: string, bytes: Uint8Array): void;
  export function has(path: string): boolean;
  export function take(path: string): Uint8Array | undefined;
  export function solve(request: string, send: (line: string) => void): void;
}
declare module "*/pkg/aside.js" {
  export function __wbg_reset_state(): void;
  export function initSync(options: { module: WebAssembly.Module }): unknown;
  export function answer(mode: string, input: Uint8Array): Uint8Array;
}
