import type { ChiptuneSongInfo } from './chiptunomatic-types';

/** Where the engine is served from. */
export interface EngineHrefs {
  script: string;
  wasm: string;
}

/** Main thread → worker. */
export type MainWorkerMessage =
  | MainGenerateMessage
  | MainCancelMessage
  | MainGetModesMessage;

export interface MainGenerateMessage {
  type: 'generate';
  id: number;
  engine: EngineHrefs;
  /** Read little by little by the worker. */
  file: File;
  /** Plugin mode name, e.g. `"chiptune"`, `"lofi"`, `"rock"`, … */
  mode: string;
}

/** Stop a generation. The worker does not reply. */
export interface MainCancelMessage {
  type: 'cancel';
  id: number;
}

export interface MainGetModesMessage {
  type: 'get_modes';
  id: number;
  engine: EngineHrefs;
}

/**
 * What failed: the `engine` could not be loaded or crashed, which may work the next time, or it
 * refused this file (`metadata`), or the audio could not be generated (`wav`).
 */
export type ErrorPhase = 'engine' | 'metadata' | 'wav';

/** Worker → main: `start`, then the audio as `pcm` chunks, then `end`; or `error` at any time. */
export type WorkerReply =
  | {
      type: 'start';
      id: number;
      info: ChiptuneSongInfo;
      sampleRateHz: number;
    }
  /** Interleaved stereo 16-bit little-endian samples. */
  | { type: 'pcm'; id: number; pcm: ArrayBuffer }
  | { type: 'end'; id: number }
  | { type: 'error'; id: number; phase: ErrorPhase; message: string }
  | { type: 'modes'; id: number; names: string[] };
