/// <reference lib="webworker" />

import { songInfoFromMetadataView } from './chiptunomatic-metadata';
import type {
  ChiptunomaticWasmModule,
  IncrementalSynthesizerHandle,
  SongMetadataJs,
} from './chiptunomatic-types';
import type {
  EngineHrefs,
  ErrorPhase,
  MainGenerateMessage,
  MainWorkerMessage,
  WorkerReply,
} from './chiptunomatic-worker-messages';

/**
 * The file is fed in this many pieces, much shorter than a bar of music, so that the first
 * notes come out at once whatever the size of the file.
 */
const PIECES = 400;
const MAX_PIECE_BYTES = 64 * 1024;
/** Longest time spent without looking at the incoming messages. */
const MAX_BUSY_MS = 30;

let enginePromise: Promise<ChiptunomaticWasmModule> | null = null;

function loadEngine(hrefs: EngineHrefs): Promise<ChiptunomaticWasmModule> {
  enginePromise ??= (async () => {
    const mod = (await import(
      /* webpackIgnore: true */
      hrefs.script
    )) as ChiptunomaticWasmModule;
    await mod.default({ module_or_path: hrefs.wasm });
    return mod;
  })();
  return enginePromise;
}

function post(reply: WorkerReply, transfer: Transferable[] = []) {
  (self as DedicatedWorkerGlobalScope).postMessage(reply, transfer);
}

function messageOf(e: unknown): string {
  return e instanceof Error ? e.message : String(e);
}

const cancelled = new Set<number>();

/** Let the worker receive messages. Timers would do too, but browsers slow them down. */
const breather = new MessageChannel();
const waiting: (() => void)[] = [];
breather.port1.onmessage = () => waiting.shift()?.();
function breathe(): Promise<void> {
  return new Promise((resolve) => {
    waiting.push(resolve);
    breather.port2.postMessage(null);
  });
}

async function generate({ id, engine, file, mode }: MainGenerateMessage) {
  let metadata: SongMetadataJs | undefined;
  let synth: IncrementalSynthesizerHandle | undefined;
  let phase: ErrorPhase = 'engine';

  try {
    const glue = await loadEngine(engine);
    if (cancelled.has(id)) return;

    phase = 'metadata';
    if (file.size === 0) throw new Error('the file is empty');
    metadata = glue.createSongMetadataFromStringWithMode(
      file.name,
      BigInt(file.size),
      mode,
    );
    const reader = file.stream().getReader();
    let read = await reader.read();

    phase = 'wav';
    post({
      type: 'start',
      id,
      info: songInfoFromMetadataView(metadata),
      sampleRateHz: glue.chiptuneSampleRate(),
    });
    synth = glue.IncrementalSynthesizer.withMetadata(metadata);

    const pieceBytes = Math.min(MAX_PIECE_BYTES, Math.ceil(file.size / PIECES));
    let consumed = 0;
    let busySince = performance.now();
    while (!read.done) {
      const bytes = read.value;
      for (let offset = 0; offset < bytes.length; offset += pieceBytes) {
        // The glue returns a copy, which can be given away
        const pcm = synth.consumeBytes(bytes.subarray(offset, offset + pieceBytes));
        if (pcm.length > 0) {
          const buffer = pcm.buffer as ArrayBuffer;
          post({ type: 'pcm', id, pcm: buffer }, [buffer]);
        }
        if (performance.now() - busySince > MAX_BUSY_MS) {
          await breathe();
          busySince = performance.now();
        }
        if (cancelled.has(id)) {
          void reader.cancel();
          return;
        }
      }
      consumed += bytes.length;
      read = await reader.read();
    }
    if (consumed !== file.size) throw new Error('the file has changed');
    post({ type: 'end', id });
  } catch (e: unknown) {
    if (!cancelled.has(id)) {
      post({ type: 'error', id, phase, message: messageOf(e) });
    }
  } finally {
    cancelled.delete(id);
    try {
      synth?.free();
      metadata?.free();
    } catch {
      // The engine has crashed, and the page is about to replace this worker
    }
  }
}

self.onmessage = async (evt: MessageEvent<MainWorkerMessage>) => {
  const msg = evt.data;
  switch (msg.type) {
    case 'get_modes':
      try {
        const glue = await loadEngine(msg.engine);
        const names = glue.musicModeNames().split(',');
        post({ type: 'modes', id: msg.id, names });
      } catch (e: unknown) {
        post({ type: 'error', id: msg.id, phase: 'engine', message: messageOf(e) });
      }
      return;
    case 'cancel':
      cancelled.add(msg.id);
      return;
    case 'generate':
      await generate(msg);
  }
};

export {};
