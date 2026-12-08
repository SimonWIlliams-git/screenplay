import React, { useEffect, useId, useLayoutEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { Check, ChevronDown } from "lucide-react";
import type { UiLanguage } from "../types";

export interface ColorOption {
  hex: string;
  labels: Record<UiLanguage, string>;
}

const NO_COLOR_LABEL: Record<UiLanguage, string> = {
  en: "No color",
  it: "Nessun colore",
  es: "Sin color",
  fr: "Aucune couleur",
  de: "Keine Farbe",
  pt: "Sem cor",
};

const CHOOSE_COLOR_LABEL: Record<UiLanguage, string> = {
  en: "Color",
  it: "Colore",
  es: "Color",
  fr: "Couleur",
  de: "Farbe",
  pt: "Cor",
};

/**
 * High-visibility highlighter palette for Cast/Dialogue highlighting, Script Notes, and Beat Cards.
 * Saturated enough to pop clearly on white/warm/night paper & PDFs while keeping dark ink crisp.
 */
export const HIGHLIGHT_COLOR_OPTIONS: ColorOption[] = [
  {
    hex: "#FFE14D",
    labels: { en: "Yellow", it: "Giallo", es: "Amarillo", fr: "Jaune", de: "Gelb", pt: "Amarelo" },
  },
  {
    hex: "#4DD9FF",
    labels: { en: "Cyan", it: "Ciano", es: "Cian", fr: "Cyan", de: "Cyan", pt: "Ciano" },
  },
  {
    hex: "#6EE77B",
    labels: { en: "Green", it: "Verde", es: "Verde", fr: "Vert", de: "Grün", pt: "Verde" },
  },
  {
    hex: "#FF7EB6",
    labels: { en: "Pink", it: "Rosa", es: "Rosa", fr: "Rose", de: "Pink", pt: "Rosa" },
  },
  {
    hex: "#FFA64D",
    labels: { en: "Orange", it: "Arancione", es: "Naranja", fr: "Orange", de: "Orange", pt: "Laranja" },
  },
  {
    hex: "#B892FF",
    labels: { en: "Purple", it: "Viola", es: "Morado", fr: "Violet", de: "Violett", pt: "Roxo" },
  },
  {
    hex: "#FF7875",
    labels: { en: "Red", it: "Rosso", es: "Rojo", fr: "Rouge", de: "Rot", pt: "Vermelho" },
  },
  {
    hex: "#3CE3C5",
    labels: { en: "Teal", it: "Turchese", es: "Turquesa", fr: "Turquoise", de: "Türkis", pt: "Turquesa" },
  },
  {
    hex: "#70B5FF",
    labels: { en: "Blue", it: "Blu", es: "Azul", fr: "Bleu", de: "Blau", pt: "Azul" },
  },
  {
    hex: "#C6F135",
    labels: { en: "Lime", it: "Lime", es: "Lima", fr: "Citron vert", de: "Limette", pt: "Lima" },
  },
  {
    hex: "#F48FB1",
    labels: { en: "Magenta", it: "Magenta", es: "Magenta", fr: "Magenta", de: "Magenta", pt: "Magenta" },
  },
  {
    hex: "#D1D5DB",
    labels: { en: "Silver", it: "Argento", es: "Plata", fr: "Argent", de: "Silber", pt: "Prata" },
  },
];

/**
 * Bold, distinct primary colors for Scene strips, Outline Acts/Sequences, and Revision ink.
 */
export const VIVID_COLOR_OPTIONS: ColorOption[] = [
  {
    hex: "#EF4444",
    labels: { en: "Red", it: "Rosso", es: "Rojo", fr: "Rouge", de: "Rot", pt: "Vermelho" },
  },
  {
    hex: "#F97316",
    labels: { en: "Orange", it: "Arancione", es: "Naranja", fr: "Orange", de: "Orange", pt: "Laranja" },
  },
  {
    hex: "#EAB308",
    labels: { en: "Yellow", it: "Giallo", es: "Amarillo", fr: "Jaune", de: "Gelb", pt: "Amarelo" },
  },
  {
    hex: "#84CC16",
    labels: { en: "Lime", it: "Lime", es: "Lima", fr: "Citron vert", de: "Limette", pt: "Lima" },
  },
  {
    hex: "#10B981",
    labels: { en: "Green", it: "Verde", es: "Verde", fr: "Vert", de: "Grün", pt: "Verde" },
  },
  {
    hex: "#14B8A6",
    labels: { en: "Teal", it: "Turchese", es: "Turquesa", fr: "Turquoise", de: "Türkis", pt: "Turquesa" },
  },
  {
    hex: "#06B6D4",
    labels: { en: "Cyan", it: "Ciano", es: "Cian", fr: "Cyan", de: "Cyan", pt: "Ciano" },
  },
  {
    hex: "#3B82F6",
    labels: { en: "Blue", it: "Blu", es: "Azul", fr: "Bleu", de: "Blau", pt: "Azul" },
  },
  {
    hex: "#6366F1",
    labels: { en: "Indigo", it: "Indaco", es: "Índigo", fr: "Indigo", de: "Indigo", pt: "Índigo" },
  },
  {
    hex: "#A855F7",
    labels: { en: "Purple", it: "Viola", es: "Morado", fr: "Violet", de: "Violett", pt: "Roxo" },
  },
  {
    hex: "#EC4899",
    labels: { en: "Magenta", it: "Magenta", es: "Magenta", fr: "Magenta", de: "Magenta", pt: "Magenta" },
  },
  {
    hex: "#71717A",
    labels: { en: "Graphite", it: "Grafite", es: "Grafito", fr: "Graphite", de: "Graphit", pt: "Grafite" },
  },
];

/**
 * Industry-standard WGA colored revision page tints.
 */
export const WGA_PAGE_COLOR_OPTIONS: ColorOption[] = [
  {
    hex: "#FFFFFF",
    labels: { en: "White", it: "Bianco", es: "Blanco", fr: "Blanc", de: "Weiß", pt: "Branco" },
  },
  {
    hex: "#DCEEFF",
    labels: { en: "Blue", it: "Blu", es: "Azul", fr: "Bleu", de: "Blau", pt: "Azul" },
  },
  {
    hex: "#FFE0EC",
    labels: { en: "Pink", it: "Rosa", es: "Rosa", fr: "Rose", de: "Rosa", pt: "Rosa" },
  },
  {
    hex: "#FFF8CC",
    labels: { en: "Yellow", it: "Giallo", es: "Amarillo", fr: "Jaune", de: "Gelb", pt: "Amarelo" },
  },
  {
    hex: "#DCFCE7",
    labels: { en: "Green", it: "Verde", es: "Verde", fr: "Vert", de: "Grün", pt: "Verde" },
  },
  {
    hex: "#FDE68A",
    labels: { en: "Goldenrod", it: "Ocra", es: "Dorado", fr: "Ocre", de: "Goldgelb", pt: "Dourado" },
  },
  {
    hex: "#EDE9FE",
    labels: { en: "Lavender", it: "Lavanda", es: "Lavanda", fr: "Lavande", de: "Lavendel", pt: "Lavanda" },
  },
  {
    hex: "#FED7AA",
    labels: { en: "Salmon", it: "Salmone", es: "Salmón", fr: "Saumon", de: "Lachs", pt: "Salmão" },
  },
  {
    hex: "#FECDD3",
    labels: { en: "Cherry", it: "Ciliegia", es: "Cereza", fr: "Cerise", de: "Kirsche", pt: "Cereja" },
  },
  {
    hex: "#EFE6D5",
    labels: { en: "Buff / Tan", it: "Sabbia", es: "Arena", fr: "Sable", de: "Sand", pt: "Areia" },
  },
];

const HEX_COLOR_RE = /^#[0-9a-fA-F]{6}$/;

export function sanitizeHexColor(
  raw: string | null | undefined,
  fallback: string | null = null
): string | null {
  if (!raw) return fallback;
  const trimmed = raw.trim();
  return HEX_COLOR_RE.test(trimmed) ? trimmed : fallback;
}

export function colorLabelFor(
  hex: string | null | undefined,
  options: ColorOption[],
  language: UiLanguage
): string {
  const safe = sanitizeHexColor(hex);
  if (!safe) return NO_COLOR_LABEL[language] ?? NO_COLOR_LABEL.en;
  const norm = safe.toUpperCase();
  const hit = options.find((o) => o.hex.toUpperCase() === norm);
  if (hit) return hit.labels[language] ?? hit.labels.en;
  return norm;
}

interface ColorPickerDropdownProps {
  value: string | null;
  options: ColorOption[];
  language: UiLanguage;
  onChange: (hex: string | null) => void;
  allowClear?: boolean;
  compact?: boolean;
  title?: string;
  placeholder?: string;
  align?: "left" | "right";
}

export const ColorPickerDropdown: React.FC<ColorPickerDropdownProps> = React.memo(({
  value,
  options,
  language,
  onChange,
  allowClear = false,
  compact = false,
  title,
  placeholder,
  align = "right",
}) => {
  const [open, setOpen] = useState(false);
  const [coords, setCoords] = useState<{ left: number; top: number }>({ left: 0, top: 0 });
  const triggerRef = useRef<HTMLButtonElement | null>(null);
  const menuRef = useRef<HTMLDivElement | null>(null);
  const menuId = useId();

  const closeMenu = (restoreFocus = false) => {
    setOpen(false);
    if (restoreFocus) {
      triggerRef.current?.focus({ preventScroll: true });
    }
  };

  const computePosition = () => {
    const btn = triggerRef.current;
    if (!btn) return;
    const rect = btn.getBoundingClientRect();
    const menuWidth = 178;
    const estimatedHeight = Math.min(340, options.length * 29 + (allowClear ? 44 : 16));
    let left = align === "right" ? rect.right - menuWidth : rect.left;
    left = Math.max(8, Math.min(left, window.innerWidth - menuWidth - 8));
    let top = rect.bottom + 5;
    if (top + estimatedHeight > window.innerHeight - 10) {
      top = Math.max(8, rect.top - estimatedHeight - 5);
    }
    setCoords({ left, top });
  };

  useLayoutEffect(() => {
    if (!open) return;
    computePosition();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open, options.length, allowClear, align]);

  useEffect(() => {
    if (!open) return;
    const onPointerDown = (e: MouseEvent) => {
      const target = e.target as Node | null;
      if (
        (triggerRef.current && target && triggerRef.current.contains(target)) ||
        (menuRef.current && target && menuRef.current.contains(target))
      ) {
        return;
      }
      setOpen(false);
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        e.stopPropagation();
        e.stopImmediatePropagation();
        closeMenu(true);
      }
    };
    const onScroll = (e: Event) => {
      const target = e.target as Node | null;
      if (menuRef.current && target && menuRef.current.contains(target)) return;
      const hadFocus = Boolean(menuRef.current?.contains(document.activeElement));
      closeMenu(hadFocus);
    };
    window.addEventListener("mousedown", onPointerDown, true);
    window.addEventListener("keydown", onKeyDown, true);
    window.addEventListener("scroll", onScroll, true);
    window.addEventListener("resize", onScroll);
    return () => {
      window.removeEventListener("mousedown", onPointerDown, true);
      window.removeEventListener("keydown", onKeyDown, true);
      window.removeEventListener("scroll", onScroll, true);
      window.removeEventListener("resize", onScroll);
    };
  }, [open]);

  const safeValue = sanitizeHexColor(value);
  const activeNorm = safeValue?.toUpperCase() ?? null;
  const label = safeValue
    ? colorLabelFor(safeValue, options, language)
    : placeholder ?? (allowClear ? NO_COLOR_LABEL[language] : CHOOSE_COLOR_LABEL[language]);

  return (
    <>
      <button
        ref={triggerRef}
        type="button"
        className={`color-picker-trigger ${compact ? "compact" : ""} ${open ? "open" : ""}`}
        title={title ?? label}
        aria-haspopup="listbox"
        aria-expanded={open}
        aria-controls={open ? menuId : undefined}
        onClick={(e) => {
          e.stopPropagation();
          setOpen((v) => !v);
        }}
      >
        <span
          className={`color-picker-swatch ${!safeValue ? "empty" : ""}`}
          style={safeValue ? { backgroundColor: safeValue } : undefined}
        />
        {!compact && <span className="color-picker-label">{label}</span>}
        <ChevronDown size={12} className="color-picker-chevron" />
      </button>

      {open &&
        createPortal(
          <div
            ref={menuRef}
            id={menuId}
            className="color-picker-menu"
            role="listbox"
            style={{ left: coords.left, top: coords.top }}
            onClick={(e) => e.stopPropagation()}
            onMouseDown={(e) => e.stopPropagation()}
          >
            {options.map((opt) => {
              const isSelected = activeNorm === opt.hex.toUpperCase();
              const optLabel = opt.labels[language] ?? opt.labels.en;
              return (
                <button
                  key={opt.hex}
                  type="button"
                  role="option"
                  aria-selected={isSelected}
                  className={`color-picker-option ${isSelected ? "selected" : ""}`}
                  onClick={() => {
                    onChange(opt.hex);
                    closeMenu(true);
                  }}
                >
                  <span
                    className="color-picker-option-swatch"
                    style={{ backgroundColor: opt.hex }}
                  />
                  <span className="color-picker-option-label">{optLabel}</span>
                  {isSelected && <Check size={13} className="color-picker-check" />}
                </button>
              );
            })}
            {allowClear && (
              <>
                <div className="color-picker-divider" />
                <button
                  type="button"
                  role="option"
                  aria-selected={safeValue === null}
                  className={`color-picker-option ${safeValue === null ? "selected" : ""}`}
                  onClick={() => {
                    onChange(null);
                    closeMenu(true);
                  }}
                >
                  <span className="color-picker-option-swatch empty" />
                  <span className="color-picker-option-label">
                    {NO_COLOR_LABEL[language] ?? NO_COLOR_LABEL.en}
                  </span>
                  {safeValue === null && <Check size={13} className="color-picker-check" />}
                </button>
              </>
            )}
          </div>,
          document.body
        )}
    </>
  );
});
