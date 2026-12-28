'use client';

export type { ChiptuneSongInfo } from './chiptunomatic-types';
export type { ErrorPhase } from './chiptunomatic-worker-messages';

export {
  ChiptunomaticGenerationError,
  generateSong,
  getMusicModes,
} from './chiptunomatic-worker-client';
