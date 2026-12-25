import type { Accent, Appearance, Layout } from "./types";

export type ThemeDef = {
  id: Appearance;
  title: string;
  subtitle: string;
  scheme: "light" | "dark";
  swatch: string;
  defaultAccent: Accent;
};

export type AccentDef = {
  id: Accent;
  name: string;
  swatch: string;
};

export type LayoutDef = {
  id: Layout;
  title: string;
  subtitle: string;
};

export const LAYOUTS: LayoutDef[] = [
  { id: "moodboard", title: "Top navigation", subtitle: "Mosaic workspace · default" },
  { id: "sidebar", title: "Sidebar", subtitle: "Classic darkroom layout" },
];

export const THEMES: ThemeDef[] = [
  {
    id: "darkroom",
    title: "Darkroom",
    subtitle: "Cool charcoal, gold accent",
    scheme: "dark",
    swatch: "linear-gradient(135deg, #0e1013, #2b313b)",
    defaultAccent: "amber",
  },
  {
    id: "moodboard",
    title: "Moodboard",
    subtitle: "Warm, editorial canvas",
    scheme: "light",
    swatch: "linear-gradient(135deg, #f4efe6, #d9c9b2)",
    defaultAccent: "terracotta",
  },
  {
    id: "moodboard-dark",
    title: "Moodboard Dark",
    subtitle: "Warm, low-light editorial",
    scheme: "dark",
    swatch: "linear-gradient(135deg, #3a2b22, #1a1613)",
    defaultAccent: "terracotta",
  },
  {
    id: "midnight",
    title: "Midnight",
    subtitle: "Cool ink-blue night",
    scheme: "dark",
    swatch: "linear-gradient(135deg, #1c2740, #0d1220)",
    defaultAccent: "ocean",
  },
  {
    id: "sage",
    title: "Sage",
    subtitle: "Soft botanical light",
    scheme: "light",
    swatch: "linear-gradient(135deg, #eef1e8, #c9d6bd)",
    defaultAccent: "forest",
  },
  {
    id: "blush",
    title: "Blush",
    subtitle: "Soft rose editorial",
    scheme: "light",
    swatch: "linear-gradient(135deg, #f7eee9, #e6c8bc)",
    defaultAccent: "rose",
  },
];

export const ACCENTS: AccentDef[] = [
  { id: "terracotta", name: "Terracotta", swatch: "#b4552d" },
  { id: "amber", name: "Amber", swatch: "#e6b450" },
  { id: "forest", name: "Forest", swatch: "#4f7a4f" },
  { id: "ocean", name: "Ocean", swatch: "#2f6f92" },
  { id: "plum", name: "Plum", swatch: "#7a4b7c" },
  { id: "rose", name: "Rose", swatch: "#a84a5b" },
];

const THEME_BY_ID = new Map<string, ThemeDef>(THEMES.map((theme) => [theme.id, theme]));

export function themeFor(id: Appearance): ThemeDef {
  return THEME_BY_ID.get(id) ?? THEMES[0];
}

export function isAppearance(value: unknown): value is Appearance {
  return typeof value === "string" && THEME_BY_ID.has(value);
}

export function isAccent(value: unknown): value is Accent {
  return typeof value === "string" && ACCENTS.some((accent) => accent.id === value);
}

export function isLayout(value: unknown): value is Layout {
  return value === "moodboard" || value === "sidebar";
}

export function accentFor(id: Accent): AccentDef {
  return ACCENTS.find((accent) => accent.id === id) ?? ACCENTS[0];
}
