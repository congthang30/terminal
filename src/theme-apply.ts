export interface ThemeAnsiPalette {
  readonly black: string;
  readonly red: string;
  readonly green: string;
  readonly yellow: string;
  readonly blue: string;
  readonly magenta: string;
  readonly cyan: string;
  readonly white: string;
  readonly brightBlack: string;
  readonly brightRed: string;
  readonly brightGreen: string;
  readonly brightYellow: string;
  readonly brightBlue: string;
  readonly brightMagenta: string;
  readonly brightCyan: string;
  readonly brightWhite: string;
}

export interface ThemeDefinition {
  readonly id: string;
  readonly name: string;
  readonly bgWindow: string;
  readonly bgHeader: string;
  readonly bgOverlay: string;
  readonly accent: string;
  readonly accentBright: string;
  readonly borderAccent: string;
  readonly borderFocused: string;
  readonly borderUnfocused: string;
  readonly borderSubtle: string;
  readonly textPrimary: string;
  readonly textMuted: string;
  readonly textDim: string;
  readonly ansi: ThemeAnsiPalette;
}

export function buildAnsiPalette(normal: string, bright: string): ThemeAnsiPalette {
  const n = normal.split(" ");
  const b = bright.split(" ");
  return {
    black: n[0] ?? "#000000",
    red: n[1] ?? "#ff0000",
    green: n[2] ?? "#00ff00",
    yellow: n[3] ?? "#ffff00",
    blue: n[4] ?? "#0000ff",
    magenta: n[5] ?? "#ff00ff",
    cyan: n[6] ?? "#00ffff",
    white: n[7] ?? "#ffffff",
    brightBlack: b[0] ?? "#666666",
    brightRed: b[1] ?? "#ff5555",
    brightGreen: b[2] ?? "#55ff55",
    brightYellow: b[3] ?? "#ffff55",
    brightBlue: b[4] ?? "#5555ff",
    brightMagenta: b[5] ?? "#ff55ff",
    brightCyan: b[6] ?? "#55ffff",
    brightWhite: b[7] ?? "#ffffff",
  };
}

export function applyThemeDefinition(
  theme: ThemeDefinition,
  target: CSSStyleDeclaration = document.documentElement.style,
): ThemeDefinition {
  const vars: readonly [string, string][] = [
    ["--bg-window", theme.bgWindow],
    ["--bg-pane-header", theme.bgHeader],
    ["--bg-overlay", theme.bgOverlay],
    ["--bg-hover", hexToRgba(theme.accent, 0.1)],
    ["--bg-active-surface", hexToRgba(theme.accent, 0.18)],
    ["--accent-cyan", theme.accent],
    ["--accent-cyan-bright", theme.accentBright],
    ["--border-cyan", theme.borderAccent],
    ["--border-focused", theme.borderFocused],
    ["--border-unfocused", theme.borderUnfocused],
    ["--border-subtle", theme.borderSubtle],
    ["--border-window-outer", hexToRgba(theme.borderFocused, 0.42)],
    ["--glow-focused", `0 0 10px ${hexToRgba(theme.accent, 0.22)}`],
    ["--glow-window", `inset 0 0 0 1px ${hexToRgba(theme.borderFocused, 0.24)}`],
    ["--glow-status-ready", `0 0 8px ${hexToRgba(theme.accent, 0.55)}`],
    ["--status-ready", theme.accent],
    ["--text-primary", theme.textPrimary],
    ["--text-muted", theme.textMuted],
    ["--text-dim", theme.textDim],
    ["--ansi-black", theme.ansi.black],
    ["--ansi-red", theme.ansi.red],
    ["--ansi-green", theme.ansi.green],
    ["--ansi-yellow", theme.ansi.yellow],
    ["--ansi-blue", theme.ansi.blue],
    ["--ansi-magenta", theme.ansi.magenta],
    ["--ansi-cyan", theme.ansi.cyan],
    ["--ansi-white", theme.ansi.white],
    ["--ansi-bright-black", theme.ansi.brightBlack],
    ["--ansi-bright-red", theme.ansi.brightRed],
    ["--ansi-bright-green", theme.ansi.brightGreen],
    ["--ansi-bright-yellow", theme.ansi.brightYellow],
    ["--ansi-bright-blue", theme.ansi.brightBlue],
    ["--ansi-bright-magenta", theme.ansi.brightMagenta],
    ["--ansi-bright-cyan", theme.ansi.brightCyan],
    ["--ansi-bright-white", theme.ansi.brightWhite],
  ];
  for (const [name, value] of vars) {
    target.setProperty(name, value);
  }
  return theme;
}

export function hexToRgba(hex: string, alpha: number): string {
  const clean = hex.replace("#", "");
  if (clean.length !== 6) {
    return `rgba(136, 192, 208, ${alpha})`;
  }
  const red = Number.parseInt(clean.slice(0, 2), 16);
  const green = Number.parseInt(clean.slice(2, 4), 16);
  const blue = Number.parseInt(clean.slice(4, 6), 16);
  return `rgba(${red}, ${green}, ${blue}, ${alpha})`;
}
