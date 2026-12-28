"use client";

import { formatTime } from "@/lib/format-time";
import { songKey, type Song, type Track } from "@/lib/use-songs";

interface PlaylistProps {
  tracks: Track[];
  currentId: number | null;
  playing: boolean;
  songs: Record<string, Song | undefined>;
  mode: string;
  onSelect: (track: Track) => void;
  onRemove: (track: Track) => void;
  onClear: () => void;
}

export default function Playlist({
  tracks,
  currentId,
  playing,
  songs,
  mode,
  onSelect,
  onRemove,
  onClear,
}: PlaylistProps) {
  return (
    <div className="playlist">
      <div className="playlist-header d-flex align-items-center justify-content-between">
        <span>PLAYLIST ({tracks.length})</span>
        <button type="button" className="playlist-clear" onClick={onClear}>
          CLEAR
        </button>
      </div>
      <ol className="playlist-tracks">
        {tracks.map((track, i) => {
          const song = songs[songKey(track, mode)];
          const current = track.id === currentId;
          let marker = String(i + 1);
          if (song?.error) marker = "✖";
          else if (current) marker = playing ? "▶" : "▪";
          return (
            <li
              key={track.id}
              className={`playlist-track d-flex align-items-center${current ? " playlist-track--current" : ""}${song?.error ? " playlist-track--error" : ""}`}
            >
              <button
                type="button"
                className="playlist-select d-flex align-items-center"
                onClick={() => onSelect(track)}
                aria-current={current ? "true" : undefined}
                title={song?.error?.message ?? track.file.name}
              >
                <span className="playlist-marker">{marker}</span>
                <span className="playlist-name">{track.file.name}</span>
                <span className="playlist-time">
                  {song?.info ? formatTime(song.info.totalDurationSec) : ""}
                </span>
              </button>
              <button
                type="button"
                className="playlist-remove"
                onClick={() => onRemove(track)}
                aria-label={`Remove ${track.file.name}`}
              >
                <svg
                  aria-hidden="true"
                  viewBox="0 0 16 16"
                  width="16"
                  height="16"
                  fill="none"
                  stroke="currentColor"
                  strokeWidth="1.5"
                  strokeLinecap="round"
                  strokeLinejoin="round"
                >
                  <path d="M2.5 4h11M6 4V2.5h4V4m2.5 0-.6 9.5H4.1L3.5 4m3 2.5v4.5m3-4.5v4.5" />
                </svg>
              </button>
            </li>
          );
        })}
      </ol>
    </div>
  );
}
