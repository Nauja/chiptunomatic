/** Preferences kept in the browser. Storage may be full or forbidden: then nothing is kept. */
export function loadSetting(name: string): string | null {
  try {
    return window.localStorage.getItem(`chiptunomatic.${name}`);
  } catch {
    return null;
  }
}

export function saveSetting(name: string, value: string) {
  try {
    window.localStorage.setItem(`chiptunomatic.${name}`, value);
  } catch {
    //
  }
}
