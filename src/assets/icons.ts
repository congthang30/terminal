export type PaneIconId = "none" | "folder" | "file" | "terminal" | "cpu" | "bot" | "sparkles";
export type WatermarkId = "none" | "swirl" | "terminal";

const SVG_ATTRS =
  'viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"';

export const UI_ICONS = {
  chevronDown: `<svg ${SVG_ATTRS}><path d="m6 9 6 6 6-6"/></svg>`,
  plus: `<svg ${SVG_ATTRS}><line x1="12" y1="5" x2="12" y2="19"/><line x1="5" y1="12" x2="19" y2="12"/></svg>`,
  layoutGrid: `<svg ${SVG_ATTRS}><rect x="3" y="3" width="7" height="7" rx="1"/><rect x="14" y="3" width="7" height="7" rx="1"/><rect x="3" y="14" width="7" height="7" rx="1"/><rect x="14" y="14" width="7" height="7" rx="1"/></svg>`,
  menu: `<svg ${SVG_ATTRS}><line x1="4" y1="6" x2="20" y2="6"/><line x1="4" y1="12" x2="20" y2="12"/><line x1="4" y1="18" x2="20" y2="18"/></svg>`,
  close: `<svg ${SVG_ATTRS}><line x1="5" y1="5" x2="19" y2="19"/><line x1="19" y1="5" x2="5" y2="19"/></svg>`,
  folderSolid: `<svg viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><path d="M3 6a2 2 0 0 1 2-2h5l2 2h7a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V6z"/></svg>`,
  shellMonitor: `<svg ${SVG_ATTRS}><rect x="3" y="4" width="18" height="14" rx="2"/><path d="M8 20h8"/><path d="M12 18v2"/></svg>`,
  cpu: `<svg ${SVG_ATTRS}><rect x="6" y="6" width="12" height="12" rx="2"/><path d="M9 2v4M15 2v4M9 18v4M15 18v4M2 9h4M2 15h4M18 9h4M18 15h4"/></svg>`,
  ram: `<svg ${SVG_ATTRS}><rect x="3" y="7" width="18" height="10" rx="2"/><path d="M7 11v2M11 11v2M15 11v2M17 7v10"/></svg>`,
  clock: `<svg ${SVG_ATTRS}><circle cx="12" cy="12" r="9"/><path d="M12 7v5l3 2"/></svg>`,
} as const;

export const PANE_ICONS: Record<PaneIconId, string> = {
  none: "",
  folder: `<svg viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><path d="M3 6a2 2 0 0 1 2-2h5l2 2h7a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V6z"/></svg>`,
  file: `<svg ${SVG_ATTRS}><path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z"/><path d="M14 2v6h6"/></svg>`,
  terminal: `<svg ${SVG_ATTRS}><rect x="3" y="4" width="18" height="16" rx="2"/><path d="m7 10 3 2-3 2"/><path d="M13 14h4"/></svg>`,
  cpu: UI_ICONS.cpu,
  bot: `<svg ${SVG_ATTRS}><rect x="4" y="7" width="16" height="12" rx="3"/><path d="M12 3v4"/><circle cx="9" cy="13" r="1"/><circle cx="15" cy="13" r="1"/></svg>`,
  sparkles: `<svg ${SVG_ATTRS}><path d="M12 3l1.8 5.2L19 10l-5.2 1.8L12 17l-1.8-5.2L5 10l5.2-1.8z"/></svg>`,
};

export const WATERMARK_ICONS: Record<WatermarkId, string> = {
  none: "",
  swirl: `<svg viewBox="0 0 120 120" fill="none" stroke="currentColor" stroke-width="6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
    <path d="M60 18c14 0 25 11 25 25v24L52 48"/>
    <path d="M96 39c7 12 3 27-9 34L66 85V47"/>
    <path d="M96 81c-7 12-22 16-34 9L41 78l33-19"/>
    <path d="M60 102c-14 0-25-11-25-25V53l33 19"/>
    <path d="M24 81c-7-12-3-27 9-34l21-12v38"/>
    <path d="M24 39c7-12 22-16 34-9l21 12-33 19"/>
  </svg>`,
  terminal: `<svg viewBox="0 0 120 120" fill="none" stroke="currentColor" stroke-width="6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
    <rect x="14" y="20" width="92" height="80" rx="12"/>
    <path d="m34 48 18 14-18 14"/>
    <path d="M60 76h26"/>
  </svg>`,
};
