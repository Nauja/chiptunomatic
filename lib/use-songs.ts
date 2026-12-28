"use client";

import { useEffect, useRef, useState } from "react";
import {
  ChiptunomaticGenerationError,
  runChiptunomaticGeneration,
  type ChiptuneSongInfo,
} from "./chiptune-wasm";

export interface Track {
  id: number;
  file: File;
}

export interface Song {
  info?: ChiptuneSongInfo;
  /** Object URL of the WAV, only while the song is wanted. */
  url?: string;
  error?: { phase: "metadata" | "wav"; message: string };
}

export function songKey(track: Track, mode: string): string {
  return `${track.id}:${mode}`;
}

function toSongError(err: unknown): Song["error"] {
  return {
    phase:
      err instanceof ChiptunomaticGenerationError ? err.phase : "metadata",
    message:
      err instanceof Error ? err.message : "generation failed unknown error",
  };
}

/**
 * Generates the wanted tracks one after the other, the first one having priority. A WAV takes
 * about 20 MB, so those that are no longer wanted are released. What is known about the other
 * songs is kept. `pickWanted` receives it, as which tracks are wanted depends on the broken ones.
 */
export function useSongs(
  pickWanted: (songs: Record<string, Song | undefined>) => Track[],
  mode: string,
): Record<string, Song | undefined> {
  const [songs, setSongs] = useState<Record<string, Song | undefined>>({});
  const runningRef = useRef(new Map<string, AbortController>());
  const urlsRef = useRef(new Map<string, string>());

  const wanted = pickWanted(songs);
  const wantedKeys = wanted.map((track) => songKey(track, mode));
  // The first one that is neither generated nor known to be broken
  const todo = wanted.find((track) => {
    const song = songs[songKey(track, mode)];
    return !song?.url && !song?.error;
  });
  const todoKey = todo ? songKey(todo, mode) : null;

  useEffect(() => {
    const running = runningRef.current;
    const urls = urlsRef.current;
    const update = (key: string, change: Partial<Song>) =>
      setSongs((prev) => ({ ...prev, [key]: { ...prev[key], ...change } }));

    running.forEach((ac, key) => {
      if (key === todoKey) return;
      running.delete(key);
      ac.abort();
    });
    urls.forEach((url, key) => {
      if (wantedKeys.includes(key)) return;
      urls.delete(key);
      URL.revokeObjectURL(url);
      update(key, { url: undefined });
    });

    if (!todo || !todoKey || running.has(todoKey)) return;
    const ac = new AbortController();
    running.set(todoKey, ac);

    void (async () => {
      try {
        const wav = await runChiptunomaticGeneration(
          todo.file,
          (info) => {
            if (!ac.signal.aborted) update(todoKey, { info });
          },
          { signal: ac.signal, mode },
        );
        if (ac.signal.aborted) return;
        const blob = new Blob([new Uint8Array(wav)], { type: "audio/wav" });
        const url = URL.createObjectURL(blob);
        urls.set(todoKey, url);
        running.delete(todoKey);
        update(todoKey, { url });
      } catch (err: unknown) {
        if (ac.signal.aborted) return;
        running.delete(todoKey);
        update(todoKey, { error: toSongError(err) });
      }
    })();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [todoKey, wantedKeys.join()]);

  useEffect(() => {
    const running = runningRef.current;
    const urls = urlsRef.current;
    return () => {
      running.forEach((ac) => ac.abort());
      running.clear();
      urls.forEach((url) => URL.revokeObjectURL(url));
      urls.clear();
    };
  }, []);

  return songs;
}
