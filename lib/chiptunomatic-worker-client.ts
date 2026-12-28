"use client";

import type { ChiptuneSongInfo } from "./chiptunomatic-types";
import type {
  EngineHrefs,
  ErrorPhase,
  MainWorkerMessage,
  WorkerReply,
} from "./chiptunomatic-worker-messages";

export class ChiptunomaticGenerationError extends Error {
  readonly phase: ErrorPhase;

  constructor(message: string, phase: ErrorPhase) {
    super(message);
    this.name = "ChiptunomaticGenerationError";
    this.phase = phase;
  }
}

interface Pending {
  /** Handle a reply, and return whether it is the last one. */
  onReply: (reply: WorkerReply) => boolean;
  fail: (error: Error) => void;
}

let worker: Worker | null = null;
let serial = 1;
const pendingById = new Map<number, Pending>();

/** The version changes with the engine, so that a page never runs with a cached older one. */
function engineHrefs(): EngineHrefs {
  const basePath = process.env.NEXT_PUBLIC_BASE_PATH ?? "";
  const version = process.env.NEXT_PUBLIC_ENGINE_VERSION ?? "";
  const href = (name: string) =>
    new URL(
      `${basePath}/chiptunomatic-wasm/${name}?v=${version}`,
      window.location.origin,
    ).href;
  return {
    script: href("chiptunomatic_wasm.js"),
    wasm: href("chiptunomatic_wasm_bg.wasm"),
  };
}

/** Forget a worker that is in a bad state. The next request starts a new one. */
function discardWorker(w: Worker, reason: string) {
  if (worker !== w) return;
  worker = null;
  w.terminate();
  const pending = Array.from(pendingById.values());
  pendingById.clear();
  pending.forEach((p) =>
    p.fail(new ChiptunomaticGenerationError(reason, "engine")),
  );
}

function acquireWorker(): Worker {
  if (worker) return worker;
  const w = new Worker(new URL("./chiptunomatic.worker.ts", import.meta.url), {
    type: "module",
    name: "chiptunomatic",
  });
  w.addEventListener("message", (ev: MessageEvent<WorkerReply>) => {
    const reply = ev.data;
    const pending = pendingById.get(reply.id);
    if (reply.type === "error") {
      pendingById.delete(reply.id);
      pending?.fail(
        new ChiptunomaticGenerationError(
          reply.message || "generation failed",
          reply.phase,
        ),
      );
      // The engine is not loaded, or stopped in the middle of something
      if (reply.phase !== "metadata") discardWorker(w, reply.message);
      return;
    }
    if (pending?.onReply(reply)) pendingById.delete(reply.id);
  });
  w.addEventListener("error", (ev) => {
    discardWorker(w, ev.message || "the music engine has stopped");
  });
  worker = w;
  return w;
}

function request(message: MainWorkerMessage, pending: Pending) {
  const w = acquireWorker();
  pendingById.set(message.id, pending);
  w.postMessage(message);
}

/** Names of the modes, in the order of the engine. */
export function getMusicModes(): Promise<string[]> {
  return new Promise((resolve, reject) => {
    request(
      { type: "get_modes", id: serial++, engine: engineHrefs() },
      {
        onReply: (reply) => {
          if (reply.type === "modes") resolve(reply.names);
          return true;
        },
        fail: reject,
      },
    );
  });
}

/**
 * Generate a song. The audio is given piece by piece, much faster than it plays, as interleaved
 * stereo 16-bit samples. Resolves once it is complete.
 */
export function generateSong(
  file: File,
  mode: string,
  options: {
    signal: AbortSignal;
    onStart: (info: ChiptuneSongInfo, sampleRateHz: number) => void;
    onPcm: (pcm: Int16Array) => void;
  },
): Promise<void> {
  const { signal, onStart, onPcm } = options;
  return new Promise((resolve, reject) => {
    if (signal.aborted) {
      reject(new DOMException("Aborted", "AbortError"));
      return;
    }
    const id = serial++;
    const onAbort = () => {
      pendingById.delete(id);
      worker?.postMessage({ type: "cancel", id } satisfies MainWorkerMessage);
      reject(new DOMException("Aborted", "AbortError"));
    };
    signal.addEventListener("abort", onAbort, { once: true });

    request(
      { type: "generate", id, engine: engineHrefs(), file, mode },
      {
        onReply: (reply) => {
          if (reply.type === "start") onStart(reply.info, reply.sampleRateHz);
          else if (reply.type === "pcm") onPcm(new Int16Array(reply.pcm));
          else if (reply.type === "end") {
            signal.removeEventListener("abort", onAbort);
            resolve();
            return true;
          }
          return false;
        },
        fail: (error) => {
          signal.removeEventListener("abort", onAbort);
          reject(error);
        },
      },
    );
  });
}
